//! `tracr mcp` (T-0066): lets Claude ask tracr about time, sessions and cost
//! over MCP (JSON-RPC, one message per line on stdin and stdout). It only
//! reads, and it answers only while the switch in tracr's settings is on; the
//! switch is looked at for every call. What Claude asks for becomes part of
//! its conversation and so leaves this Mac: answers hold figures, folder,
//! project and branch names, never prompts, messages, descriptions or paths.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, Write};
use std::path::Path;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Reader;
use crate::day::{CostView, ReportingZone, SessionDay, union_ms};
use crate::search::SessionQuery;

/// Newest first. A client that asks for another one is offered the newest.
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_DAYS: usize = 92;
const MAX_SESSIONS: usize = 100;

const OFF: &str = "This is switched off. The user can switch it on in tracr under Settings > Recording and data > Claude asks tracr.";
const NOTE_TIME: &str = "human_minutes is the user's own counted time. agent_minutes is the time in which at least one agent ran; it is not human time and must not be added to it. unresolved_minutes are not counted.";
const NOTE_COST: &str =
    "Costs are API-equivalent estimates, not spend. null means no price is known, not zero.";

/// An error whose text Claude may see. Any other could name a path.
#[derive(Debug)]
struct Told(String);

impl std::fmt::Display for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Told {}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpPrefs {
    pub enabled: bool,
}

pub fn load(data_dir: &Path) -> McpPrefs {
    fs::read_to_string(data_dir.join("mcp.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save(data_dir: &Path, prefs: McpPrefs) -> Result<()> {
    fs::create_dir_all(data_dir)?;
    let text = serde_json::to_string_pretty(&prefs)? + "\n";
    fs::write(data_dir.join("mcp.json"), text)?;
    Ok(())
}

/// The command that makes the server known to Claude Code, for the user to run.
pub fn register_command(tracr_bin: &Path, data_dir: &Path) -> String {
    let quote = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "'\\''"));
    format!(
        "claude mcp add --scope user tracr -- {} --data-dir {} mcp",
        quote(tracr_bin),
        quote(data_dir)
    )
}

