use super::*;
use crate::Reference;
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
pub struct SearchHit {
    pub entry_id: String,
    pub case_id: String,
    pub kind: String,
    pub created_at: String,
    pub excerpt: String,
    pub references: Vec<Reference>,
}

#[derive(Debug, Serialize)]
pub struct SearchPage {
    pub hits: Vec<SearchHit>,
    pub backend: &'static str,
    pub index_state: &'static str,
}

#[derive(Debug, Serialize)]
pub struct IndexStatus {
    pub state: &'static str,
    pub indexed_through: Option<i64>,
    pub latest_seq: i64,
    pub pending: i64,
}

/// A single Case, literal substring semantics, newest first.
pub trait KnowledgeIndex {
    fn search(
        &self,
        case_id: &str,
        query: &str,
        kind: Option<&str>,
        limit: usize,
    ) -> Result<SearchPage, Error>;
}

fn sidecar(db: &Connection, case_id: &str) -> Result<PathBuf, Error> {
    valid_id(case_id)?;
    let path = db
        .path()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Validation("index requires a file database".into()))?;
    Ok(format!("{path}.ophi-{case_id}.fts.db").into())
}

fn latest(db: &Connection, case_id: &str) -> Result<i64, Error> {
    valid_id(case_id)?;
    db.query_row(
        "SELECT coalesce((SELECT max(seq) FROM entries WHERE case_id=?1),0) FROM cases WHERE id=?1",
        [case_id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| Error::NotFound {
        entity: "case",
        id: case_id.into(),
    })
}

fn checkpoint(src: &Connection, idx: &Connection, case_id: &str) -> Result<i64, Error> {
    let (seq, id): (i64, Option<String>) = idx.query_row(
        "SELECT seq,entry_id FROM ophi_checkpoint WHERE case_id=?1 AND version=1",
        [case_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let anchor: Option<String> = src
        .query_row(
            "SELECT id FROM entries WHERE seq=?1 AND case_id=?2",
            params![seq, case_id],
            |r| r.get(0),
        )
        .optional()?;
    let last: Option<(i64, String)> = idx
        .query_row(
            "SELECT rowid,entry_id FROM docs ORDER BY rowid DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if seq < 0 || (seq == 0) != id.is_none() || id != anchor || last != id.map(|id| (seq, id)) {
        return Err(Error::Validation(
            "index checkpoint mismatch, rebuild the index".into(),
        ));
    }
    Ok(seq)
}

fn read_index(src: &Connection, case_id: &str) -> Result<Option<(Connection, i64)>, Error> {
    let path = sidecar(src, case_id)?;
    if !path.try_exists()? {
        return Ok(None);
    }
    let idx = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    idx.execute_batch("BEGIN")?;
    let seq = checkpoint(src, &idx, case_id)?;
    Ok(Some((idx, seq)))
}

impl SqliteRepository {
    pub fn index_status(&self, case_id: &str) -> Result<IndexStatus, Error> {
        let src = self.connection.unchecked_transaction()?;
        let latest_seq = latest(&src, case_id)?;
        let (state, indexed_through) = match read_index(&src, case_id) {
            Ok(Some((_, seq))) => (
                if seq == latest_seq {
                    "current"
                } else {
                    "stale"
                },
                Some(seq),
            ),
            Ok(None) => ("missing", None),
            Err(_) => ("unavailable", None),
        };
        let pending = src.query_row(
            "SELECT count(*) FROM entries WHERE case_id=?1 AND seq>?2",
            params![case_id, indexed_through.unwrap_or(0)],
            |r| r.get(0),
        )?;
        Ok(IndexStatus {
            state,
            indexed_through,
            latest_seq,
            pending,
        })
    }

    /// Only writes the derived database. Rebuilding and advancing the cursor commit together.
    pub fn sync_index(&self, case_id: &str, rebuild: bool) -> Result<IndexStatus, Error> {
        let path = sidecar(&self.connection, case_id)?;
        latest(&self.connection, case_id)?;
        let new_file = if !path.try_exists()? {
            Some(tempfile::NamedTempFile::new_in(path.parent().unwrap())?)
        } else {
            None
        };
        let mut idx = Connection::open_with_flags(
            new_file.as_ref().map_or(path.as_path(), |f| f.path()),
            OpenFlags::SQLITE_OPEN_READ_WRITE,
        )?;
        let tx = idx.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let src = self.connection.unchecked_transaction()?;
        let end = latest(&src, case_id)?;
        if new_file.is_some() {
            tx.execute_batch("CREATE TABLE ophi_checkpoint(version INTEGER,case_id TEXT PRIMARY KEY,seq INTEGER,entry_id TEXT);")?;
            tx.execute("INSERT INTO ophi_checkpoint VALUES(1,?1,0,NULL)", [case_id])?;
        } else {
            tx.query_row(
                "SELECT 1 FROM ophi_checkpoint WHERE case_id=?1 AND version=1",
                [case_id],
                |_| Ok(()),
            )?;
        }
        let start = if rebuild || new_file.is_some() {
            tx.execute_batch("DROP TABLE IF EXISTS docs;
                CREATE VIRTUAL TABLE docs USING fts5(entry_id UNINDEXED, body, tokenize='trigram case_sensitive 1');")?;
            0
        } else {
            checkpoint(&src, &tx, case_id)?
        };
        let mut rows=src.prepare("SELECT seq,id,json_extract(record,'$.content') FROM entries WHERE case_id=?1 AND seq>?2 ORDER BY seq")?;
        let mut rows = rows.query(params![case_id, start])?;
        {
            let mut insert =
                tx.prepare("INSERT OR REPLACE INTO docs(rowid,entry_id,body) VALUES (?1,?2,?3)")?;
            while let Some(r) = rows.next()? {
                insert.execute(params![
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?
                ])?;
            }
        }
        tx.execute(
            "UPDATE ophi_checkpoint SET seq=?1,entry_id=(SELECT entry_id FROM docs WHERE rowid=?1)",
            [end],
        )?;
        tx.execute_batch("INSERT INTO docs(docs) VALUES('integrity-check')")?;
        checkpoint(&src, &tx, case_id)?;
        tx.commit()?;
        drop(idx);
        if let Some(f) = new_file {
            f.persist_noclobber(path).map_err(|e| e.error)?;
        }
        Ok(IndexStatus {
            state: "current",
            indexed_through: Some(end),
            latest_seq: end,
            pending: 0,
        })
    }
}

struct Query<'a> {
    case_id: &'a str,
    text: &'a str,
    kind: Option<&'a str>,
    limit: usize,
}
impl Query<'_> {
    fn hit(&self, json: String) -> Result<SearchHit, Error> {
        let e: Entry = serde_json::from_str(&json)?;
        let pos = e
            .content
            .find(self.text)
            .ok_or_else(|| Error::Validation("missing match".into()))?;
        let start = e.content[..pos]
            .char_indices()
            .rev()
            .nth(47)
            .map_or(0, |(i, _)| i);
        Ok(SearchHit {
            entry_id: e.id,
            case_id: e.case_id,
            kind: e.kind,
            created_at: e.created_at,
            excerpt: e.content[start..].chars().take(160).collect(),
            references: e.references,
        })
    }
    fn scan(&self, src: &Connection, after: i64) -> Result<Vec<SearchHit>, Error> {
        let mut stmt = src.prepare(
            "SELECT record FROM entries WHERE case_id=?1 AND seq>?2
        AND (?3 IS NULL OR json_extract(record,'$.kind')=?3)
        AND instr(json_extract(record,'$.content'),?4)>0 ORDER BY seq DESC LIMIT ?5",
        )?;
        stmt.query_map(
            params![self.case_id, after, self.kind, self.text, self.limit as i64],
            |r| r.get(0),
        )?
        .map(|r| self.hit(r?))
        .collect()
    }

    fn indexed(&self, src: &Connection, end: i64) -> Result<Option<SearchPage>, Error> {
        let Some((idx, seq)) = read_index(src, self.case_id)? else {
            return Ok(None);
        };
        let mut hits = self.scan(src, seq)?;
        let mut matches = idx.prepare(
            "SELECT rowid,entry_id FROM docs WHERE docs MATCH ?1 AND rowid<=?2 ORDER BY rowid DESC",
        )?;
        let phrase = format!("\"{}\"", self.text.replace('"', "\"\""));
        let mut candidates = matches.query(params![phrase, seq])?;
        let mut get=src.prepare("SELECT record FROM entries WHERE case_id=?1 AND seq=?2 AND id=?3
            AND (?4 IS NULL OR json_extract(record,'$.kind')=?4) AND instr(json_extract(record,'$.content'),?5)>0")?;
        while hits.len() < self.limit {
            let Some(r) = candidates.next()? else { break };
            if let Some(json) = get
                .query_row(
                    params![
                        self.case_id,
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        self.kind,
                        self.text
                    ],
                    |r| r.get(0),
                )
                .optional()?
            {
                hits.push(self.hit(json)?);
            }
        }
        Ok(Some(SearchPage {
            hits,
            backend: "fts5",
            index_state: if end == seq { "current" } else { "stale" },
        }))
    }
}
impl KnowledgeIndex for SqliteRepository {
    fn search(
        &self,
        case_id: &str,
        query: &str,
        kind: Option<&str>,
        limit: usize,
    ) -> Result<SearchPage, Error> {
        bounded(query, "query", 512)?;
        if let Some(k) = kind {
            bounded(k, "kind", 128)?;
        }
        check_limit(limit)?;
        let src = self.connection.unchecked_transaction()?;
        let end = latest(&src, case_id)?;
        let q = Query {
            case_id,
            text: query,
            kind,
            limit,
        };
        let index_state = if query.chars().count() < 3 || query.contains('\0') {
            "bypassed"
        } else {
            match q.indexed(&src, end) {
                Ok(Some(page)) => return Ok(page),
                Ok(None) => "missing",
                Err(_) => "unavailable",
            }
        };
        Ok(SearchPage {
            hits: q.scan(&src, 0)?,
            backend: "scan",
            index_state,
        })
    }
}
