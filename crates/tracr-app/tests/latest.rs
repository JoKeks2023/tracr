//! What a running session does right now (T-0062): from the end of its transcript.

use std::io::Write;

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::latest::Latest;
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_core::time::UtcMillis;
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";

fn call(a: &mut ClaudeSession, hhmm: &str, msg: &str, id: &str, name: &str) -> Value {
    let mut v: Value = serde_json::from_str(&a.assistant(hhmm, msg, 10)).unwrap();
    v["message"]["content"] =
        json!([{"type": "tool_use", "id": id, "name": name, "input": {"command": "QUAGGA"}}]);
    v
}

#[test]
fn the_last_call_and_the_mode_come_from_the_end_of_the_transcript() {
    let dir = TempDir::new().unwrap();
    let (data, home) = (dir.path().join("data"), dir.path().join("home"));
    let mode = |m: &str| json!({"type": "permission-mode", "permissionMode": m, "sessionId": A});
    let mut a = ClaudeSession::new(A);
    let mut side = call(&mut a, "09:04", "msg_3", "toolu_3", "Grep");
    side["isSidechain"] = json!(true);
    let lines = vec![
        mode("default").to_string(),
        a.prompt("09:00"),
        call(&mut a, "09:01", "msg_1", "toolu_1", "Read").to_string(),
        a.tool_result("09:02", "toolu_1"),
    ];
    let file = home.join("projects/-x").join(format!("{A}.jsonl"));
    write_lines(&file, &lines);
    std::fs::create_dir_all(home.join("sessions")).unwrap();
    let me = std::process::id();
    std::fs::write(
        home.join(format!("sessions/{me}.json")),
        json!({"pid": me, "sessionId": A, "status": "busy"}).to_string(),
    )
    .unwrap();
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &home.join("projects"))
        .unwrap();
    app.add_root(RootKind::Config, &home).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let at = |hhmm: &str| {
        UtcMillis::parse_rfc3339(&tracr_testkit::collector::at(hhmm))
            .unwrap()
            .0
    };
    let look = || -> Latest {
        let f = Reader::open(&data).unwrap().fleet(at("09:10")).unwrap();
        assert!(!serde_json::to_string(&f).unwrap().contains("QUAGGA"));
        f.latest[0].clone()
    };
    let l = look();
    assert_eq!(l.bypass, Some(false));
    let t = l.last_tool.unwrap();
    assert_eq!(
        (t.name.as_str(), t.at, t.open),
        ("Read", at("09:01"), false)
    );

    // The session writes on, not imported yet: more than the tail of old lines, a subagent's call, half a line.
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap();
    let filler = json!({"type": "x", "text": "y".repeat(9_000)}).to_string();
    for _ in 0..150 {
        writeln!(f, "{filler}").unwrap();
    }
    let l = look();
    assert_eq!((l.bypass, l.last_tool), (None, None), "not in the tail");
    writeln!(f, "{}", mode("bypassPermissions")).unwrap();
    writeln!(f, "{}", call(&mut a, "09:03", "msg_2", "toolu_2", "Bash")).unwrap();
    writeln!(f, "{side}").unwrap();
    write!(f, "{{\"type\":\"assis").unwrap();
    let l = look();
    assert_eq!(l.bypass, Some(true));
    let t = l.last_tool.unwrap();
    assert_eq!((t.name.as_str(), t.at, t.open), ("Bash", at("09:03"), true));
}
