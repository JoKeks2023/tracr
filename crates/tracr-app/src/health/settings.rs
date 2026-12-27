//! Settings files and permission rules.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use super::{Finding, Severity, finding, skills};
use crate::environment::{Environment, Raw};

const MANY_BACKUPS: usize = 3;
/// The setup is worth a note from here on.
const SETUP_TOKENS: f64 = 10_000.0;

/// The tools reference, and names of tools that were removed or renamed.
pub(super) const TOOLS: [&str; 62] = [
    "Agent",
    "Artifact",
    "AskUserQuestion",
    "Bash",
    "BashOutput",
    "Cd",
    "CodeHost",
    "CronCreate",
    "CronDelete",
    "CronList",
    "Edit",
    "EndConversation",
    "EnterPlanMode",
    "EnterWorktree",
    "ExitPlanMode",
    "ExitWorktree",
    "Glob",
    "Grep",
    "KillShell",
    "ListAgents",
    "ListConnectors",
    "ListMcpResourcesTool",
    "ListPlugins",
    "ListSkills",
    "LS",
    "LSP",
    "McpEvents",
    "Monitor",
    "MultiEdit",
    "NotebookEdit",
    "NotebookRead",
    "PowerShell",
    "PushNotification",
    "Read",
    "ReadMcpResourceTool",
    "ReadNotifications",
    "RemoteTrigger",
    "REPL",
    "ReportFindings",
    "ScheduleWakeup",
    "SearchMcpRegistry",
    "SearchPlugins",
    "SearchSkills",
    "SendFeedback",
    "SendMessage",
    "SendUserFile",
    "Skill",
    "SlashCommand",
    "SuggestConnectors",
    "SuggestSkills",
    "Task",
    "TaskCreate",
    "TaskGet",
    "TaskList",
    "TaskOutput",
    "TaskStop",
    "TaskUpdate",
    "TodoWrite",
    "ToolSearch",
    "WebFetch",
    "WebSearch",
    "Write",
];

/// Keys that are deprecated or gone, by the settings reference.
const OLD_KEYS: [&str; 9] = [
    "advisorModel",
    "disableArtifact",
    "ignorePatterns",
    "includeCoAuthoredBy",
    "keybindingFlavor",
    "permissionExplainerEnabled",
    "taskOutputMaxChars",
    "teammateDefaultModel",
    "voiceEnabled",
];

/// First folders that show that a full path was meant.
const TOP_FOLDERS: [&str; 13] = [
    "Applications",
    "Library",
    "Users",
    "Volumes",
    "etc",
    "home",
    "mnt",
    "opt",
    "private",
    "root",
    "tmp",
    "usr",
    "var",
];

/// `Tool` or `Tool(content)`; `None` for anything else, which Claude Code skips.
pub(super) fn parse_rule(rule: &str) -> Option<(&str, Option<&str>)> {
    match rule.find('(') {
        None => (!rule.trim().is_empty() && !rule.contains(')')).then_some((rule, None)),
        Some(i) => {
            let content = rule[i + 1..].strip_suffix(')')?;
            (i > 0).then_some((&rule[..i], Some(content)))
        }
    }
}

pub(super) fn check(env: &Environment, raw: &Raw, f: &mut Vec<Finding>) {
    for s in &raw.settings {
        let path = Some(s.path.as_path());
        let Some(v) = &s.value else {
            f.push(finding("CFG-01", Severity::Error, s.name, path, None));
            continue;
        };
        for key in OLD_KEYS.iter().filter(|k| v.get(**k).is_some()) {
            f.push(finding("CFG-08", Severity::Info, key, path, None));
        }
        if v.get("mcpServers").is_some() {
            f.push(finding(
                "CFG-09",
                Severity::Warning,
                "mcpServers",
                path,
                None,
            ));
        }
        for key in invalid(v) {
            f.push(finding("CFG-10", Severity::Warning, key, path, None));
        }
    }
    for (path, n) in raw.backups.iter().filter(|(_, n)| *n > MANY_BACKUPS) {
        f.push(finding(
            "CFG-03",
            Severity::Info,
            "settings.json",
            Some(path),
            Some(n.to_string()),
        ));
    }
    let mut lists: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for p in &env.permissions {
        lists.entry(&p.list).or_default().insert(&p.rule);
    }
    let allow = lists.get("allow").cloned().unwrap_or_default();
    for other in ["ask", "deny"] {
        for rule in lists.get(other).into_iter().flatten() {
            if allow.contains(rule) {
                f.push(finding(
                    "CFG-02",
                    Severity::Warning,
                    rule,
                    None,
                    Some(other.to_owned()),
                ));
            }
        }
    }
    for p in &env.permissions {
        let mut add = |rule, detail| {
            f.push(finding(
                rule,
                Severity::Warning,
                &p.rule,
                Some(Path::new(&p.file)),
                detail,
            ))
        };
        let Some((tool, content)) = parse_rule(&p.rule) else {
            add("CFG-04", Some(p.list.clone()));
            continue;
        };
        if p.list == "allow" && tool.contains('*') && !names_a_server(tool) {
            add("CFG-04", Some(p.list.clone()));
            continue;
        }
        if let Some(near) = typo(tool) {
            add("CFG-06", Some(near.to_owned()));
        }
        let Some(content) = content else { continue };
        match tool {
            "Write" | "NotebookEdit" | "MultiEdit" if is_path(content) => {
                add("CFG-05", Some("Edit".into()))
            }
            "Glob" | "Grep" if is_path(content) => add("CFG-05", Some("Read".into())),
            "Read" | "Edit" if starts_at_root(content) => {
                add("CFG-07", Some(format!("/{content}")))
            }
            _ => {}
        }
    }
}

