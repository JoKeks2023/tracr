//! Plugins and the MCP servers they bring.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{Finding, Severity, finding};
use crate::environment::{Environment, Origin, Plugin, Raw};

/// Keys of a manifest or a marketplace entry that name a component.
const COMPONENT_KEYS: [&str; 13] = [
    "commands",
    "agents",
    "skills",
    "hooks",
    "mcpServers",
    "lspServers",
    "outputStyles",
    "workflows",
    "themes",
    "monitors",
    "channels",
    "experimental",
    "dependencies",
];
/// Where components are without a key.
const COMPONENT_PLACES: [&str; 12] = [
    "SKILL.md",
    "skills",
    "commands",
    "agents",
    "hooks/hooks.json",
    ".mcp.json",
    ".lsp.json",
    "output-styles",
    "workflows",
    "themes",
    "monitors/monitors.json",
    "bin",
];

fn json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// What the plugin's marketplace says about it; `None` when that cannot be read.
fn marketplace_entry(raw: &Raw, p: &Plugin) -> Option<Value> {
    raw.roots.iter().find_map(|root| {
        let dir = root.join("plugins");
        let place = json(&dir.join("known_marketplaces.json"))
            .and_then(|v| {
                Some(PathBuf::from(
                    v.get(&p.marketplace)?.get("installLocation")?.as_str()?,
                ))
            })
            .unwrap_or_else(|| dir.join("marketplaces").join(&p.marketplace));
        let list = if place.is_file() {
            json(&place)?
        } else {
            json(&place.join(".claude-plugin").join("marketplace.json"))?
        };
        list.get("plugins")?
            .as_array()?
            .iter()
            .find(|e| e["name"] == p.name)
            .cloned()
    })
}

fn is_filled(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn has_components(dir: &Path, sources: &[&Value]) -> bool {
    COMPONENT_PLACES.iter().any(|p| {
        let p = dir.join(p);
        p.is_file() || fs::read_dir(p).is_ok_and(|mut d| d.next().is_some())
    }) || sources.iter().any(|s| {
        COMPONENT_KEYS
            .iter()
            .any(|k| s.get(k).is_some_and(is_filled))
    })
}

/// `name`, `name@marketplace` or an object; without a marketplace it is the plugin's own.
fn dependencies(source: &Value, own: &str) -> Vec<String> {
    source["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let name = d.as_str().or_else(|| d["name"].as_str())?;
            Some(match (name.contains('@'), d["marketplace"].as_str()) {
                (true, _) => name.to_owned(),
                (false, m) => format!("{name}@{}", m.unwrap_or(own)),
            })
        })
        .collect()
}

pub(super) fn check(env: &Environment, raw: &Raw, f: &mut Vec<Finding>) {
    let on: BTreeSet<&str> = env
        .plugins
        .iter()
        .filter(|p| p.enabled)
        .map(|p| p.id.as_str())
        .collect();
    let mut needs: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for p in &env.plugins {
        let dir = p.path.as_deref().map(Path::new);
        match dir {
            None if p.enabled => f.push(finding("PLG-01", Severity::Error, &p.id, None, None)),
            Some(d) if !d.is_dir() => {
                f.push(finding("PLG-02", Severity::Error, &p.id, dir, None));
            }
            Some(_) if !p.enabled => {
                f.push(finding("PLG-03", Severity::Info, &p.id, dir, None));
            }
            _ => {}
        }
        let Some(dir) = dir.filter(|d| p.enabled && d.is_dir()) else {
            continue;
        };
        let file = dir.join(".claude-plugin").join("plugin.json");
        let manifest = json(&file);
        if file.is_file() && !manifest.as_ref().is_some_and(|m| m["name"].is_string()) {
            f.push(finding("PLG-07", Severity::Error, &p.id, Some(&file), None));
            continue;
        }
        let manifest = manifest.unwrap_or_default();
        let entry = marketplace_entry(raw, p);
        let mut deps = dependencies(&manifest, &p.marketplace);
        if let Some(e) = &entry {
            deps.extend(dependencies(e, &p.marketplace));
            // Some plugins are described in their marketplace only, so this needs it.
            if !has_components(dir, &[&manifest, e]) {
                f.push(finding("PLG-06", Severity::Info, &p.id, Some(dir), None));
            }
        }
        deps.sort();
        deps.dedup();
        for d in deps.iter().filter(|d| !on.contains(d.as_str())) {
            f.push(finding(
                "PLG-04",
                Severity::Error,
                &p.id,
                Some(&file),
                Some(d.clone()),
            ));
        }
        needs.insert(&p.id, deps);
    }
    for circle in circles(&needs) {
        let names: Vec<&str> = circle
            .iter()
            .map(|id| id.split('@').next().unwrap_or(id))
            .collect();
        f.push(finding(
            "PLG-05",
            Severity::Info,
            &names.join(" + "),
            None,
            None,
        ));
    }
    // Claude Code connects once to what is the same server, whatever its name.
    let mut servers: BTreeMap<String, (&str, usize)> = BTreeMap::new();
    for s in env.mcp_servers.iter().filter(|s| s.active) {
        let owner = match &s.origin {
            Origin::Plugin(id) if s.endpoint.0.contains("CLAUDE_PLUGIN_ROOT") => id.as_str(),
            _ => "",
        };
        servers
            .entry(format!("{owner}\n{}", s.endpoint.0))
            .or_insert((&s.name, 0))
            .1 += 1;
    }
    for (name, n) in servers.into_values().filter(|(_, n)| *n > 1) {
        f.push(finding(
            "MCP-01",
            Severity::Info,
            name,
            None,
            Some(n.to_string()),
        ));
    }
}

/// Groups of plugins that need each other, directly or through others.
fn circles<'a>(needs: &BTreeMap<&'a str, Vec<String>>) -> Vec<Vec<&'a str>> {
    let reach = |from: &str| -> BTreeSet<&'a str> {
        let mut seen = BTreeSet::new();
        let mut next: Vec<&str> = vec![from];
        while let Some(id) = next.pop() {
            for d in needs.get(id).into_iter().flatten() {
                if let Some((known, _)) = needs.get_key_value(d.as_str())
                    && seen.insert(*known)
                {
                    next.push(known);
                }
            }
        }
        seen
    };
    let all: BTreeMap<&'a str, BTreeSet<&'a str>> =
        needs.keys().map(|id| (*id, reach(id))).collect();
    let mut out: Vec<Vec<&'a str>> = vec![];
    for (id, reached) in &all {
        if reached.contains(id) && !out.iter().any(|c| c.contains(id)) {
            out.push(
                reached
                    .iter()
                    .filter(|o| all[**o].contains(id))
                    .copied()
                    .collect(),
            );
        }
    }
    out
}
