mod dashboard;
pub use dashboard::{
    CaseActivity, EntryGraph, EntryPreview, Overview, PreviewPage, RelatedEntry, TaskPage,
};
mod lesson;
pub use lesson::{EvidenceLocator, FollowUp, Lesson, LessonView};
mod archive;
mod memory;
mod search;
use crate::{
    Case, CasePage, CaseStatus, CaseSummary, CaseWithStatus, Entry, Error, HistoryOrder,
    HistoryPage, NewCase, NewEntry, PublishedStatus, Repository,
    model::{STATUS_KIND, STATUS_PREFIX, bounded, encode, valid_id},
};
pub use archive::ArchiveSummary;
pub use memory::*;
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
pub use search::{IndexStatus, KnowledgeIndex, SearchHit, SearchPage};
use std::{path::Path, time::Duration};

pub struct SqliteRepository {
    connection: Connection,
}

impl SqliteRepository {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.pragma_update(None, "foreign_keys", true)?;
        connection.pragma_update(None, "recursive_triggers", true)?;
        connection.pragma_update(None, "synchronous", "FULL")?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match version {
            0 | 1 => {
                if version == 0 {
                    tx.execute_batch(SCHEMA)?;
                }
                tx.execute_batch(REQUEST_SCHEMA)?;
                tx.pragma_update(None, "user_version", 2)?;
            }
            2 => {}
            other => return Err(Error::UnsupportedSchema(other)),
        }
        tx.commit()?;
        Ok(Self { connection })
    }

    /// Open an existing database without creating, migrating, or modifying it.
    pub fn open_read_only(path: impl AsRef<Path>) -> Result<Self, Error> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        let version = connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
        match version {
            1 | 2 => Ok(Self { connection }),
            other => Err(Error::UnsupportedSchema(other)),
        }
    }

    /// Find Cases by literal title substring with ASCII case folding, in UUID order.
    pub fn list_cases(
        &self,
        query: Option<&str>,
        after: Option<&str>,
        limit: usize,
    ) -> Result<CasePage, Error> {
        check_limit(limit)?;
        if let Some(query) = query {
            bounded(query, "query", 512)?;
        }
        if let Some(after) = after {
            valid_id(after)?;
        }

        let mut statement = self.connection.prepare(
            "SELECT id, json_extract(record, '$.title'), json_extract(record, '$.created_at')
             FROM cases WHERE id > ?1
             AND (?2 IS NULL OR instr(lower(json_extract(record, '$.title')), lower(?2)) > 0)
             ORDER BY id LIMIT ?3",
        )?;
        let rows = statement.query_map(
            params![after.unwrap_or(""), query, (limit + 1) as i64],
            |r| {
                Ok(CaseSummary {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    created_at: r.get(2)?,
                })
            },
        )?;
        let mut cases = rows.collect::<Result<Vec<_>, _>>()?;
        let next_cursor = if cases.len() > limit {
            cases.pop();
            cases.last().map(|case| case.id.clone())
        } else {
            None
        };
        Ok(CasePage { cases, next_cursor })
    }

    pub fn create_case_with_request_id(
        &mut self,
        input: NewCase,
        request_id: Option<&str>,
    ) -> Result<Case, Error> {
        check_request_id(request_id)?;
        let case = Case::create(input)?;
        let json = encode(&case)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(result) = prior_write(&tx, request_id)? {
            let original: Case = decode_result(result.case)?;
            if original.title == case.title {
                return Ok(original);
            }
            return Err(Error::RequestConflict);
        }
        tx.execute(
            "INSERT INTO cases (id, record) VALUES (?1, ?2)",
            params![case.id, json],
        )?;
        remember_write(&tx, request_id, Some(&case.id), None)?;
        tx.commit()?;
        Ok(case)
    }

    pub fn append_with_request_id(
        &mut self,
        input: NewEntry,
        request_id: Option<&str>,
    ) -> Result<Entry, Error> {
        self.append_scoped(input, request_id, &[])
    }

    fn append_scoped(
        &mut self,
        input: NewEntry,
        request_id: Option<&str>,
        sources: &[String],
    ) -> Result<Entry, Error> {
        check_request_id(request_id)?;
        let entry = Entry::create(input)?;
        validate_status(&entry)?;
        let json = encode(&entry)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        lesson::validate_lesson(&tx, &entry, sources)?;
        if let Some(result) = prior_write(&tx, request_id)? {
            let original: Entry = decode_result(result.entry)?;
            if original.case_id == entry.case_id
                && original.kind == entry.kind
                && original.content == entry.content
                && original.author == entry.author
                && original.references == entry.references
            {
                return Ok(original);
            }
            return Err(Error::RequestConflict);
        }
        insert_entry(&tx, &entry, &json)?;
        remember_write(&tx, request_id, None, Some(&entry.id))?;
        tx.commit()?;
        Ok(entry)
    }

    pub fn publish_status(
        &mut self,
        case_id: String,
        author: String,
        status: CaseStatus,
        request_id: Option<&str>,
    ) -> Result<PublishedStatus, Error> {
        let entry = self.append_with_request_id(
            NewEntry {
                case_id,
                author,
                kind: STATUS_KIND.into(),
                content: format!("{STATUS_PREFIX}{}", serde_json::to_string(&status)?),
                references: status.references()?,
            },
            request_id,
        )?;
        Ok(PublishedStatus {
            entry_id: entry.id,
            created_at: entry.created_at,
            status,
        })
    }

    pub fn get_case_with_status(&self, case_id: &str) -> Result<Option<CaseWithStatus>, Error> {
        case_with_status(&self.connection, case_id)
    }
}

