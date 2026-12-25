//! The conversation of a session (T-0052), read on demand.
//!
//! The text comes from the transcripts below the approved folders and goes to
//! the window. Nothing of it is written to the ledger or the derived store.
//! One call reads the whole transcript but hands out one page: a long session
//! has tens of thousands of entries.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

use anyhow::{Result, anyhow};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracr_core::adapter::{ExtractContext, ObservationAdapter, StreamRef};
use tracr_core::events::FactKind;
use tracr_core::evidence::ExtractOutcome;
use tracr_core::time::UtcMillis;

use crate::outcomes::{self, Outcome};
use crate::transcripts;

/// Entries per page.
const PAGE: usize = 200;
/// Characters shown before "show all": what people and agents wrote, and the rest.
const TEXT: usize = 20_000;
const DETAIL: usize = 4_000;
/// Index of an entry the focus mode leaves out: it has no place in the pages.
const HIDDEN: usize = usize::MAX;
/// Entries shown before the one a page was opened at.
const LEAD: usize = 10;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ChatQuery {
    /// A subagent's conversation; `None` for the main one.
    #[serde(default)]
    pub agent: Option<String>,
    /// First entry of the page.
    #[serde(default)]
    pub start: usize,
    /// Open the page at this tool call instead.
    #[serde(default)]
    pub call: Option<String>,
    /// Text to look for in the whole conversation.
    #[serde(default)]
    pub find: Option<String>,
    /// Only the entry at `start`, with its complete text.
    #[serde(default)]
    pub full: bool,
    /// Only what was said: no tools, thinking or automatic input.
    #[serde(default)]
    pub focus: bool,
}

