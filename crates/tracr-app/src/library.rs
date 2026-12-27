//! Library (T-0076): what Claude is given to read, with its text. Skills,
//! commands and agents of your repositories, memory and instruction files,
//! plans, and the canon of each repository.
//!
//! The listing carries names, titles and sizes. A text is read only when the
//! window asks for one file, is shown and then forgotten: nothing of it is
//! stored, exported or offered to the MCP server. Only files the listing (or
//! the environment) names can be read, never a path of the caller's choice.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::environment::{self, Environment, Hook, Item, McpServer, Origin};

/// More than this of one file is not shown.
const MAX_TEXT_BYTES: u64 = 512 * 1024;
/// How much of a plan is read to find its heading.
const HEAD_BYTES: u64 = 4 * 1024;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Library {
    /// Project level: `<repository>/.claude/skills` and so on.
    pub skills: Vec<Item>,
    pub commands: Vec<Item>,
    pub agents: Vec<Item>,
    pub hooks: Vec<Hook>,
    pub mcp_servers: Vec<McpServer>,
    /// Instruction files, rules and auto-memory, with their topic files.
    pub memory: Vec<Document>,
    /// Newest first.
    pub plans: Vec<Document>,
    pub canons: Vec<Canon>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    /// `CLAUDE.md` and `AGENTS.md`: loaded in every session there.
    Instructions,
    /// `rules/*.md`.
    Rule,
    /// The index of an auto-memory.
    MemoryIndex,
    /// A topic file next to the index.
    MemoryTopic,
    Plan,
}

