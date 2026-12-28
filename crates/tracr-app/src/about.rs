//! What a session is about (T-0057): its title, worktree, pull requests, and
//! which call started which subagent.
//!
//! Read on demand from the transcripts below the approved folders, never
//! stored: titles and task descriptions are content.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;

use crate::transcripts;

/// Titles and descriptions are one line in the window.
const LINE: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PullRequest {
    /// `owner/name` on GitHub.
    pub repository: String,
    pub number: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StartedAgent {
    pub agent: String,
    /// The task's short description, as the starting agent wrote it.
    pub label: Option<String>,
    /// The call that started it, and in whose conversation (`None`: the main one).
    pub call: String,
    pub parent: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SessionAbout {
    pub session_id: String,
    pub title: Option<String>,
    /// You named the session; otherwise Claude Code did.
    pub title_by_you: bool,
    pub worktree_path: Option<String>,
    pub worktree_branch: Option<String>,
    pub pull_requests: Vec<PullRequest>,
    pub agents: Vec<StartedAgent>,
    pub unreadable: usize,
}

fn line_of(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.chars().take(LINE).collect())
}

/// `owner/name` with the characters GitHub allows, so that it can stand in a URL.
fn is_slug(s: &str) -> bool {
    let ok = |p: &str| {
        !p.is_empty()
            && !p.starts_with('.')
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    s.split_once('/').is_some_and(|(o, n)| ok(o) && ok(n))
}

#[derive(Default)]
struct Reading {
    out: SessionAbout,
    given: Option<String>,
    named: Option<String>,
    /// Descriptions of the calls that start an agent.
    tasks: HashMap<String, String>,
}

impl Reading {
    fn line(&mut self, text: &str, parent: Option<&str>) {
        // Cheap look first: these records are few.
        let wanted = [
            "-title\"",
            "\"pr-link\"",
            "\"worktree-state\"",
            "\"subagent_type\"",
            "\"name\":\"Agent\"",
        ];
        // Results are many and large; only those that name an agent matter.
        let started = || text.contains("\"toolUseResult\"") && text.contains("\"agentId\"");
        if !wanted.iter().any(|w| text.contains(w)) && !started() {
            return;
        }
        let Ok(r) = serde_json::from_str::<Value>(text) else {
            return; // a line that is still being written
        };
        match r["type"].as_str().unwrap_or_default() {
            "ai-title" => {
                self.given = r["aiTitle"]
                    .as_str()
                    .and_then(line_of)
                    .or(self.given.take())
            }
            // An empty name takes the own title back.
            "custom-title" => self.named = r["customTitle"].as_str().and_then(line_of),
            "worktree-state" => {
                let w = &r["worktreeSession"];
                self.out.worktree_path = w["worktreePath"].as_str().map(str::to_owned);
                self.out.worktree_branch = w["worktreeBranch"].as_str().map(str::to_owned);
            }
            "pr-link" => {
                if let (Some(repository), Some(number)) =
                    (r["prRepository"].as_str(), r["prNumber"].as_u64())
                    && is_slug(repository)
                {
                    let pr = PullRequest {
                        repository: repository.to_owned(),
                        number,
                    };
                    if !self.out.pull_requests.contains(&pr) {
                        self.out.pull_requests.push(pr);
                    }
                }
            }
            "assistant" => {
                for b in r["message"]["content"].as_array().into_iter().flatten() {
                    if let (Some("Agent" | "Task"), Some(id), Some(d)) = (
                        b["name"].as_str(),
                        b["id"].as_str(),
                        b["input"]["description"].as_str(),
                    ) && let Some(d) = line_of(d)
                    {
                        self.tasks.insert(id.to_owned(), d);
                    }
                }
            }
            "user" => {
                let Some(agent) = r["toolUseResult"]["agentId"].as_str() else {
                    return;
                };
                let call = r["message"]["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find_map(|b| b["tool_use_id"].as_str());
                if let Some(call) = call
                    && !self.out.agents.iter().any(|a| a.agent == agent)
                {
                    self.out.agents.push(StartedAgent {
                        agent: agent.to_owned(),
                        label: self.tasks.get(call).cloned(),
                        call: call.to_owned(),
                        parent: parent.map(str::to_owned),
                    });
                }
            }
            _ => {}
        }
    }
}

pub fn session_about(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    session_id: &str,
) -> Result<SessionAbout> {
    let source = transcripts::of_session(ledger, derived, roots, session_id)?;
    let mut r = Reading::default();
    if source.provider == tracr_provider_claude::PRODUCER {
        for t in &source.transcripts {
            transcripts::each_line(&t.path, |l| r.line(l, t.stream.native_agent.as_deref()))?;
        }
    }
    let mut out = r.out;
    out.title_by_you = r.named.is_some();
    out.title = r.named.or(r.given);
    out.session_id = session_id.to_owned();
    out.unreadable = source.unreadable;
    Ok(out)
}

/// What a session is called in a list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SessionTitle {
    pub session_id: String,
    pub title: Option<String>,
    pub worktree_branch: Option<String>,
    /// Numbers of the pull requests it worked with, in order.
    pub pull_requests: Vec<u64>,
}

/// The titles of many sessions, from their main conversations. Sessions
/// without a readable transcript, and those of Codex, are left out.
pub fn titles(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    sessions: &[String],
) -> Result<Vec<SessionTitle>> {
    let mut ids = HashMap::new();
    for id in sessions {
        let source = transcripts::of_session(ledger, derived, roots, id)?;
        if source.provider != tracr_provider_claude::PRODUCER {
            continue;
        }
        // A resumed session can have several files.
        for t in source.transcripts {
            if t.stream.native_agent.is_none() {
                ids.insert(t.path, id.clone());
            }
        }
    }
    let paths: Vec<PathBuf> = ids.keys().cloned().collect();
    let read = |path: &Path| {
        let mut r = Reading::default();
        transcripts::each_line(path, |l| {
            if l.contains("-title\"")
                || l.contains("\"pr-link\"")
                || l.contains("\"worktree-state\"")
            {
                r.line(l, None);
            }
        })
        .ok()?;
        Some(SessionTitle {
            session_id: ids[path].clone(),
            title: r.named.or(r.given),
            worktree_branch: r.out.worktree_branch,
            pull_requests: r.out.pull_requests.iter().map(|p| p.number).collect(),
        })
    };
    let mut out: Vec<SessionTitle> = transcripts::read_all(&paths, read)
        .into_iter()
        .flatten()
        .collect();
    out.sort_by(|a, b| (&a.session_id, a.title.is_none()).cmp(&(&b.session_id, b.title.is_none())));
    out.dedup_by(|b, a| a.session_id == b.session_id);
    Ok(out)
}

/// The address of a pull request to open: only one this session worked with.
pub fn pull_request_url(about: &SessionAbout, repository: &str, number: u64) -> Result<String> {
    if !about
        .pull_requests
        .iter()
        .any(|p| p.repository == repository && p.number == number)
    {
        bail!("not a pull request of this session");
    }
    Ok(format!("https://github.com/{repository}/pull/{number}"))
}
