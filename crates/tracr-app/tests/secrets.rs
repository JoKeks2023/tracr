//! Keys in the user's own transcripts (T-0070). Every key here is put
//! together at run time: the repository holds nothing that looks like one.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::secrets::{Rule, SecretScan, Watch};
use tracr_app::{App, Reader, RootKind, SystemClock, UtcMillis};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::codex::{CodexThread, Origin, SECRET};
use tracr_testkit::collector::at;
use tracr_testkit::{append_raw, write_lines};

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const B: &str = "bbbbbbbb-2222-4222-8222-222222222222";
const C: &str = "cccccccc-3333-4333-8333-333333333333";
const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const CAPITALS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// `n` characters that look random and are the same for the same seed.
fn noise(alphabet: &str, n: usize, seed: u64) -> String {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            char::from(alphabet.as_bytes()[(x >> 33) as usize % alphabet.len()])
        })
        .collect()
}

fn key(prefix: &str, n: usize, seed: u64) -> String {
    format!("{prefix}{}", noise(LETTERS, n, seed))
}

fn pem(kind: &str, seed: u64) -> String {
    let lines: Vec<String> = (0..12).map(|i| noise(LETTERS, 64, seed + i)).collect();
    format!(
        "-----BEGIN {kind}-----\n{}\n-----END {kind}-----",
        lines.join("\n")
    )
}

/// One invented key per known form.
fn samples() -> Vec<(Rule, String)> {
    let marker = ["T3Blbk", "FJ"].concat();
    let openai = |prefix: &str, n| format!("{}{marker}{}", key(prefix, n, 3), noise(LETTERS, n, 4));
    let numbers = noise("0123456789", 12, 5);
    vec![
        (Rule::Anthropic, key("sk-ant-api03-", 95, 1)),
        (Rule::Anthropic, key("sk-ant-oat01-", 95, 2)),
        (Rule::Openai, openai("sk-", 20)),
        (Rule::Openai, openai("sk-proj-", 74)),
        (Rule::Github, key("ghp_", 36, 6)),
        (Rule::Github, key("gho_", 36, 7)),
        (Rule::Github, key("ghs_", 36, 8)),
        (
            Rule::Github,
            format!("{}_{}", key("github_pat_", 22, 9), noise(LETTERS, 59, 10)),
        ),
        (Rule::Gitlab, key("glpat-", 20, 11)),
        (Rule::Aws, format!("AKIA{}", noise(CAPITALS, 16, 12))),
        (Rule::Google, key("AIza", 35, 13)),
        (
            Rule::Slack,
            key(&format!("xoxb-{numbers}-{numbers}-"), 24, 14),
        ),
        (Rule::Slack, key(&format!("xapp-1-A{numbers}-"), 40, 15)),
        (Rule::Stripe, key(&["sk", "live", ""].join("_"), 24, 16)),
        (Rule::Stripe, key(&["rk", "live", ""].join("_"), 99, 17)),
        (Rule::Npm, key("npm_", 36, 18)),
        (Rule::PrivateKey, pem("RSA PRIVATE KEY", 20)),
        (Rule::PrivateKey, pem("OPENSSH PRIVATE KEY", 40)),
        (Rule::PrivateKey, pem("PGP PRIVATE KEY BLOCK", 60)),
    ]
}

fn says(line: String, text: &str) -> String {
    let mut v: Value = serde_json::from_str(&line).unwrap();
    v["message"]["content"] = json!(text);
    v.to_string()
}

/// A thread with one turn whose tool output, at 10:02, holds the key.
fn thread_with(thread: &mut CodexThread, secret: &str) -> Vec<String> {
    let mut lines = vec![thread.meta("10:00")];
    let turn = format!("turn_{}", thread.thread_id);
    lines.extend(thread.human_turn("10:00", "10:02", &turn, &turn, 100, 10));
    for line in &mut lines {
        if line.contains("custom_tool_call_output") {
            *line = line.replace(SECRET, secret);
        }
    }
    lines
}

struct Env {
    _dir: TempDir,
    data: PathBuf,
    root: PathBuf,
}

