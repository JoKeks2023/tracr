//! The conversation of a session (T-0052): read on demand, never stored.

use std::path::Path;

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::chat::{ChatItem, ChatQuery};
use tracr_app::outcomes::Outcome;
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::codex::{CodexThread, Origin};
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const DAY: &str = "2026-09-28";

fn with(line: String, change: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(&line).unwrap();
    change(&mut v);
    v.to_string()
}

fn import(data: &Path, root: &Path) -> String {
    let mut app = App::open_writer(data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let day = Reader::open(data).unwrap().day_agents(DAY).unwrap();
    assert_eq!(day.sessions.len(), 1);
    day.sessions[0].session_id.clone()
}

fn claude(data: &Path, root: &Path, turns: usize) -> String {
    let mut a = ClaudeSession::new(A);
    let blocks = |v: &mut Value, b: Value| v["message"]["content"] = b;
    let mut lines = vec![
        with(a.prompt("09:00"), |v| {
            blocks(
                v,
                json!([{"type": "text", "text": "Please add the ZEBRA"}, {"type": "image", "source": {}}]),
            );
        }),
        with(a.assistant("09:01", "msg_1", 100), |v| {
            blocks(
                v,
                json!([{"type": "thinking", "thinking": "", "signature": "x"}, {"type": "text", "text": "I will start an agent."}]),
            );
        }),
        with(a.assistant("09:01", "msg_1", 100), |v| {
            blocks(
                v,
                json!([{"type": "tool_use", "id": "toolu_1", "name": "Agent", "input": {"prompt": "find it"}}]),
            );
        }),
        with(a.tool_result("09:03", "toolu_1"), |v| {
            blocks(
                v,
                json!([{"type": "tool_result", "tool_use_id": "toolu_1", "is_error": true, "content": [{"type": "text", "text": "x".repeat(5_000)}]}]),
            );
            v["toolUseResult"] = json!({"agentId": "abc123"});
        }),
    ];
    let copy = lines[0].clone(); // written again by a resume
    lines.push(copy);
    for i in 0..turns {
        lines.push(with(a.prompt("09:10"), |v| {
            v["message"]["content"] = json!(format!("question {i}"));
        }));
    }
    let project = root.join("-Users-dev-project");
    write_lines(&project.join(format!("{A}.jsonl")), &lines);
    let mut sub = ClaudeSession::new(A);
    sub.uuid_prefix = "bbbbbbbb".into();
    let lines: Vec<String> = [sub.prompt("09:01"), sub.assistant("09:02", "msg_2", 100)]
        .into_iter()
        .map(|l| {
            with(l, |v| {
                v["isSidechain"] = json!(true);
                v["agentId"] = json!("abc123");
            })
        })
        .collect();
    write_lines(
        &project.join(A).join("subagents/agent-abc123.jsonl"),
        &lines,
    );
    import(data, root)
}

fn kinds(items: &[ChatItem]) -> Vec<&str> {
    items.iter().map(|i| i.kind.as_str()).collect()
}

#[test]
fn a_conversation_shows_who_said_what_with_tools_and_usage() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let id = claude(&data, &root, 0);
    let r = Reader::open(&data).unwrap();
    let p = r.session_chat(&id, &ChatQuery::default()).unwrap();
    assert_eq!(
        kinds(&p.items),
        ["prompt", "answer", "tool"],
        "the copied prompt is there once"
    );
    assert_eq!(
        (p.items[0].text.as_str(), p.items[0].images),
        ("Please add the ZEBRA", 1)
    );
    let tool = p.items[2].tool.as_ref().unwrap();
    assert_eq!(
        (tool.name.as_str(), tool.outcome),
        ("Agent", Some(Outcome::Failed))
    );
    assert_eq!(tool.agent.as_deref(), Some("abc123"));
    assert_eq!(tool.result_omitted, 1_000, "what is left out is said");
    assert!(p.items[1].usage.is_some());
    assert!(
        p.items[2].usage.is_none(),
        "the usage of a request is shown once"
    );

    let q = ChatQuery {
        start: 2,
        full: true,
        ..ChatQuery::default()
    };
    let full = r.session_chat(&id, &q).unwrap();
    assert_eq!(full.items.len(), 1);
    assert_eq!(full.items[0].tool.as_ref().unwrap().result_omitted, 0);

    assert_eq!(p.agents, ["abc123"]);
    let q = ChatQuery {
        agent: Some("abc123".into()),
        ..ChatQuery::default()
    };
    let sub = r.session_chat(&id, &q).unwrap();
    assert_eq!(sub.items[0].kind, "input", "an agent wrote it, not you");
    let q = ChatQuery {
        agent: Some("nope".into()),
        ..ChatQuery::default()
    };
    assert!(r.session_chat(&id, &q).is_err());
}

