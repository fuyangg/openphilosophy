use super::*;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct CaseActivity {
    #[serde(flatten)]
    case: CaseSummary,
    entries: i64,
    progress: Option<Progress>,
}

#[derive(Serialize)]
struct Progress {
    entry_id: String,
    created_at: String,
    completed: usize,
    open_items: usize,
    conclusions: usize,
    has_newer_entries: bool,
}

#[derive(Serialize)]
pub struct TaskPage {
    items: Vec<Task>,
    next_offset: Option<usize>,
}

#[derive(Serialize)]
struct Task {
    case_id: String,
    status_id: String,
    #[serde(flatten)]
    item: crate::StatusItem,
}

#[derive(Default, Serialize)]
pub struct Overview {
    cases: Vec<CaseActivity>,
    days: BTreeMap<String, i64>,
    kinds: BTreeMap<String, i64>,
    references: i64,
    authors: i64,
}

fn status(entry: &Entry) -> Option<CaseStatus> {
    if entry.kind != STATUS_KIND {
        return None;
    }
    serde_json::from_str(entry.content.strip_prefix(STATUS_PREFIX)?).ok()
}

fn preview(entry: &Entry) -> String {
    let text = status(entry)
        .and_then(|s| {
            s.conclusions
                .into_iter()
                .chain(s.open_items)
                .chain(s.completed)
                .next()
        })
        .map(|item| item.text)
        .or_else(|| lesson::decode(entry).ok().map(|value| value.statement));
    text.as_deref()
        .unwrap_or(&entry.content)
        .chars()
        .take(180)
        .collect()
}

#[derive(Serialize)]
pub struct EntryPreview {
    id: String,
    case_id: String,
    kind: String,
    author: String,
    created_at: String,
    preview: String,
    references: i64,
}

#[derive(Serialize)]
pub struct PreviewPage {
    entries: Vec<EntryPreview>,
    next_cursor: Option<String>,
}

// Sequence numbers, rather than timestamps, define the latest publication.
// Walk the case_id/seq index backwards until the first matching status. This
// keeps task filtering independent of the size of older publication bodies.
const LATEST: &str = "(SELECT seq FROM entries WHERE case_id=c.id
    AND json_extract(record,'$.kind')=?1 AND instr(json_extract(record,'$.content'),?2)=1
    ORDER BY seq DESC LIMIT 1)";

impl SqliteRepository {
    /// All Cases for the selector, plus aggregates for one Case or the entire database.
    pub fn overview(&self, case_id: Option<&str>) -> Result<Overview, Error> {
        if let Some(id) = case_id {
            valid_id(id)?;
        }
        let tx = self.connection.unchecked_transaction()?;
        let mut overview = Overview::default();
        let mut cases = tx.prepare(&format!(
            "WITH activity AS (
                SELECT case_id, count(*) AS n, max(seq) AS last_seq FROM entries GROUP BY case_id
            )
            SELECT c.id, json_extract(c.record,'$.title'), json_extract(c.record,'$.created_at'),
                   coalesce(a.n,0), e.record, a.last_seq > e.seq
            FROM cases c LEFT JOIN activity a ON c.id=a.case_id
            LEFT JOIN entries e ON e.seq={LATEST}
            ORDER BY a.last_seq DESC, c.id"
        ))?;
        let mut rows = cases.query(params![STATUS_KIND, STATUS_PREFIX])?;
        while let Some(r) = rows.next()? {
            let progress = if let Some(record) = r.get::<_, Option<String>>(4)? {
                let entry: Entry = serde_json::from_str(&record)?;
                let has_newer_entries = r.get(5)?;
                status(&entry).map(|s| Progress {
                    entry_id: entry.id,
                    created_at: entry.created_at,
                    completed: s.completed.len(),
                    open_items: s.open_items.len(),
                    conclusions: s.conclusions.len(),
                    has_newer_entries,
                })
            } else {
                None
            };
            overview.cases.push(CaseActivity {
                case: CaseSummary {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    created_at: r.get(2)?,
                },
                entries: r.get(3)?,
                progress,
            });
        }
        let mut activity = tx.prepare(
            "SELECT date(json_extract(record,'$.created_at')), json_extract(record,'$.kind'),
                    count(*), sum(json_array_length(record,'$.references'))
             FROM entries WHERE ?1 IS NULL OR case_id=?1 GROUP BY 1,2",
        )?;
        let mut rows = activity.query([case_id])?;
        while let Some(row) = rows.next()? {
            let count = row.get::<_, i64>(2)?;
            *overview.days.entry(row.get(0)?).or_default() += count;
            *overview.kinds.entry(row.get(1)?).or_default() += count;
            overview.references += row.get::<_, i64>(3)?;
        }
        overview.authors = tx.query_row(
            "SELECT count(DISTINCT json_extract(record,'$.author'))
             FROM entries WHERE ?1 IS NULL OR case_id=?1",
            [case_id],
            |r| r.get(0),
        )?;
        Ok(overview)
    }

    /// Page the current items without loading historic reports or their evidence bodies.
    pub fn tasks(
        &self,
        case_id: Option<&str>,
        section: &str,
        query: &str,
        offset: usize,
    ) -> Result<TaskPage, Error> {
        if let Some(id) = case_id {
            valid_id(id)?;
        }
        if !matches!(section, "open_items" | "completed" | "conclusions") || query.len() > 512 {
            return Err(Error::Validation("invalid task filter".into()));
        }
        let mut stmt = self.connection.prepare(&format!(
            "SELECT e.record FROM cases c JOIN entries e ON e.seq={LATEST}
            WHERE (?3 IS NULL OR c.id=?3) ORDER BY e.seq DESC"
        ))?;
        let mut rows = stmt.query(params![STATUS_KIND, STATUS_PREFIX, case_id])?;
        let mut items = Vec::new();
        let mut skip = offset;
        while let Some(row) = rows.next()? {
            let entry: Entry = serde_json::from_str(&row.get::<_, String>(0)?)?;
            let Some(s) = status(&entry) else { continue };
            let values = match section {
                "completed" => s.completed,
                "conclusions" => s.conclusions,
                _ => s.open_items,
            };
            for item in values.into_iter().filter(|item| item.text.contains(query)) {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                if items.len() == 20 {
                    return Ok(TaskPage {
                        items,
                        next_offset: Some(offset + 20),
                    });
                }
                items.push(Task {
                    case_id: entry.case_id.clone(),
                    status_id: entry.id.clone(),
                    item,
                });
            }
        }
        Ok(TaskPage {
            items,
            next_offset: None,
        })
    }

    /// Keep large records out of list responses. The cursor is exclusive in append order.
    pub fn previews(
        &self,
        case_id: Option<&str>,
        kind: Option<&str>,
        query: Option<&str>,
        before: Option<&str>,
        limit: usize,
    ) -> Result<PreviewPage, Error> {
        if let Some(id) = case_id {
            valid_id(id)?;
        }
        if let Some(kind) = kind {
            bounded(kind, "kind", 128)?;
        }
        if let Some(query) = query {
            bounded(query, "query", 512)?;
        }
        check_limit(limit)?;
        let seq = before
            .map(str::parse::<i64>)
            .transpose()
            .map_err(|_| Error::Validation("invalid cursor".into()))?;
        let mut stmt = self.connection.prepare(
            "SELECT seq,record
             FROM entries WHERE seq < coalesce(?1,9223372036854775807)
             AND (?2 IS NULL OR case_id=?2)
             AND (?3 IS NULL OR json_extract(record,'$.kind')=?3)
             AND (?4 IS NULL OR instr(json_extract(record,'$.content'),?4)>0)
             ORDER BY seq DESC LIMIT ?5",
        )?;
        let mut rows = stmt.query(params![seq, case_id, kind, query, (limit + 1) as i64])?;
        let mut entries = Vec::new();
        let mut last = None;
        while let Some(r) = rows.next()? {
            if entries.len() == limit {
                return Ok(PreviewPage {
                    entries,
                    next_cursor: last,
                });
            }
            last = Some(r.get::<_, i64>(0)?.to_string());
            let entry: Entry = serde_json::from_str(&r.get::<_, String>(1)?)?;
            entries.push(EntryPreview {
                preview: preview(&entry),
                id: entry.id,
                case_id: entry.case_id,
                kind: entry.kind,
                author: entry.author,
                created_at: entry.created_at,
                references: entry.references.len() as i64,
            });
        }
        Ok(PreviewPage {
            entries,
            next_cursor: None,
        })
    }
}

