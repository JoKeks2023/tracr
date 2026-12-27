//! Title, worktree, pull requests and started subagents (T-0057): read on demand.

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::about::{PullRequest, pull_request_url};
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const DAY: &str = "2026-09-28";

#[test]
fn a_session_says_what_it_is_about_and_nothing_of_it_is_stored() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    let side = |t: &str, more: Value| {
        let mut v = json!({"type": t, "sessionId": A});
        v.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        v.to_string()
    };
    let pr = |repository: &str, number: u64| {
        side(
            "pr-link",
            json!({"prNumber": number, "prRepository": repository, "prUrl": "https://evil.example/", "timestamp": "2026-09-28T09:03:00.000Z"}),
        )
    };
    let mut call: Value = serde_json::from_str(&a.assistant("09:01", "msg_1", 10)).unwrap();
    call["message"]["content"] = json!([{"type": "tool_use", "id": "toolu_1", "name": "Agent", "input": {"description": "QUAGGA task\nmore", "prompt": "x", "subagent_type": "Explore"}}]);
    let mut started: Value = serde_json::from_str(&a.tool_result("09:02", "toolu_1")).unwrap();
    started["toolUseResult"] = json!({"agentId": "abc123", "status": "completed"});
    let lines = vec![
        a.prompt("09:00"),
        side("ai-title", json!({"aiTitle": "First idea"})),
        call.to_string(),
        started.to_string(),
        pr("dev/project", 7),
        pr("dev/project", 7),
        pr("dev/project/../../x", 8),
        side("ai-title", json!({"aiTitle": "QUAGGA title"})),
    ];
    let file = root.join("-Users-dev-project").join(format!("{A}.jsonl"));
    write_lines(&file, &lines);
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let r = Reader::open(&data).unwrap();
    let id = r.day_agents(DAY).unwrap().sessions[0].session_id.clone();

    let titles = r.session_titles(DAY, DAY).unwrap();
    assert_eq!(titles.len(), 1);
    assert_eq!(
        (titles[0].session_id.as_str(), titles[0].title.as_deref()),
        (id.as_str(), Some("QUAGGA title"))
    );
    assert_eq!(titles[0].pull_requests, [7]);

    let s = r.session_about(&id).unwrap();
    assert_eq!(
        (s.title.as_deref(), s.title_by_you),
        (Some("QUAGGA title"), false)
    );
    assert_eq!(s.agents.len(), 1);
    let agent = &s.agents[0];
    assert_eq!(
        (agent.agent.as_str(), agent.call.as_str()),
        ("abc123", "toolu_1")
    );
    assert_eq!(
        (agent.label.as_deref(), agent.parent.as_deref()),
        (Some("QUAGGA task"), None)
    );
    assert_eq!(
        s.pull_requests,
        [PullRequest {
            repository: "dev/project".into(),
            number: 7
        }],
        "once, and only a real repository name"
    );
    // The address is built here, never taken from the transcript.
    assert_eq!(
        pull_request_url(&s, "dev/project", 7).unwrap(),
        "https://github.com/dev/project/pull/7"
    );
    assert!(pull_request_url(&s, "dev/other", 7).is_err());

    for f in std::fs::read_dir(&data).unwrap().flatten() {
        if f.path().is_file() {
            let bytes = std::fs::read(f.path()).unwrap();
            assert!(!bytes.windows(6).any(|w| w == b"QUAGGA"), "{:?}", f.path());
        }
    }

    // Your own name wins over a later automatic one.
    let mut lines = lines;
    lines.push(side("custom-title", json!({"customTitle": "Mine"})));
    lines.push(side("ai-title", json!({"aiTitle": "Later"})));
    lines.push(side(
        "worktree-state",
        json!({"worktreeSession": {"worktreePath": "/Users/dev/wt", "worktreeBranch": "fix"}}),
    ));
    write_lines(&file, &lines);
    let s = r.session_about(&id).unwrap();
    assert_eq!((s.title.as_deref(), s.title_by_you), (Some("Mine"), true));
    assert_eq!(
        (s.worktree_path.as_deref(), s.worktree_branch.as_deref()),
        (Some("/Users/dev/wt"), Some("fix"))
    );
}
