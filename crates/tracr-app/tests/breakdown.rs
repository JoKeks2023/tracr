//! What a session's requests were made for (T-0068): read on demand.

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::breakdown::Part;
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const DAY: &str = "2026-09-28";

fn with(line: String, fields: Value) -> String {
    let mut v: Value = serde_json::from_str(&line).unwrap();
    for (k, x) in fields.as_object().unwrap() {
        v[k] = x.clone();
    }
    v.to_string()
}

fn names(parts: &[Part]) -> Vec<(Option<&str>, u32)> {
    parts
        .iter()
        .map(|p| (p.name.as_deref(), p.requests))
        .collect()
}

#[test]
fn every_split_covers_all_requests_and_adds_up() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let project = root.join("-Users-dev-project");
    let mut a = ClaudeSession::new(A);
    let first = with(
        a.assistant("09:01", "msg_1", 100_000),
        json!({"effort": "high", "attributionSkill": "review"}),
    );
    let mut unpriced: Value = serde_json::from_str(&with(
        a.assistant("09:04", "msg_4", 100),
        json!({"effort": "low"}),
    ))
    .unwrap();
    unpriced["message"]["model"] = json!("claude-unheard-of-1");
    let lines = vec![
        a.prompt("09:00"),
        first.clone(),
        first, // copied by a resume: once
        with(
            a.assistant("09:02", "msg_2", 100),
            json!({"effort": "medium", "attributionMcpServer": "huly"}),
        ),
        with(
            a.assistant("09:03", "msg_3", 100),
            json!({"effort": "medium"}),
        ),
        unpriced.to_string(),
    ];
    write_lines(&project.join(format!("{A}.jsonl")), &lines);
    let mut sub = ClaudeSession::new(A);
    sub.uuid_prefix = "bbbbbbbb".into();
    let side = json!({"isSidechain": true, "agentId": "abc123"});
    let answer = with(
        sub.assistant("09:02", "msg_5", 200),
        json!({"effort": "medium", "attributionAgent": "Explore"}),
    );
    let lines = [with(sub.prompt("09:01"), side.clone()), with(answer, side)];
    let sub_file = project.join(A).join("subagents/agent-abc123.jsonl");
    write_lines(&sub_file, &lines);

    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let r = Reader::open(&data).unwrap();
    let s = r.day_agents(DAY).unwrap().sessions[0].clone();
    let b = r.session_breakdown(&s.session_id).unwrap();
    assert_eq!(
        (b.sessions, b.unsupported, b.requests, b.not_found),
        (1, 0, 5, 0)
    );
    assert_eq!(
        names(&b.effort),
        [(Some("high"), 1), (Some("medium"), 3), (Some("low"), 1)]
    );
    assert_eq!(names(&b.skill), [(Some("review"), 1), (None, 4)]);
    assert_eq!(names(&b.agent), [(None, 4), (Some("Explore"), 1)]);
    let [m] = &b.agent_model[..] else {
        panic!("one subagent on one model");
    };
    let explore = b.agent.iter().find(|p| p.name.is_some()).unwrap();
    assert_eq!((m.agent.as_str(), m.requests), ("Explore", 1));
    assert_eq!(m.amount_nano, explore.amount_nano);
    assert!(m.model.as_deref().unwrap().starts_with("claude-"));
    let server = names(&b.mcp_server);
    assert!(server.contains(&(Some("huly"), 1)) && server.contains(&(None, 4)));
    // No price is no price, not zero.
    assert_eq!((b.effort[2].amount_nano, b.effort[2].incomplete), (None, 1));
    for split in [&b.effort, &b.skill, &b.mcp_server, &b.agent] {
        let sum: i64 = split.iter().filter_map(|p| p.amount_nano).sum();
        assert_eq!(Some(sum), s.cost.amount_nano, "adds up to the session");
    }

    // The day holds the same session; the day after has none of its requests.
    let day = r.range_breakdown(DAY, DAY, None).unwrap();
    assert_eq!((day.sessions, day.requests), (1, 5));
    assert_eq!(day.effort, b.effort);
    let next = r.range_breakdown("2026-09-29", "2026-09-29", None).unwrap();
    assert_eq!((next.requests, next.effort.len()), (0, 0));
    // One project of the day: its own sessions, or none of another one.
    let key = &r.project_overview(DAY, DAY).unwrap().entries[0].key;
    let own = r.range_breakdown(DAY, DAY, Some(key)).unwrap();
    assert_eq!((own.requests, own.effort), (5, day.effort));
    let other = r.range_breakdown(DAY, DAY, Some("dir:/other")).unwrap();
    assert_eq!((other.sessions, other.requests), (0, 0));

    // A transcript that is gone takes its requests out of the splits, and that is said.
    std::fs::rename(&sub_file, dir.path().join("gone.jsonl")).unwrap();
    let b = r.session_breakdown(&s.session_id).unwrap();
    assert_eq!((b.requests, b.not_found), (5, 1));
    assert!(
        b.agent.is_empty(),
        "only the main conversation is left: no split"
    );
}
