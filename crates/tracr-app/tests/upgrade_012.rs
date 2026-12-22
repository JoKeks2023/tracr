//! Upgrade of a ledger written by the released 0.12.0 (T-0042).
//!
//! `fixtures/ledger-0.12.0` holds the data directory and the figures of the
//! 0.12.0 code for five invented days: Claude and Codex sessions in parallel,
//! a subagent, a fork, child threads, every kind of correction, manual entries,
//! a running timer, projects, coverage gaps, a lost range, a key conflict, a
//! session over midnight and one over the end of summer time, and four
//! reviewed days (one with an accepted r2, one with an open difference, one
//! with a dismissed one). How it was made: `fixtures/ledger-0.12.0/README.md`.
//!
//! If a rule or an estimate changes on purpose, figures here change with it:
//! name the reason, and leave the ledger file as it is.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::Connection;
use serde_json::Value;
use tempfile::TempDir;
use tracr_app::correct::CorrectionRequest;
use tracr_app::{App, Reader};
use tracr_core::time::UtcMillis;
use tracr_platform::ManualClock;
use tracr_store::connection::LEDGER_FILE;
use tracr_store::derived::{self, DERIVED_FILE};
use tracr_store::migrate::LEDGER_MIGRATIONS;

const LEDGER: &[u8] = include_bytes!("fixtures/ledger-0.12.0/ledger.sqlite.zst");
const DERIVED: &[u8] = include_bytes!("fixtures/ledger-0.12.0/derived.sqlite.zst");
const FIGURES: &[u8] = include_bytes!("fixtures/ledger-0.12.0/figures.json.zst");

fn unpack(zst: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    ruzstd::decoding::StreamingDecoder::new(zst)
        .unwrap()
        .read_to_end(&mut out)
        .unwrap();
    out
}

/// A data directory as 0.12.0 left it, and an untouched copy of its ledger.
struct Old {
    dir: TempDir,
    figures: Value,
}

impl Old {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir(dir.path().join("data")).unwrap();
        let ledger = unpack(LEDGER);
        std::fs::write(dir.path().join("before.sqlite"), &ledger).unwrap();
        std::fs::write(dir.path().join("data").join(LEDGER_FILE), &ledger).unwrap();
        std::fs::write(dir.path().join("data").join(DERIVED_FILE), unpack(DERIVED)).unwrap();
        let figures = serde_json::from_slice(&unpack(FIGURES)).unwrap();
        Self { dir, figures }
    }

    fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }

    fn before(&self) -> PathBuf {
        self.dir.path().join("before.sqlite")
    }

    /// Opens the ledger at the time of 0.12.0's last derivation, so a running
    /// timer and the coverage end where they did there.
    fn open(&self) -> App {
        let as_of = self.figures["days"]["derived_as_of"].as_i64().unwrap();
        let clock = Arc::new(ManualClock::new(UtcMillis(as_of)));
        App::open_writer(&self.data(), Box::new(clock)).unwrap()
    }

    fn backups(&self) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(self.data().join("backups")) else {
            return Vec::new();
        };
        entries.map(|e| e.unwrap().path()).collect()
    }
}

fn version(db: &Path) -> i64 {
    let conn = Connection::open(db).unwrap();
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap()
}

/// `(table, rows of old that new lacks, rows of new that old lacks)`, for the
/// columns old knows. A changed row counts on both sides.
fn row_changes(old: &Path, new: &Path) -> Vec<(String, i64, i64)> {
    let conn = Connection::open_in_memory().unwrap();
    for (path, name) in [(old, "old"), (new, "new")] {
        conn.execute(
            &format!("ATTACH ?1 AS {name}"),
            [path.to_string_lossy().as_ref()],
        )
        .unwrap();
    }
    let list = |sql: &str| -> Vec<String> {
        let mut stmt = conn.prepare(sql).unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    };
    let tables = list("SELECT name FROM old.sqlite_master WHERE type = 'table' ORDER BY 1");
    assert!(tables.iter().any(|t| t == "worklog_revision"));
    let mut out = Vec::new();
    for t in tables {
        let cols = list(&format!(
            "SELECT '\"' || name || '\"' FROM pragma_table_info('{t}', 'old')"
        ))
        .join(", ");
        let missing = |a: &str, b: &str| -> i64 {
            let sql = format!(
                "SELECT count(*) FROM (SELECT {cols} FROM {a}.{t} EXCEPT SELECT {cols} FROM {b}.{t})"
            );
            conn.query_row(&sql, [], |r| r.get(0)).unwrap()
        };
        let (gone, added) = (missing("old", "new"), missing("new", "old"));
        out.push((t, gone, added));
    }
    out
}

