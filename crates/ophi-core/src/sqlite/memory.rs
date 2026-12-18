//! Budgeted, Case-local reads and atomic multi-entry writes.
use super::*;
use crate::{Reference, StatusItem};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

mod recall;
pub use recall::*;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub kind: String,
    pub content: String,
    #[serde(default)]
    pub references: Vec<Reference>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Addition {
    pub text: String,
    #[serde(default)]
    pub entry_ids: Vec<String>,
    /// Zero-based positions in this batch.
    #[serde(default)]
    pub change_indices: Vec<usize>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StatusDelta {
    pub conclusions: Vec<Addition>,
    pub completed: Vec<Addition>,
    pub open_items: Vec<Addition>,
    pub base_status_id: Option<String>,
    pub resolve_open_items: Vec<usize>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Remember {
    pub case_id: String,
    pub author: String,
    pub batch_id: String,
    pub changes: Vec<Change>,
    pub status_delta: Option<StatusDelta>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Remembered {
    pub entry_ids: Vec<String>,
    pub status_id: Option<String>,
}

fn invalid(reason: &str) -> Error {
    Error::Validation(reason.into())
}

impl StatusDelta {
    fn apply(self, current: Option<PublishedStatus>, ids: &[String]) -> Result<CaseStatus, Error> {
        if let Some(base) = &self.base_status_id {
            if current.as_ref().map(|s| &s.entry_id) != Some(base) {
                return Err(invalid("stale base_status_id, read the latest status"));
            }
        } else if !self.resolve_open_items.is_empty() {
            return Err(invalid("resolving open items requires base_status_id"));
        }
        let mut status = current.map(|s| s.status).unwrap_or(CaseStatus {
            conclusions: vec![],
            completed: vec![],
            open_items: vec![],
        });
        if self.resolve_open_items.is_empty()
            && self.conclusions.is_empty()
            && self.completed.is_empty()
            && self.open_items.is_empty()
        {
            return Err(invalid("empty status_delta"));
        }
        let mut resolved = self.resolve_open_items;
        resolved.sort_unstable();
        resolved.dedup();
        for index in resolved.into_iter().rev() {
            if index >= status.open_items.len() {
                return Err(invalid("unknown open item index"));
            }
            status.open_items.remove(index);
        }
        for (dest, additions) in [
            (&mut status.conclusions, self.conclusions),
            (&mut status.completed, self.completed),
            (&mut status.open_items, self.open_items),
        ] {
            for item in additions {
                let mut entry_ids = item.entry_ids;
                for i in item.change_indices {
                    entry_ids.push(
                        ids.get(i)
                            .ok_or_else(|| invalid("unknown change index"))?
                            .clone(),
                    );
                }
                dest.push(StatusItem {
                    text: item.text,
                    entry_ids,
                });
            }
        }
        Ok(status)
    }
}

impl SqliteRepository {
    /// One IMMEDIATE transaction covers changes, the optional status and every receipt.
    pub fn remember(&mut self, input: Remember) -> Result<Remembered, Error> {
        valid_id(&input.batch_id)?;
        valid_id(&input.case_id)?;
        if !(1..=16).contains(&input.changes.len()) {
            return Err(invalid("expected 1 to 16 changes"));
        }
        // Keep receipts portable through v1 archives and v2 databases. A fixed
        // UUID prefix makes this lookup unambiguous and indexable with GLOB.
        let prefix = format!("ophi:batch:v1:{}:", input.batch_id);
        // Bind the normalized payload to each generated UUID. A legacy write
        // can choose its request ID, but cannot choose the resulting entry ID.
        let digest = Sha256::new().chain_update(serde_json::to_vec(&input)?);
        let key = |i: usize, id: &str| {
            let hash = digest.clone().chain_update(id).finalize();
            format!("{prefix}{hash:x}:{i:02}")
        };
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous = tx
            .prepare(
                "SELECT w.request_id, e.id FROM write_requests w
                 LEFT JOIN entries e ON e.id=w.entry_id AND e.case_id=?2
                 WHERE w.request_id GLOB ?1 ORDER BY substr(w.request_id,-2) LIMIT 18",
            )?
            .query_map(params![format!("{prefix}*"), input.case_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut entry_ids = Vec::new();
        if !previous.is_empty() {
            if previous.len() != input.changes.len() + usize::from(input.status_delta.is_some()) {
                return Err(Error::RequestConflict);
            }
            for (i, (receipt, id)) in previous.into_iter().enumerate() {
                let id = id.ok_or(Error::RequestConflict)?;
                if receipt != key(i, &id) {
                    return Err(Error::RequestConflict);
                }
                entry_ids.push(id);
            }
            let status_id = input.status_delta.and_then(|_| entry_ids.pop());
            return Ok(Remembered {
                entry_ids,
                status_id,
            });
        }
        for change in input.changes {
            if change.kind == STATUS_KIND {
                return Err(invalid("use status_delta to publish status"));
            }
            let entry = Entry::create(NewEntry {
                case_id: input.case_id.clone(),
                author: input.author.clone(),
                kind: change.kind,
                content: change.content,
                references: change.references,
            })?;
            lesson::validate_lesson(&tx, &entry, &[])?;
            insert_entry(&tx, &entry, &encode(&entry)?)?;
            remember_write(
                &tx,
                Some(&key(entry_ids.len(), &entry.id)),
                None,
                Some(&entry.id),
            )?;
            entry_ids.push(entry.id);
        }
        let status_id = if let Some(delta) = input.status_delta {
            let current = case_with_status(&tx, &input.case_id)?.and_then(|s| s.current_status);
            let status = delta.apply(current, &entry_ids)?;
            let entry = Entry::create(NewEntry {
                case_id: input.case_id,
                author: input.author,
                kind: STATUS_KIND.into(),
                content: format!("{STATUS_PREFIX}{}", serde_json::to_string(&status)?),
                references: status.references()?,
            })?;
            insert_entry(&tx, &entry, &encode(&entry)?)?;
            remember_write(
                &tx,
                Some(&key(entry_ids.len(), &entry.id)),
                None,
                Some(&entry.id),
            )?;
            Some(entry.id)
        } else {
            None
        };
        tx.commit()?;
        Ok(Remembered {
            entry_ids,
            status_id,
        })
    }
}
