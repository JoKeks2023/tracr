//! What agents did and cost per target (T-0045, cost model §6).
//!
//! Usage follows the binding of its session, or of the session's repository,
//! that is valid **when the record starts** (OQ-P-17). It is the rule human
//! time follows, so a binding moves both from the same instant on. Without a
//! binding, the repository stands in, or the project it is mapped to.
//! Bindings that disagree give one `conflicting` row: nothing is split and no
//! target gets it (attribution §3).
//!
//! Corrections and manual entries act on human time only and move nothing
//! here (AT-10). Every record is in exactly one row, so the rows add up to
//! the cost of the session list they are made from.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;

use crate::bindings::{BindingConfig, Subject};
use crate::day::{CostView, SessionDay, SessionList, UsageLine, target_label, union_ms};
use crate::projects::ProjectConfig;

/// The part of a session that counts for one target.
#[derive(Debug, Clone, Serialize)]
pub struct TargetSession {
    pub session_id: String,
    /// False when other parts of the session count for other targets.
    pub whole: bool,
    /// Added up over the session's agents.
    pub agent_ms: i64,
    /// Time in which at least one of its agents ran.
    pub elapsed_ms: i64,
    pub usage: Vec<UsageLine>,
    /// Estimated API cost of the identified usage.
    pub cost: CostView,
    pub last_at: Option<i64>,
    #[serde(skip)]
    runs: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TargetEntry {
    /// A target key, `conflicting` or `unattributed`.
    pub key: String,
    /// `project`, `category`, `label`, `repository`, `conflicting` or `unattributed`.
    pub kind: &'static str,
    /// Empty for `conflicting`, `unattributed` and a deleted project.
    pub label: String,
    pub agent_ms: i64,
    pub elapsed_ms: i64,
    pub cost: CostView,
    pub last_at: Option<i64>,
    pub sessions: Vec<TargetSession>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TargetOverview {
    pub from: String,
    pub to: String,
    pub timezone: String,
    /// Highest cost first; `conflicting` and `unattributed` last.
    pub entries: Vec<TargetEntry>,
    pub pricing: crate::pricing::PricingInfo,
}

/// Which row a session's activity at `at` belongs to.
fn key_at(
    s: &SessionDay,
    subjects: &[Subject],
    at: i64,
    bindings: &BindingConfig,
    projects: &ProjectConfig,
) -> String {
    let bound: BTreeSet<&str> = bindings
        .active_at(subjects, at)
        .into_iter()
        .map(|b| b.target.as_str())
        .collect();
    match (bound.len(), &s.repository) {
        (0, None) => "unattributed".to_owned(),
        (0, Some(repo)) => match projects.repository_projects.get(repo) {
            Some(id) if projects.projects.iter().any(|p| &p.id == id) => format!("project:{id}"),
            _ => format!("repository:{repo}"),
        },
        (1, _) => bound.into_iter().next().unwrap_or_default().to_owned(),
        _ => "conflicting".to_owned(),
    }
}

fn kind_and_label(key: &str, projects: &ProjectConfig) -> (&'static str, String) {
    match key.split_once(':') {
        None if key == "conflicting" => ("conflicting", String::new()),
        None => ("unattributed", String::new()),
        Some(("project", id)) => {
            let project = projects.projects.iter().find(|p| p.id == id);
            (
                "project",
                project.map(|p| p.name.clone()).unwrap_or_default(),
            )
        }
        Some(("repository", _)) => ("repository", target_label(key)),
        Some(("category", _)) => ("category", target_label(key)),
        Some(_) => ("label", target_label(key)),
    }
}

/// Groups the sessions of `list`, which covers `[start, end)`, by target.
pub fn overview(
    conn: &Connection,
    list: &SessionList,
    (start, end): (i64, i64),
    bindings: &BindingConfig,
    projects: &ProjectConfig,
) -> Result<TargetOverview> {
    let revision = &crate::pricing::bundled().revision;
    let mut by: BTreeMap<String, Vec<TargetSession>> = BTreeMap::new();
    for s in &list.sessions {
        let mut subjects = vec![Subject::Session(s.native_session_id.clone())];
        subjects.extend(s.repository.clone().map(Subject::Repository));
        // The target can change only where a binding starts or ends.
        let mut cuts: Vec<i64> = bindings
            .bindings
            .iter()
            .filter(|b| subjects.contains(&b.subject))
            .flat_map(|b| std::iter::once(b.valid_from).chain(b.valid_to))
            .filter(|&t| t > start && t < end)
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        cuts.push(end);

        let mut parts: BTreeMap<String, TargetSession> = BTreeMap::new();
        let mut from = start;
        for to in cuts {
            let mut runs = Vec::new();
            let mut agent_ms = 0;
            for a in &s.actors {
                let mine: Vec<(i64, i64)> = a
                    .segments
                    .iter()
                    .map(|g| (g.start.max(from), g.end.min(to)))
                    .filter(|(a, b)| a < b)
                    .collect();
                agent_ms += union_ms(mine.clone());
                runs.extend(mine);
            }
            let usage = if (from, to) == (start, end) {
                s.usage.clone()
            } else {
                // A record that ends after the cut still counts where it starts.
                crate::day::usage_lines(conn, &s.session_id, (from, to), end, revision)?
            };
            let whole = (from, to) == (start, end);
            let key = key_at(s, &subjects, from, bindings, projects);
            from = to;
            if !whole && runs.is_empty() && usage.is_empty() {
                continue;
            }
            let p = parts.entry(key).or_insert_with(|| TargetSession {
                session_id: s.session_id.clone(),
                whole: true,
                agent_ms: 0,
                elapsed_ms: 0,
                usage: Vec::new(),
                cost: CostView::default(),
                last_at: None,
                runs: Vec::new(),
            });
            p.agent_ms += agent_ms;
            for u in usage.iter().filter(|u| u.identified) {
                p.cost.absorb(&u.cost);
            }
            p.usage.extend(usage);
            p.last_at = p.last_at.max(runs.iter().map(|r| r.1).max());
            p.runs.extend(runs);
        }
        let split = parts.len() > 1;
        for (key, mut p) in parts {
            p.whole = !split;
            p.elapsed_ms = union_ms(p.runs.clone());
            p.last_at = p.last_at.or(s.last_evidence_at.filter(|_| !split));
            by.entry(key).or_default().push(p);
        }
    }
    let mut entries: Vec<TargetEntry> = by
        .into_iter()
        .map(|(key, sessions)| {
            let (kind, label) = kind_and_label(&key, projects);
            let mut cost = CostView::default();
            for s in &sessions {
                cost.absorb(&s.cost);
            }
            TargetEntry {
                kind,
                label,
                agent_ms: sessions.iter().map(|s| s.agent_ms).sum(),
                elapsed_ms: union_ms(sessions.iter().flat_map(|s| s.runs.clone()).collect()),
                cost,
                last_at: sessions.iter().filter_map(|s| s.last_at).max(),
                sessions,
                key,
            }
        })
        .collect();
    let open = |e: &TargetEntry| matches!(e.kind, "conflicting" | "unattributed");
    entries.sort_by(|a, b| {
        open(a)
            .cmp(&open(b))
            .then(b.cost.amount_nano.cmp(&a.cost.amount_nano))
            .then(b.elapsed_ms.cmp(&a.elapsed_ms))
            .then(a.key.cmp(&b.key))
    });
    Ok(TargetOverview {
        from: list.from.clone(),
        to: list.to.clone(),
        timezone: list.timezone.clone(),
        entries,
        pricing: list.pricing.clone(),
    })
}