fn case_with_status(db: &Connection, case_id: &str) -> Result<Option<CaseWithStatus>, Error> {
    valid_id(case_id)?;
    // Select the status and check its freshness in the same SQLite snapshot.
    let row = db
        .query_row(
            "WITH latest_status AS (
                SELECT seq, record FROM entries WHERE case_id = ?1
                    AND json_extract(record, '$.kind') = ?2
                    AND instr(json_extract(record, '$.content'), ?3) = 1
                ORDER BY seq DESC LIMIT 1
            )
            SELECT cases.record, latest_status.record,
                EXISTS(SELECT 1 FROM entries WHERE case_id = ?1 AND seq > latest_status.seq)
            FROM cases LEFT JOIN latest_status ON 1 = 1 WHERE cases.id = ?1",
            params![case_id, STATUS_KIND, STATUS_PREFIX],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, bool>(2)?,
                ))
            },
        )
        .optional()?;
    let Some((case_json, status_json, has_newer_entries)) = row else {
        return Ok(None);
    };
    let current_status = if let Some(json) = status_json {
        let entry: Entry = serde_json::from_str(&json)?;
        let content = entry
            .content
            .strip_prefix(STATUS_PREFIX)
            .ok_or_else(|| Error::Validation("invalid published status format".into()))?;
        Some(PublishedStatus {
            entry_id: entry.id,
            created_at: entry.created_at,
            status: serde_json::from_str(content)?,
        })
    } else {
        None
    };
    Ok(Some(CaseWithStatus {
        case: serde_json::from_str(&case_json)?,
        current_status,
        has_newer_entries,
    }))
}

impl Repository for SqliteRepository {
    fn create_case(&mut self, input: NewCase) -> Result<Case, Error> {
        self.create_case_with_request_id(input, None)
    }

    fn get_case(&self, id: &str) -> Result<Option<Case>, Error> {
        valid_id(id)?;
        let json: Option<String> = self
            .connection
            .query_row("SELECT record FROM cases WHERE id=?1", [id], |r| r.get(0))
            .optional()?;
        json.map(|j| serde_json::from_str(&j).map_err(Error::from))
            .transpose()
    }

    fn append(&mut self, input: NewEntry) -> Result<Entry, Error> {
        self.append_with_request_id(input, None)
    }

    fn get(&self, id: &str) -> Result<Option<Entry>, Error> {
        valid_id(id)?;
        let json: Option<String> = self
            .connection
            .query_row("SELECT record FROM entries WHERE id=?1", [id], |r| r.get(0))
            .optional()?;
        json.map(|j| serde_json::from_str(&j).map_err(Error::from))
            .transpose()
    }

