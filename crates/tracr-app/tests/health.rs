//! The check of the setup (T-0080): for every rule one setup that has the
//! mistake and one close to it that does not. All files are invented.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::day::ReportingZone;
use tracr_app::environment::{self, Environment};
use tracr_app::health::{Category, Finding, Severity, score, sessions};
use tracr_app::{App, RootKind, SystemClock, UtcMillis};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

/// Path below the temp folder and text; `{D}` in a text is that folder.
type Files = Vec<(String, String)>;

fn file(path: &str, text: &str) -> Files {
    vec![(path.to_owned(), text.to_owned())]
}

fn settings(v: Value) -> Files {
    file(".claude/settings.json", &v.to_string())
}

fn allow(rule: &str) -> Files {
    settings(json!({"permissions": {"allow": [rule]}}))
}

fn deny(rule: &str) -> Files {
    settings(json!({"permissions": {"deny": [rule]}}))
}

fn hook(event: &str, group: Value) -> Files {
    settings(json!({"hooks": {event: [group]}}))
}

fn skill(name: &str, text: &str) -> Files {
    file(&format!(".claude/skills/{name}/SKILL.md"), text)
}

/// A skill with a good block and this body.
fn body(text: &str) -> Files {
    skill(
        "tidy",
        &format!(
            "---\nname: tidy\ndescription: Tidies up a folder. Use when files pile up.\n---\n{text}"
        ),
    )
}

/// Name, manifest, marketplace entry and one more file.
type Plugin<'a> = (&'a str, Value, Value, Option<(&'a str, &'a str)>);

/// Enabled and installed plugins of the marketplace `m`.
fn plugins(list: &[Plugin]) -> Files {
    let on: serde_json::Map<String, Value> = list
        .iter()
        .map(|p| (format!("{}@m", p.0), json!(true)))
        .collect();
    let installed: serde_json::Map<String, Value> = list
        .iter()
        .map(|p| {
            let path = format!("{{D}}/plug/{}", p.0);
            (
                format!("{}@m", p.0),
                json!([{"scope": "user", "installPath": path, "version": "1.0.0"}]),
            )
        })
        .collect();
    let entries: Vec<Value> = list
        .iter()
        .map(|p| {
            let mut e = p.2.clone();
            e["name"] = json!(p.0);
            e
        })
        .collect();
    let mut out = settings(json!({"enabledPlugins": on}));
    out.extend(file(
        ".claude/plugins/installed_plugins.json",
        &json!({"version": 2, "plugins": installed}).to_string(),
    ));
    out.extend(file(
        ".claude/plugins/marketplaces/m/.claude-plugin/marketplace.json",
        &json!({"name": "m", "plugins": entries}).to_string(),
    ));
    for (name, manifest, _, extra) in list {
        let text = manifest
            .as_str()
            .map_or_else(|| manifest.to_string(), str::to_owned);
        out.extend(file(
            &format!("plug/{name}/.claude-plugin/plugin.json"),
            &text,
        ));
        if let Some((path, text)) = extra {
            out.extend(file(&format!("plug/{name}/{path}"), text));
        }
    }
    out
}

const COMMAND: Option<(&str, &str)> = Some(("commands/go.md", "Go."));

fn server(url: &str) -> Files {
    let mcp = json!({"mcpServers": {"s": {"type": "http", "url": url}}}).to_string();
    plugins(&[(
        "a",
        json!({"name": "a"}),
        json!({}),
        Some((".mcp.json", &mcp)),
    )])
}

fn repo(files: &[(&str, &str)]) -> Files {
    files
        .iter()
        .map(|(p, t)| (format!("repo/{p}"), (*t).to_owned()))
        .collect()
}

const BOTH: (&str, &str) = ("CLAUDE.md", "@AGENTS.md\n");
const AGENTS: (&str, &str) = ("AGENTS.md", "Be kind.\n");
const CANON: &str = "## A title\nkind: choice | date: 2026-10-01 | status: canon\nBecause.\n";
const PROTOCOL: (&str, &str) = (".claude/rules/canon.md", "Read the canon.\n");

fn canon(text: &str) -> Files {
    repo(&[BOTH, AGENTS, PROTOCOL, (".claude/canon.md", text)])
}

