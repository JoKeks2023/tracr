//! Safeguards (T-0085): groups of permission rules the user can switch on, one
//! by one, in Claude Code's own settings.
//!
//! Nothing is written without a click. A copy of the settings is made before
//! every change. tracr notes which rules it added, so switching a safeguard
//! off removes those and never a rule the user wrote.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::hooks::{back_up, read_settings, write_atomically};

/// A group of rules for one list of the permissions.
struct Baseline {
    id: &'static str,
    list: &'static str,
    rules: &'static [&'static str],
}

/// Patterns as in code.claude.com/docs/en/permissions, read on 2026-12-27: in
/// the user's settings `//` starts at the root of the disk, so the rules hold
/// in every project.
const BASELINE: [Baseline; 7] = [
    Baseline {
        id: "env_files",
        list: "deny",
        rules: &[
            "Read(//**/.env)",
            "Read(//**/.env.local)",
            "Read(//**/.env.*.local)",
            "Read(//**/.env.production)",
        ],
    },
    Baseline {
        id: "ssh_keys",
        list: "deny",
        rules: &["Read(~/.ssh/id_*)", "Read(~/.gnupg/**)"],
    },
    Baseline {
        id: "access_data",
        list: "deny",
        rules: &[
            "Read(~/.aws/credentials)",
            "Read(~/.config/gcloud/**)",
            "Read(~/.config/gh/hosts.yml)",
            "Read(~/.kube/config)",
            "Read(~/.netrc)",
            "Read(~/.npmrc)",
        ],
    },
    Baseline {
        id: "force_push",
        list: "ask",
        rules: &["Bash(git push --force *)", "Bash(git push -f *)"],
    },
    Baseline {
        id: "lost_changes",
        list: "ask",
        rules: &["Bash(git reset --hard *)", "Bash(git clean *)"],
    },
    Baseline {
        id: "delete",
        list: "ask",
        rules: &["Bash(rm -rf *)", "Bash(rm -fr *)", "Bash(rm -r *)"],
    },
    Baseline {
        id: "admin",
        list: "ask",
        rules: &["Bash(sudo *)"],
    },
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rule {
    pub rule: String,
    /// It is in the settings, in this list or in a stricter one.
    pub set: bool,
    /// tracr added it.
    pub ours: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Safeguard {
    pub id: String,
    /// `deny` or `ask`.
    pub list: String,
    pub rules: Vec<Rule>,
}

/// What tracr added.
#[derive(Default, Serialize, Deserialize)]
struct Added {
    /// The settings file it was added to.
    file: PathBuf,
    /// By list of the permissions.
    rules: BTreeMap<String, Vec<String>>,
}

fn notes(data_dir: &Path) -> PathBuf {
    data_dir.join("safeguards.json")
}

fn added(data_dir: &Path) -> Result<Added> {
    match fs::read_to_string(notes(data_dir)) {
        Ok(t) => Ok(serde_json::from_str(&t)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Added::default()),
        Err(e) => Err(e.into()),
    }
}

fn has(settings: &Value, list: &str, rule: &str) -> bool {
    settings["permissions"][list]
        .as_array()
        .is_some_and(|l| l.iter().any(|r| r == rule))
}

/// Every safeguard and which of its rules are in the settings.
pub fn state(data_dir: &Path, settings: &Path) -> Result<Vec<Safeguard>> {
    let (v, added) = (read_settings(settings)?, added(data_dir)?);
    let state = |b: &Baseline| Safeguard {
        id: b.id.to_owned(),
        list: b.list.to_owned(),
        rules: b
            .rules
            .iter()
            .map(|r| Rule {
                rule: (*r).to_owned(),
                set: has(&v, b.list, r) || has(&v, "deny", r),
                ours: added
                    .rules
                    .get(b.list)
                    .is_some_and(|l| l.iter().any(|a| a == r)),
            })
            .collect(),
    };
    Ok(BASELINE.iter().map(state).collect())
}

/// Rules tracr added that are gone from the settings (in no list any more), and
/// the file. Only looked at if the file is in one of the approved folders.
pub(crate) fn missing(data_dir: &Path, roots: &[PathBuf]) -> Option<(PathBuf, Vec<String>)> {
    let added = added(data_dir).ok()?;
    // The folder, not the file: the file may be a link to somewhere else.
    let folder = added.file.parent()?.canonicalize().ok()?;
    if !roots
        .iter()
        .any(|r| r.canonicalize().is_ok_and(|r| r == folder))
    {
        return None;
    }
    let v = read_settings(&added.file).ok()?;
    let gone = added.rules.iter().flat_map(|(list, rules)| {
        rules
            .iter()
            .filter(|r| !has(&v, list, r) && !has(&v, "deny", r))
            .cloned()
    });
    Some((added.file.clone(), gone.collect()))
}

/// Switches one safeguard on or off. Off takes back only what tracr added.
pub fn set(data_dir: &Path, settings: &Path, id: &str, on: bool, now: i64) -> Result<()> {
    let b = BASELINE
        .iter()
        .find(|b| b.id == id)
        .ok_or_else(|| anyhow!("unknown safeguard"))?;
    let mut v = read_settings(settings)?;
    let mut added = added(data_dir)?;
    added.file = settings.to_owned();
    let ours = added.rules.entry(b.list.to_owned()).or_default();
    if on {
        let root = v
            .as_object_mut()
            .ok_or_else(|| anyhow!("settings.json is not an object"))?;
        let permissions = root.entry("permissions").or_insert_with(|| json!({}));
        let denied: Vec<Value> = permissions["deny"].as_array().cloned().unwrap_or_default();
        let list = permissions
            .as_object_mut()
            .ok_or_else(|| anyhow!("settings permissions is not an object"))?
            .entry(b.list)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| anyhow!("settings permissions.{} is not a list", b.list))?;
        for rule in b.rules {
            if !list.iter().chain(&denied).any(|r| r == rule) {
                list.push(json!(rule));
                if !ours.iter().any(|r| r == rule) {
                    ours.push((*rule).to_owned());
                }
            }
        }
    } else {
        let taken: Vec<String> = ours
            .extract_if(.., |r| b.rules.contains(&r.as_str()))
            .collect();
        if taken.is_empty() {
            bail!("tracr added none of these rules");
        }
        let list = v.pointer_mut(&format!("/permissions/{}", b.list));
        if let Some(list) = list.and_then(Value::as_array_mut) {
            list.retain(|r| !taken.iter().any(|t| r == t));
        }
    }
    back_up(data_dir, settings, "safeguards", now)?;
    // Noted first: a rule without a note could not be taken back.
    let note = notes(data_dir);
    let before = fs::read(&note).ok();
    fs::write(&note, serde_json::to_string_pretty(&added)?)?;
    if let Err(e) = write_atomically(settings, &v) {
        match before {
            Some(b) => fs::write(&note, b)?,
            None => fs::write(&note, "{}")?,
        }
        return Err(e);
    }
    Ok(())
}
