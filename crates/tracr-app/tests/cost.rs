//! Estimated API cost and provider-reported figures (S1.5, architecture §8).
//!
//! Every record is estimated on its own. Unpriced is never zero, a partial
//! estimate says what it leaves out, and the provider's cumulative figure is
//! kept apart and never summed.

use std::path::Path;

use tempfile::TempDir;
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const DAY: &str = "2026-09-28";

fn with_usage(line: String, f: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut v: serde_json::Value = serde_json::from_str(&line).unwrap();
    f(&mut v["message"]);
    v.to_string()
}

fn setup(data: &Path, root: &Path) {
    let mut a = ClaudeSession::new(A);
    let lines = vec![
        a.prompt("09:00"),
        // Cache writes with their TTL tier: every category is priced.
        with_usage(a.assistant("09:01", "msg_1", 100), |m| {
            m["usage"]["cache_creation"] = serde_json::json!({
                "ephemeral_5m_input_tokens": 100, "ephemeral_1h_input_tokens": 0
            });
        }),
        a.cost_state("0.40"),
        // Cache writes without a tier: those 100 tokens stay unpriced.
        a.assistant("09:05", "msg_2", 200),
        // A model without a price rule: unpriced, not zero.
        with_usage(a.assistant("09:10", "msg_3", 300), |m| {
            m["model"] = serde_json::json!("claude-opus-5-5-preview");
        }),
        a.cost_state("0.95"),
    ];
    write_lines(
        &root.join("-Users-dev-project").join(format!("{A}.jsonl")),
        &lines,
    );
    let mut app = App::open_writer(data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
}

#[test]
fn records_are_estimated_one_by_one_and_unpriced_is_never_zero() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    setup(&data, &root);

    let day = Reader::open(&data).unwrap().day_agents(DAY).unwrap();
    let s = &day.sessions[0];
    let line = |model: &str| {
        s.usage
            .iter()
            .find(|u| u.model.as_deref() == Some(model))
            .unwrap_or_else(|| panic!("{model} line"))
    };

    // claude-opus-5-5: $4 input, $5 5m write, $0.20 read, $20 output per MTok.
    // msg_1: 10×4000 + 100×5000 + 1000×200 + 100×20000 = 2,740,000 nano
    // msg_2: 10×4000 + 1000×200 + 200×20000 = 4,240,000 nano (+100 unpriced)
    let opus = &line("claude-opus-5-5").cost;
    assert_eq!(opus.amount_nano, Some(6_980_000));
    assert_eq!(opus.priced_records, 1);
    assert_eq!(opus.partially_priced_records, 1);
    assert_eq!(opus.unpriced_tokens, 100);
    assert!(
        opus.reasons
            .contains(&"cache_write_tier_not_reported".to_owned())
    );
    // The fixture states no speed or geography: the assumption is stated, not hidden.
    assert!(
        opus.assumptions
            .contains(&"speed_not_recorded:standard".to_owned())
    );

    let unknown = &line("claude-opus-5-5-preview").cost;
    assert_eq!(unknown.amount_nano, None, "unpriced, not zero");
    assert_eq!(unknown.status(), Some("unpriced"));
    assert_eq!(unknown.unpriced_tokens, 10 + 100 + 1000 + 300);

    // The session and the day add estimates of one kind and one revision.
    assert_eq!(s.cost.amount_nano, Some(6_980_000));
    assert_eq!(s.cost.status(), Some("partially_priced"));
    assert_eq!(s.cost.unpriced_tokens, 100 + 1410);
    assert_eq!(day.cost.identified.amount_nano, Some(6_980_000));
    assert_eq!(day.cost.spanning_records, 0);
    assert!(day.cost.pricing.revision.starts_with("2026-12-22.1+"));
    assert_eq!(day.cost.pricing.label, "API-equivalent estimate, not spend");
    assert!(day.pending.is_empty(), "the cost lane is derived now");

    // The provider's figure: the latest only, never summed with 0.40.
    assert_eq!(s.reported.len(), 1);
    assert_eq!(s.reported[0].value_as_stated, "0.95");
    assert_eq!(s.reported[0].value_nano, Some(950_000_000));
}

