//! Which hooks ran in a session or a period, how often they failed and how long they took
//! (T-0069).
//!
//! Read on demand from the transcripts below the approved folders, never
//! stored. A hook's command, output and error text stay in this module; at
//! most the file name of its program leaves it, to tell hooks apart.
//!
//! Claude Code records a run as an attachment, but in the transcripts seen so
//! far only when the hook returned something or failed. Stop hooks are listed
//! in one summary per stop, and one that failed there has an attachment too.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;

use crate::transcripts::{self, Transcript};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Hook {
    /// Claude Code's name: the event, mostly with what it matched (`PostToolUse:Edit`).
    pub name: String,
    /// File name of the program, only when several hooks share the name.
    pub program: Option<String>,
    /// Counts hooks that share the name and the program too, from 1.
    pub number: Option<u32>,
    pub runs: u32,
    pub failed: u32,
    /// Runs for which no outcome is recorded.
    pub unknown: u32,
    /// Runs with a recorded duration; the two durations cover only these.
    pub timed: u32,
    pub total_ms: Option<u64>,
    pub longest_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct HookRuns {
    pub session_id: String,
    pub supported: bool,
    /// The one that took longest in total first.
    pub hooks: Vec<Hook>,
    /// Hook records of a kind tracr does not know. They are in no hook.
    pub other: u32,
    pub unreadable: usize,
}

/// Records that come with a run and are none themselves.
const COMPANIONS: [&str; 3] = [
    "hook_additional_context",
    "hook_system_message",
    "hook_permission_decision",
];

/// What is read of a run's record.
const FIELDS: [&str; 7] = [
    "type",
    "hookName",
    "hookEvent",
    "command",
    "exitCode",
    "durationMs",
    "toolUseID",
];

struct Run {
    name: String,
    command: String,
    failed: Option<bool>,
    ms: Option<u64>,
}

/// The run an attachment states. `None`: its kind or its fields are unknown.
fn run(a: &Value) -> Option<Run> {
    let (exit, ms) = (a["exitCode"].as_i64(), a["durationMs"].as_u64());
    let error = a["type"] == "hook_non_blocking_error";
    if !error && a["type"] != "hook_success" && exit.is_none() && ms.is_none() {
        return None;
    }
    Some(Run {
        name: a["hookName"]
            .as_str()
            .or(a["hookEvent"].as_str())?
            .to_owned(),
        command: a["command"].as_str().unwrap_or_default().to_owned(),
        failed: exit.map(|e| e != 0).or(error.then_some(true)),
        ms,
    })
}

/// File name of the program a command line starts, without its path, its
/// arguments and the variables set before it (they can hold secrets).
fn program(command: &str) -> Option<String> {
    let mut chars = command.trim_start().chars().peekable();
    loop {
        let (mut word, mut quote) = (String::new(), None);
        while let Some(&c) = chars.peek() {
            if quote.is_none() && (c.is_whitespace() || ";|&<>()".contains(c)) {
                break;
            }
            chars.next();
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (None, '"' | '\'') => quote = Some(c),
                (None | Some('"'), '\\') => word.extend(chars.next()),
                _ => word.push(c),
            }
        }
        let variable = word.split_once('=').is_some_and(|(n, _)| {
            !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        if variable {
            while chars.next_if(|c| c.is_whitespace()).is_some() {}
            continue;
        }
        let name = word.rsplit('/').next()?;
        let plain = |c: char| c.is_alphanumeric() || "._-+".contains(c);
        return (!name.is_empty() && name.len() <= 64 && name.chars().all(plain))
            .then(|| name.to_owned());
    }
}

/// Adds the runs up by name and command, in the order they first appear.
fn add_up(runs: Vec<Run>, prompts: &HashSet<String>) -> Vec<Hook> {
    let mut index = HashMap::<(String, String), usize>::new();
    let mut hooks = Vec::<(Hook, String)>::new();
    for r in runs {
        let i = *index
            .entry((r.name.clone(), r.command.clone()))
            .or_insert_with(|| {
                let name = r.name;
                hooks.push((
                    Hook {
                        name,
                        ..Hook::default()
                    },
                    r.command,
                ));
                hooks.len() - 1
            });
        let h = &mut hooks[i].0;
        h.runs += 1;
        h.failed += u32::from(r.failed == Some(true));
        h.unknown += u32::from(r.failed.is_none());
        if let Some(ms) = r.ms {
            h.timed += 1;
            h.total_ms = Some(h.total_ms.unwrap_or(0).saturating_add(ms));
            h.longest_ms = h.longest_ms.max(Some(ms));
        }
    }
    let mut names = HashMap::<String, u32>::new();
    for (h, _) in &hooks {
        *names.entry(h.name.clone()).or_default() += 1;
    }
    let mut same = HashMap::<(String, Option<String>), Vec<usize>>::new();
    for (i, (h, command)) in hooks.iter_mut().enumerate() {
        if names[&h.name] > 1 {
            // The "command" of a prompt hook is its text, not a program.
            h.program = if prompts.contains(command) {
                Some("prompt".to_owned())
            } else {
                program(command)
            };
            let key = (h.name.clone(), h.program.clone());
            same.entry(key).or_default().push(i);
        }
    }
    for group in same.values().filter(|g| g.len() > 1) {
        for (n, i) in (1..).zip(group) {
            hooks[*i].0.number = Some(n);
        }
    }
    let mut hooks: Vec<Hook> = hooks.into_iter().map(|(h, _)| h).collect();
    hooks.sort_by_key(|h| std::cmp::Reverse((h.total_ms, h.runs)));
    hooks
}

/// The hook records of one transcript with their uuid, if made in `[start, end)`.
fn records(t: &Transcript, (start, end): (i64, i64)) -> Result<Vec<Value>> {
    let mut found = Vec::new();
    transcripts::each_line(&t.path, |line| {
        if !line.contains("\"hook_") && !line.contains("\"stop_hook_summary\"") {
            return;
        }
        let Ok(mut record) = serde_json::from_str::<Value>(line) else {
            return; // a line that is still being written
        };
        let kind = record["attachment"]["type"].as_str().unwrap_or_default();
        let hook = record["type"] == "attachment" && kind.starts_with("hook_");
        if !is_stop(&record) && (!hook || COMPANIONS.contains(&kind)) {
            return;
        }
        // A resume copies records. Most copies still state the session the
        // hook ran in; the others keep their uuid.
        let session = record["sessionId"].as_str();
        if session.is_some() && session != t.stream.native_session.as_deref() {
            return;
        }
        // Without a time a record counts: it is in a session of the period.
        let at = record["timestamp"].as_str();
        let at = at.and_then(|a| a.parse::<jiff::Timestamp>().ok());
        if at.is_some_and(|a| !(start..end).contains(&a.as_millisecond())) {
            return;
        }
        // What a hook printed can be long and is not needed.
        if let Some(a) = record["attachment"].as_object_mut() {
            a.retain(|k, _| FIELDS.contains(&k.as_str()));
        }
        found.push(record);
    })?;
    Ok(found)
}

fn is_stop(record: &Value) -> bool {
    record["type"] == "system" && record["subtype"] == "stop_hook_summary"
}

/// Adds up the hook records of any number of transcripts; every run counts
/// once. Also says how many records are of an unknown kind.
fn hooks_of(records: impl Iterator<Item = Value>) -> (Vec<Hook>, u32) {
    let (mut runs, mut stops, mut other) = (Vec::<Run>::new(), Vec::<Value>::new(), 0);
    let mut seen = HashSet::new();
    // Runs with a record of their own by `toolUseID` and command, and the
    // failed ones by `toolUseID`: a Stop summary names them again.
    let mut own = HashMap::<(String, String), u32>::new();
    let mut own_failed = HashMap::<String, usize>::new();
    for record in records {
        if let Some(id) = record["uuid"].as_str()
            && !seen.insert(id.to_owned())
        {
            continue;
        }
        if is_stop(&record) {
            stops.push(record);
            continue;
        }
        let a = &record["attachment"];
        let Some(r) = run(a) else {
            other += 1;
            continue;
        };
        if let Some(id) = a["toolUseID"].as_str() {
            *own.entry((id.to_owned(), r.command.clone())).or_default() += 1;
            *own_failed.entry(id.to_owned()).or_default() += usize::from(r.failed == Some(true));
        }
        runs.push(r);
    }
    let mut prompts = HashSet::new();
    for s in &stops {
        let id = s["toolUseID"].as_str().unwrap_or_default();
        let errors = s["hookErrors"].as_array().map_or(0, Vec::len);
        // An error without a record of its own does not say whose it is.
        let unclear = errors > own_failed.get(id).copied().unwrap_or(0);
        for info in s["hookInfos"].as_array().into_iter().flatten() {
            let command = info["command"].as_str().unwrap_or_default().to_owned();
            if info["promptText"].is_string() {
                prompts.insert(command.clone());
            }
            if let Some(n) = own.get_mut(&(id.to_owned(), command.clone()))
                && *n > 0
            {
                *n -= 1;
                continue;
            }
            let ms = info["durationMs"].as_u64();
            runs.push(Run {
                name: "Stop".to_owned(),
                command,
                // Without a duration nothing says that it finished.
                failed: (!unclear && ms.is_some()).then_some(false),
                ms,
            });
        }
    }
    (add_up(runs, &prompts), other)
}

pub fn hook_runs(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    session_id: &str,
) -> Result<HookRuns> {
    let source = transcripts::of_session(ledger, derived, roots, session_id)?;
    let mut out = HookRuns {
        session_id: session_id.to_owned(),
        supported: source.provider == tracr_provider_claude::PRODUCER,
        unreadable: source.unreadable,
        ..HookRuns::default()
    };
    if !out.supported {
        return Ok(out);
    }
    let mut found = Vec::new();
    for t in &source.transcripts {
        found.extend(records(t, (i64::MIN, i64::MAX))?);
    }
    (out.hooks, out.other) = hooks_of(found.into_iter());
    Ok(out)
}

/// The same over all sessions of a period (T-0083).
#[derive(Debug, Clone, Default, Serialize)]
pub struct RangeHooks {
    /// Claude Code sessions that were looked at.
    pub sessions: u32,
    /// Sessions of a provider that does not record hook runs (Codex).
    pub unsupported: u32,
    pub hooks: Vec<Hook>,
    pub other: u32,
    pub unreadable: usize,
}

pub fn range_hooks(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    sessions: &[String],
    bounds: (i64, i64),
) -> Result<RangeHooks> {
    let (mut out, mut all) = (RangeHooks::default(), Vec::new());
    for id in sessions {
        let source = transcripts::of_session(ledger, derived, roots, id)?;
        if source.provider != tracr_provider_claude::PRODUCER {
            out.unsupported += 1;
            continue;
        }
        out.sessions += 1;
        out.unreadable += source.unreadable;
        all.extend(source.transcripts);
    }
    let mut found = Vec::new();
    for (_, records) in transcripts::each_of(&all, |t| records(t, bounds)) {
        match records {
            Ok(r) => found.extend(r),
            Err(_) => out.unreadable += 1,
        }
    }
    (out.hooks, out.other) = hooks_of(found.into_iter());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::program;

    #[test]
    fn only_the_file_name_of_the_program_is_taken() {
        for (command, name) in [
            ("/opt/tools/check.sh --token abc", Some("check.sh")),
            ("TOKEN=abc KEY='d e' \"$ROOT/a b/lint\" x", Some("lint")),
            ("node /srv/secret.js", Some("node")),
            ("\"/opt/my tool\" x", None),
            ("/opt/my\\ tool x", None),
            ("TOKEN=abc", None),
            ("[ -f x ] && y", None),
            ("", None),
        ] {
            assert_eq!(program(command).as_deref(), name, "{command}");
        }
    }
}
