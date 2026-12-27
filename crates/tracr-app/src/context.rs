//! How full the model's context window is, and with what (T-0054).
//!
//! Read on demand from the main transcript below the approved folders, never
//! stored. The size of a request is what the provider states. What fills it is
//! an estimate from the length of the recorded texts; what the transcript does
//! not hold (thinking, images) stays unassigned instead of being guessed.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use anyhow::Result;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracr_core::time::UtcMillis;

use crate::transcripts;

#[derive(Debug, Deserialize)]
struct Windows {
    chars_per_token: f64,
    windows: Vec<Window>,
}

#[derive(Debug, Deserialize)]
struct Window {
    tokens: i64,
    models: Vec<String>,
}

fn bundled() -> Windows {
    toml::from_str(include_str!("../../../pricing/context_windows.toml"))
        .expect("the bundled context windows parse (tested)")
}

pub(crate) fn chars_per_token() -> f64 {
    bundled().chars_per_token
}

/// The documented window of a model; dated IDs (`…-20251001`) count as their model.
fn documented(windows: &Windows, model: &str) -> Option<i64> {
    let name = match model.rsplit_once('-') {
        Some((name, d)) if d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => model,
    };
    windows
        .windows
        .iter()
        .find(|w| w.models.iter().any(|m| m == name))
        .map(|w| w.tokens)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContextPart {
    /// `system`, `tools`, `mcp`, `skills`, `instructions`, `messages`,
    /// `calls`, `results` or `reminders`.
    pub kind: String,
    /// Estimated from the text length.
    pub tokens: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Compaction {
    pub at: Option<i64>,
    pub automatic: bool,
    /// Sizes the transcript states.
    pub before: Option<i64>,
    pub after: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionContext {
    pub session_id: String,
    pub model: Option<String>,
    pub window: Option<i64>,
    /// True when the transcript states the window, false when it comes from the model's documentation.
    pub window_recorded: bool,
    /// Size of the latest request, as the provider states it.
    pub latest: Option<i64>,
    /// What fills the latest request, largest first; empty when not known.
    pub parts: Vec<ContextPart>,
    /// The part of `latest` that no recorded text explains.
    pub unassigned: i64,
    pub compactions: Vec<Compaction>,
    pub unreadable: usize,
}

/// Characters of every text in a value, without keys and punctuation.
fn chars(v: &Value) -> usize {
    match v {
        Value::String(s) => s.chars().count(),
        Value::Array(a) => a.iter().map(chars).sum(),
        Value::Object(o) => o.values().map(chars).sum(),
        _ => 0,
    }
}

/// Characters of a value the model gets as JSON: tool definitions and inputs.
fn json_chars(v: &Value) -> usize {
    if v.is_null() {
        0
    } else {
        v.to_string().chars().count()
    }
}

type Parts = BTreeMap<&'static str, usize>;

#[derive(Default)]
struct Claude {
    seen: HashSet<String>,
    /// Sent with every request; a new statement replaces the old one.
    fixed: Parts,
    /// Added since the start or the last compaction.
    grown: Parts,
    latest: Option<(i64, Parts)>,
    model: Option<String>,
    peak: i64,
    compactions: Vec<Compaction>,
}

impl Claude {
    fn grow(&mut self, kind: &'static str, n: usize) {
        *self.grown.entry(kind).or_default() += n;
    }

    /// Tool definitions, those of MCP servers apart.
    fn definitions(tools: &Value) -> (usize, usize) {
        let (mut own, mut mcp) = (0, 0);
        for t in tools.as_array().into_iter().flatten() {
            let text = t.as_str().map_or_else(|| t.to_string(), str::to_owned);
            let n = text.chars().count();
            if text.contains("mcp__") {
                mcp += n;
            } else {
                own += n;
            }
        }
        (own, mcp)
    }

    fn attachment(&mut self, a: &Value) {
        match a["type"].as_str().unwrap_or_default() {
            "prompt_snapshot" => {
                self.fixed.insert("system", chars(&a["systemPrompt"]));
                if a["tools"].as_array().is_some_and(|t| !t.is_empty()) {
                    let (own, mcp) = Self::definitions(&a["tools"]);
                    self.fixed.insert("tools", own);
                    self.fixed.insert("mcp", mcp);
                }
            }
            "instructions" => {
                let n = a["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|f| chars(&f["content"]))
                    .sum();
                self.fixed.insert("instructions", n);
            }
            "nested_memory" => self.grow("instructions", chars(&a["content"])),
            "skill_listing" => {
                let n = chars(&a["content"]);
                if a["isInitial"] == true {
                    self.fixed.insert("skills", n);
                } else {
                    self.grow("skills", n);
                }
            }
            "agent_listing_delta" => self.grow("tools", chars(&a["addedLines"])),
            "mcp_instructions_delta" => self.grow("mcp", chars(&a["addedBlocks"])),
            "deferred_tools_delta" => {
                let (own, mcp) = Self::definitions(&a["surfacedDefinitions"]);
                self.grow("tools", own);
                self.grow("mcp", mcp);
            }
            _ => {
                let n = ["content", "text", "prompt", "context"]
                    .iter()
                    .map(|k| chars(&a[*k]))
                    .sum();
                self.grow("reminders", n);
            }
        }
    }

    fn message(&mut self, r: &Value) {
        let m = &r["message"];
        if r["type"] == "assistant" {
            let u = &m["usage"];
            let size: i64 = [
                "input_tokens",
                "cache_read_input_tokens",
                "cache_creation_input_tokens",
            ]
            .iter()
            .filter_map(|k| u[*k].as_i64())
            .sum();
            // A request spans several records: its first one shows what it was sent.
            let new = m["id"]
                .as_str()
                .is_some_and(|id| self.seen.insert(format!("request/{id}")));
            if size > 0 && new {
                let mut parts = self.fixed.clone();
                for (k, n) in &self.grown {
                    *parts.entry(k).or_default() += n;
                }
                self.latest = Some((size, parts));
                self.model = m["model"].as_str().map(str::to_owned);
                self.peak = self.peak.max(size);
            }
        }
        match &m["content"] {
            Value::String(s) => self.grow("messages", s.chars().count()),
            Value::Array(blocks) => {
                for b in blocks {
                    match b["type"].as_str().unwrap_or_default() {
                        "text" => self.grow("messages", chars(&b["text"])),
                        "tool_use" => self.grow("calls", json_chars(&b["input"])),
                        "tool_result" => {
                            let n = match &b["content"] {
                                Value::Array(parts) => {
                                    parts.iter().map(|p| chars(&p["text"])).sum()
                                }
                                c => chars(c),
                            };
                            self.grow("results", n);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn line(&mut self, text: &str) {
        let Ok(r) = serde_json::from_str::<Value>(text) else {
            return; // a line that is still being written
        };
        if r["uuid"]
            .as_str()
            .is_some_and(|u| !self.seen.insert(u.to_owned()))
        {
            return;
        }
        match r["type"].as_str() {
            Some("attachment") => self.attachment(&r["attachment"]),
            Some("user" | "assistant") => self.message(&r),
            Some("system") if r["subtype"] == "compact_boundary" => {
                let c = &r["compactMetadata"];
                self.compactions.push(Compaction {
                    at: r["timestamp"]
                        .as_str()
                        .and_then(UtcMillis::parse_rfc3339)
                        .map(|t| t.0),
                    automatic: c["trigger"] != "manual",
                    before: c["preTokens"].as_i64(),
                    after: c["postTokens"].as_i64(),
                });
                self.grown.clear();
            }
            _ => {}
        }
    }
}

/// Turns characters into tokens that add up to at most the stated size.
fn estimate(latest: i64, parts: &Parts, chars_per_token: f64) -> (Vec<ContextPart>, i64) {
    let raw: f64 = parts.values().map(|n| *n as f64 / chars_per_token).sum();
    // Dense text (code, JSON) takes more tokens, plain text fewer: never more than the request had.
    let scale = if raw > latest as f64 {
        latest as f64 / raw
    } else {
        1.0
    };
    let mut out: Vec<ContextPart> = parts
        .iter()
        .map(|(kind, n)| ContextPart {
            kind: (*kind).to_owned(),
            tokens: (*n as f64 / chars_per_token * scale) as i64,
        })
        .filter(|p| p.tokens > 0)
        .collect();
    out.sort_by_key(|p| -p.tokens);
    let rest = latest - out.iter().map(|p| p.tokens).sum::<i64>();
    (out, rest.max(0))
}

pub fn session_context(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    session_id: &str,
) -> Result<SessionContext> {
    let source = transcripts::of_session(ledger, derived, roots, session_id)?;
    let mut out = SessionContext {
        session_id: session_id.to_owned(),
        model: None,
        window: None,
        window_recorded: false,
        latest: None,
        parts: Vec::new(),
        unassigned: 0,
        compactions: Vec::new(),
        unreadable: source.unreadable,
    };
    let Some(t) = source
        .transcripts
        .iter()
        .find(|t| t.stream.native_agent.is_none())
    else {
        return Ok(out);
    };
    if source.provider != tracr_provider_claude::PRODUCER {
        transcripts::each_line(&t.path, |l| {
            if !l.contains("\"model_context_window\"") {
                return;
            }
            if let Ok(r) = serde_json::from_str::<Value>(l)
                && let Some(w) = r["payload"]["model_context_window"].as_i64()
            {
                out.window = Some(w);
                out.window_recorded = true;
            }
        })?;
        return Ok(out);
    }
    let mut c = Claude::default();
    transcripts::each_line(&t.path, |l| c.line(l))?;
    let windows = bundled();
    out.window = c
        .model
        .as_deref()
        .and_then(|m| documented(&windows, m))
        // A larger request proves the documented figure wrong for this session.
        .filter(|w| c.peak <= *w);
    if let Some((latest, parts)) = &c.latest {
        out.latest = Some(*latest);
        // Older versions did not record the system prompt: then the split would mislead.
        if parts.contains_key("system") {
            (out.parts, out.unassigned) = estimate(*latest, parts, windows.chars_per_token);
        }
    }
    out.model = c.model;
    out.compactions = c.compactions;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_follow_the_documented_models() {
        let w = bundled();
        assert_eq!(documented(&w, "claude-opus-5-6"), Some(1_000_000));
        assert_eq!(documented(&w, "claude-haiku-4-5-20251001"), Some(200_000));
        assert_eq!(documented(&w, "claude-unknown-9"), None);
    }

    #[test]
    fn an_estimate_never_exceeds_the_stated_size() {
        let parts = Parts::from([("system", 2_500), ("results", 7_500)]);
        let (p, rest) = estimate(10_000, &parts, 2.5);
        assert_eq!(
            (p[0].kind.as_str(), p[0].tokens, rest),
            ("results", 3_000, 6_000)
        );
        let (p, rest) = estimate(1_000, &parts, 2.5);
        assert_eq!((p[0].tokens, p[1].tokens, rest), (750, 250, 0));
    }
}