fn assert_same_rows(old: &Path, new: &Path) {
    for (table, gone, added) in row_changes(old, new) {
        assert_eq!(gone, 0, "{table}: rows of 0.12.0 changed or lost");
        // A newer price catalog is recorded on first use.
        if table != "pricing_catalog" {
            assert_eq!(added, 0, "{table}: rows added by the upgrade");
        }
    }
}

/// What a user saw, in the shape of `figures.json`.
fn figures(data: &Path) -> Value {
    let r = Reader::open(data).unwrap();
    let days = r.days().unwrap();
    let (from, to) = (days.days.last().unwrap(), days.days.first().unwrap());
    let views: serde_json::Map<String, Value> = days
        .days
        .iter()
        .map(|d| {
            let view = r.day_agents(d).unwrap();
            (d.clone(), serde_json::to_value(view).unwrap())
        })
        .collect();
    serde_json::json!({
        "days": days,
        "day_views": views,
        "sessions": r.sessions(from, to).unwrap(),
        "analytics": r.analytics(from, to).unwrap(),
        "project_overview": r.project_overview(from, to).unwrap(),
        "project_config": r.project_config().unwrap(),
        "targets": r.targets().unwrap(),
        "running_timer": r.running_timer().unwrap(),
        "timesheet_csv": tracr_app::export::timesheet_csv(&r, from, to).unwrap(),
        "agent_sessions_csv": tracr_app::export::agent_sessions_csv(&r, from, to).unwrap(),
    })
}

/// Paths at which `new` differs from a value 0.12.0 had. Fields it did not
/// have are collected in `added`: there is no old figure to compare.
fn differences(
    path: &str,
    old: &Value,
    new: &Value,
    out: &mut Vec<String>,
    added: &mut BTreeSet<String>,
) {
    match (old, new) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                let p = format!("{path}.{k}");
                match y.get(k) {
                    Some(w) => differences(&p, v, w, out, added),
                    None => out.push(format!("{p}: {v} is gone")),
                }
            }
            added.extend(y.keys().filter(|k| !x.contains_key(*k)).cloned());
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (v, w)) in x.iter().zip(y).enumerate() {
                differences(&format!("{path}[{i}]"), v, w, out, added);
            }
        }
        _ if old == new => {}
        _ => out.push(format!("{path}: {old} -> {new}")),
    }
}

/// Fields that hold or contain an estimate; they follow the price catalog.
fn drop_costs(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.retain(|k, _| k != "cost" && k != "pricing");
            o.values_mut().for_each(drop_costs);
        }
        Value::Array(a) => a.iter_mut().for_each(drop_costs),
        _ => {}
    }
}

/// The figures of 0.12.0 and of this build, ready to compare.
fn comparable(old: &Old) -> (Value, Value) {
    let (mut want, mut got) = (old.figures.clone(), figures(&old.data()));
    let w = want.as_object_mut().unwrap();
    // The text report is worded anew; `stats` states the schema version.
    w.remove("day_texts").unwrap();
    w.remove("stats").unwrap();
    let revision = |v: &Value| v["day_views"]["2026-10-22"]["cost"]["pricing"]["revision"].clone();
    assert!(revision(&want).is_string());
    if revision(&want) != revision(&got) {
        // Prices changed since 0.12.0: estimates differ for that reason.
        for v in [&mut want, &mut got] {
            for k in ["analytics", "agent_sessions_csv"] {
                v.as_object_mut().unwrap().remove(k);
            }
            drop_costs(v);
        }
    }
    (want, got)
}

