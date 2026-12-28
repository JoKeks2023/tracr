//! The check of the Claude Code setup (T-0080). `environment` reads, this
//! module judges.
//!
//! What a finding may carry: names, file paths, sizes, counts and permission
//! rules, as `environment` shows them too. Never a secret, an environment
//! value, a hook command line, an MCP argument, a URL beyond its host or the
//! text of an instruction file. Records of a canon are given by number, not
//! by title. Sessions are judged from the derived store alone.
//!
//! Every rule follows the documentation of Claude Code (code.claude.com/docs)
//! as of 2026-12-27; `docs/tasks/T-0080_health` names the page per rule.

mod hooks;
mod instructions;
mod plugins;
pub(crate) mod security;
pub mod sessions;
mod settings;
mod skills;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::environment::{Environment, Raw};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Security,
    Sessions,
    SkillsHooks,
    Configuration,
    Plugins,
    /// Canon and instruction files.
    Instructions,
}

/// The session a finding is about, and a day on which the window finds it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SessionRef {
    pub id: String,
    pub day: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    /// e.g. `SKL-01`; the window holds the rule's title and advice.
    pub rule: String,
    pub category: Category,
    pub severity: Severity,
    /// What it is about: a name, a plugin id, a permission rule.
    pub subject: String,
    pub file: Option<String>,
    /// A short fact for the text, e.g. a size or a count.
    pub detail: Option<String>,
    pub session: Option<SessionRef>,
}

/// The part of the rule id before the number says where a rule belongs.
fn category(rule: &str) -> Category {
    match rule.split(['-', '.']).next().unwrap_or_default() {
        "SEC" => Category::Security,
        "SES" => Category::Sessions,
        "SKL" | "CMD" | "AGT" | "HOOK" => Category::SkillsHooks,
        "PLG" | "MCP" => Category::Plugins,
        "MEM" | "INS" | "CAN" | "setup" => Category::Instructions,
        _ => Category::Configuration,
    }
}

fn finding(
    rule: &str,
    severity: Severity,
    subject: &str,
    file: Option<&Path>,
    detail: Option<String>,
) -> Finding {
    Finding {
        rule: rule.to_owned(),
        category: category(rule),
        severity,
        subject: subject.to_owned(),
        file: file.map(|p| p.display().to_string()),
        detail,
        session: None,
    }
}

/// Everything but the sessions, which need the derived store.
pub(crate) fn check(env: &Environment, raw: &Raw, repos: &[PathBuf]) -> Vec<Finding> {
    let mut f = vec![];
    security::check(env, raw, &mut f);
    skills::check(env, raw, &mut f);
    hooks::check(env, raw, &mut f);
    settings::check(env, raw, &mut f);
    plugins::check(env, raw, &mut f);
    let loaded = instructions::check(env, raw, &mut f);
    for repo in repos {
        instructions::check_repo(repo, &mut f);
    }
    settings::check_cost(env, raw, loaded, &mut f);
    f
}

/// Errors first, then by rule and name.
pub(crate) fn sort(f: &mut [Finding]) {
    f.sort_by(|a, b| (a.severity, &a.rule, &a.subject).cmp(&(b.severity, &b.rule, &b.subject)));
}

/// 100 minus 10 for each rule with an error and 3 for each rule with a
/// warning; a rule counts once, however many places it hits.
pub fn score(findings: &[Finding]) -> u32 {
    let mut worst: BTreeMap<&str, Severity> = BTreeMap::new();
    for f in findings {
        let s = worst.entry(&f.rule).or_insert(f.severity);
        *s = (*s).min(f.severity);
    }
    let lost = worst
        .values()
        .map(|s| match s {
            Severity::Error => 10,
            Severity::Warning => 3,
            Severity::Info => 0,
        })
        .sum();
    100u32.saturating_sub(lost)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_counts_once_at_its_worst() {
        let f = |rule: &str, severity| finding(rule, severity, "x", None, None);
        assert_eq!(score(&[]), 100);
        let many: Vec<Finding> = (0..200)
            .map(|_| f("SKL-01", Severity::Warning))
            .chain([f("SKL-01", Severity::Info), f("CFG-01", Severity::Error)])
            .collect();
        assert_eq!(score(&many), 87);
        let all: Vec<Finding> = (0..12)
            .map(|i| f(&format!("CFG-{i}"), Severity::Error))
            .collect();
        assert_eq!(score(&all), 0);
    }
}
