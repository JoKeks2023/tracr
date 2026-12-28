//! Models of subagents (T-0086): changed on request, with a copy first, and
//! taken back to what was there.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;
use tempfile::TempDir;
use tracr_app::{App, Reader, RootKind, SystemClock};

struct Setup {
    _dir: TempDir,
    data: PathBuf,
    home: PathBuf,
    settings: PathBuf,
}

fn setup(agents: &[(&str, &str)]) -> Setup {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let home = dir.path().join(".claude");
    fs::create_dir_all(home.join("agents")).unwrap();
    let home = home.canonicalize().unwrap();
    for (name, text) in agents {
        fs::write(home.join("agents").join(name), text).unwrap();
    }
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Config, &home).unwrap();
    Setup {
        settings: home.join("settings.json"),
        _dir: dir,
        data,
        home,
    }
}

impl Setup {
    fn reader(&self) -> Reader {
        Reader::open(&self.data).unwrap()
    }
    fn agent(&self, name: &str) -> String {
        self.home.join("agents").join(name).display().to_string()
    }
    fn set(&self, name: &str, to: Option<&str>) -> bool {
        let r = self.reader();
        r.set_agent_model(&self.agent(name), to, 7).is_ok()
    }
    /// Model, whether tracr set it, and what was there before.
    fn model(&self, i: usize) -> (Option<String>, bool, Option<String>) {
        let r = self.reader().agent_models(&self.settings).unwrap();
        let m = r.agents[i].model.clone();
        (m.model, m.ours, m.before)
    }
}

fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap()
}

const HEAD: &str = "---\r\nname: a\r\n# note\r\nmodel: claude-opus-5-5\r\ntools: Read\r\n---\r\nmodel: in the text\r\n";

#[test]
fn an_agent_gets_another_model_and_its_old_one_back() {
    let s = setup(&[("a.md", HEAD), ("b.md", "---\nname: b\n---\nBody")]);
    let some = |t: &str| Some(t.to_owned());
    assert_eq!(s.model(0), (some("claude-opus-5-5"), false, None));

    assert!(s.set("a.md", Some("sonnet")));
    assert!(s.set("a.md", Some("haiku")));
    let changed = HEAD.replace("claude-opus-5-5", "haiku");
    assert_eq!(read(s.agent("a.md")), changed, "one line, nothing else");
    assert_eq!(s.model(0), (some("haiku"), true, some("claude-opus-5-5")));
    assert!(s.data.join("backups/claude-agent.a.7.md").is_file());
    assert!(s.set("a.md", Some("claude-opus-5-5")));
    assert_eq!(read(s.agent("a.md")), HEAD);
    assert_eq!(s.model(0), (some("claude-opus-5-5"), false, None));

    assert!(s.set("b.md", Some("haiku")));
    assert_eq!(
        read(s.agent("b.md")),
        "---\nname: b\nmodel: haiku\n---\nBody"
    );
    assert_eq!(s.model(1), (some("haiku"), true, None));
    assert!(s.set("b.md", None));
    assert_eq!(read(s.agent("b.md")), "---\nname: b\n---\nBody");

    // Changed by hand since: it is yours again.
    assert!(s.set("b.md", Some("haiku")));
    fs::write(s.agent("b.md"), "---\nname: b\nmodel: opus\n---\n").unwrap();
    assert_eq!(s.model(1), (some("opus"), false, None));
}

#[test]
fn other_files_and_unknown_models_are_refused() {
    let folded = "---\nname: c\nmodel: >\n  opus\n---\n";
    let s = setup(&[("a.md", HEAD), ("c.md", folded), ("d.md", "no head")]);
    assert!(!s.set("a.md", Some("haiku\ntools: Bash")));
    assert!(!s.set("a.md", Some("gpt")));
    assert!(!s.set("../settings.md", Some("haiku")));
    let r = s.reader();
    let claude = s.home.join("CLAUDE.md");
    fs::write(&claude, HEAD).unwrap();
    assert!(
        r.set_agent_model(claude.to_str().unwrap(), None, 1)
            .is_err()
    );
    assert!(!s.set("c.md", Some("haiku")));
    assert!(!s.set("d.md", Some("haiku")));
    assert_eq!(read(s.agent("a.md")), HEAD);
    assert_eq!(read(s.agent("c.md")), folded);
    assert_eq!(read(s.agent("d.md")), "no head");
}

#[test]
fn the_default_is_one_line_in_the_settings() {
    let s = setup(&[]);
    let before = json!({"env": {"A": "1"}, "model": "opus"});
    fs::write(&s.settings, before.to_string()).unwrap();
    let r = s.reader();
    let set = |to| r.set_default_agent_model(&s.settings, to, 3);
    let now = || -> serde_json::Value { serde_json::from_str(&read(&s.settings)).unwrap() };
    set(Some("sonnet")).unwrap();
    assert_eq!(now()["env"]["CLAUDE_CODE_SUBAGENT_MODEL"], "sonnet");
    let state = r.agent_models(&s.settings).unwrap();
    assert!(state.default.ours && !state.forced);
    assert!(set(Some("inherit")).is_err() && set(Some("x y")).is_err());
    set(None).unwrap();
    assert_eq!(now(), before);
    assert!(!r.agent_models(&s.settings).unwrap().default.ours);
}
