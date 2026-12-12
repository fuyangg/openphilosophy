use ophi_core::{
    CaseStatus, Entry, Error, KnowledgeIndex, NewCase, NewEntry, Repository, SqliteRepository,
    StatusItem,
};
use rusqlite::Connection;
use std::{fs, process::Command};

fn case(repo: &mut SqliteRepository, title: &str) -> String {
    repo.create_case_with_request_id(
        NewCase {
            title: title.into(),
        },
        Some(title),
    )
    .unwrap()
    .id
}
fn append(repo: &mut SqliteRepository, id: &str, text: &str, kind: &str) -> Entry {
    repo.append(NewEntry {
        case_id: id.into(),
        kind: kind.into(),
        content: text.into(),
        author: "user".into(),
        references: vec![],
    })
    .unwrap()
}

#[test]
fn search_handles_stale_index_and_recovers_after_interrupted_projection() {
    if let Some(path) = std::env::var_os("OPHI_CRASH_FIXTURE") {
        let db = Connection::open(path).unwrap();
        db.execute_batch(
            "BEGIN IMMEDIATE; DELETE FROM docs; UPDATE ophi_checkpoint SET seq=0,entry_id=NULL",
        )
        .unwrap();
        std::process::exit(42);
    }
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("source.db");
    let mut w = SqliteRepository::open(&db).unwrap();
    let a = case(&mut w, "a");
    let b = case(&mut w, "b");
    let path = tmp.path().join(format!("source.db.ophi-{a}.fts.db"));
    let r = SqliteRepository::open_read_only(&db).unwrap();
    let body = "修复数据库锁超时 履歴検索機能 ophi_get_case C++ \"OR *\"";
    let first = append(&mut w, &a, body, "report");
    append(&mut w, &b, body, "report");
    assert_eq!(r.search(&a, "超时", None, 1).unwrap().backend, "scan");
    assert_eq!(
        r.search(&a, "数据库锁", None, 1).unwrap().index_state,
        "missing"
    );
    assert!(!path.exists());
    assert_eq!(r.sync_index(&a, false).unwrap().state, "current");
    let last = append(&mut w, &a, body, "correction");
    append(&mut w, &b, body, "report");
    assert_eq!(r.index_status(&a).unwrap().pending, 1);
    for q in ["数据库锁", "検索機能", "ophi_get_case", "C++", "\"OR *\""] {
        let page = r.search(&a, q, None, 10).unwrap();
        assert_eq!(page.backend, "fts5");
        assert_eq!(page.index_state, "stale");
        assert_eq!(page.hits.len(), 2);
        assert_eq!(page.hits[0].entry_id, last.id);
        assert_eq!(page.hits[1].entry_id, first.id);
        assert!(page.hits[1].excerpt.contains(q));
        assert_eq!(
            r.search(&a, q, Some("report"), 1).unwrap().hits[0].entry_id,
            first.id
        );
    }
    assert!(r.search(&a, "OPHI", None, 5).unwrap().hits.is_empty());
    assert!(r.search(&a, "  ", None, 5).is_err());
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "search_handles_stale_index_and_recovers_after_interrupted_projection",
        ])
        .env("OPHI_CRASH_FIXTURE", &path)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(42));
    for rebuild in [false, false, true] {
        assert_eq!(r.sync_index(&a, rebuild).unwrap().pending, 0);
        assert_eq!(r.search(&a, "C++", None, 10).unwrap().hits.len(), 2);
    }
    let idx = Connection::open(&path).unwrap();
    idx.execute("UPDATE ophi_checkpoint SET seq=999", [])
        .unwrap();
    drop(idx);
    assert_eq!(
        r.search(&a, "C++", None, 10).unwrap().index_state,
        "unavailable"
    );
    assert!(r.sync_index(&a, false).is_err());
    assert_eq!(r.sync_index(&a, true).unwrap().state, "current");
    fs::write(&path, b"broken").unwrap();
    append(&mut w, &a, body, "new");
    assert_eq!(r.search(&a, "C++", None, 10).unwrap().hits.len(), 3);
    fs::remove_file(path).unwrap();
    assert_eq!(r.sync_index(&a, true).unwrap().state, "current");
}