/// Usage of the request an entry belongs to, on its first entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatUsage {
    pub input_fresh: Option<i64>,
    pub cache_read: Option<i64>,
    pub cache_creation: Option<i64>,
    pub output: Option<i64>,
    /// Estimated API cost; `None` when unpriced (never zero).
    pub amount_nano: Option<i64>,
    pub partial: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatTool {
    pub name: String,
    pub call: Option<String>,
    pub result: Option<String>,
    pub result_omitted: usize,
    /// Set when the call did not go through.
    pub outcome: Option<Outcome>,
    pub finished_at: Option<i64>,
    /// The subagent this call started, if its conversation can be opened.
    pub agent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatItem {
    pub index: usize,
    pub at: Option<i64>,
    /// `prompt` (you), `input` (automatic), `answer`, `thinking`, `tool`,
    /// `summary` (after a compaction), `compaction`, `error`.
    pub kind: String,
    /// What was said; for a tool its input.
    pub text: String,
    /// Characters left out of `text`.
    pub omitted: usize,
    pub images: usize,
    pub model: Option<String>,
    pub tool: Option<ChatTool>,
    pub usage: Option<ChatUsage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatPage {
    pub session_id: String,
    pub timezone: String,
    pub currency: String,
    pub agent: Option<String>,
    pub agents: Vec<String>,
    pub total: usize,
    pub start: usize,
    pub items: Vec<ChatItem>,
    /// Entries that contain the searched text, over the whole conversation.
    pub matches: Vec<usize>,
    /// Entry of `call`, if it was asked for and exists.
    pub target: Option<usize>,
    pub unreadable: usize,
}

fn cut(text: &str, max: usize) -> (String, usize) {
    match text.char_indices().nth(max) {
        Some((at, _)) => (text[..at].to_owned(), text[at..].chars().count()),
        None => (text.to_owned(), 0),
    }
}

/// Collects one page while the whole conversation is read.
struct Sink {
    start: usize,
    end: usize,
    full: bool,
    focus: bool,
    find: Option<String>,
    next: usize,
    items: Vec<ChatItem>,
    matches: BTreeSet<usize>,
    calls: HashMap<String, usize>,
}

impl Sink {
    fn new(q: &ChatQuery, start: usize) -> Self {
        Self {
            start,
            end: start.saturating_add(if q.full { 1 } else { PAGE }),
            full: q.full,
            focus: q.focus,
            find: q
                .find
                .as_deref()
                .map(|f| f.trim().to_lowercase())
                .filter(|f| !f.is_empty()),
            next: 0,
            items: Vec::new(),
            matches: BTreeSet::new(),
            calls: HashMap::new(),
        }
    }

    fn limit(&self, kind: &str) -> usize {
        match kind {
            _ if self.full => usize::MAX,
            "prompt" | "answer" | "summary" => TEXT,
            _ => DETAIL,
        }
    }

    fn look(&mut self, index: usize, text: &str) {
        if index != HIDDEN
            && self
                .find
                .as_deref()
                .is_some_and(|f| text.to_lowercase().contains(f))
        {
            self.matches.insert(index);
        }
    }

    fn item(&mut self, index: usize) -> Option<&mut ChatItem> {
        let i = index.checked_sub(self.start)?;
        self.items.get_mut(i)
    }

    fn push(&mut self, at: Option<i64>, kind: &str, text: &str) -> usize {
        if self.focus && matches!(kind, "tool" | "thinking" | "input") {
            return HIDDEN;
        }
        let index = self.next;
        self.next += 1;
        self.look(index, text);
        if (self.start..self.end).contains(&index) {
            let (text, omitted) = cut(text, self.limit(kind));
            self.items.push(ChatItem {
                index,
                at,
                kind: kind.to_owned(),
                text,
                omitted,
                images: 0,
                model: None,
                tool: None,
                usage: None,
            });
        }
        index
    }

    fn call(&mut self, at: Option<i64>, name: &str, id: Option<&str>, input: &str) -> usize {
        let index = self.push(at, "tool", input);
        self.look(index, name);
        if let Some(id) = id {
            self.calls.insert(id.to_owned(), index);
        }
        if let Some(item) = self.item(index) {
            item.tool = Some(ChatTool {
                name: name.to_owned(),
                call: id.map(str::to_owned),
                result: None,
                result_omitted: 0,
                outcome: None,
                finished_at: None,
                agent: None,
            });
        }
        index
    }

    /// Adds a result to its call. `None` when the call is not in the transcript.
    fn result(
        &mut self,
        at: Option<i64>,
        call: Option<&str>,
        text: &str,
        images: usize,
        outcome: Option<Outcome>,
        agent: Option<&str>,
    ) -> Option<()> {
        let index = *self.calls.get(call?)?;
        self.look(index, text);
        let limit = self.limit("tool");
        if let Some(item) = self.item(index) {
            item.images += images;
            if let Some(tool) = &mut item.tool {
                let (text, omitted) = cut(text, limit);
                tool.result = Some(text);
                tool.result_omitted = omitted;
                tool.outcome = outcome;
                tool.finished_at = at;
                tool.agent = agent.map(str::to_owned);
            }
        }
        Some(())
    }
}

/// The text of a content list, and how many images it holds.
fn content_text(content: &Value) -> (String, usize) {
    match content {
        Value::String(s) => (s.clone(), 0),
        Value::Array(blocks) => {
            let text: Vec<&str> = blocks.iter().filter_map(|b| b["text"].as_str()).collect();
            let images = blocks
                .iter()
                .filter(|b| b["type"].as_str().is_some_and(|t| t.contains("image")))
                .count();
            (text.join("\n"), images)
        }
        _ => (String::new(), 0),
    }
}

/// A tool's input: its one text as it is, else the fields as JSON.
fn input_text(input: &Value) -> String {
    match input {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Object(o) if o.is_empty() => String::new(),
        v => serde_json::to_string_pretty(v).unwrap_or_default(),
    }
}

type Usages = HashMap<String, ChatUsage>;

struct Claude<'a> {
    adapter: tracr_provider_claude::ClaudeAdapter,
    usages: &'a Usages,
    agents: &'a [String],
    seen: HashSet<String>,
    charged: HashSet<String>,
}

impl Claude<'_> {
    fn line(&mut self, text: &str, stream: &StreamRef, sink: &mut Sink) {
        let Ok(r) = serde_json::from_str::<Value>(text) else {
            return; // a line that is still being written
        };
        let kind = r["type"].as_str().unwrap_or_default();
        if !matches!(kind, "user" | "assistant" | "system") {
            return;
        }
        if r["uuid"]
            .as_str()
            .is_some_and(|u| !self.seen.insert(u.to_owned()))
        {
            return;
        }
        let at = r["timestamp"]
            .as_str()
            .and_then(UtcMillis::parse_rfc3339)
            .map(|t| t.0);
        match kind {
            "user" => self.user(&r, text, at, stream, sink),
            "assistant" => self.assistant(&r, at, sink),
            _ if r["subtype"] == "compact_boundary" => {
                sink.push(at, "compaction", "");
            }
            _ => {}
        }
    }

    fn user(
        &mut self,
        r: &Value,
        line: &str,
        at: Option<i64>,
        stream: &StreamRef,
        sink: &mut Sink,
    ) {
        let content = &r["message"]["content"];
        let results: Vec<&Value> = content
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "tool_result")
            .collect();
        if !results.is_empty() {
            let agent = r["toolUseResult"]["agentId"]
                .as_str()
                .filter(|a| self.agents.iter().any(|k| k == a));
            for b in results {
                let (text, images) = content_text(&b["content"]);
                let failed = (b["is_error"] == true).then(|| outcomes::outcome(r, &b["content"]));
                sink.result(at, b["tool_use_id"].as_str(), &text, images, failed, agent);
            }
            return;
        }
        let kind = if r["isCompactSummary"] == true {
            "summary"
        } else {
            // The rule that also decides what counts as your work.
            match self
                .adapter
                .extract(line.as_bytes(), &ExtractContext { stream })
            {
                ExtractOutcome::Record(r) if r.kind == FactKind::UserInteraction => "prompt",
                _ => "input",
            }
        };
        let (text, images) = content_text(content);
        let index = sink.push(at, kind, &text);
        if let Some(item) = sink.item(index) {
            item.images = images;
        }
    }

    fn assistant(&mut self, r: &Value, at: Option<i64>, sink: &mut Sink) {
        let m = &r["message"];
        let mut first = None;
        for b in m["content"].as_array().into_iter().flatten() {
            let index = match b["type"].as_str().unwrap_or_default() {
                "text" if r["isApiErrorMessage"] == true => {
                    sink.push(at, "error", b["text"].as_str().unwrap_or_default())
                }
                "text" => sink.push(at, "answer", b["text"].as_str().unwrap_or_default()),
                // Often recorded without its text: then there is nothing to show.
                "thinking" => match b["thinking"].as_str().filter(|t| !t.is_empty()) {
                    Some(t) => sink.push(at, "thinking", t),
                    None => continue,
                },
                "tool_use" | "server_tool_use" => sink.call(
                    at,
                    b["name"].as_str().unwrap_or("?"),
                    b["id"].as_str(),
                    &input_text(&b["input"]),
                ),
                _ => continue,
            };
            if let Some(item) = sink.item(index) {
                item.model = m["model"].as_str().map(str::to_owned);
            }
            if index != HIDDEN {
                first.get_or_insert(index);
            }
        }
        // A request spans several records; its usage is shown once.
        let identity = match (r["requestId"].as_str(), m["id"].as_str()) {
            (Some(r), Some(m)) => format!("{r}/{m}"),
            (None, Some(m)) => format!("msg/{m}"),
            _ => return,
        };
        if let (Some(index), Some(usage)) = (first, self.usages.get(&identity))
            && self.charged.insert(identity)
            && let Some(item) = sink.item(index)
        {
            item.usage = Some(usage.clone());
        }
    }
}

