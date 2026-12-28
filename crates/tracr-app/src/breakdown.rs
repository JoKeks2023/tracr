//! What requests were made for (T-0068, T-0071): by effort, skill, MCP server
//! and subagent type, with their estimated cost, for a session or a period.
//!
//! Claude Code writes these on every answer. They are read on demand from the
//! transcripts below the approved folders and never stored; the cost is the
//! one tracr already has for the same request. Each split covers every
//! request, so its parts add up to the same total.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::Result;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::transcripts;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Part {
    /// `None`: the request states none (for agents: the main conversation).
    pub name: Option<String>,
    pub requests: u32,
    /// Estimated; `None` when no request of the part has a price.
    pub amount_nano: Option<i64>,
    /// Requests without a price, or with one for a part of their tokens only.
    pub incomplete: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Breakdown {
    /// Claude Code sessions that were looked at.
    pub sessions: u32,
    /// Sessions of a provider that does not state what a request was for (Codex).
    pub unsupported: u32,
    pub currency: String,
    pub requests: u32,
    /// Requests whose record is not in a readable transcript any more. They
    /// are in no split.
    pub not_found: u32,
    pub effort: Vec<Part>,
    pub skill: Vec<Part>,
    pub mcp_server: Vec<Part>,
    pub agent: Vec<Part>,
    /// The same by subagent type and model, without the main conversation.
    pub agent_model: Vec<AgentModel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentModel {
    pub agent: String,
    pub model: Option<String>,
    pub requests: u32,
    pub amount_nano: Option<i64>,
    pub incomplete: u32,
}

/// The fields of an answer's record that matter here; its content is skipped.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    request_id: Option<String>,
    message: Message,
    effort: Option<String>,
    attribution_skill: Option<String>,
    attribution_mcp_server: Option<String>,
    attribution_agent: Option<String>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
}

#[derive(Default)]
struct Split(BTreeMap<Option<String>, (u32, Option<i64>, u32)>);

impl Split {
    fn add(&mut self, name: &Option<String>, nano: Option<i64>, complete: bool) {
        let p = self.0.entry(name.clone()).or_default();
        p.0 += 1;
        if let Some(n) = nano {
            p.1 = Some(p.1.unwrap_or(0) + n);
        }
        p.2 += u32::from(!complete);
    }

    /// The most expensive first. Empty when no request states a name.
    fn parts(self) -> Vec<Part> {
        if self.0.keys().all(Option::is_none) {
            return Vec::new();
        }
        let mut parts: Vec<Part> = self
            .0
            .into_iter()
            .map(|(name, (requests, amount_nano, incomplete))| Part {
                name,
                requests,
                amount_nano,
                incomplete,
            })
            .collect();
        parts.sort_by_key(|p| std::cmp::Reverse((p.amount_nano, p.requests)));
        parts
    }
}

/// The answers of a transcript by `request/message`, the identity tracr stores for a request.
/// One that cannot be read leaves its requests not found.
fn answers(path: &Path) -> HashMap<String, Answer> {
    let mut into = HashMap::new();
    let _ = transcripts::each_line(path, |line| {
        if !line.contains("\"assistant\"") || !line.contains("\"requestId\"") {
            return;
        }
        let Ok(a) = serde_json::from_str::<Answer>(line) else {
            return; // another kind of record, or a line still being written
        };
        if let (Some(r), Some(m)) = (&a.request_id, &a.message.id) {
            into.entry(format!("{r}/{m}")).or_insert(a);
        }
    });
    into
}

/// The requests of `sessions` that start in `[start, end)`.
pub fn breakdown(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    sessions: &[String],
    (start, end): (i64, i64),
) -> Result<Breakdown> {
    let pricing = crate::pricing::bundled();
    let mut out = Breakdown {
        currency: pricing.catalog.currency.clone(),
        ..Breakdown::default()
    };
    let (mut supported, mut paths) = (Vec::new(), Vec::new());
    for id in sessions {
        let source = transcripts::of_session(ledger, derived, roots, id)?;
        if source.provider == tracr_provider_claude::PRODUCER {
            supported.push(id);
            paths.extend(source.transcripts.into_iter().map(|t| t.path));
        } else {
            out.unsupported += 1;
        }
    }
    out.sessions = u32::try_from(supported.len()).unwrap_or(u32::MAX);
    let mut found = HashMap::new();
    for f in transcripts::read_all(&paths, answers) {
        found.extend(f);
    }
    let mut stmt = derived.prepare(
        "SELECT u.dedup_identity, c.amount_nano, COALESCE(c.status = 'priced', 0), u.model FROM usage_record u
         LEFT JOIN cost_estimate c ON c.usage_id = u.id AND c.pricing_revision = ?2
         WHERE u.session_id = ?1 AND u.canonical = 1 AND u.identified = 1
           AND u.extent_start >= ?3 AND u.extent_start < ?4",
    )?;
    let (mut effort, mut skill, mut server, mut agent) = <(Split, Split, Split, Split)>::default();
    let mut models: BTreeMap<String, Split> = BTreeMap::new();
    for id in supported {
        let mut rows = stmt.query(rusqlite::params![id, pricing.revision, start, end])?;
        while let Some(r) = rows.next()? {
            let (identity, nano): (Option<String>, Option<i64>) = (r.get(0)?, r.get(1)?);
            let complete: bool = r.get(2)?;
            out.requests += 1;
            let Some(a) = identity.and_then(|i| found.get(&i)) else {
                out.not_found += 1;
                continue;
            };
            effort.add(&a.effort, nano, complete);
            skill.add(&a.attribution_skill, nano, complete);
            server.add(&a.attribution_mcp_server, nano, complete);
            agent.add(&a.attribution_agent, nano, complete);
            if let Some(name) = &a.attribution_agent {
                let by = models.entry(name.clone()).or_default();
                by.add(&r.get(3)?, nano, complete);
            }
        }
    }
    out.effort = effort.parts();
    out.skill = skill.parts();
    out.mcp_server = server.parts();
    out.agent = agent.parts();
    for (agent, split) in models {
        for (model, (requests, amount_nano, incomplete)) in split.0 {
            out.agent_model.push(AgentModel {
                agent: agent.clone(),
                model,
                requests,
                amount_nano,
                incomplete,
            });
        }
    }
    out.agent_model
        .sort_by_key(|p| std::cmp::Reverse((p.amount_nano, p.requests)));
    Ok(out)
}
