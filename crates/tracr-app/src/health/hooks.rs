//! Hooks that cannot do what they are meant to.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::settings::TOOLS;
use super::{Finding, Severity, finding};
use crate::environment::{Environment, Hook, Origin, Raw};

/// Every event of the hooks reference.
const EVENTS: [&str; 33] = [
    "SessionStart",
    "Setup",
    "UserPromptSubmit",
    "UserPromptExpansion",
    "PreSkillShellCommand",
    "PreToolUse",
    "PermissionRequest",
    "PermissionDenied",
    "PostToolUse",
    "PostToolUseFailure",
    "PostToolBatch",
    "Notification",
    "MessageDisplay",
    "SubagentStart",
    "SubagentStop",
    "TaskCreated",
    "TaskCompleted",
    "Stop",
    "StopFailure",
    "Interrupt",
    "TeammateIdle",
    "InstructionsLoaded",
    "ConfigChange",
    "CwdChanged",
    "DirectoryAdded",
    "FileChanged",
    "WorktreeCreate",
    "WorktreeRemove",
    "PreCompact",
    "PostCompact",
    "PreModelSwitch",
    "PostModelSwitch",
    "SessionEnd",
];
/// Two more that only MCP servers cause.
const MCP_EVENTS: [&str; 2] = ["Elicitation", "ElicitationResult"];

const NO_MATCHER: [&str; 10] = [
    "UserPromptSubmit",
    "PostToolBatch",
    "Stop",
    "TeammateIdle",
    "TaskCreated",
    "TaskCompleted",
    "WorktreeCreate",
    "WorktreeRemove",
    "MessageDisplay",
    "CwdChanged",
];

const TOOL_EVENTS: [&str; 5] = [
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "PermissionDenied",
];

/// The timeout is in seconds; more than an hour is most likely milliseconds.
const LONG_TIMEOUT_S: f64 = 3600.0;

/// The complete lists of what an event reports, where the reference gives one.
fn values(event: &str) -> Option<&'static [&'static str]> {
    Some(match event {
        "SessionStart" => &["startup", "resume", "clear", "compact", "fork"],
        "PreCompact" | "PostCompact" => &["manual", "auto"],
        "Setup" => &["init", "maintenance"],
        "Interrupt" => &["user", "session", "system"],
        "PreSkillShellCommand" => &["Bash", "PowerShell"],
        _ => return None,
    })
}

fn subject(h: &Hook) -> String {
    let program = h.program.as_deref().unwrap_or("");
    let event = match &h.matcher {
        Some(m) => format!("{} ({m})", h.event),
        None => h.event.clone(),
    };
    if program.is_empty() {
        event
    } else {
        format!("{event} · {program}")
    }
}

pub(super) fn check(env: &Environment, raw: &Raw, f: &mut Vec<Finding>) {
    let active: Vec<&Hook> = env.hooks.iter().filter(|h| h.active).collect();
    let mut same: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for h in &active {
        let file = Some(Path::new(&h.file));
        if h.missing {
            f.push(finding(
                "HOOK-01",
                Severity::Warning,
                &subject(h),
                file,
                None,
            ));
        } else if h.program_path.0.as_deref().is_some_and(is_not_executable) {
            f.push(finding(
                "HOOK-08",
                Severity::Warning,
                &subject(h),
                file,
                None,
            ));
        }
        if !EVENTS.contains(&h.event.as_str()) && !MCP_EVENTS.contains(&h.event.as_str()) {
            f.push(finding("HOOK-03", Severity::Warning, &h.event, file, None));
        }
        if let Some(m) = &h.raw_matcher.0 {
            if NO_MATCHER.contains(&h.event.as_str()) {
                if m != "" && m != "*" {
                    f.push(finding("HOOK-04", Severity::Info, &subject(h), file, None));
                }
            } else if matches_nothing(&h.event, m) {
                f.push(finding(
                    "HOOK-05",
                    Severity::Warning,
                    &subject(h),
                    file,
                    None,
                ));
            }
        }
        if let Some(t) = h.timeout_s.filter(|t| *t > LONG_TIMEOUT_S) {
            let detail = Some(format!("{t:.0}"));
            f.push(finding(
                "HOOK-06",
                Severity::Warning,
                &subject(h),
                file,
                detail,
            ));
        }
        // The same text in two plugins starts two different programs.
        let text = h.handler.0.to_string();
        let owner = match &h.origin {
            Origin::Plugin(id) if text.contains("CLAUDE_PLUGIN_ROOT") => id.as_str(),
            _ => "",
        };
        let key = format!(
            "{}\n{:?}\n{owner}\n{}",
            h.event,
            h.matcher,
            without_timeout(&h.handler.0)
        );
        same.entry(key).or_insert_with(|| (subject(h), 0)).1 += 1;
    }
    for (subject, n) in same.into_values().filter(|(_, n)| *n > 1) {
        f.push(finding(
            "HOOK-02",
            Severity::Warning,
            &subject,
            None,
            Some(n.to_string()),
        ));
    }
    for s in &raw.settings {
        if s.value
            .as_ref()
            .is_some_and(|v| v["disableAllHooks"] == true)
            && !active.is_empty()
        {
            let n = Some(active.len().to_string());
            f.push(finding(
                "HOOK-07",
                Severity::Warning,
                "disableAllHooks",
                Some(&s.path),
                n,
            ));
        }
    }
}