impl Env {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        Self {
            data: dir.path().join("data"),
            root: dir.path().join("projects"),
            _dir: dir,
        }
    }

    fn main_file(&self, session: &str) -> PathBuf {
        self.root
            .join("-Users-dev-project")
            .join(format!("{session}.jsonl"))
    }

    fn approve(&self, roots: &[&Path]) {
        let mut app = App::open_writer(&self.data, Box::new(SystemClock)).unwrap();
        for r in roots {
            app.add_root(RootKind::Provider, r).unwrap();
        }
        app.import(&mut |_, _| {}).unwrap();
        app.rebuild().unwrap();
    }

    fn scan(&self) -> SecretScan {
        Reader::open(&self.data).unwrap().secret_scan().unwrap()
    }

    /// Scans one session whose prompts say these texts.
    fn scan_texts(texts: &[String]) -> SecretScan {
        let env = Self::new();
        let mut a = ClaudeSession::new(A);
        let lines: Vec<String> = texts.iter().map(|t| says(a.prompt("09:00"), t)).collect();
        write_lines(&env.main_file(A), &lines);
        env.approve(&[&env.root]);
        env.scan()
    }
}

fn ms(hhmm: &str) -> Option<i64> {
    UtcMillis::parse_rfc3339(&at(hhmm)).map(|t| t.0)
}

/// Fails if any 6 characters of `secret` in a row are in `text`.
fn assert_absent(text: &str, secret: &str) {
    for part in secret.as_bytes().windows(6) {
        let part = std::str::from_utf8(part).unwrap();
        if "github_pat_".contains(part) {
            continue; // The rule is called that.
        }
        // No `assert!(…, "{part}")`: the habit of not printing one starts here.
        assert!(!text.contains(part), "a part of an invented key got out");
    }
}

#[test]
fn every_rule_finds_its_format_in_any_surrounding_and_nothing_gets_out() {
    for (rule, secret) in samples() {
        for text in [
            secret.clone(),
            format!("KEY={secret}"),
            format!("a\n{secret}\nb"),
            format!("\"{secret}\", and more"),
            // Text inside JSON inside JSON: `\\n` before the key.
            json!({ "output": format!("a\n{secret}\n") }).to_string(),
            format!("https://user:{secret}@host/"),
        ] {
            let scan = Env::scan_texts(&[text]);
            assert_eq!(scan.findings.len(), 1, "{rule:?}");
            let f = &scan.findings[0];
            assert_eq!((f.rule, f.records, f.subagent), (rule, 1, false));
            assert_eq!((scan.secrets, scan.files, scan.unreadable), (1, 1, 0));
            assert_absent(&serde_json::to_string(&scan).unwrap(), &secret);
            assert_absent(&format!("{scan:?}"), &secret);
        }
    }
}

#[test]
fn an_escaped_equals_sign_does_not_hide_a_key() {
    let env = Env::new();
    let secret = key("ghp_", 36, 6);
    let line = says(ClaudeSession::new(A).prompt("09:00"), "KEY@@")
        .replace("@@", &format!("\\u003d{secret}"));
    write_lines(&env.main_file(A), &[line]);
    env.approve(&[&env.root]);
    assert_eq!(env.scan().findings.len(), 1);
}

#[test]
fn examples_placeholders_and_longer_words_are_not_findings() {
    let github = key("ghp_", 36, 6);
    let aws = format!("AKIA{}", noise(CAPITALS, 16, 12));
    let google = key("AIza", 35, 13);
    let begin = ["-----BEGIN ", "PRIVATE KEY-----"].concat();
    let texts = [
        // Documented and made up.
        format!("AKIA{}EXAMPLE", noise(CAPITALS, 9, 1)),
        format!("ghp_{}", "x".repeat(36)),
        format!("ghp_{}", "abc123".repeat(6)),
        format!("sk-ant-api03-{}", "A1".repeat(48)),
        format!("sk-ant-api03-your-key-{}", noise(LETTERS, 80, 2)),
        format!("glpat-{}", "put-the-own-token-in-here"),
        format!("glpat-{}", "this-is-where-the-token-goes"),
        format!("xoxb-{}", "not-a-number-but-long-enough-for-one"),
        format!("npm_{}…", noise(LETTERS, 12, 3)),
        // The right prefix inside or at the start of a longer word.
        format!("a{github}"),
        format!("{github}Z"),
        format!("{github}_more"),
        format!("X{aws}"),
        format!("{aws}7"),
        format!("{google}0"),
        format!("ta{}", key("sk-", 90, 9)),
        // Prefixes of other things: no marker, a test key.
        key("sk-", 48, 10),
        key(&["sk", "test", ""].join("_"), 24, 11),
        "npm_config_registry and npm_package_version".to_owned(),
        // The header alone, as in code, and other kinds of data.
        format!("if text.contains(\"{begin}\") {{ return; }}"),
        format!("{begin}\n...\n{}", begin.replace("BEGIN", "END")),
        format!("{begin}\n{}", "x".repeat(64)),
        pem("CERTIFICATE", 80),
        pem("PUBLIC KEY", 90),
    ];
    for text in texts {
        // The first five characters are enough to tell which one it was.
        let name: String = text.chars().take(5).collect();
        let scan = Env::scan_texts(&[text]);
        assert_eq!(scan.findings.len(), 0, "{name}");
        assert_eq!(scan.files, 1);
    }
}