#[test]
fn the_ledger_keeps_the_catalog_and_csv_carries_the_estimate() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    setup(&data, &root);

    let reader = Reader::open(&data).unwrap();
    let day = reader.day_agents(DAY).unwrap();
    let ledger = rusqlite::Connection::open(data.join("ledger.sqlite")).unwrap();
    let stored: String = ledger
        .query_row(
            "SELECT content FROM pricing_catalog WHERE revision = ?1",
            [&day.cost.pricing.revision],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored, tracr_app::pricing::bundled_text());

    let csv = tracr_app::export::agent_sessions_csv(&reader, DAY, DAY).unwrap();
    let mut lines = csv.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').collect();
    let row: Vec<&str> = lines.next().unwrap().split(',').collect();
    let col = |name: &str| row[header.iter().position(|h| *h == name).unwrap()];
    assert_eq!(col("estimated_api_cost"), "0.00698");
    assert_eq!(col("estimated_api_cost_currency"), "USD");
    assert_eq!(col("estimate_status"), "partially_priced");
    assert_eq!(col("unpriced_tokens"), "1510");
    assert_eq!(col("provider_reported_cost"), "0.95");
}

#[test]
fn an_incremental_update_keeps_the_estimates() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    setup(&data, &root);
    let before = Reader::open(&data).unwrap().day_agents(DAY).unwrap();

    let mut a = ClaudeSession::new(A);
    a.uuid_prefix = "cccccccc".into(); // a new record, not a repeat of the first
    let path = root.join("-Users-dev-project").join(format!("{A}.jsonl"));
    let mut content = std::fs::read_to_string(&path).unwrap();
    content.push_str(&format!("{}\n", a.assistant("09:20", "msg_4", 50)));
    std::fs::write(&path, content).unwrap();
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.update_derived().unwrap();

    let after = Reader::open(&data).unwrap().day_agents(DAY).unwrap();
    // msg_4: 10×4000 + 1000×200 + 50×20000 = 1,240,000 nano
    assert_eq!(
        after.sessions[0].cost.amount_nano,
        before.sessions[0].cost.amount_nano.map(|n| n + 1_240_000)
    );
}

/// INV-7: no API sums different money kinds or successive reported
/// snapshots. The day DTO has no total across kinds, and the reported figure
/// is the latest one, never added to anything.
#[test]
fn inv7_no_total_across_money_kinds() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    setup(&data, &root);
    let day = Reader::open(&data).unwrap().day_agents(DAY).unwrap();
    let json = serde_json::to_value(&day).unwrap();

    fn keys(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, x) in m {
                    out.push(k.clone());
                    keys(x, out);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| keys(x, out)),
            _ => {}
        }
    }
    let mut all = Vec::new();
    keys(&json, &mut all);
    for k in &all {
        let k = k.to_lowercase();
        assert!(
            !(k.contains("total")
                && (k.contains("cost") || k.contains("money") || k.contains("spend"))),
            "a key that totals money: {k}"
        );
    }
    // The estimate and the reported figure live in separate places.
    assert!(json["cost"].get("reported").is_none());
    assert_eq!(
        json["sessions"][0]["reported"][0]["value_nano"],
        950_000_000
    );
    assert_eq!(json["sessions"][0]["cost"]["amount_nano"], 6_980_000);
}

/// `tracr day`: the estimate and the provider's figure are separate lines,
/// partial estimates are floors, and the footer names the catalog.
#[test]
fn day_report_keeps_money_kinds_apart() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    setup(&data, &root);
    let reader = Reader::open(&data).unwrap();
    let day = reader.day_agents(DAY).unwrap();
    let text = tracr_app::report::day_text(&day);
    assert!(text.contains("API-equivalent estimate, not spend · catalog 2026-12-22.1"));
    assert!(text.contains(">= 0.01 USD"), "{text}");
    assert!(text.contains("0.95 USD (totalCostUSD"), "{text}");
    assert!(
        !text.contains("0.40 USD"),
        "only the latest reported figure"
    );
    assert!(text.contains("cost kinds: estimated API cost, provider-reported"));
}