/// Allow rules may use `*` in a tool name only after a server without one.
fn names_a_server(tool: &str) -> bool {
    tool.strip_prefix("mcp__")
        .and_then(|r| r.split_once("__"))
        .is_some_and(|(server, _)| !server.is_empty() && !server.contains('*'))
}

/// Not `*`, and not a rule on an input parameter (`name:value`).
fn is_path(content: &str) -> bool {
    let parameter = content.split_once(':').is_some_and(|(k, _)| {
        !k.is_empty() && k.chars().all(|c| c.is_ascii_lowercase() || c == '_')
    });
    content != "*" && !parameter
}

/// `/Users/…` in a user's settings means a folder inside `~/.claude`.
fn starts_at_root(content: &str) -> bool {
    content
        .strip_prefix('/')
        .and_then(|r| r.split('/').next())
        .is_some_and(|first| TOP_FOLDERS.contains(&first))
}

/// The tool that was most likely meant: other capitals, or one letter off.
fn typo(tool: &str) -> Option<&'static str> {
    if tool.contains(['_', '*']) || TOOLS.contains(&tool) {
        return None;
    }
    TOOLS
        .iter()
        .find(|t| t.eq_ignore_ascii_case(tool))
        .or_else(|| TOOLS.iter().find(|t| t.len() > 3 && one_off(t, tool)))
        .copied()
}

/// One letter missing, added or different, or two neighbours swapped.
fn one_off(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[start..], &b[start..]);
    match a.len() as i64 - b.len() as i64 {
        0 => {
            !a.is_empty()
                && (a[1..] == b[1..]
                    || (a.len() > 1 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..]))
        }
        1 => a[1..] == *b,
        -1 => *a == b[1..],
        _ => false,
    }
}

/// Keys whose value is outside what the settings reference allows.
fn invalid(v: &Value) -> Vec<&'static str> {
    let bad = |key: &'static str, value: &Value, ok: &dyn Fn(&Value) -> bool| {
        (!value.is_null() && !ok(value)).then_some(key)
    };
    let one_of = |list: &'static [&'static str]| {
        move |v: &Value| v.as_str().is_some_and(|s| list.contains(&s))
    };
    [
        bad("cleanupPeriodDays", &v["cleanupPeriodDays"], &|v| {
            v.as_u64().is_some_and(|n| n >= 1)
        }),
        bad(
            "permissions.defaultMode",
            &v["permissions"]["defaultMode"],
            &one_of(&[
                "default",
                "acceptEdits",
                "plan",
                "auto",
                "dontAsk",
                "bypassPermissions",
                "manual",
            ]),
        ),
        bad(
            "crossSessionInbound",
            &v["crossSessionInbound"],
            &one_of(&["accept", "hold", "refuse"]),
        ),
        bad(
            "skillListingBudgetFraction",
            &v["skillListingBudgetFraction"],
            &|v| v.as_f64().is_some_and(|n| n > 0.0 && n <= 1.0),
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Roughly what the setup puts into the context of every session. `loaded`:
/// characters of the instruction files that load at the start.
pub(super) fn check_cost(env: &Environment, raw: &Raw, loaded: usize, f: &mut Vec<Finding>) {
    let list = (skills::listing(env, raw) as f64).min(skills::listing_budget(raw).1);
    let agents: usize = env
        .agents
        .iter()
        .filter(|a| a.active)
        .map(|a| a.name.chars().count() + a.description.as_ref().map_or(0, |d| d.chars().count()))
        .sum();
    let tokens = (loaded as f64 + list + agents as f64) / crate::context::chars_per_token();
    if tokens > SETUP_TOKENS {
        // Two digits: more would look exact.
        let step = 10f64.powi(tokens.log10() as i32 - 1);
        let rounded = ((tokens / step).round() * step) as i64;
        let subject = "CLAUDE.md + rules + skills + agents";
        f.push(finding(
            "CFG-11",
            Severity::Info,
            subject,
            None,
            Some(rounded.to_string()),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_have_a_tool_and_closed_brackets() {
        assert_eq!(parse_rule("Bash"), Some(("Bash", None)));
        assert_eq!(
            parse_rule("Edit(./A (2024)/**)"),
            Some(("Edit", Some("./A (2024)/**")))
        );
        for bad in ["Bash(ls) x", "Bash(ls", "Bash)", "(ls)", ""] {
            assert_eq!(parse_rule(bad), None, "{bad}");
        }
    }

    #[test]
    fn typing_mistakes_but_not_unknown_tools() {
        assert_eq!(typo("bash"), Some("Bash"));
        assert_eq!(typo("Bsh"), Some("Bash"));
        assert_eq!(typo("Raed"), Some("Read"));
        assert_eq!(typo("WebFetsh"), Some("WebFetch"));
        for fine in ["Bash", "mcp__x__y", "BrandNewTool", "*"] {
            assert_eq!(typo(fine), None, "{fine}");
        }
    }
}
