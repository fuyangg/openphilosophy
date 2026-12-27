use ophi_core::{Error, NewCase, Recall, Remember, Repository, SqliteRepository};
use serde_json::{Value, json};
use uuid::Uuid;

fn create(db: &mut SqliteRepository) -> String {
    db.create_case(NewCase {
        title: "Memory".into(),
    })
    .unwrap()
    .id
}

fn batch(case: &str) -> Value {
    json!({"case_id":case, "batch_id":Uuid::new_v4().to_string(), "author":"agent",
        "changes":[{"kind":"failure","content":"retry leak"},{"kind":"test","content":"retry"}],
        "status_delta":{"open_items":[{"text":"retry again","change_indices":[0,1]}]}})
}

fn input(value: &Value) -> Remember {
    serde_json::from_value(value.clone()).unwrap()
}
fn query(case: &str) -> Recall {
    Recall {
        case_id: case.into(),
        task: "RETRY leak".into(),
        budget_tokens: Some(512),
        limit: None,
        after: None,
    }
}

#[test]
fn late_failures_rollback_every_member_and_leave_id_free() {
    let mut db = SqliteRepository::open(":memory:").unwrap();
    let case = create(&mut db);
    let foreign = create(&mut db);
    let other = db.remember(input(&batch(&foreign))).unwrap();
    let good = batch(&case);
    for delta in [
        json!({}),
        json!({"resolve_open_items":[0]}),
        json!({"completed":[{"text":"unknown","change_indices":[2]}]}),
        json!({"completed":[{"text":"missing evidence"}]}),
        json!({"completed":[{"text":"other Case","entry_ids":other.entry_ids}]}),
    ] {
        let mut bad = good.clone();
        bad["status_delta"] = delta;
        assert!(db.remember(input(&bad)).is_err());
    }
    let mut bad = good.clone();
    bad["changes"][1]["content"] = json!(" ");
    assert!(db.remember(input(&bad)).is_err());
    bad["changes"][1] = json!({"kind":"case_status","content":"reserved"});
    assert!(db.remember(input(&bad)).is_err());
    assert!(db.history(&case, None, 10).unwrap().entries.is_empty());
    db.remember(input(&good)).unwrap();
}

#[test]
fn delta_replay_after_resolution_and_restore() {
    let tmp = tempfile::tempdir().unwrap();
    let mut db = SqliteRepository::open(tmp.path().join("db")).unwrap();
    let case = create(&mut db);
    let first = batch(&case);
    let original = db.remember(input(&first)).unwrap();
    let mut next = batch(&case);
    next["status_delta"] = json!({"base_status_id":original.status_id,
        "resolve_open_items":[0],"completed":[{"text":"fixed","entry_ids":[original.entry_ids[0]],"change_indices":[1]}]});
    let second = db.remember(input(&next)).unwrap();
    let status = db
        .get_case_with_status(&case)
        .unwrap()
        .unwrap()
        .current_status
        .unwrap();
    assert!(status.status.open_items.is_empty());
    assert_eq!(
        status.status.completed[0].entry_ids,
        [&original.entry_ids[0], &second.entry_ids[1]].map(String::clone)
    );
    assert_eq!(Some(status.entry_id), second.status_id);
    let mut stale = next.clone();
    stale["batch_id"] = batch(&case)["batch_id"].clone();
    assert!(db.remember(input(&stale)).is_err());
    let mut conflict = first.clone();
    conflict["changes"][1]["content"] = json!("different");
    assert!(matches!(
        db.remember(input(&conflict)),
        Err(Error::RequestConflict)
    ));
    let page = db.recall(query(&case)).unwrap();
    let archive = tmp.path().join("backup");
    let restored = tmp.path().join("restore");
    let summary = db.export_archive(&archive).unwrap();
    assert_eq!((summary.entries, summary.receipts), (6, 6));
    assert_eq!(
        SqliteRepository::restore_archive(&archive, &restored).unwrap(),
        summary
    );
    let mut db = SqliteRepository::open(restored).unwrap();
    assert_eq!(db.remember(input(&first)).unwrap(), original);
    assert_eq!(db.remember(input(&next)).unwrap(), second);
    assert_eq!(db.recall(query(&case)).unwrap(), page);
    assert_eq!(db.history(&case, None, 10).unwrap().entries.len(), 6);
}

