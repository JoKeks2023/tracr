//! Analytics over a range: cost, tokens and activity per day, model and
//! project, cache health, cold requests, what-if.

use std::path::Path;

use tempfile::TempDir;
use tracr_app::analytics::{Activity, TokenKinds};
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::codex::{CodexThread, Origin};
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const DAY: &str = "2026-09-28";

/// An assistant record whose usage is replaced: input, cache write (5 min tier), cache read, output.
fn usage(line: &str, input: u64, write: u64, read: u64, output: u64) -> String {
    let mut v: serde_json::Value = serde_json::from_str(line).unwrap();
    v["message"]["usage"] = serde_json::json!({
        "input_tokens": input,
        "cache_creation_input_tokens": write,
        "cache_read_input_tokens": read,
        "output_tokens": output,
        "service_tier": "standard",
        "cache_creation": {"ephemeral_5m_input_tokens": write, "ephemeral_1h_input_tokens": 0}
    });
    v.to_string()
}

fn import(dir: &TempDir, lines: Vec<String>) -> std::path::PathBuf {
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    write_lines(
        &Path::new(&root)
            .join("-Users-dev-project")
            .join(format!("{A}.jsonl")),
        &lines,
    );
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    data
}

#[test]
fn cost_per_day_and_model_and_the_cache_numbers_add_up() {
    let dir = TempDir::new().unwrap();
    let mut a = ClaudeSession::new(A);
    let lines = vec![
        a.prompt("09:00"),
        usage(&a.assistant("09:01", "m1", 100), 10, 100, 1000, 100),
        usage(&a.assistant("09:02", "m2", 100), 10, 100, 1000, 100),
    ];
    let data = import(&dir, lines);
    let an = Reader::open(&data)
        .unwrap()
        .analytics("2026-09-27", "2026-09-29")
        .unwrap();
    assert_eq!(
        an.days.len(),
        3,
        "every day of the range is there, even without usage"
    );
    let d = an.days.iter().find(|d| d.day == DAY).unwrap();
    assert_eq!(d.models.len(), 1);
    assert_eq!(d.models[0].model, "claude-opus-5-5");
    assert_eq!(d.models[0].records, 2);
    assert!(d.models[0].amount_nano.is_some());
    assert!(
        an.days
            .iter()
            .filter(|d| d.day != DAY)
            .all(|d| d.models.is_empty())
    );
    assert_eq!(an.models[0].tokens, 2 * (10 + 100 + 1000 + 100));
    // 2000 read of 2220 input tokens.
    assert_eq!(an.cache.read_tokens, 2000);
    assert_eq!(an.cache.write_5m_tokens, 200);
    let hit = an.cache.hit_ratio.unwrap();
    assert!((hit - 2000.0 / 2220.0).abs() < 1e-9, "{hit}");
    assert!(
        an.cache.saved_nano > 0,
        "reading from the cache is cheaper than reading fresh"
    );
    assert_eq!(an.cache.cold_requests, 0);
    // The what-if reprices Opus on Sonnet 5.5: cheaper per the catalog.
    let w = an.what_if.unwrap();
    assert_eq!(w.to_model, "claude-sonnet-5-5");
    assert!(w.saving_nano > 0 && w.repriced_nano < w.current_nano);
}

#[test]
fn a_request_that_rewrites_the_context_after_the_cache_expired_is_cold() {
    let dir = TempDir::new().unwrap();
    let mut a = ClaudeSession::new(A);
    let lines = vec![
        a.prompt("09:00"),
        usage(&a.assistant("09:01", "m1", 100), 10, 100, 9000, 100),
        a.prompt("09:20"),
        // 19 minutes later: the whole context is written again, nothing is read.
        usage(&a.assistant("09:21", "m2", 100), 10, 9000, 0, 100),
    ];
    let data = import(&dir, lines);
    let an = Reader::open(&data).unwrap().analytics(DAY, DAY).unwrap();
    assert_eq!(an.cache.cold_requests, 1);
    assert_eq!(an.cache.cold_tokens, 9000);
    assert!(an.cache.cold_extra_nano > 0);
}

#[test]
fn a_reversed_or_malformed_range_is_refused() {
    let dir = TempDir::new().unwrap();
    let mut a = ClaudeSession::new(A);
    let data = import(&dir, vec![a.prompt("09:00")]);
    let r = Reader::open(&data).unwrap();
    assert!(r.analytics(DAY, "2026-09-01").is_err());
    assert!(r.analytics("nope", DAY).is_err());
}