#[test]
fn focus_leaves_only_what_was_said() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let id = claude(&data, &root, 3);
    let q = ChatQuery {
        focus: true,
        find: Some("agent".into()),
        call: Some("toolu_1".into()),
        ..ChatQuery::default()
    };
    let p = Reader::open(&data).unwrap().session_chat(&id, &q).unwrap();
    assert_eq!(
        kinds(&p.items),
        ["prompt", "answer", "prompt", "prompt", "prompt"]
    );
    assert_eq!(
        (p.total, p.items[2].index),
        (5, 2),
        "pages count only what is shown"
    );
    assert_eq!(p.matches, [1], "the hidden Agent call is no match");
    assert_eq!(p.target, None);
    assert!(p.items[1].usage.is_some());
}

#[test]
fn a_long_conversation_comes_in_pages_and_can_be_searched() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let id = claude(&data, &root, 500);
    let r = Reader::open(&data).unwrap();
    let q = ChatQuery {
        start: 200,
        find: Some(" QUESTION 49 ".into()),
        ..ChatQuery::default()
    };
    let p = r.session_chat(&id, &q).unwrap();
    assert_eq!((p.total, p.start, p.items.len()), (503, 200, 200));
    assert_eq!(p.items[0].index, 200);
    assert_eq!(p.matches.len(), 11, "49 and 490 to 499, over all pages");
    let q = ChatQuery {
        start: 400,
        call: Some("toolu_1".into()),
        ..ChatQuery::default()
    };
    let p = r.session_chat(&id, &q).unwrap();
    assert_eq!((p.target, p.start), (Some(2), 0));
}

#[test]
fn nothing_is_stored_and_a_withdrawn_folder_is_not_read() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let id = claude(&data, &root, 0);
    let q = ChatQuery {
        find: Some("zebra".into()),
        ..ChatQuery::default()
    };
    let p = Reader::open(&data).unwrap().session_chat(&id, &q).unwrap();
    assert_eq!(p.matches, [0]);
    for f in std::fs::read_dir(&data).unwrap().flatten() {
        if f.path().is_file() {
            let bytes = std::fs::read(f.path()).unwrap();
            assert!(!bytes.windows(5).any(|w| w == b"ZEBRA"), "{:?}", f.path());
        }
    }
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.remove_root(RootKind::Provider, &root).unwrap();
    drop(app);
    let p = Reader::open(&data).unwrap().session_chat(&id, &q).unwrap();
    assert_eq!((p.items.len(), p.unreadable), (0, 2));
}

#[test]
fn a_codex_conversation_is_read_too() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("sessions"));
    let mut c = CodexThread::new("01990000-0000-7000-8000-000000000001", Origin::Interactive);
    let mut lines = vec![c.meta("09:00")];
    lines.extend(c.human_turn("09:01", "09:05", "turn_1", "resp_1", 1_000, 100));
    write_lines(&root.join("2026/09/28").join(c.file_name()), &lines);
    let id = import(&data, &root);
    let p = Reader::open(&data)
        .unwrap()
        .session_chat(&id, &ChatQuery::default())
        .unwrap();
    assert_eq!(kinds(&p.items), ["prompt", "tool", "answer"]);
    assert!(p.items[1].tool.as_ref().unwrap().result.is_some());
    assert!(p.items[2].model.is_some());
}