#[test]
fn stated_speed_and_geography_choose_the_price_rule() {
    // GH #1: claude-extract/3 keeps usage.speed and usage.inference_geo.
    // One session per case: the day view sums usage per actor and model.
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let cases = [
        ("bbbbbbbb-1111-4111-8111-111111111111", "fast", "global"),
        (
            "cccccccc-1111-4111-8111-111111111111",
            "standard",
            "not_available",
        ),
        ("dddddddd-1111-4111-8111-111111111111", "standard", "us"),
    ];
    for (id, speed, geo) in cases {
        let mut s = ClaudeSession::new(id);
        let lines = vec![
            s.prompt("09:00"),
            with_usage(
                s.assistant("09:01", &format!("msg_{speed}_{geo}"), 100),
                |m| {
                    m["usage"]["cache_creation_input_tokens"] = serde_json::json!(0);
                    m["usage"]["speed"] = serde_json::json!(speed);
                    m["usage"]["inference_geo"] = serde_json::json!(geo);
                },
            ),
        ];
        write_lines(
            &root.join("-Users-dev-project").join(format!("{id}.jsonl")),
            &lines,
        );
    }
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();

    let day = Reader::open(&data).unwrap().day_agents(DAY).unwrap();
    let cost = |id: &str| {
        let s = day
            .sessions
            .iter()
            .find(|s| s.native_session_id == id)
            .unwrap_or_else(|| panic!("session {id}"));
        s.usage[0].cost.clone()
    };

    // Opus 5.5 fast: $8 input, $0.40 read, $40 output per MTok.
    // 10×8000 + 1000×400 + 100×40000 = 4,480,000 nano; nothing assumed.
    let fast = cost(cases[0].0);
    assert_eq!(fast.amount_nano, Some(4_480_000));
    assert!(fast.assumptions.is_empty(), "{:?}", fast.assumptions);

    // "not_available" is not a geography: the stated assumption stays.
    let na = cost(cases[1].0);
    assert_eq!(na.amount_nano, Some(10 * 4000 + 1000 * 200 + 100 * 20000));
    assert_eq!(
        na.assumptions,
        vec!["inference_geo_not_recorded:global".to_owned()]
    );

    // US-only inference is not in the catalog: unpriced, never zero.
    let us = cost(cases[2].0);
    assert_eq!(us.amount_nano, None);
    assert!(
        us.reasons.iter().any(|r| r.ends_with("/standard/us")),
        "{:?}",
        us.reasons
    );
}

#[test]
fn current_models_are_priced() {
    // T-0043: list prices of 2026-12-22. 10 input, 1000 cache read, 100 output.
    let models = [
        ("claude-fable-5-2", 10 * 8000 + 1000 * 200 + 100 * 40000),
        ("claude-opus-5-6", 10 * 4000 + 1000 * 200 + 100 * 20000),
        ("claude-sonnet-5-6", 10 * 2000 + 1000 * 100 + 100 * 10000),
    ];
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    let mut lines = vec![a.prompt("09:00")];
    for (i, (model, _)) in models.iter().enumerate() {
        let line = a.assistant(&format!("09:0{}", i + 1), &format!("msg_{i}"), 100);
        lines.push(with_usage(line, |m| {
            m["model"] = serde_json::json!(model);
            m["usage"]["cache_creation_input_tokens"] = serde_json::json!(0);
        }));
    }
    write_lines(
        &root.join("-Users-dev-project").join(format!("{A}.jsonl")),
        &lines,
    );
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let day = Reader::open(&data).unwrap().day_agents(DAY).unwrap();
    for (model, nano) in models {
        let line = day.sessions[0]
            .usage
            .iter()
            .find(|u| u.model.as_deref() == Some(model))
            .unwrap_or_else(|| panic!("{model} line"));
        assert_eq!(line.cost.amount_nano, Some(nano), "{model}");
    }
}

