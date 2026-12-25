//! What an agent changed in files, per session (T-0051).
//!
//! Read on demand from the transcripts below the approved folders and handed to
//! the window. Nothing of it is written to the ledger or the derived store.
//! Claude Code records every edit with its diff; Codex rollouts seen so far
//! hold no file changes, which `supported` says instead of an empty list.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use tracr_core::time::UtcMillis;
use tracr_store::ledger;

/// Lines shown per edit and per session. Counts are always complete.
const EDIT_LINES: usize = 2_000;
const SESSION_LINES: usize = 40_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hunk {
    /// 0 when the transcript does not state where the text was.
    pub old_start: u64,
    pub old_lines: u64,
    pub new_start: u64,
    pub new_lines: u64,
    /// Each line starts with ` `, `+` or `-`, as in a unified diff.
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileEdit {
    pub at: Option<i64>,
    /// The subagent that made the edit; `None` for the main conversation.
    pub agent: Option<String>,
    /// `create`, `overwrite` or `edit`.
    pub kind: String,
    /// You changed the text before you allowed the edit.
    pub user_modified: bool,
    pub added: u64,
    pub removed: u64,
    pub hunks: Vec<Hunk>,
    /// Lines left out because the edit or the session is very large.
    pub omitted: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChangedFile {
    pub path: String,
    /// The path below the session's working folder, else the full path.
    pub label: String,
    pub created: bool,
    pub added: u64,
    pub removed: u64,
    pub edits: Vec<FileEdit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionFiles {
    pub session_id: String,
    pub timezone: String,
    /// False for providers whose files hold no changes.
    pub supported: bool,
    pub files: Vec<ChangedFile>,
    /// Transcripts of the session that are gone or in a folder that is not approved any more.
    pub unreadable: usize,
}

struct Transcript {
    agent: Option<String>,
    path: PathBuf,
}

/// The session's transcripts that may be read now, and how many may not.
fn transcripts(
    ledger: &Connection,
    roots: &[PathBuf],
    native_session: &str,
) -> Result<(Vec<Transcript>, usize)> {
    let roots: Vec<PathBuf> = roots.iter().filter_map(|r| r.canonicalize().ok()).collect();
    let (mut found, mut unreadable) = (Vec::new(), 0);
    for (source, meta) in
        ledger::sources_of_native_session(ledger, "claude_transcript", native_session)?
    {
        let path = ledger::locators(ledger, &source)?
            .into_iter()
            .filter_map(|l| Path::new(&l.path).canonicalize().ok())
            .find(|p| p.is_file() && roots.iter().any(|r| p.starts_with(r)));
        match path {
            Some(path) => found.push(Transcript {
                agent: serde_json::from_str::<Value>(&meta)
                    .ok()
                    .and_then(|m| m["native_agent"].as_str().map(str::to_owned)),
                path,
            }),
            None => unreadable += 1,
        }
    }
    Ok((found, unreadable))
}

fn text_lines(text: &str, sign: char) -> Vec<String> {
    text.lines().map(|l| format!("{sign}{l}")).collect()
}

fn whole_text(text: &str) -> Vec<Hunk> {
    let lines = text_lines(text, '+');
    if lines.is_empty() {
        return Vec::new();
    }
    vec![Hunk {
        old_start: 0,
        old_lines: 0,
        new_start: 1,
        new_lines: lines.len() as u64,
        lines,
    }]
}

fn recorded_hunks(patch: &Value) -> Vec<Hunk> {
    let n = |h: &Value, k: &str| h[k].as_u64().unwrap_or(0);
    patch
        .as_array()
        .into_iter()
        .flatten()
        .map(|h| Hunk {
            old_start: n(h, "oldStart"),
            old_lines: n(h, "oldLines"),
            new_start: n(h, "newStart"),
            new_lines: n(h, "newLines"),
            lines: h["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| l.as_str().map(str::to_owned))
                .collect(),
        })
        .collect()
}

/// The edit a tool result states: `(path, edit)`, or `None` for any other record.
fn edit_of(record: &Value, agent: Option<&str>) -> Option<(String, FileEdit)> {
    let r = record.get("toolUseResult")?;
    let path = r["filePath"].as_str()?.to_owned();
    r.get("structuredPatch")?.as_array()?;
    let mut hunks = recorded_hunks(&r["structuredPatch"]);
    let kind = match r["type"].as_str() {
        Some("create") => "create",
        Some(_) => "overwrite",
        None => "edit",
    };
    if hunks.is_empty() {
        if kind == "create" {
            hunks = whole_text(r["content"].as_str().unwrap_or_default());
        } else if let (Some(old), Some(new)) = (r["oldString"].as_str(), r["newString"].as_str()) {
            let mut lines = text_lines(old, '-');
            lines.extend(text_lines(new, '+'));
            hunks = vec![Hunk {
                old_start: 0,
                old_lines: old.lines().count() as u64,
                new_start: 0,
                new_lines: new.lines().count() as u64,
                lines,
            }];
        }
    }
    let count = |sign: char| {
        hunks
            .iter()
            .flat_map(|h| &h.lines)
            .filter(|l| l.starts_with(sign))
            .count() as u64
    };
    let (added, removed) = (count('+'), count('-'));
    Some((
        path,
        FileEdit {
            at: record["timestamp"]
                .as_str()
                .and_then(UtcMillis::parse_rfc3339)
                .map(|t| t.0),
            agent: agent.map(str::to_owned),
            kind: kind.to_owned(),
            user_modified: r["userModified"].as_bool().unwrap_or(false),
            added,
            removed,
            hunks,
            omitted: 0,
        },
    ))
}

/// Keeps at most `budget` lines of an edit.
fn shorten(edit: &mut FileEdit, budget: usize) -> usize {
    let mut left = budget;
    for h in &mut edit.hunks {
        let keep = h.lines.len().min(left);
        edit.omitted += (h.lines.len() - keep) as u64;
        h.lines.truncate(keep);
        left -= keep;
    }
    edit.hunks.retain(|h| !h.lines.is_empty());
    budget - left
}

fn read(
    t: &Transcript,
    seen: &mut HashSet<String>,
    out: &mut Vec<(String, FileEdit)>,
) -> Result<()> {
    let mut reader = BufReader::new(File::open(&t.path)?);
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        // Cheap look first: most lines hold no edit.
        let Ok(text) = std::str::from_utf8(&line) else {
            continue;
        };
        if !text.contains("\"structuredPatch\"") {
            continue;
        }
        let Ok(record) = serde_json::from_str::<Value>(text) else {
            continue; // a line that is still being written
        };
        let Some(edit) = edit_of(&record, t.agent.as_deref()) else {
            continue;
        };
        // A copied record (fork, resume) states the same edit again.
        let call = record["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|b| b["tool_use_id"].as_str())
            .or(record["uuid"].as_str());
        if call.is_some_and(|c| !seen.insert(c.to_owned())) {
            continue;
        }
        out.push(edit);
    }
}

pub fn session_files(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    timezone: String,
    session_id: &str,
) -> Result<SessionFiles> {
    let (provider, native, cwd): (String, String, Option<String>) = derived
        .query_row(
            "SELECT provider, native_session_id, cwd FROM agent_session WHERE id = ?1",
            [session_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| anyhow!("unknown session"))?;
    let mut out = SessionFiles {
        session_id: session_id.to_owned(),
        timezone,
        supported: provider == tracr_provider_claude::PRODUCER,
        files: Vec::new(),
        unreadable: 0,
    };
    if !out.supported {
        return Ok(out);
    }
    let (found, unreadable) = transcripts(ledger, roots, &native)?;
    out.unreadable = unreadable;
    let (mut seen, mut edits) = (HashSet::new(), Vec::new());
    for t in &found {
        read(t, &mut seen, &mut edits)?;
    }
    edits.sort_by_key(|(_, e)| e.at);
    let mut budget = SESSION_LINES;
    let mut files: BTreeMap<String, ChangedFile> = BTreeMap::new();
    for (path, mut edit) in edits {
        budget -= shorten(&mut edit, budget.min(EDIT_LINES));
        let f = files.entry(path.clone()).or_insert_with(|| ChangedFile {
            label: cwd
                .as_deref()
                .and_then(|c| Path::new(&path).strip_prefix(c).ok())
                .map_or_else(|| path.clone(), |p| p.display().to_string()),
            created: edit.kind == "create",
            path,
            added: 0,
            removed: 0,
            edits: Vec::new(),
        });
        f.added += edit.added;
        f.removed += edit.removed;
        f.edits.push(edit);
    }
    out.files = files.into_values().collect();
    // Files of the working folder first, then those outside it.
    out.files
        .sort_by(|a, b| (a.label == a.path, &a.label).cmp(&(b.label == b.path, &b.label)));
    Ok(out)
}

/// The path to hand to Finder or an editor: only a file this session changed,
/// so that the window cannot open anything else.
pub fn changed_path(files: &SessionFiles, path: &str) -> Result<PathBuf> {
    if !files.files.iter().any(|f| f.path == path) {
        bail!("not a file of this session");
    }
    let p = PathBuf::from(path);
    if !p.is_absolute() || !p.is_file() {
        bail!("the file is not there any more");
    }
    Ok(p)
}