    fn history(
        &self,
        case_id: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<HistoryPage, Error> {
        self.history_with_order(case_id, after, limit, HistoryOrder::OldestFirst)
    }
}

impl SqliteRepository {
    pub fn history_with_order(
        &self,
        case_id: &str,
        after: Option<&str>,
        limit: usize,
        order: HistoryOrder,
    ) -> Result<HistoryPage, Error> {
        valid_id(case_id)?;
        check_limit(limit)?;
        let (prefix, query) = match order {
            HistoryOrder::OldestFirst => (
                "",
                "SELECT seq, record FROM entries WHERE case_id=?1 AND seq>?2 ORDER BY seq LIMIT ?3",
            ),
            HistoryOrder::NewestFirst => (
                "newest:",
                "SELECT seq, record FROM entries WHERE case_id=?1 AND seq<=?2 ORDER BY seq DESC LIMIT ?3",
            ),
        };
        let cursor = match after {
            Some(value) => value
                .strip_prefix(prefix)
                .and_then(|seq| {
                    seq.parse::<i64>()
                        .ok()
                        .filter(|n| *n > 0 && n.to_string() == seq)
                })
                .ok_or_else(|| Error::Validation("invalid history cursor".into()))?,
            None => match order {
                HistoryOrder::OldestFirst => 0,
                HistoryOrder::NewestFirst => i64::MAX,
            },
        };
        // The descending query uses an inclusive bound so the first page can include i64::MAX.
        let cursor = match order {
            HistoryOrder::NewestFirst if after.is_some() => cursor - 1,
            _ => cursor,
        };
        if self.get_case(case_id)?.is_none() {
            return Err(Error::NotFound {
                entity: "case",
                id: case_id.into(),
            });
        }
        let mut statement = self.connection.prepare(query)?;
        let rows = statement.query_map(params![case_id, cursor, (limit + 1) as i64], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut records = rows.collect::<Result<Vec<_>, _>>()?;
        let next_cursor = if records.len() > limit {
            records.pop();
            records.last().map(|r| format!("{prefix}{}", r.0))
        } else {
            None
        };
        let entries = records
            .into_iter()
            .map(|(_, json)| serde_json::from_str(&json).map_err(Error::from))
            .collect::<Result<_, _>>()?;
        Ok(HistoryPage {
            entries,
            next_cursor,
        })
    }
}

fn insert_entry(tx: &Transaction<'_>, entry: &Entry, json: &str) -> Result<(), Error> {
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM cases WHERE id=?1)",
        [&entry.case_id],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(Error::NotFound {
            entity: "case",
            id: entry.case_id.clone(),
        });
    }
    for reference in &entry.references {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM entries WHERE id=?1 AND case_id=?2)",
            params![reference.target_id, entry.case_id],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(Error::InvalidReference(reference.target_id.clone()));
        }
    }
    tx.execute(
        "INSERT INTO entries (id, case_id, record) VALUES (?1, ?2, ?3)",
        params![entry.id, entry.case_id, json],
    )?;
    for (position, reference) in entry.references.iter().enumerate() {
        tx.execute("INSERT INTO entry_references (source_id, case_id, position, target_id, relation) VALUES (?1, ?2, ?3, ?4, ?5)", params![entry.id, entry.case_id, position as i64, reference.target_id, reference.relation])?;
    }
    Ok(())
}

fn validate_status(entry: &Entry) -> Result<(), Error> {
    if entry.kind == STATUS_KIND
        && let Some(content) = entry.content.strip_prefix(STATUS_PREFIX)
    {
        let status: CaseStatus = serde_json::from_str(content)?;
        if status.references()? != entry.references {
            return Err(Error::Validation(
                "status entry references must match its evidence".into(),
            ));
        }
    }
    Ok(())
}

fn check_limit(limit: usize) -> Result<(), Error> {
    if !(1..=1000).contains(&limit) {
        return Err(Error::Validation("limit must be in 1..=1000".into()));
    }
    Ok(())
}