#[test]
fn competing_batches_replay_once_and_keep_independent_additions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local");
    let mut db = SqliteRepository::open(&path).unwrap();
    let case = create(&mut db);
    let a = batch(&case);
    let b = batch(&case);
    let run = |value: &Value| {
        SqliteRepository::open(&path)
            .unwrap()
            .remember(input(value))
            .unwrap()
    };
    std::thread::scope(|s| {
        let x = s.spawn(|| run(&a));
        let y = s.spawn(|| run(&a));
        run(&b);
        assert_eq!(x.join().unwrap(), y.join().unwrap());
    });
    let state = db.get_case_with_status(&case).unwrap().unwrap();
    assert_eq!(state.current_status.unwrap().status.open_items.len(), 2);
    assert_eq!(db.history(&case, None, 10).unwrap().entries.len(), 6);
}

#[test]
fn budgeted_pages_rank_originals_keep_corrections_and_skip_statuses() {
    let mut db = SqliteRepository::open(":memory:").unwrap();
    let case = create(&mut db);
    let foreign = create(&mut db);
    db.remember(input(&batch(&foreign))).unwrap();
    let mut ids = vec![];
    for _ in 0..8 {
        ids.push(db.remember(input(&batch(&case))).unwrap().entry_ids);
    }
    let original = &ids[7][0];
    let mut correction = batch(&case);
    correction["changes"] = json!([{"kind":"check","content":"另有原因".repeat(60),
        "references":[{"relation":"contradicts","target_id":original}]}]);
    correction.as_object_mut().unwrap().remove("status_delta");
    let revision = db.remember(input(&correction)).unwrap();
    let mut q = query(&case);
    let mut seen = vec![];
    loop {
        let page = db.recall(q).unwrap();
        assert!(serde_json::to_vec(&page).unwrap().len() <= 512);
        assert!(page.has_newer_entries && page.status_id.is_some());
        assert!(!page.hits.is_empty());
        if seen.is_empty() {
            assert_eq!(&page.hits[0].entry_id, original);
            assert_eq!(page.hits[0].corrections[0].entry_id, revision.entry_ids[0]);
        }
        seen.extend(page.hits.into_iter().map(|h| h.entry_id));
        assert!(seen.len() <= 16);
        let Some(cursor) = page.next_cursor else {
            break;
        };
        q = query(&case);
        q.after = Some(cursor);
    }
    let expected: Vec<_> = (0..2)
        .flat_map(|i| ids.iter().rev().map(move |pair| pair[i].clone()))
        .collect();
    assert_eq!(seen, expected);
    let mut q = query(&case);
    q.task = "另有原因".into();
    assert_eq!(
        db.recall(q).unwrap().hits[0].entry_id,
        revision.entry_ids[0]
    );
    for cursor in ["0:2", "1:0", "9:1", "newest:12"] {
        let mut q = query(&case);
        q.after = Some(cursor.into());
        assert!(db.recall(q).is_err());
    }
}

#[test]
fn receipt_failure_is_atomic_even_after_status_and_evidence_inserts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let mut db = SqliteRepository::open(&path).unwrap();
    let case = create(&mut db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER fail_last BEFORE INSERT ON write_requests WHEN NEW.request_id LIKE '%:02'
        BEGIN SELECT RAISE(ABORT,'injected'); END;",
    )
    .unwrap();
    let payload = batch(&case);
    assert!(matches!(
        db.remember(input(&payload)),
        Err(Error::Storage(_))
    ));
    for table in ["entries", "entry_references", "write_requests"] {
        let count: i64 = conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
    conn.execute_batch("DROP TRIGGER fail_last").unwrap();
    db.remember(input(&payload)).unwrap();
}

#[test]
fn small_budget_keeps_warning_even_with_escaped_unicode_and_many_links() {
    let mut db = SqliteRepository::open(":memory:").unwrap();
    let case = create(&mut db);
    let mut payload = batch(&case);
    payload["changes"][0]["content"] = json!(format!("retry leak {}", "\u{1}超时".repeat(200)));
    let target = db.remember(input(&payload)).unwrap().entry_ids[0].clone();
    let mut latest = String::new();
    for _ in 0..3 {
        let mut extra = batch(&case);
        extra.as_object_mut().unwrap().remove("status_delta");
        extra["changes"] = json!([{"kind":"correction", "content":"注意".repeat(90),
            "references":[{"target_id":target,"relation":"supersedes"}]}]);
        latest = db.remember(input(&extra)).unwrap().entry_ids[0].clone();
    }
    let result = db.recall(query(&case)).unwrap();
    let hit = &result.hits[0];
    assert_eq!(hit.entry_id, target);
    assert!(hit.more_links);
    assert_eq!(hit.corrections[0].entry_id, latest);
    assert!(serde_json::to_vec(&result).unwrap().len() <= 512);
    assert!(result.next_cursor.is_some());
}

