//! Which tool calls of a session did not go through (T-0053).
//!
//! Read on demand from the transcripts below the approved folders, never
//! stored. Only the outcome and the call ID leave this module, no text.
//! Codex rollouts do not state it per call, which `supported` says.

use std::collections::HashSet;
use std::path::PathBuf;

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;

use crate::transcripts;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// It ran and reported an error.
    Failed,
    /// A permission rule or Claude Code's automatic check stopped it.
    Blocked,
    /// You said no.
    Refused,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CallOutcome {
    pub call: String,
    /// The subagent that made the call; `None` for the main conversation.
    pub agent: Option<String>,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionOutcomes {
    pub session_id: String,
    pub supported: bool,
    /// Only the calls that did not go through.
    pub calls: Vec<CallOutcome>,
    pub unreadable: usize,
}

/// `toolDenialKind` states who stopped a call. Older versions wrote only
/// their fixed sentence, which starts the result.
pub(crate) fn outcome(record: &Value, content: &Value) -> Outcome {
    match record["toolDenialKind"].as_str() {
        Some("user-rejected") => return Outcome::Refused,
        Some(_) => return Outcome::Blocked,
        None => {}
    }
    let text = content.as_str().or(content[0]["text"].as_str());
    match text {
        Some(t) if t.starts_with("The user doesn't want to proceed") => Outcome::Refused,
        Some(t) if t.starts_with("Permission for this") => Outcome::Blocked,
        _ => Outcome::Failed,
    }
}

pub fn session_outcomes(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    session_id: &str,
) -> Result<SessionOutcomes> {
    let source = transcripts::of_session(ledger, derived, roots, session_id)?;
    let mut out = SessionOutcomes {
        session_id: session_id.to_owned(),
        supported: source.provider == tracr_provider_claude::PRODUCER,
        calls: Vec::new(),
        unreadable: source.unreadable,
    };
    if !out.supported {
        return Ok(out);
    }
    let mut seen = HashSet::new();
    for t in &source.transcripts {
        transcripts::each_line(&t.path, |line| {
            // Cheap look first: most results are fine.
            if !line.contains("\"is_error\":true") {
                return;
            }
            let Ok(record) = serde_json::from_str::<Value>(line) else {
                return; // a line that is still being written
            };
            for b in record["message"]["content"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if b["type"] != "tool_result" || b["is_error"] != true {
                    continue;
                }
                let Some(call) = b["tool_use_id"].as_str() else {
                    continue;
                };
                if seen.insert(call.to_owned()) {
                    out.calls.push(CallOutcome {
                        call: call.to_owned(),
                        agent: t.stream.native_agent.clone(),
                        outcome: outcome(&record, &b["content"]),
                    });
                }
            }
        })?;
    }
    Ok(out)
}
