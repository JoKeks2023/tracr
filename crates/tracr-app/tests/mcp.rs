//! `tracr mcp` (T-0066): off by default, read-only, figures and names only.

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::mcp::{McpPrefs, answer, load, register_command, save, serve};
use tracr_app::{App, RootKind, SystemClock};
use tracr_core::time::UtcMillis;
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";

fn ask(data: &std::path::Path, method: &str, params: Value) -> Value {
    let now = UtcMillis::parse_rfc3339(&tracr_testkit::collector::at("09:30"))
        .unwrap()
        .0;
    let line = json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params}).to_string();
    let v = answer(data, &line, now).unwrap();
    assert_eq!((&v["jsonrpc"], &v["id"]), (&json!("2.0"), &json!(7)));
    v
}

fn call(data: &std::path::Path, tool: &str, args: Value) -> (bool, String) {
    let v = ask(data, "tools/call", json!({"name": tool, "arguments": args}));
    let r = &v["result"];
    (
        r["isError"].as_bool().unwrap(),
        r["content"][0]["text"].as_str().unwrap().to_owned(),
    )
}

#[test]
fn the_protocol_is_answered() {
    let dir = TempDir::new().unwrap();
    let d = dir.path();
    let v = ask(d, "initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!(v["result"]["protocolVersion"], "2025-06-18");
    let v = ask(d, "initialize", json!({"protocolVersion": "1999-01-01"}));
    assert_eq!(v["result"]["protocolVersion"], "2025-11-25");
    let v = ask(d, "tools/list", json!({}));
    let tools = v["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 5);
    assert!(
        tools
            .iter()
            .all(|t| t["annotations"]["readOnlyHint"] == true)
    );
    assert_eq!(ask(d, "resources/list", json!({}))["error"]["code"], -32601);
    let v = ask(d, "tools/call", json!({"name": "delete_all"}));
    assert_eq!(v["error"]["code"], -32602);

    // One line per message, none for a notification.
    let input = "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n\nnope\n{\"jsonrpc\":\"2.0\",\"id\":\"a\",\"method\":\"ping\"}\n";
    let mut out = Vec::new();
    serve(d, input.as_bytes(), &mut out).unwrap();
    let out: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(out.len(), 2);
    assert_eq!(out[0]["error"]["code"], -32700);
    assert_eq!(out[1], json!({"jsonrpc": "2.0", "id": "a", "result": {}}));
}

#[test]
fn it_answers_only_while_switched_on_and_without_content() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    let mut prompt: Value = serde_json::from_str(&a.prompt("09:00")).unwrap();
    prompt["message"]["content"] = json!("QUAGGA");
    write_lines(
        &root.join("-x").join(format!("{A}.jsonl")),
        &[prompt.to_string(), a.assistant("09:01", "msg_1", 10)],
    );
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let day = json!({"from": "2026-09-28", "to": "2026-09-28"});
    let names = [
        "get_time",
        "list_sessions",
        "get_cost",
        "list_running",
        "get_limits",
    ];

    assert_eq!(load(&data), McpPrefs { enabled: false });
    for n in names {
        let (failed, text) = call(&data, n, day.clone());
        assert!(
            failed && text.contains("switched off") && !text.contains(A),
            "{n}"
        );
    }
    save(&data, McpPrefs { enabled: true }).unwrap();
    let mut all = String::new();
    for n in names {
        let (failed, text) = call(&data, n, day.clone());
        assert!(!failed, "{n}: {text}");
        all += &text;
    }
    assert!(all.contains(A));
    assert!(!all.contains("QUAGGA"), "no prompt");
    assert!(!all.contains(&dir.path().display().to_string()), "no path");

    // Without days: today.
    let v =
        |t: &str, args: Value| -> Value { serde_json::from_str(&call(&data, t, args).1).unwrap() };
    let s = v("list_sessions", json!({}));
    assert_eq!(
        (&s["found"], &s["sessions"][0]["id"]),
        (&json!(1), &json!(A))
    );
    assert!(s["cost"]["estimated"].is_number(), "{s}");
    assert_eq!(v("list_sessions", json!({"text": "no such"}))["found"], 0);
    let t = v("get_time", json!({}));
    assert_eq!(t["days"][0]["day"], "2026-09-28");
    assert!(t["days"][0]["agent_minutes"].is_number());
    let c = v("get_cost", json!({}));
    assert_eq!(c["total"], s["cost"]);
    assert_eq!(c["by_project"][0]["sessions"], 1);

    for bad in [
        json!({"from": "yesterday"}),
        json!({"from": "2026-09-28", "to": "2026-09-27"}),
        json!({"from": "2020-01-01", "to": "2026-09-28"}),
    ] {
        assert!(call(&data, "get_cost", bad).0);
    }

    // An error names no path either.
    let empty = dir.path().join("empty");
    save(&empty, McpPrefs { enabled: true }).unwrap();
    let (failed, text) = call(&empty, "get_time", json!({}));
    assert!(failed && text.contains("could not read") && !text.contains("empty"));
}

#[test]
fn the_command_to_register_it_is_quoted() {
    let c = register_command("/A b/tracr".as_ref(), "/it's/data".as_ref());
    assert_eq!(
        c,
        "claude mcp add --scope user tracr -- '/A b/tracr' --data-dir '/it'\\''s/data' mcp"
    );
}