fn read(dir: &Path, files: &Files) -> Environment {
    for (path, text) in files {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text.replace("{D}", &dir.display().to_string())).unwrap();
    }
    fs::create_dir_all(dir.join(".claude")).unwrap();
    let repo = dir.join("repo");
    let repos: Vec<PathBuf> = repo.is_dir().then_some(repo).into_iter().collect();
    environment::read_with(&[dir.join(".claude")], &repos, vec![])
}

fn has(env: &Environment, rule: &str) -> bool {
    env.findings.iter().any(|f| f.rule == rule)
}

fn command(text: &str) -> Value {
    json!({"hooks": [{"type": "command", "command": text}]})
}

#[rustfmt::skip]
fn cases() -> Vec<(&'static str, Severity, Files, Files)> {
    use Severity::{Error, Info, Warning};
    let block = |fields: &str| format!("---\n{fields}\n---\nText\n");
    let long = |n: usize| "word ".repeat(n / 5);
    let deps = |d: Value| json!({"name": "a", "dependencies": d});
    vec![
        // Security
        ("SEC-01", Error, settings(json!({"permissions": {"defaultMode": "bypassPermissions"}})), settings(json!({"permissions": {"defaultMode": "plan"}}))),
        ("SEC-02", Error, allow("Bash(*)"), allow("Bash(ls *)")),
        ("SEC-03", Warning, allow("Bash(python3 *)"), allow("Bash(git log *)")),
        ("SEC-04", Warning, allow("Read"), deny("Read(./.env)")),
        ("SEC-05", Warning, settings(json!({"sandbox": {"enabled": true, "network": {"allowAllUnixSockets": true}}})), settings(json!({"sandbox": {"enabled": true}}))),
        ("SEC-06", Warning, settings(json!({"enableAllProjectMcpServers": true})), settings(json!({"enableAllProjectMcpServers": false}))),
        ("SEC-07", Warning, server("http://mcp.example.com/x"), server("http://localhost:3000/x")),
        ("SEC-08", Warning, settings(json!({"env": {"SHOP_TOKEN": "invented-value-1"}})), settings(json!({"env": {"MAX_THINKING_TOKENS": "invented-value-1"}}))),
        ("SEC-09", Warning, file(".claude/agents/a.md", &block("name: a\ndescription: Helps.\npermissionMode: bypassPermissions")), file(".claude/agents/a.md", &block("name: a\ndescription: Helps.\npermissionMode: plan"))),
        // Skills and hooks
        ("SKL-01", Warning, skill("tidy", "Text\n"), body("")),
        ("SKL-02", Info, skill("tidy", &block("name: clean\ndescription: Cleans when asked.")), body("")),
        ("SKL-03", Warning, skill("tidy", &block(&format!("name: tidy\ndescription: {}\nwhen_to_use: {}", long(1000), long(700)))), skill("tidy", &block(&format!("name: tidy\ndescription: {}", long(1400))))),
        ("SKL-04", Info, [plugins(&[("a", json!({"name": "a"}), json!({}), Some(("skills/tidy/SKILL.md", "---\nname: tidy\n---\n")))]), body("")].concat(), body("")),
        ("SKL-05", Warning, skill("tidy", "---\nname: tidy\ndescription: Never closed.\n"), body("")),
        ("SKL-06", Info, skill("My Skill", &block("description: Tidies when asked.")), body("")),
        ("SKL-07", Info, skill("tidy", &block("name: tidy\ndescription: Tidies.")), skill("tidy", &block("name: tidy\ndescription: Tidies.\ndisable-model-invocation: true"))),
        ("SKL-08", Info, body(&"line\n".repeat(600)), body(&"line\n".repeat(400))),
        ("SKL-09", Warning, body("[a](docs/gone.md)"), [body("[a](docs/here.md)"), file(".claude/skills/tidy/docs/here.md", "x")].concat()),
        ("SKL-10", Info, (0..9).flat_map(|i| skill(&format!("s{i}"), &block(&format!("name: s{i}\ndescription: {}", long(1000))))).collect(), body("")),
        ("CMD-01", Warning, file(".claude/commands/big.md", &long(25_000)), file(".claude/commands/big.md", &long(5_000))),
        ("AGT-01", Error, file(".claude/agents/a.md", &block("description: No name.")), file(".claude/agents/README.md", "Notes about the agents.\n")),
        ("HOOK-01", Warning, hook("Stop", command("/nowhere/x.sh")), [hook("Stop", command("{D}/x.sh")), file("x.sh", "")].concat()),
        ("HOOK-02", Warning, hook("Stop", json!({"hooks": [{"type": "command", "command": "say hi"}, {"type": "command", "command": "say hi", "timeout": 5}]})), hook("Stop", json!({"hooks": [{"type": "command", "command": "say hi"}, {"type": "command", "command": "say ho"}]}))),
        ("HOOK-03", Warning, hook("OnStop", command("say hi")), hook("Stop", command("say hi"))),
        ("HOOK-04", Info, hook("Stop", json!({"matcher": "Bash", "hooks": [{"type": "command", "command": "say hi"}]})), hook("Stop", json!({"matcher": "", "hooks": [{"type": "command", "command": "say hi"}]}))),
        ("HOOK-05", Warning, hook("PreToolUse", json!({"matcher": "bash", "hooks": [{"type": "command", "command": "say hi"}]})), hook("PreToolUse", json!({"matcher": "Bash", "hooks": [{"type": "command", "command": "say hi"}]}))),
        ("HOOK-06", Warning, hook("Stop", json!({"hooks": [{"type": "command", "command": "say hi", "timeout": 5000}]})), hook("Stop", json!({"hooks": [{"type": "command", "command": "say hi", "timeout": 5}]}))),
        ("HOOK-07", Warning, settings(json!({"disableAllHooks": true, "hooks": {"Stop": [command("say hi")]}})), settings(json!({"disableAllHooks": true}))),
        // Configuration
        ("CFG-01", Error, file(".claude/settings.json", "{ nope"), settings(json!({}))),
        ("CFG-02", Warning, settings(json!({"permissions": {"allow": ["Read"], "ask": ["Read"]}})), settings(json!({"permissions": {"allow": ["Read"], "ask": ["Edit"]}}))),
        ("CFG-03", Info, (0..4).flat_map(|i| file(&format!(".claude/settings.json.{i}.bak"), "{}")).collect(), file(".claude/settings.json.bak", "{}")),
        ("CFG-04", Warning, allow("mcp__*"), allow("mcp__shop__*")),
        ("CFG-05", Warning, deny("Write(./secret/**)"), deny("Edit(./secret/**)")),
        ("CFG-06", Warning, deny("Bsah(rm *)"), deny("Bash(rm *)")),
        ("CFG-07", Warning, deny("Read(/Users/dev/keys/**)"), deny("Read(//Users/dev/keys/**)")),
        ("CFG-08", Info, settings(json!({"includeCoAuthoredBy": false})), settings(json!({"attribution": {}}))),
        ("CFG-09", Warning, settings(json!({"mcpServers": {}})), settings(json!({}))),
        ("CFG-10", Warning, settings(json!({"cleanupPeriodDays": 0})), settings(json!({"cleanupPeriodDays": 90}))),
        ("CFG-11", Info, file(".claude/CLAUDE.md", &long(30_000)), file(".claude/CLAUDE.md", &long(3_000))),
        // Plugins
        ("PLG-01", Error, settings(json!({"enabledPlugins": {"a@m": true}})), settings(json!({"enabledPlugins": {"a@m": false}}))),
        ("PLG-02", Error, file(".claude/plugins/installed_plugins.json", r#"{"version": 2, "plugins": {"a@m": [{"installPath": "{D}/gone"}]}}"#), plugins(&[("a", json!({"name": "a"}), json!({}), COMMAND)])),
        ("PLG-03", Info, [file(".claude/plugins/installed_plugins.json", r#"{"version": 2, "plugins": {"a@m": [{"installPath": "{D}/plug/a"}]}}"#), file("plug/a/commands/go.md", "Go.")].concat(), plugins(&[("a", json!({"name": "a"}), json!({}), COMMAND)])),
        ("PLG-04", Error, plugins(&[("a", deps(json!(["b"])), json!({}), COMMAND)]), plugins(&[("a", deps(json!(["b", {"name": "c", "marketplace": "m"}])), json!({}), COMMAND), ("b", json!({"name": "b"}), json!({}), COMMAND), ("c", json!({"name": "c"}), json!({}), COMMAND)])),
        ("PLG-05", Info, plugins(&[("a", deps(json!(["b"])), json!({}), COMMAND), ("b", json!({"name": "b", "dependencies": ["a"]}), json!({}), COMMAND)]), plugins(&[("a", deps(json!(["b"])), json!({}), COMMAND), ("b", json!({"name": "b"}), json!({}), COMMAND)])),
        ("PLG-06", Info, plugins(&[("a", json!({"name": "a"}), json!({}), None)]), plugins(&[("a", json!({"name": "a"}), json!({"lspServers": {"x": {"command": "x"}}}), None)])),
        ("PLG-07", Error, plugins(&[("a", json!("{ nope"), json!({}), COMMAND)]), plugins(&[("a", json!({"name": "a"}), json!({}), COMMAND)])),
        ("MCP-01", Info, plugins(&[("a", json!({"name": "a"}), json!({}), Some((".mcp.json", r#"{"mcpServers": {"x": {"command": "srv", "args": ["1"]}}}"#))), ("b", json!({"name": "b"}), json!({}), Some((".mcp.json", r#"{"mcpServers": {"y": {"command": "srv", "args": ["1"]}}}"#)))]), plugins(&[("a", json!({"name": "a"}), json!({}), Some((".mcp.json", r#"{"mcpServers": {"x": {"command": "srv", "args": ["1"]}}}"#))), ("b", json!({"name": "b"}), json!({}), Some((".mcp.json", r#"{"mcpServers": {"x": {"command": "srv", "args": ["2"]}}}"#)))])),
        // Canon and instructions
        ("MEM-01", Warning, file(".claude/CLAUDE.md", &long(41_000)), file(".claude/CLAUDE.md", &long(39_000))),
        ("MEM-02", Warning, file(".claude/projects/-x/memory/MEMORY.md", &long(26_000)), file(".claude/projects/-x/memory/MEMORY.md", &"- a\n".repeat(190))),
        ("INS-01", Info, file(".claude/CLAUDE.md", &"a\n".repeat(210)), file(".claude/CLAUDE.md", &"a\n".repeat(190))),
        ("INS-02", Warning, file(".claude/CLAUDE.md", "@more/gone.md\n"), [file(".claude/CLAUDE.md", "@more/here.md, `@more/gone.md` and @scope/package\n"), file(".claude/more/here.md", "x")].concat()),
        ("INS-03", Warning, file(".claude/rules/a.md", &block("paths:\n  - \"photos [2024/**\"")), file(".claude/rules/a.md", &block("paths:\n  - \"src/**/*.{ts,tsx}\""))),
        ("INS-04", Warning, file(".claude/rules/sub/a.md", &block("globs: \"*.ts\"")), file(".claude/rules/sub/a.md", &block("paths: \"*.ts\""))),
        ("CAN-01", Warning, repo(&[BOTH, AGENTS, (".claude/canon.md", CANON)]), canon(CANON)),
        ("CAN-03", Warning, canon("## A title\nNo line of facts.\n"), canon(CANON)),
        ("CAN-04", Warning, canon("## A title\nkind: choice | date: 2026-10-01 | status: non-canon, superseded by: Gone\n"), canon(CANON)),
        ("setup.no_instructions", Info, repo(&[("README.md", "x")]), repo(&[BOTH, AGENTS])),
        ("setup.single_instruction_file", Info, repo(&[("CLAUDE.md", "x")]), repo(&[AGENTS])),
        ("setup.instructions_unlinked", Warning, repo(&[("CLAUDE.md", "x"), AGENTS]), repo(&[BOTH, AGENTS])),
        ("setup.reference_missing", Warning, repo(&[("CLAUDE.md", "@docs/gone.md"), AGENTS]), repo(&[("CLAUDE.md", "@AGENTS.md uses @scope/package"), AGENTS])),
    ]
}

#[test]
fn every_rule_finds_its_mistake_and_leaves_the_good_setup_alone() {
    let mut wrong = vec![];
    for (rule, severity, bad, good) in cases() {
        let (a, b) = (TempDir::new().unwrap(), TempDir::new().unwrap());
        let env = read(a.path(), &bad);
        match env.findings.iter().find(|f| f.rule == rule) {
            None => wrong.push(format!("{rule}: not found")),
            Some(f) if f.severity != severity => wrong.push(format!("{rule}: {:?}", f.severity)),
            Some(f) if f.subject.is_empty() => wrong.push(format!("{rule}: no subject")),
            _ => {}
        }
        if has(&read(b.path(), &good), rule) {
            wrong.push(format!("{rule}: false alarm"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn each_rule_has_one_case() {
    let rules: Vec<&str> = cases().iter().map(|c| c.0).collect();
    assert_eq!(rules.iter().collect::<BTreeSet<_>>().len(), rules.len());
}

#[test]
fn a_wrong_character_in_a_name_is_worse_than_an_unusual_name() {
    let dir = TempDir::new().unwrap();
    let env = read(
        dir.path(),
        &skill("odd", "---\nname: a<b>\ndescription: x\n---\n"),
    );
    let f = env.findings.iter().find(|f| f.rule == "SKL-06").unwrap();
    assert_eq!(f.severity, Severity::Warning);
}

#[cfg(unix)]
#[test]
fn a_hook_program_must_be_executable() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new().unwrap();
    let files = [
        hook("Stop", command("{D}/x.sh")),
        file("x.sh", "#!/bin/sh\n"),
    ]
    .concat();
    assert!(has(&read(dir.path(), &files), "HOOK-08"));
    fs::set_permissions(dir.path().join("x.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    let env = environment::read(&[dir.path().join(".claude")]);
    assert!(!has(&env, "HOOK-08") && !has(&env, "HOOK-01"));
}

#[test]
fn a_canon_that_git_ignores_is_not_shared() {
    let dir = TempDir::new().unwrap();
    let files = canon(CANON);
    assert!(
        !has(&read(dir.path(), &files), "CAN-02"),
        "no git, no finding"
    );
    let repo = dir.path().join("repo");
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(&repo)
            .status()
            .unwrap()
            .success()
    );
    assert!(!has(&read(dir.path(), &files), "CAN-02"));
    fs::write(repo.join(".gitignore"), ".claude/\n").unwrap();
    assert!(has(&read(dir.path(), &files), "CAN-02"));
}

#[test]
fn no_secret_reaches_a_finding() {
    let dir = TempDir::new().unwrap();
    let mut files = server("http://user:SECRET-PW@mcp.example.com/SECRET-PATH?k=SECRET-QUERY");
    files.extend(file(
        ".claude/settings.local.json",
        &json!({
            "env": {"SHOP_TOKEN": "SECRET-ENV-VALUE"},
            "hooks": {"Stop": [{"hooks": [
                {"type": "command", "command": "K=SECRET-HOOK /nowhere/x.sh SECRET-HOOK", "timeout": 9000},
                {"type": "command", "command": "K=SECRET-HOOK /nowhere/x.sh SECRET-HOOK"},
                {"type": "http", "url": "http://hooks.example.com/SECRET-PATH"}
            ]}]}
        })
        .to_string(),
    ));
    files.extend(file(
        ".claude/agents/a.md",
        "---\nname: a\ndescription: x\npermissionMode: bypassPermissions\n---\nSECRET-BODY",
    ));
    files.extend(canon("## SECRET-TITLE\nnothing\n"));
    let env = read(dir.path(), &files);
    for rule in [
        "SEC-07", "SEC-08", "SEC-09", "HOOK-01", "HOOK-02", "HOOK-06", "CAN-03",
    ] {
        assert!(has(&env, rule), "{rule}");
    }
    for text in [serde_json::to_string(&env).unwrap(), format!("{env:?}")] {
        assert!(!text.contains("SECRET-"), "a secret leaked");
    }
}

#[test]
fn three_hundred_skills_are_checked_well_below_a_second() {
    let dir = TempDir::new().unwrap();
    let text = "Read [the notes](notes.md) first.\n".repeat(150);
    let mut files: Files = (0..300)
        .flat_map(|i| {
            let head = format!(
                "---\nname: s{i}\ndescription: Does thing {i}. Use when it is needed.\n---\n"
            );
            [
                (
                    format!(".claude/skills/s{i}/SKILL.md"),
                    format!("{head}{text}"),
                ),
                (format!(".claude/skills/s{i}/notes.md"), String::new()),
            ]
        })
        .collect();
    files.extend(settings(json!({"permissions": {"deny": ["Read(./.env)"]}})));
    read(dir.path(), &files);
    let start = Instant::now();
    let env = environment::read(&[dir.path().join(".claude")]);
    let took = start.elapsed();
    println!("300 skills: {took:?}");
    assert_eq!(env.skills.len(), 300);
    assert!(took < Duration::from_secs(1), "{took:?}");
}

/// An answer with these tokens.
fn answer(s: &mut ClaudeSession, at: &str, id: &str, read: u64, written: u64, out: u64) -> String {
    let mut v: Value = serde_json::from_str(&s.assistant(at, id, out)).unwrap();
    v["message"]["usage"]["cache_read_input_tokens"] = json!(read);
    v["message"]["usage"]["cache_creation_input_tokens"] = json!(written);
    v.to_string()
}

fn sessions_of(lines: Vec<(String, Vec<String>)>, limit: u32, now: &str) -> Vec<Finding> {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    for (id, lines) in lines {
        write_lines(
            &root.join("-Users-dev-project").join(format!("{id}.jsonl")),
            &lines,
        );
    }
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let conn = tracr_store::derived::open_read_only(&data)
        .unwrap()
        .unwrap();
    let zone = ReportingZone::resolve(Some("UTC")).unwrap();
    let now = UtcMillis::parse_rfc3339(now).unwrap().0;
    sessions::findings(&conn, &zone, now, limit).unwrap()
}

/// `make` gets a session and returns its lines.
fn session(n: usize, make: impl Fn(&mut ClaudeSession) -> Vec<String>) -> (String, Vec<String>) {
    let id = format!("{n:08x}-1111-4111-8111-111111111111");
    let mut s = ClaudeSession::new(&id);
    let lines = make(&mut s);
    (id, lines)
}

#[test]
fn a_session_gets_the_worst_of_its_findings_and_opens_on_its_day() {
    let compact = |s: &mut ClaudeSession| -> Vec<String> {
        (1..=5)
            .map(|m| s.compact_boundary(&format!("11:0{m}"), 150_000, 9_000))
            .collect()
    };
    let all = vec![
        // Expensive, and compacted often as well.
        session(1, |s| {
            let mut l = vec![
                s.prompt("10:00"),
                answer(s, "10:01", "m1", 0, 1000, 5_000_000),
            ];
            l.extend(compact(s));
            l
        }),
        session(2, |s| {
            let mut l = vec![s.prompt("10:00"), answer(s, "10:01", "m2", 0, 1000, 10)];
            l.extend(compact(s));
            l
        }),
        // Back after two hours: everything is written to the cache again.
        session(3, |s| {
            vec![
                s.prompt("10:00"),
                answer(s, "10:01", "m3", 0, 150_000, 10),
                s.prompt("12:10"),
                answer(s, "12:11", "m4", 0, 150_000, 10),
            ]
        }),
        session(4, |s| {
            vec![
                s.prompt("10:00"),
                answer(s, "10:01", "m5", 450_000, 100, 10),
            ]
        }),
        // The same pause, but the cache was still there; four compactions.
        session(5, |s| {
            let mut l = vec![
                s.prompt("10:00"),
                answer(s, "10:01", "m6", 0, 150_000, 10),
                s.prompt("12:10"),
                answer(s, "12:11", "m7", 150_000, 200, 10),
            ];
            l.extend(compact(s).into_iter().take(4));
            l
        }),
    ];
    let found = sessions_of(all.clone(), 25, "2026-09-29T00:00:00Z");
    let rules: Vec<(&str, Severity)> = found
        .iter()
        .map(|f| (f.rule.as_str(), f.severity))
        .collect();
    assert_eq!(
        rules,
        [
            ("SES-01", Severity::Warning),
            ("SES-02", Severity::Warning),
            ("SES-03", Severity::Info),
            ("SES-04", Severity::Info),
        ]
    );
    for f in &found {
        let s = f.session.as_ref().unwrap();
        assert_eq!(
            (s.day.as_str(), f.category),
            ("2026-09-28", Category::Sessions)
        );
        assert!(!s.id.is_empty() && f.file.is_none());
    }
    assert_eq!(found[1].detail.as_deref(), Some("5"));
    assert_eq!(found[2].detail.as_deref(), Some("150000"));
    // A higher limit leaves the next rule its turn; an old session is no news.
    let higher = sessions_of(all.clone(), 100_000, "2026-09-29T00:00:00Z");
    assert!(higher.iter().all(|f| f.rule != "SES-01"));
    assert_eq!(higher.iter().filter(|f| f.rule == "SES-02").count(), 2);
    assert!(sessions_of(all, 25, "2026-12-01T00:00:00Z").is_empty());
}

#[test]
fn at_most_ten_sessions_are_named() {
    let many = (1..=12)
        .map(|n| {
            session(n, |s| {
                vec![
                    s.prompt("10:00"),
                    answer(s, "10:01", &format!("m{n}"), 450_000, 100, 10),
                ]
            })
        })
        .collect();
    let found = sessions_of(many, 25, "2026-09-29T00:00:00Z");
    assert_eq!(found.len(), 10);
    assert_eq!(score(&found), 100, "notes cost nothing");
}