/// An assistant record that calls WebSearch, with every token category priced.
fn search_call(s: &mut ClaudeSession, hhmm: &str, id: &str) -> String {
    let line = with_usage(s.assistant(hhmm, id, 100), |m| {
        m["content"][0]["name"] = serde_json::json!("WebSearch");
        m["usage"]["cache_creation"] = serde_json::json!({ "ephemeral_5m_input_tokens": 100 });
        m["usage"]["server_tool_use"] = serde_json::json!({ "web_search_requests": 0 });
    });
    assert!(line.contains("WebSearch"));
    line
}

/// Its result: `Some(n)` with the billed searches, `None` for a failed call.
fn search_result(s: &mut ClaudeSession, hhmm: &str, id: &str, n: Option<u64>) -> String {
    let mut v: serde_json::Value =
        serde_json::from_str(&s.tool_result(hhmm, &format!("toolu_{id}"))).unwrap();
    v["toolUseResult"] = match n {
        Some(n) => {
            serde_json::json!({ "query": "SECRET", "results": [], "durationSeconds": 1, "searchCount": n })
        }
        None => serde_json::json!("Error: SECRET"),
    };
    v["message"]["content"][0]["is_error"] = serde_json::json!(n.is_none());
    v.to_string()
}

#[test]
fn web_searches_are_priced_from_the_tool_result() {
    // GH #73: the documented usage field stays 0, the result states the count.
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    let twice = search_result(&mut a, "09:04", "s2", Some(3));
    let mut again: serde_json::Value = serde_json::from_str(&twice).unwrap();
    again["uuid"] = serde_json::json!("aaaaaaaa-0000-4000-8000-00000000ffff");
    let lines = vec![
        a.prompt("09:00"),
        search_call(&mut a, "09:01", "s1"),
        search_result(&mut a, "09:02", "s1", Some(1)),
        search_call(&mut a, "09:03", "s2"),
        twice,
        again.to_string(), // the same result again: charged once
        search_call(&mut a, "09:05", "s3"),
        search_result(&mut a, "09:06", "s3", None), // failed: nothing to charge
    ];
    write_lines(
        &root.join("-Users-dev-project").join(format!("{A}.jsonl")),
        &lines,
    );
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();

    let cost = |data: &Path| {
        let day = Reader::open(data).unwrap().day_agents(DAY).unwrap();
        day.sessions[0].cost.clone()
    };
    // Three requests of 2,740,000 nano, and 1 + 3 searches of $0.01.
    let c = cost(&data);
    assert_eq!(c.amount_nano, Some(3 * 2_740_000 + 4 * 10_000_000));
    assert_eq!(c.status(), Some("priced"), "{:?}", c.reasons);

    // Imported by an older tracr: the count was not kept. A floor, not a guess.
    let ledger = rusqlite::Connection::open(data.join("ledger.sqlite")).unwrap();
    let triggers: Vec<(String, String)> = ledger
        .prepare("SELECT name, sql FROM sqlite_master WHERE type = 'trigger' AND tbl_name = 'observation_facts'")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for (name, _) in &triggers {
        ledger
            .execute_batch(&format!("DROP TRIGGER {name}"))
            .unwrap();
    }
    let changed = ledger
        .execute(
            "UPDATE observation_facts SET facts_json = json_remove(facts_json, '$.markers.web_search_count')
             WHERE facts_json LIKE '%web_search_count%'",
            [],
        )
        .unwrap();
    assert_eq!(changed, 3);
    let text: String = ledger
        .query_row(
            "SELECT group_concat(facts_json) FROM observation_facts",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!text.contains("SECRET"), "neither query nor result is kept");
    drop(ledger);
    app.rebuild().unwrap();
    let c = cost(&data);
    assert_eq!(c.amount_nano, Some(3 * 2_740_000));
    assert_eq!(c.status(), Some("partially_priced"));
    assert_eq!(c.reasons, ["web_search_count_not_recorded"]);
}