/// The buffer is 1 MiB and a line can be larger: a key has to be found
/// wherever a border falls, once, and with the time of its record.
#[test]
fn a_key_across_a_buffer_border_is_found_once() {
    for (rule, secret) in [
        (Rule::Github, key("ghp_", 36, 6)),
        (Rule::PrivateKey, pem("PRIVATE KEY", 20)),
    ] {
        let env = Env::new();
        let file = env.main_file(A);
        let mut a = ClaudeSession::new(A);
        write_lines(&file, &[a.prompt("08:00")]);
        env.approve(&[&env.root]);
        let head = says(a.prompt("09:00"), "@@");
        let start = std::fs::metadata(&file).unwrap().len() as usize + head.find("@@").unwrap();
        let border = 1 << 20;
        // From "ends before the border and its overlap" to "starts after it".
        let room = 1024 + secret.len() + 64;
        for i in 0..40 {
            let position = border - 64 - secret.len() + i * (room + 128 + secret.len()) / 40;
            let fill = "word ".repeat(border / 5 + 1000);
            let text = format!(
                "{} {secret} {}",
                &fill[..position - start - 1],
                &fill[..700_000]
            );
            let before = std::fs::read(&file).unwrap();
            let line = says(head.clone(), &text);
            append_raw(&file, format!("{line}\n").as_bytes());
            let scan = env.scan();
            std::fs::write(&file, before).unwrap();
            assert_eq!(scan.findings.len(), 1, "{rule:?} at {position}");
            let f = &scan.findings[0];
            assert_eq!((f.rule, f.records, f.at), (rule, 1, ms("09:00")));
        }
    }
}

#[test]
fn counts_and_places_are_right() {
    let env = Env::new();
    let (one, two) = (key("ghp_", 36, 6), key("ghp_", 36, 7));
    let mut a = ClaudeSession::new(A);
    // Twice in one record is one record; the first record gives the time.
    let lines = [
        a.prompt("09:00"),
        says(a.prompt("09:05"), &format!("{one} and again {one}")),
        says(a.prompt("09:10"), &one),
        says(a.prompt("09:15"), &two),
    ];
    write_lines(&env.main_file(A), &lines);
    // Two subagents of the same session with the same key: one place.
    for (agent, time) in [("abc1", "09:07"), ("abc2", "09:06")] {
        let mut sub = ClaudeSession::new(A);
        sub.uuid_prefix = format!("{agent}0000");
        let mut v: Value = serde_json::from_str(&says(sub.prompt(time), &one)).unwrap();
        v["isSidechain"] = json!(true);
        v["agentId"] = json!(agent);
        let dir = env.main_file(A).with_extension("").join("subagents");
        write_lines(&dir.join(format!("agent-{agent}.jsonl")), &[v.to_string()]);
    }
    // Codex: a compressed thread, and a subagent's thread, which is a session of its own.
    let codex = env.root.join("codex");
    let mut b = CodexThread::new(B, Origin::Interactive);
    let mut text = thread_with(&mut b, &one).join("\n");
    // The last record is still being written: found, but it states no time yet.
    text.push_str(&format!("\n{{\"text\":\"{two}"));
    let level = ruzstd::encoding::CompressionLevel::Fastest;
    std::fs::create_dir_all(&codex).unwrap();
    std::fs::write(
        codex.join(b.file_name()).with_extension("jsonl.zst"),
        ruzstd::encoding::compress_to_vec(text.as_bytes(), level),
    )
    .unwrap();
    let mut c = CodexThread::new(C, Origin::Spawned { parent: B.into() });
    let lines = thread_with(&mut c, &one);
    write_lines(&codex.join(c.file_name()), &lines);
    env.approve(&[&env.root, &codex]);

    let scan = env.scan();
    assert_eq!((scan.secrets, scan.files), (2, 5));
    assert_eq!((scan.unreadable, scan.gone), (0, 0));
    let mut got: Vec<_> = scan
        .findings
        .iter()
        .map(|f| (f.provider, f.at, f.subagent, f.records))
        .collect();
    got.sort();
    let mut want = [
        ("claude_code", ms("09:05"), false, 2),
        ("claude_code", ms("09:15"), false, 1),
        ("claude_code", ms("09:06"), true, 2),
        ("codex", None, false, 1),
        ("codex", ms("10:02"), false, 1),
        ("codex", ms("10:02"), true, 1),
    ];
    want.sort();
    assert_eq!(got, want);
    let newest: Vec<_> = scan.findings.iter().map(|f| f.at).collect();
    assert!(newest.is_sorted_by(|a, b| a >= b));
    for f in &scan.findings {
        assert!(f.session_id.is_some());
        assert_eq!(f.label.as_deref(), Some("project"));
    }
    let mut sessions: Vec<_> = scan.findings.iter().map(|f| &f.session_id).collect();
    sessions.sort();
    sessions.dedup();
    // A Codex subagent is in the session of its parent.
    assert_eq!(sessions.len(), 2);
}