/// Answers until the client closes the connection.
pub fn serve(data_dir: &Path, input: impl BufRead, mut output: impl Write) -> Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = answer(data_dir, &line, now_ms()) {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// The reply to one message; `None` for a notification.
pub fn answer(data_dir: &Path, line: &str, now: i64) -> Option<Value> {
    let error = |id: Value, code: i64, message: &str| {
        Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))
    };
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return error(Value::Null, -32700, "not JSON");
    };
    let Some(method) = v["method"].as_str() else {
        return error(v["id"].clone(), -32600, "no method");
    };
    let id = v.get("id")?.clone();
    let result = match method {
        "initialize" => {
            let asked = v["params"]["protocolVersion"].as_str();
            let version = PROTOCOLS.iter().find(|p| Some(**p) == asked);
            json!({
                "protocolVersion": version.unwrap_or(&PROTOCOLS[0]),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "tracr", "version": env!("CARGO_PKG_VERSION")},
                "instructions": format!("Read-only access to tracr, the user's local record of working time and agent sessions. {NOTE_TIME} {NOTE_COST}"),
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let name = v["params"]["name"].as_str().unwrap_or_default();
            if !tools().iter().any(|t| t["name"] == name) {
                return error(id, -32602, "unknown tool");
            }
            let outcome = call(data_dir, name, &v["params"]["arguments"], now);
            let failed = outcome.is_err();
            let text = outcome.map_or_else(
                |e| match e.downcast_ref::<Told>() {
                    Some(told) => told.to_string(),
                    None => "tracr could not read its data. Opening tracr shows why.".to_owned(),
                },
                |r| r.to_string(),
            );
            json!({"content": [{"type": "text", "text": text}], "isError": failed})
        }
        _ => return error(id, -32601, "unknown method"),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn tools() -> Vec<Value> {
    let day = |what: &str| json!({"type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": format!("{what} day, YYYY-MM-DD, inclusive. Default: today.")});
    let tool = |name: &str, title: &str, description: String, properties: Value| {
        json!({
            "name": name,
            "title": title,
            "description": description,
            "inputSchema": {"type": "object", "properties": properties, "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "openWorldHint": false},
        })
    };
    let range = json!({"from": day("First"), "to": day("Last")});
    let mut filters = range.clone();
    filters["text"] = json!({"type": "string", "description": "Only sessions with this in the folder name, branch, repository or id."});
    vec![
        tool(
            "get_time",
            "Working time",
            format!(
                "The user's working time and the agents' running time per day, and the user's time per project. {NOTE_TIME}"
            ),
            range.clone(),
        ),
        tool(
            "list_sessions",
            "Agent sessions",
            format!(
                "Claude Code and Codex sessions of a range of days, newest first, at most {MAX_SESSIONS}, with models, running time and cost. {NOTE_COST}"
            ),
            filters,
        ),
        tool(
            "get_cost",
            "Estimated cost",
            format!("Estimated cost of agent sessions per project and per model. {NOTE_COST}"),
            range,
        ),
        tool(
            "list_running",
            "Running sessions",
            "The Claude Code sessions that run right now: what state they are in, since when, how full the context is, and how many background jobs they have.".to_owned(),
            json!({}),
        ),
        tool(
            "get_limits",
            "Usage limits",
            "How much of the Claude Code and Codex usage limits is used, as the providers last reported it, and when they reset.".to_owned(),
            json!({}),
        ),
    ]
}

fn call(data_dir: &Path, name: &str, args: &Value, now: i64) -> Result<Value> {
    if !load(data_dir).enabled {
        bail!(Told(OFF.to_owned()));
    }
    let r = Reader::open(data_dir)?;
    let zone = r.reporting_zone()?;
    let today = r.day_of(now)?;
    let text = |k: &str| args[k].as_str().map(str::to_owned);
    let (from, to) = (
        text("from").unwrap_or_else(|| today.clone()),
        text("to").unwrap_or(today),
    );
    match name {
        "get_time" => time(&r, &from, &to),
        "list_sessions" => sessions(&r, &zone, from, to, text("text")),
        "get_cost" => cost(&r, &from, &to),
        "list_running" => running(&r, &zone, now),
        "get_limits" => limits(&r, &zone),
        _ => bail!(Told("unknown tool".to_owned())),
    }
}

fn minutes(ms: i64) -> i64 {
    (ms + 30_000) / 60_000
}

/// Local time of the reporting zone.
fn clock(zone: &ReportingZone, ms: Option<i64>) -> Option<String> {
    let at = jiff::Timestamp::from_millisecond(ms?).ok()?;
    let local = at.to_zoned_datetime(zone.tz.clone());
    Some(local.strftime("%Y-%m-%d %H:%M").to_string())
}

fn money(c: &CostView) -> Value {
    let amount = c.amount_nano.map(|n| (n as f64 / 1e7).round() / 100.0);
    json!({"estimated": amount, "requests_without_price": c.unpriced_records})
}

fn agent_minutes<'a>(sessions: impl Iterator<Item = &'a SessionDay>) -> i64 {
    let actors = sessions.flat_map(|s| &s.actors);
    minutes(union_ms(
        actors
            .flat_map(|a| a.segments.iter().map(|g| (g.start, g.end)))
            .collect(),
    ))
}

fn days_between(from: &str, to: &str) -> Result<Vec<String>> {
    let parse = |d: &str| -> Result<jiff::civil::Date> {
        d.parse()
            .map_err(|_| Told(format!("{d:?} is not a day (YYYY-MM-DD)")).into())
    };
    let (mut day, last) = (parse(from)?, parse(to)?);
    if last < day {
        bail!(Told("`to` is before `from`".to_owned()));
    }
    let mut out = Vec::new();
    while day <= last {
        if out.len() == MAX_DAYS {
            bail!(Told(format!("at most {MAX_DAYS} days at a time")));
        }
        out.push(day.to_string());
        day = day.tomorrow()?;
    }
    Ok(out)
}

fn time(r: &Reader, from: &str, to: &str) -> Result<Value> {
    let (mut days, mut projects) = (Vec::new(), BTreeMap::<String, i64>::new());
    let (mut human, mut unresolved) = (0, 0);
    for day in days_between(from, to)? {
        let d = r.day_agents(&day)?;
        // A reviewed day counts as it was reviewed.
        let shown = d.review.as_ref().map(|x| &x.snapshot);
        let counted = shown.map_or(d.human.counted_ms, |s| s.counted_ms);
        let unknown = shown.map_or(d.human.unknown_ms, |s| s.unknown_ms);
        let by_target = shown.map_or(&d.human.counted_by_target, |s| &s.counted_by_target);
        if d.counted_by_project.is_empty() {
            for (label, ms) in by_target {
                *projects.entry(label.clone()).or_default() += ms;
            }
        }
        for p in &d.counted_by_project {
            *projects.entry(p.label.clone()).or_default() += p.ms;
        }
        human += counted;
        unresolved += unknown;
        let agents = agent_minutes(r.sessions(&day, &day)?.sessions.iter());
        if counted + unknown > 0 || agents > 0 {
            days.push(json!({
                "day": day,
                "human_minutes": minutes(counted),
                "unresolved_minutes": minutes(unknown),
                "agent_minutes": agents,
                "reviewed": shown.is_some(),
            }));
        }
    }
    let mut projects: Vec<_> = projects.into_iter().collect();
    projects.sort_by_key(|(_, ms)| -ms);
    Ok(json!({
        "from": from,
        "to": to,
        "human_minutes": minutes(human),
        "unresolved_minutes": minutes(unresolved),
        "days": days,
        "human_minutes_by_project": projects.iter().map(|(p, ms)| json!({"project": p, "minutes": minutes(*ms)})).collect::<Vec<_>>(),
        "note": NOTE_TIME,
    }))
}

fn sessions(
    r: &Reader,
    zone: &ReportingZone,
    from: String,
    to: String,
    text: Option<String>,
) -> Result<Value> {
    days_between(&from, &to)?;
    let found = r.search_sessions(&SessionQuery {
        from: from.clone(),
        to: to.clone(),
        text,
        ..SessionQuery::default()
    })?;
    let list = found.list.sessions.iter().take(MAX_SESSIONS).map(|s| {
        let mut models: Vec<&str> = s.usage.iter().filter_map(|u| u.model.as_deref()).collect();
        models.sort_unstable();
        models.dedup();
        json!({
            "id": s.native_session_id,
            "provider": s.provider,
            "folder": s.label,
            "repository": s.repository_label,
            "branch": s.git_branch,
            "first": clock(zone, s.first_evidence_at),
            "last": clock(zone, s.last_evidence_at),
            "agent_minutes": agent_minutes(std::iter::once(s)),
            "models": models,
            "cost": money(&s.cost),
        })
    });
    Ok(json!({
        "from": from,
        "to": to,
        "found": found.list.sessions.len(),
        "sessions": list.collect::<Vec<_>>(),
        "cost": money(&found.list.cost),
        "currency": found.list.pricing.currency,
        "timezone": found.list.timezone,
        "note": NOTE_COST,
    }))
}

fn cost(r: &Reader, from: &str, to: &str) -> Result<Value> {
    days_between(from, to)?;
    let list = r.sessions(from, to)?;
    let mut models = BTreeMap::<&str, CostView>::new();
    for u in list.sessions.iter().flat_map(|s| &s.usage) {
        // Unidentified usage is not part of any total of tracr.
        if u.identified {
            let model = u.model.as_deref().unwrap_or("unknown");
            models.entry(model).or_default().absorb(&u.cost);
        }
    }
    let mut models: Vec<_> = models.into_iter().collect();
    models.sort_by_key(|(_, c)| std::cmp::Reverse(c.amount_nano));
    let mut projects = r.project_overview(from, to)?.entries;
    projects.retain(|p| p.sessions > 0);
    projects.sort_by_key(|p| std::cmp::Reverse(p.cost.amount_nano));
    Ok(json!({
        "from": from,
        "to": to,
        "total": money(&list.cost),
        "by_project": projects.iter().map(|p| json!({
            "project": if p.kind == "none" { "no folder" } else { &p.label },
            "sessions": p.sessions,
            "agent_minutes": minutes(p.elapsed_ms),
            "cost": money(&p.cost),
        })).collect::<Vec<_>>(),
        "by_model": models.iter().map(|(m, c)| json!({"model": m, "cost": money(c)})).collect::<Vec<_>>(),
        "currency": list.pricing.currency,
        "note": NOTE_COST,
    }))
}

fn running(r: &Reader, zone: &ReportingZone, now: i64) -> Result<Value> {
    let fleet = r.fleet(now)?;
    let list = fleet.entries.iter().filter(|e| e.alive).map(|e| {
        let id = &e.native_session_id;
        let stat = fleet.stats.iter().find(|s| &s.native_session_id == id);
        let latest = fleet.latest.iter().find(|l| &l.native_session_id == id);
        json!({
            "id": id,
            "folder": r.session_label(id),
            "state": e.status,
            "since": clock(zone, e.status_since),
            "context_tokens": stat.map(|s| s.context_tokens),
            "background_jobs": latest.map(|l| l.jobs.len()),
            "estimated_cost_last_24_hours": stat.and_then(|s| s.cost_day_nano).map(|n| (n as f64 / 1e7).round() / 100.0),
        })
    });
    Ok(json!({
        "available": fleet.registry_available,
        "now": clock(zone, Some(now)),
        "sessions": list.collect::<Vec<_>>(),
        "note": NOTE_COST,
    }))
}

fn limits(r: &Reader, zone: &ReportingZone) -> Result<Value> {
    // Only the figures are used here, not whether the status line is set up.
    let l = r.limits(Path::new(""))?;
    let list = l.windows.iter().map(|w| {
        json!({
            "provider": w.provider,
            "window": w.window,
            "used_percent": w.used_percent,
            "resets_at": clock(zone, w.resets_at),
            "reported_at": clock(zone, Some(w.observed_at)),
            "outdated": w.expired,
        })
    });
    Ok(json!({"limits": list.collect::<Vec<_>>()}))
}