#[test]
fn full_status_is_never_silently_evicted() {
    let mut db = SqliteRepository::open(":memory:").unwrap();
    let case = create(&mut db);
    let mut full = batch(&case);
    full["status_delta"]["open_items"] =
        json!(vec![json!({"text":"Pending","change_indices":[0]}); 20]);
    db.remember(input(&full)).unwrap();
    let next = batch(&case);
    assert!(matches!(
        db.remember(input(&next)),
        Err(Error::Validation(_))
    ));
    assert_eq!(db.history(&case, None, 10).unwrap().entries.len(), 3);
}

#[test]
fn receipt_positions_and_payload_are_checked_for_the_largest_batch() {
    let mut db = SqliteRepository::open(":memory:").unwrap();
    let case = create(&mut db);
    let mut request = batch(&case);
    request["changes"] = json!(
        (0..16)
            .map(|i| json!({"kind":"test","content":i.to_string()}))
            .collect::<Vec<_>>()
    );
    let response = db.remember(input(&request)).unwrap();
    let retry = db.remember(input(&request)).unwrap();
    assert_eq!(response, retry);
    assert_eq!(response.entry_ids.len(), 16);
    request["status_delta"]["open_items"][0]["text"] = json!("changed");
    assert!(matches!(
        db.remember(input(&request)),
        Err(Error::RequestConflict)
    ));
}

#[test]
fn preserve_short_claims_when_only_the_end_matches() {
    let mut db = SqliteRepository::open(":memory:").unwrap();
    let case = create(&mut db);
    let mut payload = batch(&case);
    let text = "Do not assume that a timeout makes it safe to retry";
    payload["changes"][1]["content"] = json!(text);
    db.remember(input(&payload)).unwrap();
    let page = db.recall(query(&case)).unwrap();
    assert_eq!(page.hits[1].excerpt, text);
}

#[test]
fn default_recall_keeps_full_reports_corrections_and_evidence_across_pages() {
    let mut db = SqliteRepository::open(":memory:").unwrap();
    let case = create(&mut db);
    let ids = db.remember(input(&batch(&case))).unwrap().entry_ids;
    let other = db.remember(input(&batch(&case))).unwrap().entry_ids;
    let evidence = [&ids[0], &ids[1], &other[0]];
    let refs = evidence.map(|id| json!({"target_id":id,"relation":"based_on"}));
    let report = format!(
        "Pool handoff\n{}\nFix: release both leases.",
        "验证".repeat(1500)
    );
    let mut request = batch(&case);
    request["changes"] = json!([
        {"kind":"observation","content":"Pool exhaustion"},
        {"kind":"handoff","content":report,"references":refs}
    ]);
    let saved = db.remember(input(&request)).unwrap();
    let correction = format!("{}\nAlso check cancellation.", "修订".repeat(200));
    let mut revision = batch(&case);
    revision["changes"][0] = json!({"kind":"check","content":correction,
        "references":[{"target_id":saved.entry_ids[1],"relation":"contradicts"}]});
    db.remember(input(&revision)).unwrap();

    let page = |after| {
        db.recall(Recall {
            case_id: case.clone(),
            task: "pool".into(),
            budget_tokens: None,
            limit: Some(1),
            after,
        })
        .unwrap()
    };
    let first = page(None);
    assert_eq!(first.hits.len(), 1);
    let hit = &first.hits[0];
    assert_eq!(hit.excerpt, report);
    assert_eq!(hit.evidence_ids, evidence.map(String::clone));
    assert_eq!(hit.corrections[0].excerpt, correction);
    assert!(!hit.more_links);
    let second = page(first.next_cursor);
    assert_eq!(second.hits[0].entry_id, saved.entry_ids[0]);
    assert!(second.next_cursor.is_none());
}

#[test]
fn compact_windows_keep_the_match_and_avoid_one_hit_pages() {
    let mut db = SqliteRepository::open(":memory:").unwrap();
    let case = create(&mut db);
    let first = db.remember(input(&batch(&case))).unwrap();
    let mut payload = batch(&case);
    for item in payload["changes"].as_array_mut().unwrap() {
        item["content"] = json!(format!("{}keyword{}", "x".repeat(130), "y".repeat(130)));
        item["references"] = json!([{"target_id":first.entry_ids[0],"relation":"based_on"},
                                    {"target_id":first.entry_ids[1],"relation":"based_on"}]);
    }
    db.remember(input(&payload)).unwrap();
    let page = db
        .recall(Recall {
            task: "keyword".into(),
            budget_tokens: Some(800),
            ..query(&case)
        })
        .unwrap();
    assert_eq!(page.hits.len(), 2);
    assert!(page.next_cursor.is_none());
    assert!(serde_json::to_vec(&page).unwrap().len() <= 800);
    for item in page.hits {
        assert!(item.excerpt.contains("keyword"));
        assert_eq!(item.evidence_ids, first.entry_ids);
    }
}
