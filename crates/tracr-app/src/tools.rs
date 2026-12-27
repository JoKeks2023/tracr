//! How the tools were used in a period (T-0081): calls, how they ended and
//! how long they took, by tool, over all sessions.
//!
//! Names and times come from the derived store. How a call ended is read on
//! demand from the transcripts below the approved folders and never stored.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;

use crate::outcomes::{self, Outcome};
use crate::transcripts;

/// Sessions named per tool.
const SESSIONS: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolSession {
    pub session_id: String,
    /// The last day of the period it used the tool on.
    pub day: String,
    pub calls: u32,
    pub failed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolUse {
    pub name: String,
    pub kind: String,
    pub calls: u32,
    /// Calls of sessions whose transcripts state how a call ended.
    pub known: u32,
    pub failed: u32,
    /// Stopped by a rule or an automatic check.
    pub blocked: u32,
    /// Stopped by you.
    pub refused: u32,
    /// Calls with a start and an end. The time includes waiting for a permission.
    pub timed: u32,
    pub median_ms: Option<i64>,
    pub longest_ms: Option<i64>,
    /// Calls per day of the period, in order.
    pub days: Vec<u32>,
    pub session_count: u32,
    /// The sessions with the most calls.
    pub sessions: Vec<ToolSession>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RangeTools {
    pub sessions: u32,
    /// Sessions of a provider that does not state how a call ended (Codex).
    pub unsupported: u32,
    pub unreadable: usize,
    pub days: Vec<String>,
    /// Most calls first.
    pub tools: Vec<ToolUse>,
}

#[derive(Default)]
struct Sum {
    calls: u32,
    known: u32,
    ended: [u32; 3],
    ms: Vec<i64>,
    days: Vec<u32>,
    /// Calls, failed ones and the last day, as its place in the period.
    sessions: HashMap<String, (u32, u32, usize)>,
}

/// The calls of a transcript that did not go through. `None`: it cannot be read.
fn bad_calls(path: &Path) -> Option<Vec<(String, Outcome)>> {
    let mut found = Vec::new();
    transcripts::each_line(path, |line| {
        if !line.contains("\"is_error\":true") {
            return;
        }
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            return; // a line that is still being written
        };
        let content = record["message"]["content"].as_array();
        for b in content.into_iter().flatten() {
            if b["type"] == "tool_result"
                && b["is_error"] == true
                && let Some(call) = b["tool_use_id"].as_str()
            {
                found.push((call.to_owned(), outcomes::outcome(&record, &b["content"])));
            }
        }
    })
    .ok()
    .map(|()| found)
}

/// The calls of `sessions` made on `days`, each a name with its `[start, end)`.
pub fn tools(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    sessions: &[String],
    days: &[(String, (i64, i64))],
) -> Result<RangeTools> {
    let mut out = RangeTools {
        sessions: u32::try_from(sessions.len())?,
        days: days.iter().map(|d| d.0.clone()).collect(),
        ..RangeTools::default()
    };
    let (Some(first), Some(last)) = (days.first(), days.last()) else {
        return Ok(out);
    };
    let mut stmt = derived.prepare(
        "SELECT native_id, tool_name, tool_kind, started_at, finished_at FROM tool_call
         WHERE session_id = ?1 AND started_at >= ?2 AND started_at < ?3 AND tool_name IS NOT NULL",
    )?;
    type Key = (String, String);
    let mut sums = BTreeMap::<Key, Sum>::new();
    let (mut calls, mut paths) = (HashMap::<String, (Key, String)>::new(), Vec::new());
    for id in sessions {
        let source = transcripts::of_session(ledger, derived, roots, id)?;
        let supported = source.provider == tracr_provider_claude::PRODUCER;
        if supported {
            out.unreadable += source.unreadable;
        } else {
            out.unsupported += 1;
        }
        let known = supported && !source.transcripts.is_empty();
        if known {
            paths.extend(source.transcripts.into_iter().map(|t| t.path));
        }
        let mut rows = stmt.query(rusqlite::params![id, first.1.0, last.1.1])?;
        while let Some(r) = rows.next()? {
            let native: Option<String> = r.get(0)?;
            let key: Key = (
                r.get(1)?,
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            );
            let (start, end): (i64, Option<i64>) = (r.get(3)?, r.get(4)?);
            let sum = sums.entry(key.clone()).or_default();
            sum.calls += 1;
            sum.known += u32::from(known);
            sum.ms.extend(end.map(|e| e - start).filter(|ms| *ms >= 0));
            sum.days.resize(days.len(), 0);
            let day = days.partition_point(|d| d.1.1 <= start);
            if let Some(n) = sum.days.get_mut(day) {
                *n += 1;
            }
            let session = sum.sessions.entry(id.clone()).or_default();
            session.0 += 1;
            session.2 = session.2.max(day);
            if let Some(call) = native {
                calls.insert(call, (key, id.clone()));
            }
        }
    }
    for found in transcripts::read_all(&paths, bad_calls) {
        let Some(found) = found else {
            out.unreadable += 1;
            continue;
        };
        for (call, outcome) in found {
            // Taken out: a resume copies records, every call counts once.
            let Some((key, session)) = calls.remove(&call) else {
                continue;
            };
            let Some(sum) = sums.get_mut(&key) else {
                continue;
            };
            sum.ended[outcome as usize] += 1;
            if outcome == Outcome::Failed
                && let Some(s) = sum.sessions.get_mut(&session)
            {
                s.1 += 1;
            }
        }
    }
    out.tools = sums
        .into_iter()
        .map(|(k, s)| finish(k, s, &out.days))
        .collect();
    out.tools.sort_by_key(|t| std::cmp::Reverse(t.calls));
    Ok(out)
}

fn finish((name, kind): (String, String), mut s: Sum, days: &[String]) -> ToolUse {
    s.ms.sort_unstable();
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let mut sessions: Vec<ToolSession> = s
        .sessions
        .into_iter()
        .map(|(session_id, (calls, failed, day))| ToolSession {
            session_id,
            day: days.get(day).cloned().unwrap_or_default(),
            calls,
            failed,
        })
        .collect();
    sessions.sort_by(|a, b| (b.calls, &a.session_id).cmp(&(a.calls, &b.session_id)));
    let session_count = count(sessions.len());
    sessions.truncate(SESSIONS);
    ToolUse {
        name,
        kind,
        calls: s.calls,
        known: s.known,
        failed: s.ended[Outcome::Failed as usize],
        blocked: s.ended[Outcome::Blocked as usize],
        refused: s.ended[Outcome::Refused as usize],
        timed: count(s.ms.len()),
        median_ms: s.ms.get(s.ms.len() / 2).copied(),
        longest_ms: s.ms.last().copied(),
        days: s.days,
        session_count,
        sessions,
    }
}
