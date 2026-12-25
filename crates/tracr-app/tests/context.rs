//! How full the context is, and with what (T-0054): read on demand.

use std::path::Path;

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::context::SessionContext;
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::codex::{CodexThread, Origin};
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const DAY: &str = "2026-09-28";

fn context(data: &Path, root: &Path) -> SessionContext {
    let mut app = App::open_writer(data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let r = Reader::open(data).unwrap();
    let id = r.day_agents(DAY).unwrap().sessions[0].session_id.clone();
    r.session_context(&id).unwrap()
}

fn change(line: String, f: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(&line).unwrap();
    f(&mut v);
    v.to_string()
}

fn attachment(s: &mut ClaudeSession, a: Value) -> String {
    change(s.prompt("09:00"), |v| {
        v["type"] = json!("attachment");
        v.as_object_mut().unwrap().remove("message");
        v["attachment"] = a;
    })
}

/// An answer to a request of 10,000 tokens.
fn answer(s: &mut ClaudeSession, id: &str) -> String {
    change(s.assistant("09:05", id, 10), |v| {
        v["message"]["model"] = json!("claude-opus-5-6");
        v["message"]["usage"]["input_tokens"] = json!(10_000);
        v["message"]["usage"]["cache_read_input_tokens"] = json!(0);
        v["message"]["usage"]["cache_creation_input_tokens"] = json!(0);
        v["message"]["content"] = json!([{"type": "text", "text": "y".repeat(500)}]);
    })
}

fn prompt(s: &mut ClaudeSession, chars: usize) -> String {
    change(s.prompt("09:01"), |v| {
        v["message"]["content"] = json!("x".repeat(chars));
    })
}

#[test]
fn the_latest_request_is_split_by_what_was_recorded_since_the_compaction() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    let boundary = change(a.prompt("09:03"), |v| {
        v["type"] = json!("system");
        v["subtype"] = json!("compact_boundary");
        v.as_object_mut().unwrap().remove("message");
        v["compactMetadata"] =
            json!({"trigger": "auto", "preTokens": 370_000, "postTokens": 9_000});
    });
    let lines = vec![
        attachment(
            &mut a,
            json!({"type": "prompt_snapshot", "systemPrompt": ["s".repeat(2_500)], "tools": [{"name": "Bash"}, {"name": "mcp__x__y", "description": "d".repeat(5_000)}]}),
        ),
        attachment(
            &mut a,
            json!({"type": "instructions", "files": [{"path": "/ignored", "content": "i".repeat(250)}]}),
        ),
        prompt(&mut a, 1_000_000), // gone after the compaction
        answer(&mut a, "msg_1"),
        boundary,
        prompt(&mut a, 7_500),
        answer(&mut a, "msg_2"),
        prompt(&mut a, 50_000), // not sent yet
    ];
    write_lines(
        &root.join("-Users-dev-project").join(format!("{A}.jsonl")),
        &lines,
    );
    let c = context(&data, &root);
    assert_eq!(
        (c.window, c.window_recorded, c.latest),
        (Some(1_000_000), false, Some(10_000))
    );
    let of = |k: &str| c.parts.iter().find(|p| p.kind == k).map(|p| p.tokens);
    assert_eq!(
        (of("system"), of("instructions"), of("messages")),
        (Some(1_000), Some(100), Some(3_000))
    );
    assert!(of("mcp").unwrap() > 2_000 && of("tools").unwrap() < 20);
    assert_eq!(
        c.unassigned,
        10_000 - c.parts.iter().map(|p| p.tokens).sum::<i64>()
    );
    assert_eq!(c.compactions.len(), 1);
    assert!(c.compactions[0].automatic);
    assert_eq!(
        (c.compactions[0].before, c.compactions[0].after),
        (Some(370_000), Some(9_000))
    );
}

#[test]
fn without_a_recorded_system_prompt_there_is_no_split() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    let lines = vec![prompt(&mut a, 100), answer(&mut a, "msg_1")];
    write_lines(
        &root.join("-Users-dev-project").join(format!("{A}.jsonl")),
        &lines,
    );
    let c = context(&data, &root);
    assert_eq!(
        (c.latest, c.parts.len(), c.unassigned),
        (Some(10_000), 0, 0)
    );
}

#[test]
fn codex_states_its_window_itself() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("sessions"));
    let mut c = CodexThread::new("01990000-0000-7000-8000-000000000001", Origin::Interactive);
    let mut lines = vec![c.meta("09:00")];
    lines.extend(c.human_turn("09:01", "09:05", "turn_1", "resp_1", 1_000, 100));
    write_lines(&root.join("2026/09/28").join(c.file_name()), &lines);
    let c = context(&data, &root);
    assert_eq!(
        (c.window, c.window_recorded, c.parts.len()),
        (Some(258_400), true, 0)
    );
}