#[test]
fn a_removed_folder_is_not_read_and_a_broken_file_is_counted() {
    let env = Env::new();
    let other = env.root.with_file_name("other");
    let (one, two) = (key("ghp_", 36, 6), key("npm_", 36, 7));
    let mut a = ClaudeSession::new(A);
    write_lines(&env.main_file(A), &[says(a.prompt("09:00"), &one)]);
    let mut b = ClaudeSession::new(B);
    let second = other.join("-Users-dev-other").join(format!("{B}.jsonl"));
    write_lines(&second, &[says(b.prompt("09:00"), &two)]);
    env.approve(&[&env.root, &other]);
    assert_eq!(env.scan().secrets, 2);

    let mut app = App::open_writer(&env.data, Box::new(SystemClock)).unwrap();
    app.remove_root(RootKind::Provider, &other).unwrap();
    drop(app);
    let scan = env.scan();
    let rules: Vec<_> = scan.findings.iter().map(|f| f.rule).collect();
    assert_eq!(rules, [Rule::Github]);
    assert_eq!((scan.files, scan.gone, scan.unreadable), (1, 1, 0));

    // A compressed thread that is not one any more.
    let codex = env.root.join("codex");
    let mut c = CodexThread::new(C, Origin::Interactive);
    let plain = codex.join(c.file_name());
    write_lines(&plain, &[c.meta("11:00")]);
    let packed = plain.with_extension("jsonl.zst");
    let text = std::fs::read(&plain).unwrap();
    let level = ruzstd::encoding::CompressionLevel::Fastest;
    std::fs::write(&packed, ruzstd::encoding::compress_to_vec(&text[..], level)).unwrap();
    std::fs::remove_file(&plain).unwrap();
    env.approve(&[&codex]);
    std::fs::write(&packed, "not compressed").unwrap();
    let scan = env.scan();
    assert_eq!((scan.files, scan.gone, scan.unreadable), (1, 1, 1));
    assert_eq!(scan.findings.len(), 1);
}

#[test]
fn a_new_key_is_told_once_and_history_is_not() {
    let env = Env::new();
    let github = |seed| key("ghp_", 36, seed);
    let mut a = ClaudeSession::new(A);
    let file = env.main_file(A);
    write_lines(&file, &[says(a.prompt("09:00"), &github(6))]);
    env.approve(&[&env.root]);
    let r = Reader::open(&env.data).unwrap();
    let mut watch = Watch::default();
    let now = UtcMillis::parse_rfc3339(&at("09:10")).unwrap().0;
    let look = |watch: &mut Watch| -> Vec<_> {
        let found = r.new_secrets(watch, now).unwrap();
        found.into_iter().map(|a| (a.rule, a.session)).collect()
    };
    let told = |rule| vec![(rule, Some(A.to_owned()))];
    assert!(look(&mut watch).is_empty(), "already there");

    let line = says(a.prompt("09:20"), &github(7));
    let (start, rest) = line.split_at(line.len() - 20);
    append_raw(&file, start.as_bytes());
    assert!(look(&mut watch).is_empty(), "half-written");
    append_raw(&file, format!("{rest}\n").as_bytes());
    assert_eq!(look(&mut watch), told(Rule::Github));
    assert!(look(&mut watch).is_empty());

    // The same key again, and an old record that a resume copied.
    let again = says(a.prompt("09:21"), &github(7));
    let copied = says(a.prompt("09:01"), &github(8));
    append_raw(&file, format!("{again}\n{copied}\n").as_bytes());
    assert!(look(&mut watch).is_empty());

    // A folder that is not approved any more is not read.
    let mut app = App::open_writer(&env.data, Box::new(SystemClock)).unwrap();
    app.remove_root(RootKind::Provider, &env.root).unwrap();
    drop(app);
    let npm = says(a.prompt("09:30"), &key("npm_", 36, 9));
    append_raw(&file, format!("{npm}\n").as_bytes());
    assert!(look(&mut watch).is_empty());
    let mut app = App::open_writer(&env.data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &env.root).unwrap();
    drop(app);
    assert_eq!(look(&mut watch), told(Rule::Npm), "approved again");
}