#[test]
fn the_ledger_of_0_12_0_is_backed_up_migrated_once_and_keeps_every_row() {
    let old = Old::new();
    let latest = LEDGER_MIGRATIONS.last().unwrap().version;
    assert_eq!(version(&old.before()), 3);

    drop(old.open());
    assert_eq!(version(&old.data().join(LEDGER_FILE)), latest);
    assert_same_rows(&old.before(), &old.data().join(LEDGER_FILE));

    // The backup is the ledger as it was, at the schema 0.12.0 reads.
    let backups = old.backups();
    assert_eq!(backups.len(), 1, "{backups:?}");
    assert_eq!(version(&backups[0]), 3);
    for (table, gone, added) in row_changes(&old.before(), &backups[0]) {
        assert_eq!((gone, added), (0, 0), "backup of {table}");
    }

    drop(old.open());
    assert_eq!(old.backups(), backups, "the migration runs once");
}

#[test]
fn every_figure_of_0_12_0_is_the_same_after_the_upgrade() {
    let old = Old::new();
    // The store of 0.12.0 has an older schema: readers refuse it, the first
    // update builds it anew.
    assert!(derived::open_read_only(&old.data()).is_err());
    let mut app = old.open();
    app.update_derived().unwrap();
    drop(app);

    let (want, got) = comparable(&old);
    let (mut diff, mut added) = (Vec::new(), BTreeSet::new());
    differences("", &want, &got, &mut diff, &mut added);
    assert!(diff.is_empty(), "{}", diff.join("\n"));
    for field in ["elapsed_ms", "compactions", "suggestions", "bound_to"] {
        assert!(added.contains(field), "{field} is new since 0.12.0");
    }

    // The same in plain numbers, so the comparison cannot pass on nothing.
    let min = |v: &Value| v.as_i64().unwrap() / 60_000;
    let state = |day: &str| {
        let v = &got["day_views"][day];
        (
            min(&v["human"]["counted_ms"]),
            min(&v["human"]["unknown_ms"]),
            v["review"]["rev"].as_i64(),
            v["discrepancy"].is_object(),
        )
    };
    assert_eq!(state("2026-10-22"), (81, 73, Some(1), false));
    assert_eq!(state("2026-10-23"), (32, 66, Some(2), false));
    assert_eq!(state("2026-10-24"), (27, 27, Some(1), true));
    assert_eq!(state("2026-10-25"), (21, 0, Some(1), false));
    assert_eq!(state("2026-10-26"), (27, 3, None, false));
}

#[test]
fn an_upgraded_ledger_takes_new_records_and_an_update_equals_a_rebuild() {
    let old = Old::new();
    let mut app = old.open();
    app.update_derived().unwrap();
    let atoms = old.figures["day_views"]["2026-10-26"]["human"]["atoms"].as_array();
    let inferred = |a: &&Value| a["status"] == "work" && a["manual_entry"].is_null();
    let range = atoms.unwrap().iter().find(inferred).unwrap();
    let (start, end) = (range["start"].as_i64(), range["end"].as_i64());
    let id = app
        .correct(&CorrectionRequest {
            op: "mark_non_work".into(),
            start,
            end,
            target: None,
            revokes: None,
            ui_op: None,
            reason: None,
        })
        .unwrap();
    app.update_derived().unwrap();
    let updated = figures(&old.data());
    app.rebuild().unwrap();
    drop(app);
    assert_eq!(updated, figures(&old.data()));

    let day = &updated["day_views"]["2026-10-26"];
    assert_eq!(day["corrections"][0]["id"], id.as_str());
    let before = &old.figures["day_views"]["2026-10-26"];
    assert!(day["human"]["counted_ms"].as_i64() < before["human"]["counted_ms"].as_i64());
    for (table, gone, _) in row_changes(&old.before(), &old.data().join(LEDGER_FILE)) {
        // `sqlite_sequence` holds the highest row numbers, which grow.
        if table != "sqlite_sequence" {
            assert_eq!(gone, 0, "{table}");
        }
    }
}