/// Two entries that differ only in their timeout or status text do the same.
fn without_timeout(handler: &Value) -> String {
    let mut h = handler.clone();
    if let Some(o) = h.as_object_mut() {
        o.remove("timeout");
        o.remove("statusMessage");
    }
    h.to_string()
}

#[cfg(unix)]
fn is_not_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 == 0)
}

#[cfg(not(unix))]
fn is_not_executable(_: &Path) -> bool {
    false
}

/// Only what is certain: a wrong name of a server's or your own tool may be right.
fn matches_nothing(event: &str, matcher: &Value) -> bool {
    let Some(m) = matcher.as_str() else {
        return !matcher.is_null();
    };
    if matches!(m, "" | "*") || event == "FileChanged" {
        return false;
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || "_- ,|".contains(c);
    if !m.chars().all(plain) {
        return !is_regex(m);
    }
    if event == "StopFailure" {
        return false;
    }
    let mut names = m.split(['|', ',']).map(str::trim);
    if let Some(v) = values(event) {
        return names.all(|n| !v.contains(&n));
    }
    TOOL_EVENTS.contains(&event)
        && names.all(|n| match n.strip_prefix("mcp__") {
            Some(rest) => !rest.contains("__"),
            None => !TOOLS.contains(&n) && TOOLS.iter().any(|t| t.eq_ignore_ascii_case(n)),
        })
}

/// False for a pattern that JavaScript refuses for its brackets or a repeat
/// sign with nothing before it.
fn is_regex(m: &str) -> bool {
    let (mut depth, mut class, mut escaped, mut atom) = (0i32, false, false, false);
    let mut before = ' ';
    for c in m.chars() {
        if escaped {
            (escaped, atom) = (false, true);
        } else if c == '\\' {
            escaped = true;
        } else if class {
            if c == ']' {
                (class, atom) = (false, true);
            }
        } else {
            match c {
                '[' => class = true,
                '(' => (depth, atom) = (depth + 1, false),
                ')' => {
                    (depth, atom) = (depth - 1, true);
                    if depth < 0 {
                        return false;
                    }
                }
                '|' => atom = false,
                '?' if before == '(' => {}
                '*' | '+' | '?' if !atom => return false,
                _ => atom = c != '^',
            }
        }
        before = c;
    }
    depth == 0 && !class && !escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matchers_that_can_never_match() {
        for (event, m) in [
            ("PreToolUse", json!(["Edit", "Write"])),
            ("PreToolUse", json!("bash")),
            ("PostToolUse", json!("mcp__github")),
            ("PostToolUse", json!("*.py")),
            ("PostToolUse", json!("Edit(")),
            ("SessionStart", json!("start")),
            ("PreCompact", json!("automatic")),
        ] {
            assert!(matches_nothing(event, &m), "{event} {m}");
        }
        for (event, m) in [
            ("PreToolUse", json!("Edit|Write")),
            ("PreToolUse", json!("Edit, bash")),
            ("PreToolUse", json!("")),
            ("PreToolUse", json!("*")),
            ("PreToolUse", json!("mcp__github__.*")),
            ("PreToolUse", json!("mcp__github__list")),
            ("PreToolUse", json!("^(?:Edit|Write)$")),
            ("PreToolUse", json!("MyOwnTool")),
            ("FileChanged", json!(".envrc|*.x")),
            ("SessionStart", json!("startup|resume")),
            ("SubagentStop", json!("explore")),
        ] {
            assert!(!matches_nothing(event, &m), "{event} {m}");
        }
    }
}
