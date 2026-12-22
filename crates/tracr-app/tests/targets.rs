//! Agent time and cost per target (T-0045): usage follows the binding valid
//! when the record starts, everything is in exactly one row, and operations on
//! human time move nothing (AT-10).

use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;
use tracr_app::bindings::{BindingOp, Subject};
use tracr_app::projects::ProjectOp;
use tracr_app::runtime::Collector;
use tracr_app::targets::{TargetEntry, TargetOverview};
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_core::evidence::IngestTrigger;
use tracr_core::time::UtcMillis;
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-4545-4111-8111-111111111111";
const B: &str = "bbbbbbbb-4545-4111-8111-111111111111";
const DAY: &str = "2026-09-28";
/// 10 fresh, 1000 cache read, 100 output with claude-opus-5-5. The 100 cache
/// writes state no tier and stay unpriced.
const TURN: i64 = 10 * 4000 + 1000 * 200 + 100 * 20000;

fn at(hhmm: &str) -> i64 {
    UtcMillis::parse_rfc3339(&tracr_testkit::collector::at(hhmm))
        .unwrap()
        .0
}

fn repo(base: &Path, name: &str) -> String {
    let dir = base.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("https://github.com/example/{name}.git");
    for args in [vec!["init", "-q"], vec!["remote", "add", "origin", &url]] {
        let out = Command::new("git").args(&args).current_dir(&dir).output();
        assert!(out.unwrap().status.success());
    }
    dir.to_string_lossy().into_owned()
}

struct Setup {
    _dir: TempDir,
    data: PathBuf,
    app: App,
}

/// Session A in `example/shop` with turns at 09:00, 09:30 and 10:00, session
/// B outside any repository with one at 09:30.
fn setup() -> Setup {
    let dir = TempDir::new().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let (data, root, code) = (base.join("data"), base.join("projects"), base.join("code"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&code).unwrap();
    let mut a = ClaudeSession::new(A);
    a.cwd = repo(&code, "shop");
    let mut lines = Vec::new();
    for (i, (ask, answer)) in [("09:00", "09:05"), ("09:30", "09:35"), ("10:00", "10:05")]
        .into_iter()
        .enumerate()
    {
        lines.push(a.prompt(ask));
        lines.push(a.assistant(answer, &format!("msg_a{i}"), 100));
    }
    write_lines(&root.join("-code-shop").join(format!("{A}.jsonl")), &lines);
    let mut b = ClaudeSession::new(B);
    b.cwd = base.join("elsewhere").to_string_lossy().into_owned();
    let lines = [b.prompt("09:30"), b.assistant("09:35", "msg_b", 100)];
    write_lines(&root.join("-elsewhere").join(format!("{B}.jsonl")), &lines);
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.add_root(RootKind::Repository, &code).unwrap();
    // The collector knows the repositories; afterwards the app writes alone.
    let mut c = Collector::begin(app, "test", true).unwrap();
    c.reconcile_all(IngestTrigger::Startup).unwrap();
    c.probe_git().unwrap();
    c.rebuild().unwrap();
    c.end("test done").unwrap();
    let app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    Setup {
        _dir: dir,
        data,
        app,
    }
}

impl Setup {
    fn view(&self) -> TargetOverview {
        let r = Reader::open(&self.data).unwrap();
        let v = r.target_overview(DAY, DAY).unwrap();
        // Whatever is bound: nothing is lost and nothing counts twice.
        let list = r.sessions(DAY, DAY).unwrap();
        let sum: i64 = v.entries.iter().filter_map(|e| e.cost.amount_nano).sum();
        assert_eq!(Some(sum), list.cost.amount_nano);
        let unpriced: i64 = v.entries.iter().map(|e| e.cost.unpriced_tokens).sum();
        assert_eq!(unpriced, list.cost.unpriced_tokens);
        let agent: i64 = v.entries.iter().map(|e| e.agent_ms).sum();
        let all = list.sessions.iter().flat_map(|s| &s.actors);
        assert_eq!(agent, all.map(|a| a.execution_ms).sum::<i64>());
        v
    }

    fn bind(&mut self, subject: Subject, target: &str, from: &str) -> String {
        self.app
            .binding_op(&BindingOp::Bind {
                subject,
                target: target.into(),
                valid_from: Some(at(from)),
            })
            .unwrap()
    }

    fn shop(&self) -> String {
        let list = Reader::open(&self.data)
            .unwrap()
            .sessions(DAY, DAY)
            .unwrap();
        let a = list.sessions.iter().find(|s| s.native_session_id == A);
        a.unwrap().repository.clone().expect("repository")
    }
}

fn row<'a>(v: &'a TargetOverview, key: &str) -> &'a TargetEntry {
    let keys: Vec<&str> = v.entries.iter().map(|e| e.key.as_str()).collect();
    v.entries
        .iter()
        .find(|e| e.key == key)
        .unwrap_or_else(|| panic!("{key} in {keys:?}"))
}

