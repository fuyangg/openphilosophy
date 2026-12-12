use super::*;
use crate::MAX_RECORD_BYTES;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Write},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ArchiveSummary {
    pub cases: u64,
    pub entries: u64,
    pub receipts: u64,
    pub sha256: String,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Line {
    Header {
        version: u32,
    },
    Case {
        record: Case,
    },
    Entry {
        seq: i64,
        record: Entry,
    },
    Receipt {
        request_id: String,
        case_id: Option<String>,
        entry_id: Option<String>,
    },
    End {
        summary: ArchiveSummary,
    },
}

fn invalid() -> Error {
    Error::Validation("invalid archive or checksum".into())
}

fn metadata(id: &str, version: u32, created: &str) -> Result<(), Error> {
    valid_id(id)?;
    if version != 1 || OffsetDateTime::parse(created, &Rfc3339).is_err() {
        return Err(invalid());
    }
    Ok(())
}

fn temp(path: &Path) -> Result<tempfile::NamedTempFile, Error> {
    if path.try_exists()? {
        return Err(Error::Validation("destination must not exist".into()));
    }
    Ok(tempfile::NamedTempFile::new_in(
        path.parent().unwrap_or(Path::new(".")),
    )?)
}

fn finish(f: tempfile::NamedTempFile, path: &Path) -> Result<(), Error> {
    f.as_file().sync_all()?;
    f.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

impl SqliteRepository {
    pub fn export_archive(&self, path: &Path) -> Result<ArchiveSummary, Error> {
        let mut f = temp(path)?;
        let mut total = ArchiveSummary::default();
        let mut hash = Sha256::new();
        let mut emit = |line: Line| -> Result<(), Error> {
            let mut data = serde_json::to_vec(&line)?;
            data.push(b'\n');
            f.write_all(&data)?;
            hash.update(&data);
            Ok(())
        };
        let src = self.connection.unchecked_transaction()?;
        emit(Line::Header { version: 1 })?;
        let mut cases = src.prepare("SELECT record FROM cases ORDER BY id")?;
        for row in cases.query_map([], |r| r.get::<_, String>(0))? {
            emit(Line::Case {
                record: serde_json::from_str(&row?)?,
            })?;
            total.cases += 1;
        }
        let mut entries = src.prepare("SELECT seq,record FROM entries ORDER BY seq")?;
        let mut rows = entries.query([])?;
        while let Some(row) = rows.next()? {
            emit(Line::Entry {
                seq: row.get(0)?,
                record: serde_json::from_str(row.get_ref(1)?.as_str().map_err(|_| invalid())?)?,
            })?;
            total.entries += 1;
        }
        if src.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? == 2 {
            let mut stmt = src.prepare(
                "SELECT request_id,case_id,entry_id FROM write_requests ORDER BY request_id",
            )?;
            let mut rows = stmt.query([])?;
            while let Some(r) = rows.next()? {
                emit(Line::Receipt {
                    request_id: r.get(0)?,
                    case_id: r.get(1)?,
                    entry_id: r.get(2)?,
                })?;
                total.receipts += 1;
            }
        }
        total.sha256 = format!("{:x}", hash.finalize());
        serde_json::to_writer(
            &mut f,
            &Line::End {
                summary: total.clone(),
            },
        )?;
        f.write_all(b"\n")?;
        finish(f, path)?;
        Ok(total)
    }

    /// Import into a private, new database. Never run SQL supplied by an archive.
    pub fn restore_archive(path: &Path, destination: &Path) -> Result<ArchiveSummary, Error> {
        let f = temp(destination)?;
        let mut input = BufReader::new(File::open(path)?);
        let mut hash = Sha256::new();
        let mut db = Self::open(f.path())?;
        let tx = db.connection.transaction()?;
        let mut total = ArchiveSummary::default();
        let mut last = 0;
        let mut buf = Vec::new();
        let mut phase = 0;
        loop {
            buf.clear();
            input
                .by_ref()
                .take((MAX_RECORD_BYTES + 1024) as u64)
                .read_until(b'\n', &mut buf)?;
            if !buf.ends_with(b"\n") {
                return Err(invalid());
            }
            match serde_json::from_slice::<Line>(&buf)? {
                Line::Header { version: 1 } if phase == 0 => phase = 1,
                Line::Case { record: c } if phase == 1 => {
                    metadata(&c.id, c.schema_version, &c.created_at)?;
                    bounded(&c.title, "title", 512)?;
                    tx.execute(
                        "INSERT INTO cases(id,record) VALUES(?1,?2)",
                        params![c.id, encode(&c)?],
                    )?;
                    total.cases += 1;
                }
                Line::Entry { seq, record: e } if (1..=2).contains(&phase) && seq > last => {
                    phase = 2;
                    last = seq;
                    metadata(&e.id, e.schema_version, &e.created_at)?;
                    Entry::create(NewEntry {
                        case_id: e.case_id.clone(),
                        kind: e.kind.clone(),
                        author: e.author.clone(),
                        content: e.content.clone(),
                        references: e.references.clone(),
                    })?;
                    validate_status(&e)?;
                    tx.execute(
                        "INSERT INTO entries(seq,id,case_id,record) VALUES(?1,?2,?3,?4)",
                        params![seq, e.id, e.case_id, encode(&e)?],
                    )?;
                    for (position, r) in e.references.iter().enumerate() {
                        if r.target_id == e.id {
                            return Err(invalid());
                        }
                        // Immediate composite foreign keys require an earlier same-Case target.
                        tx.execute(
                            "INSERT INTO entry_references VALUES(?1,?2,?3,?4,?5)",
                            params![e.id, e.case_id, position as i64, r.target_id, r.relation],
                        )?;
                    }
                    total.entries += 1;
                }
                Line::Receipt {
                    request_id,
                    case_id,
                    entry_id,
                } if phase > 0 => {
                    phase = 3;
                    check_request_id(Some(&request_id))?;
                    remember_write(
                        &tx,
                        Some(&request_id),
                        case_id.as_deref(),
                        entry_id.as_deref(),
                    )?;
                    total.receipts += 1;
                }
                Line::End { summary } if phase > 0 => {
                    total.sha256 = format!("{:x}", hash.finalize());
                    if total != summary || !input.fill_buf()?.is_empty() {
                        return Err(invalid());
                    }
                    break;
                }
                _ => return Err(invalid()),
            }
            hash.update(&buf);
        }
        if tx.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))? != "ok" {
            return Err(invalid());
        }
        tx.commit()?;
        drop(db);
        finish(f, destination)?;
        Ok(total)
    }
}