#[derive(Debug, Clone, Serialize)]
pub struct Document {
    pub kind: DocumentKind,
    pub name: String,
    /// The repository or auto-memory folder it belongs to; `None` for your Claude folder.
    pub project: Option<String>,
    pub path: String,
    pub bytes: u64,
    pub modified_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Canon {
    pub project: String,
    pub path: String,
    pub records: Vec<CanonRecord>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CanonRecord {
    pub title: String,
    /// `choice`, `constraint`, `convention`, `gotcha`, or what the file says.
    pub kind: Option<String>,
    pub date: Option<String>,
    pub canon: bool,
    pub superseded_by: Option<String>,
    pub body: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentText {
    pub path: String,
    pub text: String,
    /// The file is longer than what is shown.
    pub cut: bool,
}

pub fn read(roots: &[PathBuf], repositories: &[PathBuf]) -> Library {
    let mut lib = Library::default();
    for root in roots.iter().filter(|r| r.is_dir()) {
        push(
            &mut lib.memory,
            DocumentKind::Instructions,
            None,
            &root.join("CLAUDE.md"),
        );
        for p in environment::md_files(&root.join("rules")) {
            push(&mut lib.memory, DocumentKind::Rule, None, &p);
        }
        for project in environment::dirs(&root.join("projects")) {
            let name = environment::file_name(&project);
            let index = project.join("memory").join("MEMORY.md");
            push(
                &mut lib.memory,
                DocumentKind::MemoryIndex,
                Some(&name),
                &index,
            );
            for p in environment::md_files(&project.join("memory")) {
                if p != index {
                    push(&mut lib.memory, DocumentKind::MemoryTopic, Some(&name), &p);
                }
            }
        }
        for p in environment::md_files(&root.join("plans")) {
            push(&mut lib.plans, DocumentKind::Plan, None, &p);
            if let (Some(plan), Some(title)) = (lib.plans.last_mut(), heading(&p)) {
                plan.name = title;
            }
        }
    }
    lib.plans.sort_by_key(|p| std::cmp::Reverse(p.modified_ms));

    for repo in repositories {
        let name = environment::file_name(repo);
        let origin = Origin::Project(name.clone());
        let claude = repo.join(".claude");
        // A home folder that is itself a repository: that is your own setup, already listed.
        if roots.contains(&claude) {
            continue;
        }
        lib.skills
            .extend(environment::skills(&claude.join("skills"), &origin, true));
        lib.commands.extend(environment::markdown_items(
            &claude.join("commands"),
            &origin,
            true,
        ));
        lib.agents.extend(environment::markdown_items(
            &claude.join("agents"),
            &origin,
            true,
        ));
        lib.mcp_servers
            .extend(environment::mcp_servers(repo, &origin, true));
        for file in ["settings.json", "settings.local.json"] {
            let path = claude.join(file);
            if let Some(v) = fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
            {
                lib.hooks
                    .extend(environment::hooks(&v, &path, &origin, true, None));
            }
        }
        for file in ["CLAUDE.md", "AGENTS.md", "CLAUDE.local.md"] {
            push(
                &mut lib.memory,
                DocumentKind::Instructions,
                Some(&name),
                &repo.join(file),
            );
        }
        for p in environment::md_files(&claude.join("rules")) {
            push(&mut lib.memory, DocumentKind::Rule, Some(&name), &p);
        }
        let path = claude.join("canon.md");
        if let Ok(t) = text(&path) {
            lib.canons.push(Canon {
                project: name,
                path: t.path,
                records: canon_records(&t.text),
            });
        }
    }
    lib
}

/// The text of one listed file.
pub fn document(env: &Environment, lib: &Library, path: &str) -> Result<DocumentText> {
    text(&listed(env, lib, path)?)
}

/// `path`, if the environment or the library lists it.
pub fn listed(env: &Environment, lib: &Library, path: &str) -> Result<PathBuf> {
    let items = [
        &env.skills,
        &env.commands,
        &env.agents,
        &lib.skills,
        &lib.commands,
        &lib.agents,
    ];
    let known = items.iter().any(|l| l.iter().any(|i| i.path == path))
        || lib.memory.iter().chain(&lib.plans).any(|d| d.path == path)
        || lib.canons.iter().any(|c| c.path == path);
    if !known {
        bail!("this file is not part of the setup tracr lists");
    }
    Ok(PathBuf::from(path))
}

fn text(path: &Path) -> Result<DocumentText> {
    let file = fs::File::open(path).context("the file can no longer be read")?;
    let cut = file.metadata()?.len() > MAX_TEXT_BYTES;
    let mut bytes = vec![];
    file.take(MAX_TEXT_BYTES).read_to_end(&mut bytes)?;
    Ok(DocumentText {
        path: path.display().to_string(),
        text: String::from_utf8_lossy(&bytes).into_owned(),
        cut,
    })
}

fn push(out: &mut Vec<Document>, kind: DocumentKind, project: Option<&str>, path: &Path) {
    let Some(meta) = fs::metadata(path).ok().filter(|m| m.is_file()) else {
        return;
    };
    out.push(Document {
        kind,
        name: environment::file_name(path),
        project: project.map(str::to_owned),
        path: path.display().to_string(),
        bytes: meta.len(),
        modified_ms: environment::modified(path),
    });
}

/// The first heading near the start of a file.
fn heading(path: &Path) -> Option<String> {
    let mut bytes = vec![];
    fs::File::open(path)
        .ok()?
        .take(HEAD_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    String::from_utf8_lossy(&bytes)
        .lines()
        .find_map(|l| l.strip_prefix("# ").map(|t| t.trim().to_owned()))
        .filter(|t| !t.is_empty())
}

/// `## Title`, a line `kind: … | date: … | status: …`, then the text.
fn canon_records(text: &str) -> Vec<CanonRecord> {
    let mut out: Vec<CanonRecord> = vec![];
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            out.push(CanonRecord {
                title: title.trim().to_owned(),
                kind: None,
                date: None,
                canon: false,
                superseded_by: None,
                body: String::new(),
            });
            continue;
        }
        let Some(r) = out.last_mut() else { continue };
        if r.kind.is_none() && r.body.is_empty() && line.trim_start().starts_with("kind:") {
            for part in line.split('|') {
                let Some((key, value)) = part.split_once(':') else {
                    continue;
                };
                let value = value.trim();
                match key.trim() {
                    "kind" => r.kind = Some(value.to_owned()),
                    "date" => r.date = Some(value.to_owned()),
                    "status" => {
                        r.canon = value == "canon";
                        r.superseded_by = value
                            .split_once("superseded by:")
                            .map(|(_, t)| t.trim().to_owned());
                    }
                    _ => {}
                }
            }
            continue;
        }
        if !(r.body.is_empty() && line.trim().is_empty()) {
            r.body.push_str(line);
            r.body.push('\n');
        }
    }
    for r in &mut out {
        r.body.truncate(r.body.trim_end().len());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canon_records_carry_kind_status_and_text() {
        let r = canon_records(
            "# Canon\nintro\n\n## A | B\nkind: choice | date: 2026-10-01 | status: canon\nWhy: x.\n\nMore.\n\n## Old\nkind: gotcha | date: 2026-10-02 | status: non-canon, superseded by: A | B\n\n## Bare\nno metadata\n",
        );
        assert_eq!(r.len(), 3);
        assert_eq!((r[0].title.as_str(), r[0].canon), ("A | B", true));
        assert_eq!(r[0].body, "Why: x.\n\nMore.");
        assert_eq!((r[1].canon, r[1].kind.as_deref()), (false, Some("gotcha")));
        assert!(r[1].superseded_by.as_deref().unwrap().starts_with('A'));
        assert_eq!(
            (r[2].kind.as_deref(), r[2].body.as_str()),
            (None, "no metadata")
        );
    }
}
