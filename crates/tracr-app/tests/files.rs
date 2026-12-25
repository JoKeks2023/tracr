//! What a session changed in files (T-0051): read on demand, never stored.

use std::path::Path;

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const DAY: &str = "2026-09-28";

fn result(s: &mut ClaudeSession, hhmm: &str, call: &str, r: Value) -> String {
    let mut v: Value = serde_json::from_str(&s.tool_result(hhmm, call)).unwrap();
    v["toolUseResult"] = r;
    v.to_string()
}

fn setup(data: &Path, root: &Path) -> String {
    let mut a = ClaudeSession::new(A);
    let created = result(
        &mut a,
        "09:02",
        "toolu_1",
        json!({"type": "create", "filePath": "/Users/dev/project/src/new.rs", "content": "ZEBRA one\ntwo\n", "structuredPatch": [], "userModified": false}),
    );
    let edited = result(
        &mut a,
        "09:03",
        "toolu_2",
        json!({"filePath": "/Users/dev/project/src/new.rs", "oldString": "two", "newString": "three\nfour", "userModified": true,
               "structuredPatch": [{"oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 3, "lines": [" ZEBRA one", "-two", "+three", "+four"]}]}),
    );
    let mut lines = vec![
        a.prompt("09:00"),
        a.assistant("09:01", "msg_1", 100),
        created.clone(),
        edited,
        created, // copied by a resume: the same call, once
    ];
    lines.push(result(
        &mut a,
        "09:04",
        "toolu_9",
        json!({"stdout": "structuredPatch"}),
    ));
    let project = root.join("-Users-dev-project");
    write_lines(&project.join(format!("{A}.jsonl")), &lines);

    let mut sub = ClaudeSession::new(A);
    sub.uuid_prefix = "bbbbbbbb".into();
    let big: String = (0..5_000).map(|i| format!("{i}\n")).collect();
    let lines: Vec<String> = [
        sub.prompt("09:05"),
        sub.assistant("09:05", "msg_2", 100),
        result(&mut sub, "09:06", "toolu_3", json!({"type": "create", "filePath": "/elsewhere/big.txt", "content": big, "structuredPatch": []})),
    ]
    .iter()
    .map(|l| {
        let mut v: Value = serde_json::from_str(l).unwrap();
        v["isSidechain"] = json!(true);
        v["agentId"] = json!("abc123");
        v.to_string()
    })
    .collect();
    write_lines(
        &project.join(A).join("subagents/agent-abc123.jsonl"),
        &lines,
    );

    let mut app = App::open_writer(data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let day = Reader::open(data).unwrap().day_agents(DAY).unwrap();
    assert_eq!(day.sessions.len(), 1);
    day.sessions[0].session_id.clone()
}

#[test]
fn edits_are_listed_per_file_with_their_diff_and_agent() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let id = setup(&data, &root);
    let f = Reader::open(&data).unwrap().session_files(&id).unwrap();
    assert!(f.supported);
    assert_eq!((f.files.len(), f.unreadable), (2, 0));

    let big = &f.files[1];
    assert_eq!(
        big.label, "/elsewhere/big.txt",
        "outside the working folder: full path"
    );
    assert_eq!(big.added, 5_000, "counts are complete");
    assert_eq!(big.edits[0].omitted, 3_000, "what is left out is said");
    assert_eq!(big.edits[0].hunks[0].lines.len(), 2_000);
    assert_eq!(big.edits[0].agent.as_deref(), Some("abc123"));

    let new = &f.files[0];
    assert_eq!(new.label, "src/new.rs");
    assert!(new.created);
    assert_eq!((new.added, new.removed), (4, 1));
    let kinds: Vec<(&str, bool)> = new
        .edits
        .iter()
        .map(|e| (e.kind.as_str(), e.user_modified))
        .collect();
    assert_eq!(kinds, [("create", false), ("edit", true)]);
    assert_eq!(new.edits[0].hunks[0].lines, ["+ZEBRA one", "+two"]);
    assert_eq!(new.edits[1].hunks[0].lines[1], "-two");
    assert_eq!(new.edits[1].agent, None);
    assert_eq!(new.edits[1].call.as_deref(), Some("toolu_2"));
}

#[test]
fn nothing_is_stored_and_a_withdrawn_folder_is_not_read() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let id = setup(&data, &root);
    Reader::open(&data).unwrap().session_files(&id).unwrap();
    for f in std::fs::read_dir(&data).unwrap().flatten() {
        if f.path().is_file() {
            let bytes = std::fs::read(f.path()).unwrap();
            assert!(!bytes.windows(5).any(|w| w == b"ZEBRA"), "{:?}", f.path());
        }
    }
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.remove_root(RootKind::Provider, &root).unwrap();
    drop(app);
    let f = Reader::open(&data).unwrap().session_files(&id).unwrap();
    assert_eq!((f.files.len(), f.unreadable), (0, 2));
}

#[test]
fn only_files_of_the_session_can_be_opened() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let id = setup(&data, &root);
    let f = Reader::open(&data).unwrap().session_files(&id).unwrap();
    let e = tracr_app::files::changed_path(&f, "/etc/hosts").unwrap_err();
    assert_eq!(e.to_string(), "not a file of this session");
    let e = tracr_app::files::changed_path(&f, "/elsewhere/big.txt").unwrap_err();
    assert_eq!(e.to_string(), "the file is not there any more");
}

#[test]
fn files_written_after_the_session_are_marked_below_approved_folders_only() {
    use std::time::{Duration, UNIX_EPOCH};
    use tracr_app::files::{ChangedFile, FileEdit, SessionFiles, on_disk};

    let dir = TempDir::new().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let last = 1_790_000_000_000_i64;
    let file = |path: &Path, written: Option<i64>| {
        if let Some(ms) = written {
            let f = std::fs::File::create(path).unwrap();
            f.set_modified(UNIX_EPOCH + Duration::from_millis(ms as u64))
                .unwrap();
        }
        let edit = |at| FileEdit {
            at: Some(at),
            agent: None,
            call: None,
            kind: "edit".into(),
            user_modified: false,
            added: 1,
            removed: 0,
            hunks: Vec::new(),
            omitted: 0,
        };
        ChangedFile {
            path: path.display().to_string(),
            label: String::new(),
            created: false,
            added: 1,
            removed: 0,
            edits: vec![edit(last - 60_000), edit(last)],
        }
    };
    let same = file(&repo.join("same"), Some(last + 1_000));
    let later = file(&repo.join("later"), Some(last + 60_000));
    let gone = file(&repo.join("gone"), None);
    let outside = file(&dir.path().join("outside"), Some(last + 60_000));
    let climbing = file(&repo.join("../outside"), None);
    let expected = [
        (later.path.clone(), "changed".to_owned()),
        (gone.path.clone(), "gone".to_owned()),
    ];
    let files = SessionFiles {
        session_id: A.into(),
        timezone: "UTC".into(),
        supported: true,
        files: vec![same, later, gone, outside, climbing],
        unreadable: 0,
    };
    let d = on_disk(&files, &[repo]);
    assert_eq!(d.states, expected.into_iter().collect());
    assert_eq!(d.unchecked, 2);
    let none = on_disk(&files, &[]);
    assert_eq!((none.states.len(), none.unchecked), (0, 5));
}
