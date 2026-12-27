//! Which tool calls of a session did not go through (T-0053).
//!
//! Read on demand from the transcripts below the approved folders, never
//! stored. Only the outcome and the call ID leave this module, no text.
//! Codex rollouts do not state it per call, which `supported` says.

use std::collections::{BTreeMap, HashSet};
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

/// Who decided whether a call may run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Decider {
    /// You were asked.
    You,
    /// Auto mode's automatic check.
    AutoCheck,
    /// A permission rule of the settings, the session or the command line.
    Rule,
    /// Claude Code's own protection, such as against dangerous deletions.
    Safety,
    Hook,
    /// The permission mode, such as accepting edits or planning.
    Mode,
    /// Nothing more is stated, for example for a call that needs no permission.
    Other,
}

/// How many calls one decider let through and stopped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Decisions {
    pub by: Decider,
    pub allowed: u32,
    pub stopped: u32,
}

/// A call that was not allowed to run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stopped {
    pub call: String,
    pub by: Decider,
    /// What the automatic check saw in it, as its fixed word (`git_destructive`).
    pub category: Option<String>,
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
    /// Empty for sessions of versions that did not record decisions.
    pub decisions: Vec<Decisions>,
    pub stopped: Vec<Stopped>,
    pub unreadable: usize,
}

/// Who decided, and whether the call was allowed. `None`: the record does not say.
pub(crate) fn decision(record: &Value) -> Option<(Decider, bool)> {
    let d = &record["permissionDecision"];
    let denial = record["toolDenialKind"].as_str();
    let allowed = match d["decision"].as_str() {
        Some(word) => word == "accept",
        None => denial.map(|_| false)?,
    };
    let by = match (d["source"].as_str(), d["reasonType"].as_str(), denial) {
        (Some(s), ..) if s.starts_with("user_") => Decider::You,
        (Some("hook"), ..) | (_, Some("hook"), _) => Decider::Hook,
        (_, Some("safetyCheck"), _) => Decider::Safety,
        (_, Some("classifier"), _) => Decider::AutoCheck,
        (_, Some("rule"), _) => Decider::Rule,
        (_, Some("mode"), _) => Decider::Mode,
        (.., Some("user-rejected")) => Decider::You,
        (.., Some("permission-rule")) => Decider::Rule,
        (.., Some(k)) if k.starts_with("automode-") => Decider::AutoCheck,
        _ => Decider::Other,
    };
    Some((by, allowed))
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
        decisions: Vec::new(),
        stopped: Vec::new(),
        unreadable: source.unreadable,
    };
    if !out.supported {
        return Ok(out);
    }
    let (mut seen, mut decided) = (HashSet::new(), HashSet::new());
    let mut counts = BTreeMap::<Decider, (u32, u32)>::new();
    for t in &source.transcripts {
        transcripts::each_line(&t.path, |line| {
            // Cheap look first: only results of calls are of interest.
            if ![
                "\"is_error\":true",
                "\"permissionDecision\":",
                "\"toolDenialKind\":",
            ]
            .iter()
            .any(|k| line.contains(k))
            {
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
                if b["type"] != "tool_result" {
                    continue;
                }
                let Some(call) = b["tool_use_id"].as_str() else {
                    continue;
                };
                // A resume copies records: every call counts once.
                if let Some((by, allowed)) = decision(&record)
                    && decided.insert(call.to_owned())
                {
                    let n = counts.entry(by).or_default();
                    if allowed {
                        n.0 += 1;
                    } else {
                        n.1 += 1;
                        let category = record["permissionDecision"]["classifierCategory"].as_str();
                        out.stopped.push(Stopped {
                            call: call.to_owned(),
                            by,
                            category: category.map(str::to_owned),
                        });
                    }
                }
                if b["is_error"] != true {
                    continue;
                }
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
    out.decisions = counts
        .into_iter()
        .map(|(by, (allowed, stopped))| Decisions {
            by,
            allowed,
            stopped,
        })
        .collect();
    Ok(out)
}