#[test]
fn portable_snapshot_preserves_status_sequence_and_receipts() {
    let tmp = tempfile::tempdir().unwrap();
    let mut w = SqliteRepository::open(tmp.path().join("db")).unwrap();
    let a = case(&mut w, "source");
    let e = append(&mut w, &a, "证据", "observation");
    let b = case(&mut w, "other");
    append(&mut w, &b, "second", "note");
    let status = CaseStatus {
        completed: vec![StatusItem {
            text: "done".into(),
            entry_ids: vec![e.id],
        }],
        conclusions: vec![],
        open_items: vec![],
    };
    let published = w
        .publish_status(a.clone(), "agent".into(), status.clone(), Some("status"))
        .unwrap();
    let file = tmp.path().join("archive");
    let restored = tmp.path().join("restored");
    let exported = w.export_archive(&file).unwrap();
    assert_eq!(
        (exported.cases, exported.entries, exported.receipts),
        (2, 3, 3)
    );
    assert!(w.export_archive(&file).is_err());
    assert_eq!(
        SqliteRepository::restore_archive(&file, &restored).unwrap(),
        exported
    );
    assert!(SqliteRepository::restore_archive(&file, &restored).is_err());
    let mut r = SqliteRepository::open(&restored).unwrap();
    assert_eq!(case(&mut r, "source"), a);
    assert_eq!(
        r.publish_status(a.clone(), "agent".into(), status.clone(), Some("status"))
            .unwrap()
            .entry_id,
        published.entry_id
    );
    assert!(matches!(
        r.publish_status(a.clone(), "other".into(), status, Some("status")),
        Err(Error::RequestConflict)
    ));
    assert_eq!(
        r.history(&a, None, 100).unwrap().entries,
        w.history(&a, None, 100).unwrap().entries
    );
    assert_eq!(
        r.export_archive(&tmp.path().join("again")).unwrap(),
        exported
    );
    let data = fs::read_to_string(&file).unwrap();
    let dest = tmp.path().join("failed");
    for bad in [
        data.replace("证据", "tamper"),
        data.lines().take(4).collect::<Vec<_>>().join("\n"),
        format!("{data}garbage\n"),
    ] {
        fs::write(&file, bad).unwrap();
        assert!(SqliteRepository::restore_archive(&file, &dest).is_err());
        assert!(!dest.exists());
    }
}

#[test]
fn lesson_replay_and_revocation_survive_restore() {
    use ophi_core::{EvidenceLocator, Lesson};
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = SqliteRepository::open(tmp.path().join("before.db")).unwrap();
    let local = case(&mut repo, "pool");
    let other = case(&mut repo, "source");
    let e = append(&mut repo, &local, "timeout", "observation");
    let external = append(&mut repo, &other, "shared report", "experiment");
    let allowed = std::slice::from_ref(&other);
    let mut lesson = Lesson {
        statement: "Release the lease".into(),
        applies_when: "lease acquired".into(),
        limitations: "no guarantee of capacity".into(),
        evidence_ids: vec![e.id.clone()],
        supersedes: None,
        external_evidence: vec![EvidenceLocator {
            case_id: other.clone(),
            entry_id: external.id.clone(),
        }],
    };
    assert!(
        repo.publish_lesson(
            local.clone(),
            "agent".into(),
            lesson.clone(),
            Some("lesson"),
            &[]
        )
        .is_err()
    );
    let original = repo
        .publish_lesson(
            local.clone(),
            "agent".into(),
            lesson.clone(),
            Some("lesson"),
            allowed,
        )
        .unwrap();
    assert!(!original.content.contains(&external.content));
    let archive = tmp.path().join("snapshot");
    let dest = tmp.path().join("restored.db");
    repo.export_archive(&archive).unwrap();
    SqliteRepository::restore_archive(&archive, &dest).unwrap();
    let mut r = SqliteRepository::open(dest).unwrap();
    assert_eq!(
        original,
        r.publish_lesson(
            local.clone(),
            "agent".into(),
            lesson.clone(),
            Some("lesson"),
            allowed
        )
        .unwrap()
    );
    assert_eq!(
        r.get_lesson(&local, &original.id, allowed)
            .unwrap()
            .resolved_evidence[0]
            .entry_id,
        external.id
    );
    assert!(
        r.get_lesson(&local, &original.id, &[])
            .unwrap()
            .resolved_evidence
            .is_empty()
    );
    lesson.supersedes = Some(original.id.clone());
    lesson.statement = "Always release on failure".into();
    assert!(matches!(
        r.publish_lesson(
            local.clone(),
            "agent".into(),
            lesson.clone(),
            Some("lesson"),
            allowed
        ),
        Err(Error::RequestConflict)
    ));
    let update = r
        .publish_lesson(local.clone(), "agent".into(), lesson, None, allowed)
        .unwrap();
    assert_eq!(
        r.get_lesson(&local, &original.id, &[]).unwrap().follow_ups[0].entry_id,
        update.id
    );
    assert_eq!(r.get(&original.id).unwrap().unwrap(), original);
}
