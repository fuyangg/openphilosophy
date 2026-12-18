//! Replay the bounded History.tla model against real SQLite transactions.
use super::*;
use crate::StatusItem;
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Debug, Deserialize, Hash, PartialEq, Eq)]
struct Command {
    owner: usize,
    key: usize,
    status: bool,
    fail: bool,
}

#[derive(Debug, Deserialize)]
struct Reply {
    code: String,
    id: usize,
}

#[derive(Debug, Deserialize)]
struct Step {
    cmd: Command,
    reply: Reply,
}

#[derive(Debug, Deserialize)]
struct View {
    latest: usize,
    newer: bool,
}

#[derive(Debug, Deserialize)]
struct Trace {
    steps: [Step; 4],
    views: [View; 2],
}

fn execute(
    db: &mut SqliteRepository,
    owner: &str,
    cmd: &Command,
    evidence: &str,
) -> Result<String, Error> {
    let key = [None, Some("one"), Some("two")][cmd.key];
    if !cmd.status {
        return db.append_with_request_id(request(owner), key).map(|e| e.id);
    }

    let status = CaseStatus {
        conclusions: vec![StatusItem {
            text: "Observed".into(),
            entry_ids: vec![evidence.into()],
        }],
        completed: vec![],
        open_items: vec![],
    };
    if cmd.fail {
        // Fail after inserting both the entry and its evidence link.
        db.connection
            .execute_batch(
                "CREATE TEMP TRIGGER fail_receipt BEFORE INSERT ON write_requests
                 BEGIN SELECT RAISE(ABORT, 'simulated receipt failure'); END;",
            )
            .unwrap();
    }
    let result = db.publish_status(owner.into(), "human".into(), status, key);
    if cmd.fail {
        db.connection
            .execute_batch("DROP TRIGGER fail_receipt")
            .unwrap();
    }
    result.map(|s| s.entry_id)
}

fn replay(trace: &Trace) {
    let mut db = repo();
    let cases = [case(&mut db), case(&mut db)];
    let mut entries: Vec<Entry> = vec![];
    let mut receipts = 0;
    let mut references = 0;
    for Step { cmd, reply } in &trace.steps {
        let owner = &cases[cmd.owner - 1].id;
        let evidence = entries
            .first()
            .map_or("00000000-0000-0000-0000-000000000000", |e| &e.id);
        let result = execute(&mut db, owner, cmd, evidence);
        match reply.code.as_str() {
            "commit" => {
                let id = result.unwrap();
                assert_eq!(reply.id, entries.len() + 1);
                receipts += i64::from(cmd.key != 0);
                references += i64::from(cmd.status);
                let entry = db.get(&id).unwrap().unwrap();
                assert_eq!(&entry.case_id, owner);
                assert_eq!(entry.kind == STATUS_KIND, cmd.status);
                assert_eq!(entry.references.len(), usize::from(cmd.status));
                if cmd.status {
                    assert_eq!(entry.references[0].target_id, evidence);
                    assert_eq!(entry.references[0].relation, "summarizes");
                }
                entries.push(entry);
            }
            "replay" => assert_eq!(result.unwrap(), entries[reply.id - 1].id),
            code => assert_eq!(result.unwrap_err().code(), code),
        }
    }
    let counts: (i64, i64) = db
        .connection
        .query_row(
            "SELECT (SELECT count(*) FROM write_requests), (SELECT count(*) FROM entry_references)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(counts, (receipts, references));
    for (case, view) in cases.iter().zip(&trace.views) {
        let history = db.history(&case.id, None, 10).unwrap();
        let expected: Vec<_> = entries.iter().filter(|e| e.case_id == case.id).collect();
        assert_eq!(history.entries.iter().collect::<Vec<_>>(), expected);
        let snapshot = db.get_case_with_status(&case.id).unwrap().unwrap();
        let latest = (view.latest != 0).then(|| &entries[view.latest - 1].id);
        assert_eq!(
            snapshot.current_status.as_ref().map(|s| &s.entry_id),
            latest
        );
        assert_eq!(snapshot.has_newer_entries, view.newer);
    }
}

#[test]
#[ignore = "run python3 scripts/check_tla.py to generate the TLC traces"]
fn history_matches_tlc() {
    let path = std::env::var_os("OPHI_TLC_TRACES").expect("run python3 scripts/check_tla.py");
    let mut seen = HashSet::new();
    for line in std::fs::read_to_string(path).unwrap().lines() {
        // TLC PrintT quotes the string returned by ToJson.
        let json: String = serde_json::from_str(line).unwrap();
        let trace: Trace = serde_json::from_str(&json).unwrap();
        if let Err(err) = std::panic::catch_unwind(|| replay(&trace)) {
            eprintln!("Failing TLC trace: {json}");
            std::panic::resume_unwind(err);
        }
        assert!(seen.insert(trace.steps.map(|step| step.cmd)));
    }
    assert_eq!(seen.len(), 8_usize.pow(4), "incomplete TLC trace set");
    println!("{} TLC traces replayed", seen.len());
}
