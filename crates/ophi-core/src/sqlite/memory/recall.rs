use super::*;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recall {
    pub case_id: String,
    pub task: String,
    pub budget_tokens: Option<usize>,
    pub limit: Option<usize>,
    pub after: Option<String>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Correction {
    pub entry_id: String,
    pub relation: String,
    pub excerpt: String,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct RecallHit {
    pub entry_id: String,
    pub kind: String,
    pub excerpt: String,
    pub evidence_ids: Vec<String>,
    pub corrections: Vec<Correction>,
    pub more_links: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct RecallPage {
    pub status_id: Option<String>,
    pub has_newer_entries: bool,
    pub hits: Vec<RecallHit>,
    pub next_cursor: Option<String>,
}

fn cursor(after: Option<&str>) -> Result<(i64, i64), Error> {
    let Some(after) = after else {
        return Ok((9, i64::MAX));
    };
    let (score, seq) = after
        .split_once(':')
        .ok_or_else(|| invalid("invalid recall cursor"))?;
    match (score.parse::<i64>(), seq.parse::<i64>()) {
        (Ok(score @ 1..=8), Ok(seq @ 1..)) => Ok((score, seq)),
        _ => Err(invalid("invalid recall cursor")),
    }
}

fn snippet(text: &str, terms: &[String]) -> String {
    if text.chars().nth(160).is_none() {
        return text.to_owned();
    }
    let folded = text.to_ascii_lowercase();
    let pos = terms
        .iter()
        .filter_map(|t| folded.find(t))
        .min()
        .unwrap_or(0);
    let start = text[..pos]
        .char_indices()
        .rev()
        .nth(24)
        .map_or(0, |(i, _)| i);
    text[start..].chars().take(160).collect()
}

// Rebuild each hit from the same source snapshot. Inbound corrections can be
// relevant even when none of their words match the original query.
fn hit(db: &Connection, case_id: &str, id: &str, terms: &[String]) -> Result<RecallHit, Error> {
    let record: String = db.query_row(
        "SELECT record FROM entries WHERE case_id=?1 AND id=?2",
        params![case_id, id],
        |row| row.get(0),
    )?;
    let entry: Entry = serde_json::from_str(&record)?;
    let excerpt = if let Ok(lesson) = lesson::decode(&entry) {
        snippet(
            &format!(
                "{} | {} | {}",
                lesson.statement, lesson.applies_when, lesson.limitations
            ),
            terms,
        )
    } else {
        snippet(&entry.content, terms)
    };
    let mut corrections = vec![];
    let mut stmt = db.prepare(
        "SELECT r.source_id,r.relation,e.record FROM entry_references r
         JOIN entries e ON e.id=r.source_id AND e.case_id=r.case_id
         WHERE r.case_id=?1 AND r.target_id=?2 AND r.relation IN ('contradicts','supersedes')
         ORDER BY e.seq DESC,r.position LIMIT 3",
    )?;
    let mut rows = stmt.query(params![case_id, id])?;
    while let Some(row) = rows.next()? {
        let source: Entry = serde_json::from_str(
            row.get_ref(2)?
                .as_str()
                .map_err(|_| invalid("invalid record"))?,
        )?;
        let text = lesson::decode(&source)
            .map(|l| l.statement)
            .unwrap_or(source.content);
        corrections.push(Correction {
            entry_id: row.get(0)?,
            relation: row.get(1)?,
            excerpt: text.chars().take(112).collect(),
        });
    }
    let more_links = entry.references.len() > 2 || corrections.len() > 2;
    corrections.truncate(2);
    Ok(RecallHit {
        entry_id: entry.id,
        kind: entry.kind,
        excerpt,
        evidence_ids: entry
            .references
            .into_iter()
            .take(2)
            .map(|r| r.target_id)
            .collect(),
        corrections,
        more_links,
    })
}

impl RecallHit {
    // Never return an unqualified claim just because a correction didn't fit.
    fn shrink(&mut self) -> bool {
        if self.corrections.len() > 1 {
            self.corrections.pop();
            self.more_links = true;
        } else if self.evidence_ids.len() > 1 {
            self.evidence_ids.pop();
            self.more_links = true;
        } else if self.excerpt.len() > 48 {
            self.excerpt = self
                .excerpt
                .chars()
                .take(self.excerpt.chars().count() / 2)
                .collect();
        } else if let Some(link) = self
            .corrections
            .first_mut()
            .filter(|c| !c.excerpt.is_empty())
        {
            link.excerpt.clear();
        } else if self.evidence_ids.pop().is_some() {
            self.more_links = true;
        } else if !self.excerpt.is_empty() {
            self.excerpt.clear();
        } else if !self.kind.is_empty() {
            self.kind.clear();
        } else {
            return false;
        }
        true
    }
}

impl SqliteRepository {
    pub fn recall(&self, query: Recall) -> Result<RecallPage, Error> {
        bounded(&query.task, "task", 512)?;
        let limit = query.limit.unwrap_or(5);
        let budget = query.budget_tokens.unwrap_or(800);
        if !(1..=10).contains(&limit) || !(512..=8192).contains(&budget) {
            return Err(invalid("limit must be 1..10 and budget_tokens 512..8192"));
        }
        let (score, seq) = cursor(query.after.as_deref())?;
        let mut terms: Vec<_> = query
            .task
            .split_whitespace()
            .map(str::to_ascii_lowercase)
            .collect();
        terms.sort();
        terms.dedup();
        if terms.len() > 8 {
            return Err(invalid("use up to 8 distinct search terms"));
        }
        let db = self.connection.unchecked_transaction()?;
        let state = case_with_status(&db, &query.case_id)?.ok_or_else(|| Error::NotFound {
            entity: "case",
            id: query.case_id.clone(),
        })?;
        let mut page = RecallPage {
            status_id: state.current_status.map(|s| s.entry_id),
            has_newer_entries: state.has_newer_entries,
            hits: vec![],
            next_cursor: None,
        };
        // Rank IDs only. Sorting full records would materialize large bodies.
        let mut stmt = db.prepare(
            "WITH ranked AS (
                SELECT id, seq, (SELECT count(*) FROM json_each(?2) t
                    WHERE instr(lower(json_extract(e.record,'$.content')), t.value)>0) AS score
                FROM entries e WHERE case_id=?1 AND NOT (
                    json_extract(record,'$.kind')=?3 AND instr(json_extract(record,'$.content'),?4)=1)
             ) SELECT id,score,seq FROM ranked
             WHERE score>0 AND (score,seq)<(?5,?6)
             ORDER BY score DESC, seq DESC LIMIT ?7")?;
        let matches = stmt
            .query_map(
                params![
                    query.case_id,
                    serde_json::to_string(&terms)?,
                    STATUS_KIND,
                    STATUS_PREFIX,
                    score,
                    seq,
                    (limit + 1) as i64
                ],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                },
            )?
            .collect::<Result<Vec<_>, _>>()?;
        for (i, (id, rank, position)) in matches.iter().take(limit).enumerate() {
            let previous = page.next_cursor.take();
            page.next_cursor = (i + 1 < matches.len()).then(|| format!("{rank}:{position}"));
            page.hits.push(hit(&db, &query.case_id, id, &terms)?);
            // One unit per serialized UTF-8 byte is a conservative upper bound
            // for byte-level BPE. Include metadata, JSON escaping and the cursor.
            while serde_json::to_vec(&page)?.len() > budget {
                if i > 0 {
                    page.hits.pop();
                    page.next_cursor = previous;
                    return Ok(page);
                }
                if !page.hits[0].shrink() {
                    return Err(invalid("increase budget_tokens"));
                }
            }
        }
        Ok(page)
    }
}
