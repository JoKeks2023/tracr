//! Instruction files, auto memory and the canon.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Finding, Severity, finding, skills::is_broken};
use crate::environment::{Environment, MemoryKind, Raw, all_fields, dirs, file_name, md_files};
use crate::setup;

const LARGE_MEMORY_CHARS: usize = 40_000;
/// Only the first 200 lines or 25 KB of the auto-memory index load.
const INDEX_LINES: usize = 200;
const INDEX_BYTES: u64 = 25 * 1024;
const LONG_LINES: usize = 200;
/// An import may import, four hops deep.
const IMPORT_HOPS: usize = 4;
const RULE_FOLDERS: usize = 5;
/// Fields other tools use to tie a rule to files. Claude Code reads `paths` only.
const FOREIGN_FIELDS: [&str; 4] = ["globs", "glob", "applyTo", "path"];

/// Returns the characters of the instruction files that load in every session.
pub(super) fn check(env: &Environment, raw: &Raw, f: &mut Vec<Finding>) -> usize {
    for m in &env.memory {
        let file = Some(Path::new(&m.path));
        match m.kind {
            MemoryKind::AutoMemory if m.lines > INDEX_LINES || m.bytes > INDEX_BYTES => {
                f.push(finding(
                    "MEM-02",
                    Severity::Warning,
                    &m.name,
                    file,
                    Some(m.lines.to_string()),
                ));
            }
            MemoryKind::Global | MemoryKind::Rule if m.chars > LARGE_MEMORY_CHARS => {
                f.push(finding(
                    "MEM-01",
                    Severity::Warning,
                    &m.name,
                    file,
                    Some(m.chars.to_string()),
                ));
            }
            MemoryKind::Global if m.lines > LONG_LINES => {
                f.push(finding(
                    "INS-01",
                    Severity::Info,
                    &m.name,
                    file,
                    Some(m.lines.to_string()),
                ));
            }
            _ => {}
        }
    }
    let mut loaded = 0;
    for root in &raw.roots {
        let mut seen = BTreeSet::new();
        loaded += imports(&root.join("CLAUDE.md"), 0, &mut seen, f);
        for path in rules(&root.join("rules"), 0) {
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let name = file_name(&path);
            let fields = all_fields(&text);
            let file = Some(path.as_path());
            if is_broken(&text) {
                f.push(finding("INS-04", Severity::Warning, &name, file, None));
            } else if let Some(paths) = fields.get("paths") {
                if has_open_bracket(paths) {
                    f.push(finding("INS-03", Severity::Warning, &name, file, None));
                }
                // Loads only with matching files.
                continue;
            } else if let Some(k) = FOREIGN_FIELDS.iter().find(|k| fields.contains_key(**k)) {
                f.push(finding(
                    "INS-04",
                    Severity::Warning,
                    &name,
                    file,
                    Some((*k).to_owned()),
                ));
            }
            loaded += imports(&path, 0, &mut seen, f);
        }
    }
    loaded
}

/// Rules may be sorted into folders, also linked ones.
fn rules(dir: &Path, depth: usize) -> Vec<PathBuf> {
    let mut out = md_files(dir);
    if depth < RULE_FOLDERS {
        for d in dirs(dir) {
            out.extend(rules(&d, depth + 1));
        }
    }
    out
}

/// Follows the `@path` imports of a file, reports the missing ones and
/// returns the characters that load with it.
fn imports(path: &Path, hops: usize, seen: &mut BTreeSet<PathBuf>, f: &mut Vec<Finding>) -> usize {
    let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let Some(text) = setup::read_small(path).filter(|_| seen.insert(real)) else {
        return 0;
    };
    let text = without_comments(&text);
    let mut chars = text.chars().count();
    if hops == IMPORT_HOPS {
        return chars;
    }
    for r in setup::references(&text) {
        let target = setup::target(path.parent().unwrap_or(path), &r);
        if target.is_file() {
            chars += imports(&target, hops + 1, seen, f);
        } else if !target.exists() && !setup::is_package_name(&r) {
            f.push(finding(
                "INS-02",
                Severity::Warning,
                &file_name(path),
                Some(path),
                Some(r),
            ));
        }
    }
    chars
}

/// Claude Code removes `<!-- … -->` before it loads the file.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("<!--") {
        out.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, r)| r);
    }
    out + rest
}

/// A `[` without its `]` makes a pattern invalid; `\[` is a plain character.
fn has_open_bracket(patterns: &str) -> bool {
    // A list on one line has brackets of its own.
    let p = patterns
        .strip_prefix('[')
        .and_then(|p| p.strip_suffix(']'))
        .unwrap_or(patterns);
    let (mut open, mut escaped) = (false, false);
    for c in p.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '[' => open = true,
            ']' => open = false,
            _ => {}
        }
    }
    open
}

