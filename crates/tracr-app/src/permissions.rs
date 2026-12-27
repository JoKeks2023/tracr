//! Who allowed or stopped the calls of a period, by tool (T-0073): which
//! questions keep coming back, and what gets stopped.
//!
//! Read on demand from the transcripts below the approved folders, never
//! stored. Only tool names, fixed words and counts leave this module.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;

use crate::outcomes::{self, Decider};
use crate::transcripts;

/// The calls of one tool that ended the same way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Decided {
    pub tool: String,
    pub by: Decider,
    pub allowed: bool,
    /// What the automatic check saw in stopped calls, as its fixed word.
    pub category: Option<String>,
    pub calls: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RangePermissions {
    /// Claude Code sessions that were looked at.
    pub sessions: u32,
    /// Sessions of a provider that does not record decisions (Codex).
    pub unsupported: u32,
    pub unreadable: usize,
    /// Most calls first.
    pub decided: Vec<Decided>,
}

type Found = Vec<(String, (Decider, bool, Option<String>))>;

/// The decisions a transcript records, by call. `None`: it cannot be read.
fn decisions(path: &Path) -> Option<Found> {
    let mut found = Vec::new();
    transcripts::each_line(path, |line| {
        if !line.contains("\"permissionDecision\":") && !line.contains("\"toolDenialKind\":") {
            return;
        }
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            return; // a line that is still being written
        };
        let Some((by, allowed)) = outcomes::decision(&record) else {
            return;
        };
        let category = record["permissionDecision"]["classifierCategory"].as_str();
        let category = category.filter(|_| !allowed).map(str::to_owned);
        let content = record["message"]["content"].as_array();
        for b in content.into_iter().flatten() {
            if b["type"] == "tool_result"
                && let Some(call) = b["tool_use_id"].as_str()
            {
                found.push((call.to_owned(), (by, allowed, category.clone())));
            }
        }
    })
    .ok()
    .map(|()| found)
}

/// The decided calls of `sessions` that were made in `[start, end)`.
pub fn permissions(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    sessions: &[String],
    (start, end): (i64, i64),
) -> Result<RangePermissions> {
    let mut out = RangePermissions::default();
    let mut stmt = derived.prepare(
        "SELECT native_id, tool_name FROM tool_call
         WHERE session_id = ?1 AND started_at >= ?2 AND started_at < ?3
           AND native_id IS NOT NULL AND tool_name IS NOT NULL",
    )?;
    let (mut names, mut paths) = (HashMap::<String, String>::new(), Vec::new());
    for id in sessions {
        let source = transcripts::of_session(ledger, derived, roots, id)?;
        if source.provider != tracr_provider_claude::PRODUCER {
            out.unsupported += 1;
            continue;
        }
        out.sessions += 1;
        out.unreadable += source.unreadable;
        paths.extend(source.transcripts.into_iter().map(|t| t.path));
        for row in stmt.query_map(rusqlite::params![id, start, end], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })? {
            let (call, name) = row?;
            names.insert(call, name);
        }
    }
    let mut counts = BTreeMap::<(String, Decider, bool, Option<String>), u32>::new();
    for found in transcripts::read_all(&paths, decisions) {
        let Some(found) = found else {
            out.unreadable += 1;
            continue;
        };
        for (call, (by, allowed, category)) in found {
            // Taken out: a resume copies records, every call counts once.
            if let Some(tool) = names.remove(&call) {
                *counts.entry((tool, by, allowed, category)).or_default() += 1;
            }
        }
    }
    out.decided = counts
        .into_iter()
        .map(|((tool, by, allowed, category), calls)| Decided {
            tool,
            by,
            allowed,
            category,
            calls,
        })
        .collect();
    out.decided.sort_by_key(|d| std::cmp::Reverse(d.calls));
    Ok(out)
}