fn check_request_id(request_id: Option<&str>) -> Result<(), Error> {
    if let Some(id) = request_id {
        bounded(id, "request_id", 128)?;
    }
    Ok(())
}

struct WriteResult {
    case: Option<String>,
    entry: Option<String>,
}

fn prior_write(
    tx: &Transaction<'_>,
    request_id: Option<&str>,
) -> Result<Option<WriteResult>, Error> {
    let Some(id) = request_id else {
        return Ok(None);
    };
    Ok(tx
        .query_row(
            "SELECT cases.record, entries.record FROM write_requests
         LEFT JOIN cases ON cases.id = write_requests.case_id
         LEFT JOIN entries ON entries.id = write_requests.entry_id
         WHERE request_id = ?1",
            [id],
            |r| {
                Ok(WriteResult {
                    case: r.get(0)?,
                    entry: r.get(1)?,
                })
            },
        )
        .optional()?)
}

fn decode_result<T: serde::de::DeserializeOwned>(record: Option<String>) -> Result<T, Error> {
    let json = record.ok_or(Error::RequestConflict)?;
    Ok(serde_json::from_str(&json)?)
}

fn remember_write(
    tx: &Transaction<'_>,
    request_id: Option<&str>,
    case_id: Option<&str>,
    entry_id: Option<&str>,
) -> Result<(), Error> {
    if let Some(id) = request_id {
        tx.execute(
            "INSERT INTO write_requests (request_id, case_id, entry_id) VALUES (?1, ?2, ?3)",
            params![id, case_id, entry_id],
        )?;
    }
    Ok(())
}

const REQUEST_SCHEMA: &str = "
CREATE TABLE write_requests (
    request_id TEXT PRIMARY KEY NOT NULL,
    case_id TEXT UNIQUE REFERENCES cases(id),
    entry_id TEXT UNIQUE REFERENCES entries(id),
    CHECK ((case_id IS NULL) <> (entry_id IS NULL))
);
CREATE TRIGGER requests_no_update BEFORE UPDATE ON write_requests BEGIN SELECT RAISE(ABORT, 'append-only'); END;
CREATE TRIGGER requests_no_delete BEFORE DELETE ON write_requests BEGIN SELECT RAISE(ABORT, 'append-only'); END;
";

const SCHEMA: &str = "
CREATE TABLE cases (id TEXT PRIMARY KEY NOT NULL, record TEXT NOT NULL);
CREATE TABLE entries (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    case_id TEXT NOT NULL REFERENCES cases(id),
    record TEXT NOT NULL,
    UNIQUE(id, case_id)
);
CREATE INDEX entries_history ON entries(case_id, seq);
CREATE TABLE entry_references (
    source_id TEXT NOT NULL,
    case_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    target_id TEXT NOT NULL,
    relation TEXT NOT NULL,
    PRIMARY KEY(source_id, position),
    UNIQUE(source_id, target_id, relation),
    FOREIGN KEY(source_id, case_id) REFERENCES entries(id, case_id),
    FOREIGN KEY(target_id, case_id) REFERENCES entries(id, case_id)
);
CREATE TRIGGER cases_no_update BEFORE UPDATE ON cases BEGIN SELECT RAISE(ABORT, 'append-only'); END;
CREATE TRIGGER cases_no_delete BEFORE DELETE ON cases BEGIN SELECT RAISE(ABORT, 'append-only'); END;
CREATE TRIGGER entries_no_update BEFORE UPDATE ON entries BEGIN SELECT RAISE(ABORT, 'append-only'); END;
CREATE TRIGGER entries_no_delete BEFORE DELETE ON entries BEGIN SELECT RAISE(ABORT, 'append-only'); END;
CREATE TRIGGER references_no_update BEFORE UPDATE ON entry_references BEGIN SELECT RAISE(ABORT, 'append-only'); END;
CREATE TRIGGER references_no_delete BEFORE DELETE ON entry_references BEGIN SELECT RAISE(ABORT, 'append-only'); END;
";

#[cfg(test)]
mod tests;