/// One repository: the findings of `setup`, and its canon.
pub(super) fn check_repo(repo: &Path, f: &mut Vec<Finding>) {
    let name = file_name(repo);
    for s in setup::inspect(repo).findings {
        let severity = if s.severity == "warning" {
            Severity::Warning
        } else {
            Severity::Info
        };
        let rule = s.rule.split('@').next().unwrap_or(s.rule);
        f.push(finding(rule, severity, &name, Some(repo), s.path));
    }
    let canon = repo.join(".claude").join("canon.md");
    let Some(text) = setup::read_small(&canon) else {
        return;
    };
    let file = Some(canon.as_path());
    if !repo
        .join(".claude")
        .join("rules")
        .join("canon.md")
        .is_file()
    {
        f.push(finding("CAN-01", Severity::Warning, &name, file, None));
    }
    // Files git already tracks are not reported as ignored.
    let ignored = Command::new("git")
        .args([
            "-c",
            "core.fsmonitor=false",
            "check-ignore",
            "-q",
            ".claude/canon.md",
        ])
        .env("GIT_OPTIONAL_LOCKS", "0")
        .current_dir(repo)
        .output()
        .is_ok_and(|o| o.status.code() == Some(0));
    if ignored {
        f.push(finding("CAN-02", Severity::Warning, &name, file, None));
    }
    let (malformed, dangling) = records(&text);
    for (rule, list) in [("CAN-03", malformed), ("CAN-04", dangling)] {
        if !list.is_empty() {
            let list: Vec<String> = list.iter().map(usize::to_string).collect();
            f.push(finding(
                rule,
                Severity::Warning,
                &name,
                file,
                Some(list.join(", ")),
            ));
        }
    }
}

/// Numbers of the canon records without a complete line of facts, and of
/// those that name a newer record which does not exist.
fn records(text: &str) -> (Vec<usize>, Vec<usize>) {
    let mut list: Vec<(&str, Option<&str>)> = vec![];
    let mut fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        } else if fence {
            continue;
        } else if let Some(title) = line.strip_prefix("## ") {
            list.push((title.trim(), None));
        } else if let Some((_, facts @ None)) = list.last_mut()
            && !line.trim().is_empty()
        {
            // The line right below the title, or the record has none.
            *facts = Some(line);
        }
    }
    let titles: BTreeSet<&str> = list.iter().map(|(t, _)| *t).collect();
    let (mut malformed, mut dangling) = (vec![], vec![]);
    for (i, (_, facts)) in list.iter().enumerate() {
        let get = |key: &str| {
            (*facts)?
                .split('|')
                .find_map(|p| p.trim().strip_prefix(key)?.strip_prefix(':').map(str::trim))
        };
        let kind = get("kind")
            .is_some_and(|k| ["choice", "constraint", "convention", "gotcha"].contains(&k));
        let date = get("date").is_some_and(|d| {
            d.len() == 10
                && d.bytes().enumerate().all(|(i, b)| {
                    if i == 4 || i == 7 {
                        b == b'-'
                    } else {
                        b.is_ascii_digit()
                    }
                })
        });
        // The title of the newer record may contain a `|`.
        let status = facts
            .and_then(|l| l.split_once("status:"))
            .map(|(_, s)| s.trim());
        let newer = status
            .and_then(|s| s.strip_prefix("non-canon, superseded by:"))
            .map(str::trim);
        if !kind || !date || !(status == Some("canon") || newer.is_some_and(|n| !n.is_empty())) {
            malformed.push(i + 1);
        } else if newer.is_some_and(|n| !titles.contains(n)) {
            dangling.push(i + 1);
        }
    }
    (malformed, dangling)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canon_records_are_judged_by_their_line_of_facts() {
        let good = "# Canon\n\n## A\nkind: choice | date: 2026-10-01 | status: canon\nx\n\n\
                    ## B\nkind: gotcha | date: 2026-10-02 | status: non-canon, superseded by: A\ny\n";
        assert_eq!(records(good), (vec![], vec![]));
        let bad = "## A\nJust text.\n\n## B\nkind: idea | date: 2026-10-01 | status: canon\n\n\
                   ## C\nkind: choice | date: soon | status: canon\n\n\
                   ## D\nkind: choice | date: 2026-10-01 | status: non-canon\n\n\
                   ## E\nkind: choice | date: 2026-10-01 | status: non-canon, superseded by: Gone\n\n\
                   ```\n## Not a record\n```\n";
        assert_eq!(records(bad), (vec![1, 2, 3, 4], vec![5]));
    }

    #[test]
    fn brackets_in_path_patterns() {
        for bad in ["photos [2024/**", "src/**, a[b"] {
            assert!(has_open_bracket(bad), "{bad}");
        }
        for fine in [
            "src/**/*.{ts,tsx}",
            "[\"src/**\", \"lib/[ab].ts\"]",
            "photos \\[2024/**",
        ] {
            assert!(!has_open_bracket(fine), "{fine}");
        }
    }
}
