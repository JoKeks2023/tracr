//! The backup written before a migration (T-0042).

use std::io::{Seek, SeekFrom, Write};

use tempfile::TempDir;
use tracr_store::connection::open_ledger;
use tracr_store::migrate::{LEDGER_MIGRATIONS, migrate, migrate_ledger};

/// `VACUUM INTO` writes straight to the final name. If it does not finish (the
/// process is killed, the disk is full), an incomplete file stays there and
/// looks like a good backup. A damaged page stops it halfway here.
#[test]
#[ignore = "an interrupted backup stays under the name of a finished one (migrate.rs)"]
fn an_interrupted_backup_does_not_look_like_a_finished_one() {
    let dir = TempDir::new().unwrap();
    let (ledger, backups) = (dir.path().join("ledger.sqlite"), dir.path().join("backups"));
    let mut conn = open_ledger(&ledger).unwrap();
    migrate(&mut conn, &LEDGER_MIGRATIONS[..3], &backups, "old").unwrap();
    conn.execute_batch(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
         INSERT INTO machine SELECT printf('%0400d', i), NULL, i FROM n;",
    )
    .unwrap();
    let page: i64 = conn
        .query_row("PRAGMA page_size", [], |r| r.get(0))
        .unwrap();
    let pages: i64 = conn
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .unwrap();
    drop(conn);
    let mut file = std::fs::File::options().write(true).open(&ledger).unwrap();
    file.seek(SeekFrom::Start(((pages - 20) * page) as u64))
        .unwrap();
    file.write_all(&vec![0xff; page as usize]).unwrap();
    drop(file);

    let mut conn = open_ledger(&ledger).unwrap();
    migrate_ledger(&mut conn, &backups, "now").unwrap_err();
    let left: Vec<_> = std::fs::read_dir(&backups)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".sqlite"))
        .collect();
    assert!(left.is_empty(), "incomplete backup left as {left:?}");
}
