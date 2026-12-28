//! Which model the subagents run on (T-0086), and a way to change it: the
//! default for all of them, in Claude Code's settings, and the `model` line of
//! the user's own agent files.
//!
//! Nothing is written without a choice in the window. A copy is made first,
//! and tracr notes what was there, so each change can be taken back.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::environment::{Origin, all_fields, markdown_items};
use crate::hooks::{back_up, read_settings, replace_file, write_atomically};

/// The names Claude Code takes for a model (code.claude.com/docs/en/sub-agents,
/// read on 2026-12-27). `inherit` is for agent files only.
const MODELS: [&str; 5] = ["haiku", "sonnet", "opus", "fable", "inherit"];
const DEFAULT: &str = "CLAUDE_CODE_SUBAGENT_MODEL";

/// A change tracr made.
#[derive(Clone, Serialize, Deserialize)]
struct Change {
    /// `None`: no model was stated.
    before: Option<String>,
    set: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Notes {
    default: Option<Change>,
    /// By agent file.
    agents: BTreeMap<String, Change>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Model {
    /// `None`: none is stated.
    pub model: Option<String>,
    /// tracr set it, and nobody changed it since.
    pub ours: bool,
    /// What it was before, if `ours`.
    pub before: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Agent {
    pub name: String,
    pub path: String,
    #[serde(flatten)]
    pub model: Model,
}

#[derive(Debug, Clone, Serialize)]
pub struct Routing {
    /// For subagents that state no model, but not for Explore and Plan.
    pub default: Model,
    /// The default beats what an agent states.
    pub forced: bool,
    /// The user's own agents.
    pub agents: Vec<Agent>,
}

fn notes_path(data_dir: &Path) -> PathBuf {
    data_dir.join("agent-models.json")
}

fn notes(data_dir: &Path) -> Result<Notes> {
    match fs::read_to_string(notes_path(data_dir)) {
        Ok(t) => Ok(serde_json::from_str(&t)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Notes::default()),
        Err(e) => Err(e.into()),
    }
}

fn model(now: Option<String>, change: Option<&Change>) -> Model {
    let change = change.filter(|c| c.set == now);
    Model {
        ours: change.is_some(),
        before: change.and_then(|c| c.before.clone()),
        model: now,
    }
}

fn default_of(settings: &Value) -> Option<String> {
    settings["env"][DEFAULT].as_str().map(str::to_owned)
}

pub(crate) fn state(data_dir: &Path, roots: &[PathBuf], settings: &Path) -> Result<Routing> {
    let (v, notes) = (read_settings(settings)?, notes(data_dir)?);
    let agents = roots
        .iter()
        .flat_map(|r| markdown_items(&r.join("agents"), &Origin::User, true))
        .map(|i| Agent {
            model: model(i.fields.get("model").cloned(), notes.agents.get(&i.path)),
            name: i.name,
            path: i.path,
        })
        .collect();
    Ok(Routing {
        default: model(default_of(&v), notes.default.as_ref()),
        forced: v["env"][format!("{DEFAULT}_FORCE")]
            .as_str()
            .is_some_and(|f| !matches!(f, "" | "0" | "false")),
        agents,
    })
}

/// The change to note. One that leads back to the start needs no note, and a
/// change on top of tracr's own keeps the first state.
fn change(old: Option<&Change>, now: Option<String>, to: Option<String>) -> Option<Change> {
    let before = match old {
        Some(c) if c.set == now => c.before.clone(),
        _ => now,
    };
    (before != to).then_some(Change { before, set: to })
}

/// Writes the notes first: a change without a note could not be taken back.
fn save(data_dir: &Path, notes: &Notes, write: impl FnOnce() -> Result<()>) -> Result<()> {
    let path = notes_path(data_dir);
    let old = fs::read(&path).unwrap_or_else(|_| b"{\"agents\":{}}".to_vec());
    fs::create_dir_all(data_dir)?;
    fs::write(&path, serde_json::to_string_pretty(notes)?)?;
    write().inspect_err(|_| {
        let _ = fs::write(&path, old);
    })
}

/// Only names Claude Code knows, or the one that stood there before.
fn allowed(to: Option<&str>, before: Option<&str>) -> Result<()> {
    if to.is_some_and(|m| !MODELS.contains(&m) && Some(m) != before) {
        bail!("unknown model");
    }
    Ok(())
}

/// Sets or removes (`None`) the default model for subagents.
pub(crate) fn set_default(
    data_dir: &Path,
    settings: &Path,
    to: Option<&str>,
    now: i64,
) -> Result<()> {
    let mut v = read_settings(settings)?;
    let mut notes = notes(data_dir)?;
    let old = default_of(&v);
    let new = change(notes.default.as_ref(), old.clone(), to.map(str::to_owned));
    allowed(to, notes.default.as_ref().and_then(|c| c.before.as_deref()))?;
    if to == Some("inherit") {
        bail!("unknown model");
    }
    if old.as_deref() == to {
        return Ok(());
    }
    let root = v
        .as_object_mut()
        .ok_or_else(|| anyhow!("settings.json is not an object"))?;
    let env = root
        .entry("env")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| anyhow!("settings env is not an object"))?;
    match to {
        Some(m) => drop(env.insert(DEFAULT.to_owned(), json!(m))),
        None => drop(env.shift_remove(DEFAULT)),
    }
    if env.is_empty() {
        root.shift_remove("env");
    }
    notes.default = new;
    back_up(data_dir, settings, "agent-model", now)?;
    save(data_dir, &notes, || write_atomically(settings, &v))
}

/// Sets or removes (`None`) the model of one of the user's own agents.
pub(crate) fn set_agent(
    data_dir: &Path,
    roots: &[PathBuf],
    path: &str,
    to: Option<&str>,
    now: i64,
) -> Result<()> {
    let agent = roots
        .iter()
        .flat_map(|r| markdown_items(&r.join("agents"), &Origin::User, true))
        .find(|i| i.path == path)
        .ok_or_else(|| anyhow!("not one of your agents"))?;
    let mut notes = notes(data_dir)?;
    let old = notes.agents.get(path);
    allowed(to, old.and_then(|c| c.before.as_deref()))?;
    let stated = agent.fields.get("model").cloned();
    if stated.as_deref() == to {
        return Ok(());
    }
    let file = Path::new(path);
    let text = fs::read_to_string(file)?;
    let new = with_model(&text, to)?;
    // Whatever the text looks like: the reader must see the new model and
    // everything else as before.
    let (mut want, got) = (all_fields(&text), all_fields(&new));
    match to {
        Some(m) => drop(want.insert("model".to_owned(), m.to_owned())),
        None => drop(want.remove("model")),
    }
    if want != got {
        bail!("the head of this file cannot be changed safely");
    }
    let changed = change(old, stated, to.map(str::to_owned));
    match changed {
        Some(c) => drop(notes.agents.insert(path.to_owned(), c)),
        None => drop(notes.agents.remove(path)),
    }
    let dir = data_dir.join("backups");
    fs::create_dir_all(&dir)?;
    let stem = file.file_stem().context("agent file")?.to_string_lossy();
    fs::copy(file, dir.join(format!("claude-agent.{stem}.{now}.md")))?;
    save(data_dir, &notes, || replace_file(file, &new))
}

/// The text with another `model` line in its head; every other byte stays.
fn with_model(text: &str, to: Option<&str>) -> Result<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let end = lines
        .iter()
        .skip(1)
        .position(|l| l.trim_end() == "---")
        .map(|i| i + 1)
        .filter(|_| lines[0].trim_end() == "---")
        .ok_or_else(|| anyhow!("the file has no head to state a model in"))?;
    let newline = if lines[0].ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let at = lines[1..end]
        .iter()
        .position(|l| l.split_once(':').is_some_and(|(k, _)| k == "model"))
        .map(|i| i + 1);
    // A value that goes on in the next line.
    if at.is_some_and(|i| lines[i + 1].starts_with([' ', '\t', '-']) && i + 1 < end) {
        bail!("the head of this file cannot be changed safely");
    }
    let line = to.map(|m| format!("model: {m}{newline}"));
    let mut out = String::with_capacity(text.len() + 16);
    for (i, l) in lines.iter().enumerate() {
        if Some(i) == at || (at.is_none() && i == end) {
            out.push_str(line.as_deref().unwrap_or_default());
        }
        if Some(i) != at {
            out.push_str(l);
        }
    }
    Ok(out)
}
