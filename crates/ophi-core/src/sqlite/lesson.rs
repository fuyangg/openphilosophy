use super::*;
use crate::Reference;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const PREFIX: &str = "OpenPhilosophy lesson v1\n";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceLocator {
    pub case_id: String,
    pub entry_id: String,
}

/// A proposed lesson with bounded scope. Author and verification labels are reports.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    pub statement: String,
    pub applies_when: String,
    pub limitations: String,
    pub evidence_ids: Vec<String>,
    #[serde(default)]
    pub supersedes: Option<String>,
    #[serde(default)]
    pub external_evidence: Vec<EvidenceLocator>,
}

#[derive(Debug, Serialize)]
pub struct FollowUp {
    pub entry_id: String,
    pub relation: String,
    pub kind: String,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct LessonView {
    pub case_id: String,
    pub entry_id: String,
    pub author: String,
    pub created_at: String,
    pub lesson: Lesson,
    pub follow_ups: Vec<FollowUp>,
    pub has_more_follow_ups: bool,
    pub resolved_evidence: Vec<SearchHit>,
}

impl Lesson {
    fn references(&self, case_id: &str) -> Result<Vec<Reference>, Error> {
        bounded(&self.statement, "statement", 4096)?;
        bounded(&self.applies_when, "applies_when", 2048)?;
        bounded(&self.limitations, "limitations", 2048)?;
        if self.evidence_ids.is_empty()
            || self.evidence_ids.len() + usize::from(self.supersedes.is_some()) > 128
            || self.external_evidence.len() > 8
        {
            return Err(Error::Validation(
                "lessons need local evidence, at most 128 references and 8 external locators"
                    .into(),
            ));
        }
        let mut seen = HashSet::new();
        for loc in &self.external_evidence {
            valid_id(&loc.case_id)?;
            valid_id(&loc.entry_id)?;
            if loc.case_id == case_id || !seen.insert(&loc.entry_id) {
                return Err(Error::Validation(
                    "expected distinct external evidence".into(),
                ));
            }
        }
        let mut refs = Vec::new();
        for id in &self.evidence_ids {
            valid_id(id)?;
            if !seen.insert(id) {
                return Err(Error::Validation("duplicate evidence".into()));
            }
            refs.push(Reference {
                target_id: id.clone(),
                relation: "based_on".into(),
            });
        }
        if let Some(id) = &self.supersedes {
            valid_id(id)?;
            refs.push(Reference {
                target_id: id.clone(),
                relation: "supersedes".into(),
            });
        }
        Ok(refs)
    }
}

fn entry_in_case(db: &Connection, case_id: &str, id: &str) -> Result<Entry, Error> {
    valid_id(case_id)?;
    valid_id(id)?;
    let record: String = db
        .query_row(
            "SELECT record FROM entries WHERE case_id=?1 AND id=?2",
            params![case_id, id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| Error::NotFound {
            entity: "entry",
            id: id.into(),
        })?;
    Ok(serde_json::from_str(&record)?)
}

pub(super) fn decode(e: &Entry) -> Result<Lesson, Error> {
    let body = e
        .content
        .strip_prefix(PREFIX)
        .filter(|_| e.kind == "lesson")
        .ok_or_else(|| Error::Validation("expected a structured lesson".into()))?;
    let lesson: Lesson = serde_json::from_str(body)?;
    if lesson.references(&e.case_id)? != e.references {
        return Err(Error::Validation(
            "lesson references must match its evidence".into(),
        ));
    }
    Ok(lesson)
}

pub(super) fn validate_lesson(db: &Connection, e: &Entry, sources: &[String]) -> Result<(), Error> {
    if e.kind != "lesson" || !e.content.starts_with(PREFIX) {
        return Ok(());
    }
    let lesson = decode(e)?;
    if let Some(old) = lesson.supersedes {
        decode(&entry_in_case(db, &e.case_id, &old)?)?;
    }
    for loc in lesson.external_evidence {
        if !sources.contains(&loc.case_id) {
            return Err(Error::Validation(
                "external Case not enabled for lesson evidence".into(),
            ));
        }
        entry_in_case(db, &loc.case_id, &loc.entry_id)?;
    }
    Ok(())
}

impl SqliteRepository {
    pub fn publish_lesson(
        &mut self,
        case_id: String,
        author: String,
        lesson: Lesson,
        request_id: Option<&str>,
        sources: &[String],
    ) -> Result<Entry, Error> {
        let references = lesson.references(&case_id)?;
        self.append_scoped(
            NewEntry {
                case_id,
                kind: "lesson".into(),
                content: format!("{PREFIX}{}", serde_json::to_string(&lesson)?),
                references,
                author,
            },
            request_id,
            sources,
        )
    }

    /// Only resolve external content from host-selected source Cases on this read.
    pub fn get_lesson(
        &self,
        case_id: &str,
        id: &str,
        sources: &[String],
    ) -> Result<LessonView, Error> {
        let db = self.connection.unchecked_transaction()?;
        let e = entry_in_case(&db, case_id, id)?;
        let lesson = decode(&e)?;
        let mut resolved_evidence = vec![];
        for loc in &lesson.external_evidence {
            if sources.contains(&loc.case_id) {
                let src = entry_in_case(&db, &loc.case_id, &loc.entry_id)?;
                resolved_evidence.push(SearchHit {
                    entry_id: src.id,
                    case_id: src.case_id,
                    kind: src.kind,
                    created_at: src.created_at,
                    excerpt: src.content.chars().take(160).collect(),
                    references: src.references,
                });
            }
        }
        let mut stmt=db.prepare("SELECT e.id,r.relation,json_extract(e.record,'$.kind'),json_extract(e.record,'$.created_at')
            FROM entry_references r JOIN entries e ON e.id=r.source_id AND e.case_id=r.case_id
            WHERE r.case_id=?1 AND r.target_id=?2 AND r.relation IN ('verifies','contradicts','supersedes')
            ORDER BY e.seq DESC, r.position LIMIT 101")?;
        let mut follow_ups = stmt
            .query_map(params![case_id, id], |r| {
                Ok(FollowUp {
                    entry_id: r.get(0)?,
                    relation: r.get(1)?,
                    kind: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let has_more_follow_ups = follow_ups.len() > 100;
        follow_ups.truncate(100);
        Ok(LessonView {
            case_id: e.case_id,
            entry_id: e.id,
            author: e.author,
            created_at: e.created_at,
            lesson,
            follow_ups,
            has_more_follow_ups,
            resolved_evidence,
        })
    }
}
