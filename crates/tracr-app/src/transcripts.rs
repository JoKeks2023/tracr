//! Finds and opens the transcripts of one session, for views that read them on
//! demand (T-0051, T-0052). Only files below a folder that is approved now.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Result, anyhow};
use rusqlite::{Connection, OptionalExtension};
use tracr_core::adapter::StreamRef;
use tracr_core::ids::SourceId;
use tracr_store::ledger;

pub(crate) struct Transcript {
    pub stream: StreamRef,
    pub path: PathBuf,
}

pub(crate) struct SessionSource {
    pub provider: String,
    pub cwd: Option<String>,
    /// The main conversation first, then the subagents.
    pub transcripts: Vec<Transcript>,
    /// Transcripts that are gone or below a folder that is not approved any more.
    pub unreadable: usize,
}

pub(crate) fn of_session(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    session_id: &str,
) -> Result<SessionSource> {
    let (provider, native, cwd): (String, String, Option<String>) = derived
        .query_row(
            "SELECT provider, native_session_id, cwd FROM agent_session WHERE id = ?1",
            [session_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| anyhow!("unknown session"))?;
    let kind = if provider == tracr_provider_claude::PRODUCER {
        tracr_provider_claude::SOURCE_KIND
    } else {
        tracr_provider_codex::SOURCE_KIND
    };
    let roots = resolved(roots);
    let (mut transcripts, mut unreadable) = (Vec::new(), 0);
    for (source, meta) in ledger::sources_of_native_session(ledger, kind, &native)? {
        let path = locate(ledger, &source, &roots)?;
        match (path, serde_json::from_str::<StreamRef>(&meta)) {
            (Some(path), Ok(stream)) => transcripts.push(Transcript { stream, path }),
            _ => unreadable += 1,
        }
    }
    transcripts.sort_by(|a, b| a.stream.native_agent.cmp(&b.stream.native_agent));
    Ok(SessionSource {
        provider,
        cwd,
        transcripts,
        unreadable,
    })
}

/// The approved folders as real paths, for `locate`.
pub(crate) fn resolved(roots: &[PathBuf]) -> Vec<PathBuf> {
    roots.iter().filter_map(|r| r.canonicalize().ok()).collect()
}

/// Where a transcript is now; `None` if it is gone or not below `roots`.
pub(crate) fn locate(
    ledger: &Connection,
    source: &SourceId,
    roots: &[PathBuf],
) -> Result<Option<PathBuf>> {
    Ok(ledger::locators(ledger, source)?
        .into_iter()
        .filter_map(|l| Path::new(&l.path).canonicalize().ok())
        .find(|p| p.is_file() && roots.iter().any(|r| p.starts_with(r))))
}

/// Opens a transcript, decompressed if needed.
pub(crate) fn open(path: &Path) -> Result<File> {
    let file = File::open(path)?;
    Ok(if tracr_ingest::reader::is_compressed(path) {
        tracr_ingest::reader::decompress(file)?
    } else {
        file
    })
}

/// How many transcripts are read at the same time.
const READERS: usize = 4;

/// Reads many transcripts with `read`; the results are in the order of the paths.
pub(crate) fn read_all<T: Send>(paths: &[PathBuf], read: impl Fn(&Path) -> T + Sync) -> Vec<T> {
    let read = |p: &PathBuf| read(p);
    each_of(paths, read).into_iter().map(|(_, t)| t).collect()
}

/// `read` for every item, a few at the same time, in the order of the items.
pub(crate) fn each_of<I: Sync, T: Send>(
    items: &[I],
    read: impl Fn(&I) -> T + Sync,
) -> Vec<(usize, T)> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(at) else {
                return done;
            };
            done.push((at, read(item)));
        }
    };
    let mut all: Vec<(usize, T)> = std::thread::scope(|s| {
        let readers: Vec<_> = (0..READERS.min(items.len()))
            .map(|_| s.spawn(work))
            .collect();
        readers
            .into_iter()
            .flat_map(|r| r.join().unwrap_or_default())
            .collect()
    });
    all.sort_by_key(|(at, _)| *at);
    all
}

/// Calls `f` for every line of a transcript (decompressed if needed). Lines
/// that are not UTF-8 are skipped.
pub(crate) fn each_line(path: &Path, mut f: impl FnMut(&str)) -> Result<()> {
    let mut reader = BufReader::with_capacity(1 << 20, open(path)?);
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if let Ok(text) = std::str::from_utf8(&line) {
            f(text);
        }
    }
}