fn codex_line(text: &str, model: &mut Option<String>, sink: &mut Sink) {
    let Ok(r) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let at = r["timestamp"]
        .as_str()
        .and_then(UtcMillis::parse_rfc3339)
        .map(|t| t.0);
    let p = &r["payload"];
    match (r["type"].as_str(), p["type"].as_str()) {
        (Some("turn_context"), _) => *model = p["model"].as_str().map(str::to_owned),
        (Some("event_msg"), Some("item_completed")) => {
            let item = &p["item"];
            let kind = match item["type"].as_str() {
                Some("UserMessage") => "prompt",
                Some("AgentMessage") => "answer",
                Some("Reasoning") => "thinking",
                Some("ContextCompaction") => "compaction",
                _ => return,
            };
            let (text, images) = if kind == "thinking" {
                let parts: Vec<&str> = item["summary_text"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                if parts.is_empty() {
                    return;
                }
                (parts.join("\n"), 0)
            } else {
                content_text(&item["content"])
            };
            let index = sink.push(at, kind, &text);
            if let Some(item) = sink.item(index) {
                item.images = images;
                item.model = (kind != "prompt").then(|| model.clone()).flatten();
            }
        }
        (Some("response_item"), Some("custom_tool_call" | "function_call")) => {
            let input = p["input"].as_str().or(p["arguments"].as_str());
            sink.call(
                at,
                p["name"].as_str().unwrap_or("?"),
                p["call_id"].as_str(),
                input.unwrap_or_default(),
            );
        }
        (Some("response_item"), Some("custom_tool_call_output" | "function_call_output")) => {
            let (text, images) = content_text(&p["output"]);
            sink.result(at, p["call_id"].as_str(), &text, images, None, None);
        }
        _ => {}
    }
}

fn usages(derived: &Connection, session_id: &str) -> Result<(Usages, String)> {
    let mut stmt = derived.prepare(
        "SELECT u.dedup_identity, u.input_fresh, u.cache_read, u.cache_creation, u.output,
                c.amount_nano, c.status, c.currency
         FROM usage_record u
         LEFT JOIN cost_estimate c ON c.usage_id = u.id AND c.pricing_revision = ?2
         WHERE u.session_id = ?1 AND u.dedup_identity IS NOT NULL
         ORDER BY u.canonical",
    )?;
    let (mut out, mut currency) = (HashMap::new(), "USD".to_owned());
    let mut rows = stmt.query([session_id, &crate::pricing::bundled().revision])?;
    while let Some(r) = rows.next()? {
        if let Some(c) = r.get::<_, Option<String>>(7)? {
            currency = c;
        }
        out.insert(
            r.get(0)?,
            ChatUsage {
                input_fresh: r.get(1)?,
                cache_read: r.get(2)?,
                cache_creation: r.get(3)?,
                output: r.get(4)?,
                amount_nano: r.get(5)?,
                partial: r.get::<_, Option<String>>(6)?.as_deref() == Some("partially_priced"),
            },
        );
    }
    Ok((out, currency))
}

pub fn session_chat(
    ledger: &Connection,
    derived: &Connection,
    roots: &[PathBuf],
    timezone: String,
    session_id: &str,
    q: &ChatQuery,
) -> Result<ChatPage> {
    let source = transcripts::of_session(ledger, derived, roots, session_id)?;
    let agents: Vec<String> = source
        .transcripts
        .iter()
        .filter_map(|t| t.stream.native_agent.clone())
        .collect();
    let (usages, currency) = usages(derived, session_id)?;
    let mut page = ChatPage {
        session_id: session_id.to_owned(),
        timezone,
        currency,
        agent: q.agent.clone(),
        agents,
        total: 0,
        start: 0,
        items: Vec::new(),
        matches: Vec::new(),
        target: None,
        unreadable: source.unreadable,
    };
    let Some(t) = source
        .transcripts
        .iter()
        .find(|t| t.stream.native_agent == q.agent)
    else {
        if q.agent.is_some() {
            return Err(anyhow!("unknown subagent"));
        }
        return Ok(page);
    };
    let claude = source.provider == tracr_provider_claude::PRODUCER;
    let read = |start: usize| -> Result<Sink> {
        let mut sink = Sink::new(q, start);
        if claude {
            let mut c = Claude {
                adapter: tracr_provider_claude::ClaudeAdapter::new(),
                usages: &usages,
                agents: &page.agents,
                seen: HashSet::new(),
                charged: HashSet::new(),
            };
            transcripts::each_line(&t.path, |l| c.line(l, &t.stream, &mut sink))?;
        } else {
            let mut model = None;
            transcripts::each_line(&t.path, |l| codex_line(l, &mut model, &mut sink))?;
        }
        Ok(sink)
    };
    let mut sink = read(q.start)?;
    let target = q
        .call
        .as_deref()
        .and_then(|c| sink.calls.get(c).copied())
        .filter(|i| *i != HIDDEN);
    if let Some(at) = target {
        sink = read(at.saturating_sub(LEAD))?;
    }
    page.total = sink.next;
    page.start = sink.start.min(sink.next);
    page.target = target;
    page.items = sink.items;
    page.matches = sink.matches.into_iter().collect();
    Ok(page)
}
