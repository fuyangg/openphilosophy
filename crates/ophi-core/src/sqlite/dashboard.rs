use super::*;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct CaseActivity {
    #[serde(flatten)]
    case: CaseSummary,
    entries: i64,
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

impl SqliteRepository {
    /// All Cases for the selector, plus aggregates for one Case or the entire database.
    pub fn overview(&self, case_id: Option<&str>) -> Result<Overview, Error> {
        if let Some(id) = case_id {
            valid_id(id)?;
        }
        let tx = self.connection.unchecked_transaction()?;
        let mut overview = Overview::default();
        let mut cases = tx.prepare(
            "SELECT c.id, json_extract(c.record,'$.title'), json_extract(c.record,'$.created_at'),
                    count(e.seq)
             FROM cases c LEFT JOIN entries e ON c.id=e.case_id
             GROUP BY c.id ORDER BY max(e.seq) DESC, c.id",
        )?;
        overview.cases = cases
            .query_map([], |r| {
                Ok(CaseActivity {
                    case: CaseSummary {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        created_at: r.get(2)?,
                    },
                    entries: r.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?;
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