#[test]
fn the_cost_alert_measures_read_the_figures_of_the_day_the_window_and_each_session() {
    use tracr_app::costwatch::CostAlertPrefs;
    use tracr_core::time::UtcMillis;
    let dir = TempDir::new().unwrap();
    let mut a = ClaudeSession::new(A);
    let lines = vec![
        a.prompt("09:00"),
        usage(&a.assistant("09:01", "m1", 100), 10, 100, 1000, 100),
        usage(&a.assistant("09:25", "m2", 100), 10, 100, 1000, 100),
    ];
    let data = import(&dir, lines);
    let prefs = CostAlertPrefs {
        enabled: true,
        window_minutes: 10,
        ..CostAlertPrefs::default()
    };
    let at = |hhmm: &str| {
        UtcMillis::parse_rfc3339(&tracr_testkit::collector::at(hhmm))
            .unwrap()
            .0
    };
    let r = Reader::open(&data).unwrap();
    let m = r.cost_measures(at("09:30"), &prefs).unwrap();
    assert!(m.day > 0.0 && m.month >= m.day);
    assert!(
        m.window > 0.0 && m.window < m.day,
        "only the 09:25 request is inside the last 10 minutes"
    );
    assert_eq!(m.sessions.len(), 1);
    assert!((m.sessions[0].2 - m.day).abs() < 1e-9);
    assert_eq!(r.day_of(at("09:30")).unwrap(), DAY);
}

fn with_model(line: &str, model: &str) -> String {
    let mut v: serde_json::Value = serde_json::from_str(line).unwrap();
    v["message"]["model"] = serde_json::json!(model);
    v.to_string()
}

fn the_day_before(line: String) -> String {
    line.replace("2026-09-28T", "2026-09-27T")
}

/// Three folders over two days: one priced, one with a model without a price,
/// one of Codex (which states no cache writes).
fn three_projects(dir: &TempDir) -> Reader {
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let session = |id: &str, folder: &str| {
        let mut s = ClaudeSession::new(id);
        s.cwd = format!("/Users/dev/{folder}");
        s
    };
    let mut a = session(A, "alpha");
    let mut a2 = session("cccccccc-1111-4111-8111-111111111111", "alpha");
    let mut b = session("bbbbbbbb-1111-4111-8111-111111111111", "beta");
    let write = |s: &ClaudeSession, lines: &[String]| {
        write_lines(
            &root.join("-x").join(format!("{}.jsonl", s.session_id)),
            lines,
        );
    };
    let lines = [
        the_day_before(a.prompt("09:00")),
        the_day_before(usage(&a.assistant("09:01", "m1", 1), 10, 100, 1000, 100)),
        a.prompt("09:00"),
        usage(&a.assistant("09:01", "m2", 1), 20, 200, 2000, 200),
        // A model tracr knows no price of.
        with_model(
            &usage(&a.assistant("09:02", "m3", 1), 1, 2, 3, 4),
            "claude-unheard-of-1",
        ),
    ];
    write(&a, &lines);
    let lines = [
        a2.prompt("10:00"),
        usage(&a2.assistant("10:01", "m4", 1), 30, 300, 3000, 300),
    ];
    write(&a2, &lines);
    let lines = [
        b.prompt("11:00"),
        with_model(
            &usage(&b.assistant("11:01", "m5", 1), 40, 400, 4000, 400),
            "claude-unheard-of-1",
        ),
    ];
    write(&b, &lines);
    let mut c = CodexThread::new("dddddddd-1111-4111-8111-111111111111", Origin::Interactive);
    let mut lines = vec![c.meta("12:00")];
    lines.extend(c.human_turn("12:01", "12:03", "t1", "r1", 500, 50));
    let codex = dir.path().join("sessions");
    write_lines(&codex.join(c.file_name()), &lines);

    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.add_root(RootKind::Provider, &codex).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    Reader::open(&data).unwrap()
}

const FROM: &str = "2026-09-26";

#[test]
fn tokens_sessions_and_requests_per_day_add_up_to_the_totals() {
    let dir = TempDir::new().unwrap();
    let an = three_projects(&dir).analytics(FROM, DAY).unwrap();
    assert_eq!(an.days.len(), 3);
    let kinds = |t: &TokenKinds| [t.input, t.output, t.cache_read, t.cache_write];
    for i in 0..4 {
        let of_days = an.days.iter().map(|d| kinds(&d.activity.tokens)[i]);
        let (sum, unknown) = of_days.fold((0, 0), |a, c| (a.0 + c.sum, a.1 + c.unknown_records));
        let all = kinds(&an.total.tokens)[i];
        assert_eq!((all.sum, all.unknown_records), (sum, unknown), "kind {i}");
        assert!(all.sum > 0);
    }
    let stated: i64 = kinds(&an.total.tokens).iter().map(|c| c.sum).sum();
    assert_eq!(stated, an.models.iter().map(|m| m.tokens).sum::<i64>());
    // Codex states no cache writes: not known, which is not the same as none.
    assert_eq!(an.total.tokens.cache_write.unknown_records, 1);
    assert_eq!(an.total.tokens.cache_write.sum, 100 + 200 + 2 + 300 + 400);

    let per_day =
        |f: fn(&Activity) -> i64| -> Vec<i64> { an.days.iter().map(|d| f(&d.activity)).collect() };
    assert_eq!(per_day(|a| a.requests), [0, 1, 5]);
    assert_eq!(per_day(|a| a.prompts), [0, 1, 4]);
    // The first session is active on both days: once in the total.
    assert_eq!(per_day(|a| a.sessions), [0, 1, 4]);
    let t = &an.total;
    assert_eq!((t.sessions, t.prompts, t.requests), (4, 5, 6));
}

