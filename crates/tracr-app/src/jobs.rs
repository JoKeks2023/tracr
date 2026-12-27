//! What a running session has going in the background (T-0065): commands and
//! subagents Claude Code started without waiting for them. A job can be hours
//! old, so the end of the transcript is not enough: a transcript is read once
//! in full and from then on only where it grew. What was read is kept in memory
//! for as long as the session runs, never stored.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use anyhow::Result;
use memchr::memmem;
use serde::Serialize;
use serde_json::Value;
use tracr_core::time::UtcMillis;

/// How many calls back the call of a background command is looked for (at most 9 in real sessions).
const CALLS: usize = 32;
/// A longer call line is not kept for its description.
const LONG_CALL: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Command,
    Agent,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Job {
    pub id: String,
    pub kind: JobKind,
    /// How Claude described it when it started it.
    pub description: Option<String>,
    pub started_at: i64,
}

#[derive(Default)]
struct Scan {
    /// Read up to here, always the start of a line.
    offset: u64,
    running: Vec<Job>,
    /// The last call lines, for the description of a command.
    calls: VecDeque<Vec<u8>>,
}

static SCANS: LazyLock<Mutex<HashMap<PathBuf, Scan>>> = LazyLock::new(Mutex::default);

/// The jobs of a session that have not ended, oldest first. A job does not
/// outlive the process that started it, so older ones than `since` are gone.
pub(crate) fn running(path: &Path, since: Option<i64>) -> Result<Vec<Job>> {
    let mut scans = SCANS.lock().unwrap_or_else(PoisonError::into_inner);
    let scan = scans.entry(path.to_owned()).or_default();
    scan.advance(path)?;
    let mut jobs = scan.running.clone();
    jobs.retain(|j| since.is_none_or(|s| j.started_at >= s));
    Ok(jobs)
}

/// Forgets the transcripts of sessions that no longer run.
pub(crate) fn keep_only(paths: &HashSet<PathBuf>) {
    let mut scans = SCANS.lock().unwrap_or_else(PoisonError::into_inner);
    scans.retain(|p, _| paths.contains(p));
}

impl Scan {
    fn advance(&mut self, path: &Path) -> Result<()> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        if len < self.offset {
            *self = Self::default(); // another file under the same name
        }
        file.seek(SeekFrom::Start(self.offset))?;
        // Not more than was there: the session writes on.
        let mut reader = BufReader::with_capacity(1 << 18, file.take(len - self.offset));
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line)? > 0 {
            if line.last() != Some(&b'\n') {
                break; // half-written, the next look has it
            }
            self.offset += line.len() as u64;
            self.line(&line);
            line.clear();
        }
        Ok(())
    }

    fn line(&mut self, line: &[u8]) {
        let has = |needle: &[u8]| memmem::find(line, needle).is_some();
        if has(b"\"tool_use\"") && has(b"\"assistant\"") && line.len() <= LONG_CALL {
            if self.calls.len() == CALLS {
                self.calls.pop_front();
            }
            self.calls.push_back(line.to_vec());
        }
        if !(has(b"<task-id>")
            || has(b"\"backgroundTaskId\"")
            || has(b"\"isAsync\"")
            || has(b"\"task_id\""))
        {
            return;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        // Only a notice of Claude Code itself ends a job, not a text that quotes one.
        let notice = match v["type"].as_str() {
            Some("queue-operation") => v["content"].as_str(),
            Some("attachment") => v["attachment"]["prompt"].as_str(),
            Some("user") => v["message"]["content"].as_str(),
            _ => None,
        };
        for id in notice.into_iter().flat_map(ended) {
            self.running.retain(|j| j.id != id);
        }
        let result = &v["toolUseResult"];
        if let Some(id) = result["task_id"].as_str() {
            self.running.retain(|j| j.id != id); // stopped
        }
        let (kind, id) = match (
            result["backgroundTaskId"].as_str(),
            result["agentId"].as_str(),
        ) {
            (Some(id), _) => (JobKind::Command, id),
            (None, Some(id)) if result["isAsync"].as_bool() == Some(true) => (JobKind::Agent, id),
            _ => return,
        };
        let Some(at) = v["timestamp"].as_str().and_then(UtcMillis::parse_rfc3339) else {
            return;
        };
        let description = result["description"].as_str().map(str::to_owned);
        let description = description.or_else(|| {
            let parts = v["message"]["content"].as_array()?;
            self.described(parts.iter().find_map(|p| p["tool_use_id"].as_str())?)
        });
        self.running.retain(|j| j.id != id);
        self.running.push(Job {
            id: id.to_owned(),
            kind,
            description,
            started_at: at.0,
        });
    }

    fn described(&self, call: &str) -> Option<String> {
        self.calls.iter().rev().find_map(|line| {
            memmem::find(line, call.as_bytes())?;
            let v: Value = serde_json::from_slice(line).ok()?;
            let parts = v["message"]["content"].as_array()?;
            let part = parts.iter().find(|p| p["id"].as_str() == Some(call))?;
            part["input"]["description"].as_str().map(str::to_owned)
        })
    }
}

/// The jobs a notice reports as over. One without a status is only a message from a running job.
fn ended(text: &str) -> Vec<&str> {
    let text = text.trim_start();
    if !text.starts_with("<task-notification>") && !text.starts_with("[SYSTEM NOTIFICATION") {
        return Vec::new();
    }
    text.split("<task-notification>")
        .filter(|n| n.contains("<status>"))
        .filter_map(|n| {
            Some(
                n.split_once("<task-id>")?
                    .1
                    .split_once("</task-id>")?
                    .0
                    .trim(),
            )
        })
        .collect()
}