#[derive(Serialize)]
pub struct RelatedEntry {
    id: String,
    author: String,
    relation: String,
    kind: String,
    preview: String,
    created_at: String,
}

#[derive(Serialize)]
pub struct EntryGraph {
    entry: Entry,
    lesson: Option<Lesson>,
    status: Option<CaseStatus>,
    sources: Vec<RelatedEntry>,
    follow_ups: Vec<RelatedEntry>,
    has_more_follow_ups: bool,
}

impl SqliteRepository {
    /// One hop in each direction, without resolving external lesson locators.
    pub fn entry_graph(&self, id: &str) -> Result<EntryGraph, Error> {
        let entry = self.get(id)?.ok_or_else(|| Error::NotFound {
            entity: "entry",
            id: id.to_owned(),
        })?;
        // Legacy free-form lessons still have a readable body and normal links.
        let lesson = lesson::decode(&entry).ok();
        let neighbors = |sql: &str| -> Result<Vec<RelatedEntry>, Error> {
            let mut stmt = self.connection.prepare(sql)?;
            let mut rows = stmt.query(params![id, entry.case_id])?;
            let mut nodes = Vec::new();
            while let Some(row) = rows.next()? {
                let neighbor: Entry = serde_json::from_str(&row.get::<_, String>(0)?)?;
                nodes.push(RelatedEntry {
                    preview: preview(&neighbor),
                    id: neighbor.id,
                    author: neighbor.author,
                    relation: row.get(1)?,
                    kind: neighbor.kind,
                    created_at: neighbor.created_at,
                });
            }
            Ok(nodes)
        };
        let sources = neighbors(
            "SELECT e.record, r.relation
             FROM entry_references r JOIN entries e ON e.id=r.target_id AND e.case_id=r.case_id
             WHERE r.source_id=?1 AND r.case_id=?2 ORDER BY r.position",
        )?;
        let mut follow_ups = neighbors(
            "SELECT e.record, r.relation
             FROM entry_references r JOIN entries e ON e.id=r.source_id AND e.case_id=r.case_id
             WHERE r.target_id=?1 AND r.case_id=?2 ORDER BY e.seq DESC, r.position LIMIT 101",
        )?;
        let has_more_follow_ups = follow_ups.len() > 100;
        follow_ups.truncate(100);
        Ok(EntryGraph {
            status: status(&entry),
            entry,
            lesson,
            sources,
            follow_ups,
            has_more_follow_ups,
        })
    }
}