#[test]
fn a_project_has_the_figures_of_the_projects_page_and_the_parts_add_up() {
    let dir = TempDir::new().unwrap();
    let r = three_projects(&dir);
    let all = r.analytics(FROM, DAY).unwrap();
    let page = r.project_overview(FROM, DAY).unwrap();
    assert_eq!(all.projects.len(), 3);
    assert_eq!(all.projects.len(), page.entries.len());

    let (mut nano, mut total) = (0, Activity::default());
    let (mut read, mut saved, mut cold) = (0, 0, 0);
    for p in &all.projects {
        let e = page.entries.iter().find(|e| e.key == p.key).unwrap();
        assert_eq!(
            (&p.label, p.kind, p.sessions, p.amount_nano),
            (&e.label, e.kind, e.sessions, e.cost.amount_nano)
        );
        assert_eq!(p.partial, e.cost.status() != Some("priced"));

        let one = r.project_analytics(FROM, DAY, Some(&p.key)).unwrap();
        assert_eq!(one.project.as_ref(), Some(&p.key));
        assert_eq!(one.projects.len(), 3, "the list stays, whatever is chosen");
        assert_eq!(one.total.sessions, p.sessions);
        assert_eq!(one.total.requests, p.requests);
        let of_models: Vec<i64> = one.models.iter().filter_map(|m| m.amount_nano).collect();
        assert_eq!(
            p.amount_nano,
            (!of_models.is_empty()).then(|| of_models.iter().sum())
        );
        nano += p.amount_nano.unwrap_or(0);
        total.sessions += one.total.sessions;
        total.prompts += one.total.prompts;
        total.requests += one.total.requests;
        total.tokens.input.sum += one.total.tokens.input.sum;
        read += one.cache.read_tokens;
        saved += one.cache.saved_nano;
        cold += one.cache.cold_requests;
    }
    assert_eq!(
        nano,
        all.models.iter().filter_map(|m| m.amount_nano).sum::<i64>()
    );
    assert_eq!(
        (total.sessions, total.prompts, total.requests),
        (all.total.sessions, all.total.prompts, all.total.requests)
    );
    assert_eq!(total.tokens.input.sum, all.total.tokens.input.sum);
    assert_eq!(
        (read, saved, cold),
        (
            all.cache.read_tokens,
            all.cache.saved_nano,
            all.cache.cold_requests
        )
    );

    let none = r.project_analytics(FROM, DAY, Some("dir:/gone")).unwrap();
    assert_eq!((none.total.sessions, none.models.len()), (0, 0));
    assert_eq!(none.days.len(), 3);
}

#[test]
fn a_model_without_a_price_is_unpriced_and_makes_a_sum_a_floor() {
    let dir = TempDir::new().unwrap();
    let an = three_projects(&dir).analytics(FROM, DAY).unwrap();
    let project = |label: &str| an.projects.iter().find(|p| p.label == label).unwrap();
    let beta = project("beta");
    assert_eq!((beta.requests, beta.amount_nano), (1, None));
    let alpha = project("alpha");
    assert!(alpha.amount_nano.unwrap() > 0 && alpha.partial);
    let m = an.models.iter().find(|m| m.model == "claude-unheard-of-1");
    let m = m.unwrap();
    assert_eq!((m.records, m.amount_nano, m.partial), (2, None, true));
    let last = an.days.last().unwrap();
    let of_day = last.models.iter().find(|x| x.model == m.model).unwrap();
    assert_eq!(of_day.amount_nano, None);
    // Nothing priced sorts after the smallest amount.
    assert_eq!(an.projects.last().unwrap().amount_nano, None);
}

#[test]
fn a_request_that_runs_past_the_end_is_in_neither_page() {
    let dir = TempDir::new().unwrap();
    let mut a = ClaudeSession::new(A);
    let lines = vec![
        a.prompt("23:50"),
        usage(&a.assistant("23:51", "m1", 1), 10, 100, 1000, 100),
        usage(&a.assistant("23:59", "m2", 1), 10, 100, 1000, 100),
        usage(&a.assistant("00:01", "m2", 1), 10, 100, 1000, 100)
            .replace("2026-09-28T", "2026-09-29T"),
    ];
    let data = import(&dir, lines);
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.set_timezone(Some("UTC")).unwrap();
    app.rebuild().unwrap();
    drop(app);
    let r = Reader::open(&data).unwrap();
    for (to, requests) in [(DAY, 1), ("2026-09-29", 2)] {
        let an = r.analytics(DAY, to).unwrap();
        let page = r.project_overview(DAY, to).unwrap();
        assert_eq!(an.total.requests, requests);
        assert_eq!(an.projects[0].amount_nano, page.entries[0].cost.amount_nano);
    }
}