#[test]
fn records_imported_before_their_version_was_validated_are_checked_again() {
    // T-0044: the ledger keeps the import's check result; the figures follow
    // the ranges of this tracr version, without a new import.
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    a.version = "2.1.355".into();
    let lines = vec![
        a.prompt("09:00"),
        a.assistant("09:01", "m1", 10),
        a.compact_boundary("09:30", 500_000, 20_000),
    ];
    write_lines(
        &root.join("-Users-dev-project").join(format!("{A}.jsonl")),
        &lines,
    );
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    drop(app);

    // As 0.12.0 left it: imported as unvalidated, and derived with its range.
    let old = "unvalidated(2.1.355)->2.1.231..=2.1.281";
    let ledger = rusqlite::Connection::open(data.join("ledger.sqlite")).unwrap();
    let trigger: String = ledger
        .query_row(
            "SELECT sql FROM sqlite_master WHERE name = 'observation_immutable'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    ledger
        .execute_batch("DROP TRIGGER observation_immutable")
        .unwrap();
    let changed = ledger
        .execute("UPDATE observation SET manifest_range = ?1", [old])
        .unwrap();
    assert!(changed >= 3);
    ledger.execute_batch(&trigger).unwrap();
    drop(ledger);
    let derived = rusqlite::Connection::open(data.join("derived.sqlite")).unwrap();
    let marks = derived
        .execute(
            "UPDATE derived_meta SET value = 'claude-normalize/2,codex-normalize/2' WHERE key = 'normalizers'",
            [],
        )
        .unwrap();
    assert_eq!(marks, 1);
    drop(derived);

    // The ordinary update notices the new ranges and rebuilds.
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    let report = app.update_derived().unwrap();
    assert!(
        !report
            .diagnostics
            .contains_key("producer_version_not_fixture_validated"),
        "{:?}",
        report.diagnostics
    );
    let day = Reader::open(&data).unwrap().day_agents(DAY).unwrap();
    assert_eq!(day.sessions[0].compactions, 1);

    // The ledger still says what the import found.
    let kept: i64 = rusqlite::Connection::open(data.join("ledger.sqlite"))
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM observation WHERE manifest_range = ?1",
            [old],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(kept as usize, changed);
}

#[test]
fn compactions_are_stated_on_the_session_and_change_no_agent_time() {
    // T-0025/T-0026: a compaction's request is not in the transcript, so the
    // estimate leaves it out and the session says how many there were.
    let run_version = |with_compaction: bool, version: &str| {
        let dir = TempDir::new().unwrap();
        let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
        let mut a = ClaudeSession::new(A);
        a.version = version.into();
        let mut lines = vec![a.prompt("09:00"), a.assistant("09:01", "m1", 10)];
        if with_compaction {
            lines.push(a.compact_boundary("09:30", 500_000, 20_000));
        }
        write_lines(
            &root.join("-Users-dev-project").join(format!("{A}.jsonl")),
            &lines,
        );
        let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
        app.add_root(RootKind::Provider, &root).unwrap();
        app.import(&mut |_, _| {}).unwrap();
        app.rebuild().unwrap();
        let day = Reader::open(&data).unwrap().day_agents(DAY).unwrap();
        let s = day.sessions[0].clone();
        (
            s.compactions,
            s.actors.iter().map(|x| x.execution_ms).sum::<i64>(),
            s.cost.amount_nano,
            s.last_evidence_at,
        )
    };
    let run = |with_compaction: bool| run_version(with_compaction, "2.1.281");
    let (n0, exec0, cost0, _) = run(false);
    let (n1, exec1, cost1, last1) = run(true);
    assert_eq!((n0, n1), (0, 1));
    assert_eq!(exec0, exec1, "a compaction marker is not agent activity");
    assert_eq!(cost0, cost1, "never priced: stated, not invented");
    assert!(last1.is_some());
    // T-0041: also for the newer validated range, not for versions outside it.
    for (version, n) in [
        ("2.1.316", 1),
        ("2.1.355", 1),
        ("2.1.300", 0),
        ("2.1.356", 0),
    ] {
        assert_eq!(run_version(true, version).0, n, "{version}");
    }
}