#[test]
fn usage_follows_the_binding_valid_when_it_starts() {
    let mut s = setup();
    let shop = s.shop();
    let v = s.view();
    // Without a binding the repository stands in; outside one nothing does.
    let r = row(&v, &format!("repository:{shop}"));
    assert_eq!((r.kind, r.label.as_str()), ("repository", "example/shop"));
    assert_eq!(r.cost.amount_nano, Some(3 * TURN));
    assert!(r.sessions[0].whole);
    assert_eq!(row(&v, "unattributed").cost.amount_nano, Some(TURN));
    assert_eq!(v.entries.last().unwrap().kind, "unattributed");

    // From 09:20 on the session is for an issue: the first turn stays.
    let issue = s.bind(Subject::Session(A.into()), "other:SHOP-1", "09:20");
    let v = s.view();
    let bound = row(&v, "other:SHOP-1");
    assert_eq!((bound.kind, bound.label.as_str()), ("label", "SHOP-1"));
    assert_eq!(bound.cost.amount_nano, Some(2 * TURN));
    assert!(!bound.sessions[0].whole);
    let rest = row(&v, &format!("repository:{shop}"));
    assert_eq!(rest.cost.amount_nano, Some(TURN));

    // From 09:50 on the repository says something else: for neither.
    s.bind(
        Subject::Repository(shop.clone()),
        "category:support",
        "09:50",
    );
    let v = s.view();
    assert_eq!(row(&v, "other:SHOP-1").cost.amount_nano, Some(TURN));
    assert_eq!(row(&v, "conflicting").cost.amount_nano, Some(TURN));
    assert!(v.entries.iter().all(|e| e.key != "category:support"));

    // Ending the session's binding there resolves it.
    let end = BindingOp::End {
        id: issue,
        at: Some(at("09:50")),
    };
    s.app.binding_op(&end).unwrap();
    let v = s.view();
    assert_eq!(row(&v, "category:support").cost.amount_nano, Some(TURN));
    assert!(v.entries.iter().all(|e| e.key != "conflicting"));
}

#[test]
fn a_project_is_one_row_whether_mapped_or_bound() {
    let mut s = setup();
    let shop = s.shop();
    let create = ProjectOp::Create {
        name: "Relaunch".into(),
    };
    let id = s.app.project_op(&create).unwrap();
    let map = ProjectOp::Map {
        repository: shop,
        project: Some(id.clone()),
    };
    s.app.project_op(&map).unwrap();
    let key = format!("project:{id}");
    s.bind(Subject::Session(B.into()), &key, "09:00");
    let v = s.view();
    assert_eq!(v.entries.len(), 1);
    let p = row(&v, &key);
    assert_eq!((p.kind, p.label.as_str()), ("project", "Relaunch"));
    assert_eq!(p.cost.amount_nano, Some(4 * TURN));
    assert_eq!(p.sessions.len(), 2);
    // Both ran at 09:30: the clock counts that once, the sum twice.
    assert!(p.elapsed_ms < p.agent_ms, "{} {}", p.elapsed_ms, p.agent_ms);

    // The project is deleted: what was bound to it stays there, without a name.
    s.app.project_op(&ProjectOp::Delete { id }).unwrap();
    let v = s.view();
    let gone = row(&v, &key);
    assert_eq!((gone.kind, gone.label.as_str()), ("project", ""));
    assert_eq!(gone.cost.amount_nano, Some(TURN));
}
