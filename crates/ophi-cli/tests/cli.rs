use serde_json::{Value, json};
use std::{
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn run(db: &Path, args: &[&str], input: Option<&[u8]>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ophi"))
        .arg("--db")
        .arg(db)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = input {
        // Oversize input can be rejected before the entire pipe is consumed.
        let _ = child.stdin.take().unwrap().write_all(input);
    } else {
        drop(child.stdin.take());
    }
    child.wait_with_output().unwrap()
}
fn data(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["protocol_version"], 1);
    value["data"].clone()
}

#[test]
fn independent_processes_can_retrieve_original_history_and_references() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("session.db");
    let case = data(run(
        &db,
        &["case", "create", "--title", "Debug timeout"],
        None,
    ));
    let input =
        json!({"case_id":case["id"],"kind":"failure","content":"Pool exhausted","author":"human"});
    let entry = data(run(
        &db,
        &["entry", "append"],
        Some(input.to_string().as_bytes()),
    ));
    let input = json!({"case_id":case["id"],"kind":"discovery","content":"Increase pool size","author":"agent","references":[{"target_id":entry["id"],"relation":"supersedes"}]});
    let revision = data(run(
        &db,
        &["entry", "append"],
        Some(input.to_string().as_bytes()),
    ));
    assert_eq!(
        data(run(
            &db,
            &["entry", "get", entry["id"].as_str().unwrap()],
            None
        )),
        entry
    );
    let history = data(run(
        &db,
        &[
            "case",
            "history",
            case["id"].as_str().unwrap(),
            "--limit",
            "1",
        ],
        None,
    ));
    assert_eq!(history["entries"], json!([entry]));
    let next = data(run(
        &db,
        &[
            "case",
            "history",
            case["id"].as_str().unwrap(),
            "--after",
            history["next_cursor"].as_str().unwrap(),
        ],
        None,
    ));
    assert_eq!(next["entries"], json!([revision]));
    assert!(next["next_cursor"].is_null());
}

#[test]
fn malformed_and_oversized_input_produce_structured_errors_without_database_creation() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("invalid.db");
    let oversized = vec![b'x'; ophi_core::MAX_RECORD_BYTES + 1];
    for input in [
        b"not json".as_slice(),
        b"{}".as_slice(),
        oversized.as_slice(),
    ] {
        let output = run(&db, &["entry", "append"], Some(input));
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let error: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(error["error"]["code"], "invalid_input");
        assert!(!db.exists());
    }
}

#[test]
fn argument_errors_are_json_and_missing_records_are_not_null_successes() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("test.db");
    let output = run(&db, &["nonsense"], None);
    assert_eq!(output.status.code(), Some(2));
    let error: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(error["error"]["code"], "invalid_arguments");
    let output = run(
        &db,
        &["entry", "get", "00000000-0000-4000-8000-000000000000"],
        None,
    );
    assert_eq!(output.status.code(), Some(1));
    let error: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(error["error"]["code"], "not_found");
}

#[test]
fn case_creation_accepts_json_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let value = data(run(
        &dir.path().join("test.db"),
        &["case", "create"],
        Some(br#"{"title":"Mathematics"}"#),
    ));
    assert_eq!(value["title"], "Mathematics");
}

#[test]
fn local_search_and_snapshot_commands_respect_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("source.db");
    let dest = dir.path().join("dest.db");
    let path = dir.path().join("snapshot.jsonl");
    let file = path.to_str().unwrap();
    let c = data(run(&db, &["case", "create", "--title", "Test"], None));
    let id = c["id"].as_str().unwrap();
    let input = json!({"case_id":id,"author":"a","kind":"note","content":"命中 ophi_get_case"});
    let e = data(run(
        &db,
        &["entry", "append"],
        Some(input.to_string().as_bytes()),
    ));
    for args in [
        vec!["--read-only", "index", "sync", id],
        vec!["--read-only", "export", file],
    ] {
        assert!(!run(&db, &args, None).status.success());
    }
    assert!(!path.exists());
    assert_eq!(
        data(run(&db, &["index", "status", id], None))["state"],
        "missing"
    );
    for action in ["sync", "rebuild"] {
        assert_eq!(
            data(run(&db, &["index", action, id], None))["state"],
            "current"
        );
    }
    let search = [
        "--read-only",
        "case",
        "search",
        id,
        "--query",
        "ophi_get_case",
    ];
    let found = data(run(&db, &search, None));
    assert_eq!(found["backend"], "fts5");
    assert_eq!(found["hits"][0]["entry_id"], e["id"]);
    let archive = data(run(&db, &["export", file], None));
    assert!(
        !run(&dest, &["--read-only", "restore", file], None)
            .status
            .success()
    );
    assert!(!dest.exists());
    assert_eq!(data(run(&dest, &["restore", file], None)), archive);
    let restored = data(run(&dest, &search, None));
    assert_eq!(restored["backend"], "scan");
    assert_eq!(restored["hits"], found["hits"]);
}

#[test]
fn memory_commands_respect_read_only_and_never_create_a_db_for_recall() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("missing.db");
    let id = "00000000-0000-0000-0000-000000000001";
    let write = json!({"case_id":id,"batch_id":id,"author":"a","changes":[{"kind":"test","content":"hello"}]});
    let read = json!({"case_id":id,"task":"hello"});
    for (args, payload) in [
        (vec!["--read-only", "case", "remember"], write),
        (vec!["case", "recall"], read),
        (vec!["case", "remember"], json!({"unknown":true})),
    ] {
        let output = run(&db, &args, Some(payload.to_string().as_bytes()));
        assert!(!output.status.success());
        assert!(!db.exists());
    }
}
