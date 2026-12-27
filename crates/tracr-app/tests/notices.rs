//! When tracr keeps quiet (T-0063).

use tempfile::TempDir;
use tracr_app::notices::{Muted, NoticePrefs, load, save};
use tracr_app::projects::{Project, ProjectConfig, keys_of, overview};
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";

fn hours(from: u8, to: u8) -> Vec<u8> {
    let p = NoticePrefs {
        quiet: true,
        quiet_from: from,
        quiet_to: to,
        ..NoticePrefs::default()
    };
    (0..24).filter(|h| p.quiet_at(*h)).collect()
}

#[test]
fn quiet_hours_can_span_midnight() {
    assert_eq!(hours(22, 2), [0, 1, 22, 23]);
    assert_eq!(hours(12, 14), [12, 13]);
    assert_eq!(hours(0, 1), [0]);
    assert_eq!(hours(9, 9).len(), 24, "the same hour twice is all day");
    assert!(
        (0..24).all(|h| !NoticePrefs::default().quiet_at(h)),
        "off by default"
    );
}

#[test]
fn a_session_goes_by_its_project_and_its_repository() {
    let mut c = ProjectConfig::default();
    c.repository_projects.insert("gh/a".into(), "p1".into());
    c.repository_projects
        .insert("gh/b".into(), "deleted".into());
    c.projects.push(Project {
        id: "p1".into(),
        name: "One".into(),
    });
    assert_eq!(
        keys_of(Some("gh/a"), Some("/x"), &c),
        ["project:p1", "repo:gh/a"]
    );
    assert_eq!(keys_of(Some("gh/b"), Some("/x"), &c), ["repo:gh/b"]);
    assert_eq!(keys_of(None, Some("/x"), &c), ["dir:/x"]);
    assert!(keys_of(None, None, &c).is_empty());
}

#[test]
fn a_muted_folder_mutes_its_sessions_only() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    write_lines(
        &root.join("-x").join(format!("{A}.jsonl")),
        &[a.prompt("09:00"), a.assistant("09:01", "msg_1", 10)],
    );
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let r = Reader::open(&data).unwrap();
    assert_eq!(load(&data), NoticePrefs::default());
    assert!(!r.muted(A, &load(&data)).unwrap());

    // The key is the one the projects page shows.
    let list = r.sessions("2026-09-28", "2026-09-28").unwrap();
    let e = &overview(&list, &ProjectConfig::default()).entries[0];
    let mut p = NoticePrefs::default();
    p.muted.push(Muted {
        key: e.key.clone(),
        label: e.label.clone(),
    });
    save(&data, &p).unwrap();
    assert_eq!(load(&data), p);
    assert!(r.muted(A, &p).unwrap());
    assert!(!r.muted("not-imported", &p).unwrap());
    p.muted[0].key.push_str("-other");
    assert!(!r.muted(A, &p).unwrap());
}
