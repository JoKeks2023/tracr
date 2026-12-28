//! Skills, commands and agents.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::Value;

use super::{Finding, Severity, finding};
use crate::environment::{Environment, Item, Origin, Raw, all_fields, file_name};

const LARGE_COMMAND_BYTES: u64 = 20 * 1024;
/// Description and `when_to_use` are cut here (`skillListingMaxDescChars`).
const DESCRIPTION_CHARS: usize = 1536;
const SHORT_DESCRIPTION: usize = 40;
const SKILL_LINES: usize = 500;
/// The list of skills gets 1 % of the context window. The documentation gives
/// 8,000 characters for 200K tokens; 1M tokens are five times that.
const LISTING_SMALL: f64 = 8_000.0;
const LISTING_LARGE: f64 = 40_000.0;

pub(super) fn check(env: &Environment, raw: &Raw, f: &mut Vec<Finding>) {
    let max = setting(raw, "skillListingMaxDescChars")
        .and_then(Value::as_u64)
        .map_or(DESCRIPTION_CHARS, |n| n as usize);
    for s in &env.skills {
        skill(s, max, f);
    }
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for s in env.skills.iter().filter(|s| s.active) {
        *seen.entry(s.name.as_str()).or_default() += 1;
    }
    for (name, n) in seen.into_iter().filter(|(_, n)| *n > 1) {
        f.push(finding(
            "SKL-04",
            Severity::Info,
            name,
            None,
            Some(n.to_string()),
        ));
    }
    let listed = listing(env, raw);
    let (small, large) = listing_budget(raw);
    if listed as f64 > small {
        let severity = if listed as f64 > large {
            Severity::Warning
        } else {
            Severity::Info
        };
        f.push(finding(
            "SKL-10",
            severity,
            "skills",
            None,
            Some(listed.to_string()),
        ));
    }
    for c in &env.commands {
        let file = Some(Path::new(&c.path));
        if c.bytes > LARGE_COMMAND_BYTES {
            f.push(finding(
                "CMD-01",
                Severity::Warning,
                &c.name,
                file,
                Some(c.bytes.to_string()),
            ));
        }
        if fs::read_to_string(&c.path).is_ok_and(|t| is_broken(&t)) {
            f.push(finding("SKL-05", Severity::Warning, &c.name, file, None));
        }
    }
    for a in &env.agents {
        let Ok(text) = fs::read_to_string(&a.path) else {
            continue;
        };
        let file = Some(Path::new(&a.path));
        let named = a.fields.contains_key("name");
        // A file without a block is documentation beside the agents. A plugin's
        // agent without a name still loads, under its file name.
        let lost = match a.origin {
            Origin::User | Origin::Project(_) => {
                text.starts_with("---") && (!named || a.description.is_none())
            }
            Origin::Plugin(_) => named && a.description.is_none(),
        };
        if lost {
            f.push(finding("AGT-01", Severity::Error, &a.name, file, None));
        }
        if is_broken(&text) {
            f.push(finding("SKL-05", Severity::Warning, &a.name, file, None));
        }
    }
}

fn skill(s: &Item, max: usize, f: &mut Vec<Finding>) {
    let path = Path::new(&s.path);
    let file = Some(path);
    let text = fs::read_to_string(path).unwrap_or_default();
    let fields = all_fields(&text);
    let folder = path.parent().map(file_name).unwrap_or_default();
    let broken = is_broken(&text);
    if broken {
        f.push(finding("SKL-05", Severity::Warning, &s.name, file, None));
    } else if s.description.is_none() {
        f.push(finding("SKL-01", Severity::Warning, &s.name, file, None));
    }
    if s.fields.get("name").is_some_and(|n| *n != folder) {
        f.push(finding(
            "SKL-02",
            Severity::Info,
            &s.name,
            file,
            Some(folder.clone()),
        ));
    }
    let extra = fields.get("when_to_use").map_or(0, |w| w.chars().count());
    let length = s.description.as_ref().map_or(0, |d| d.chars().count());
    if length + extra > max {
        let n = (length + extra).to_string();
        f.push(finding("SKL-03", Severity::Warning, &s.name, file, Some(n)));
    }
    // The rest is about writing a skill well, which only its author can do.
    if s.origin != Origin::User || broken {
        return;
    }
    let name = s.fields.get("name").unwrap_or(&folder);
    if is_refused(name) {
        f.push(finding("SKL-06", Severity::Warning, &folder, file, None));
    } else if !is_plain_name(name) {
        f.push(finding("SKL-06", Severity::Info, &folder, file, None));
    }
    if let Some(d) = &s.description
        && !is_manual(&fields)
        && extra == 0
        && (length < SHORT_DESCRIPTION || !says_when(d))
    {
        f.push(finding(
            "SKL-07",
            Severity::Info,
            &s.name,
            file,
            Some(length.to_string()),
        ));
    }
    if s.lines > SKILL_LINES {
        f.push(finding(
            "SKL-08",
            Severity::Info,
            &s.name,
            file,
            Some(s.lines.to_string()),
        ));
    }
    let dir = path.parent().unwrap_or(path);
    if let Some(link) = links(&text).into_iter().find(|l| !dir.join(l).exists()) {
        f.push(finding(
            "SKL-09",
            Severity::Warning,
            &s.name,
            file,
            Some(link),
        ));
    }
}

/// The value of a key, `settings.local.json` before `settings.json`.
fn setting<'a>(raw: &'a Raw, key: &str) -> Option<&'a Value> {
    raw.settings
        .iter()
        .rev()
        .find_map(|s| s.value.as_ref()?.get(key))
}

fn is_manual(fields: &BTreeMap<String, String>) -> bool {
    fields
        .get("disable-model-invocation")
        .is_some_and(|v| ["true", "yes", "on", "1"].contains(&v.to_ascii_lowercase().as_str()))
}

/// Characters of the skill list Claude gets, before Claude Code shortens it.
/// Skills that come with Claude Code are not in it.
pub(super) fn listing(env: &Environment, raw: &Raw) -> usize {
    let max = setting(raw, "skillListingMaxDescChars")
        .and_then(Value::as_u64)
        .map_or(DESCRIPTION_CHARS, |n| n as usize);
    let overrides = setting(raw, "skillOverrides");
    env.skills
        .iter()
        .filter(|s| s.active)
        .map(|s| {
            let name = s.name.chars().count();
            let state = match s.origin {
                Origin::User | Origin::Project(_) => {
                    overrides.and_then(|o| o.get(&s.name)?.as_str())
                }
                Origin::Plugin(_) => None,
            };
            match state {
                Some("off" | "user-invocable-only") => return 0,
                Some("name-only") => return name,
                _ => {}
            }
            let fields = fs::read_to_string(&s.path)
                .map(|t| all_fields(&t))
                .unwrap_or_default();
            if is_manual(&fields) {
                return 0;
            }
            let text = s.description.as_ref().map_or(0, |d| d.chars().count())
                + fields.get("when_to_use").map_or(0, |w| w.chars().count());
            name + text.min(max)
        })
        .sum()
}

/// What fits into the list with a 200K and with a 1M context window.
pub(super) fn listing_budget(raw: &Raw) -> (f64, f64) {
    let fixed = setting(raw, "env").and_then(|e| {
        e.get("SLASH_COMMAND_TOOL_CHAR_BUDGET")?
            .as_str()?
            .parse::<f64>()
            .ok()
    });
    if let Some(n) = fixed {
        return (n, n);
    }
    let share = setting(raw, "skillListingBudgetFraction")
        .and_then(Value::as_f64)
        .filter(|x| *x > 0.0 && *x <= 1.0)
        .unwrap_or(0.01);
    (LISTING_SMALL * share / 0.01, LISTING_LARGE * share / 0.01)
}

/// A `---` block that never ends, or one that does not start on the first
/// line: Claude Code reads no field of either.
pub(super) fn is_broken(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim_end);
    match lines.next() {
        Some("---") => !lines.any(|l| l == "---"),
        Some("") => {
            let mut rest = lines.skip_while(|l| l.is_empty());
            rest.next() == Some("---")
                && rest.next().is_some_and(|l| {
                    l.split_once(':').is_some_and(|(k, _)| {
                        !k.is_empty()
                            && k.chars()
                                .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
                    })
                })
        }
        _ => false,
    }
}

/// Claude Code does not take a name with one of these characters.
fn is_refused(name: &str) -> bool {
    name.trim() != name
        || name.contains("  ")
        || name.chars().any(|c| {
            c.is_control()
                || matches!(c, '<' | '>')
                || (c.is_whitespace() && c != ' ')
                // Without width, changing the direction, private use.
                || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{E000}'..='\u{F8FF}')
        })
}

/// Lower case letters, digits and single hyphens, as the Agent Skills format asks for.
fn is_plain_name(name: &str) -> bool {
    name.len() <= 64
        && name.split('-').all(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn says_when(description: &str) -> bool {
    let d = description.to_lowercase();
    [
        "when", "if ", "before", "after", "during", "while", "use ", "for ", "trigger", "wenn",
        "sobald", "falls ", "bevor", "nach ", "beim ", "bei ", "für ", "nutze", "verwende",
    ]
    .iter()
    .any(|w| d.contains(w))
}

/// Targets of Markdown links to files below the skill's folder, outside code.
fn links(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        // Every second piece between backticks is code.
        for plain in line.split('`').step_by(2) {
            for rest in plain.split("](").skip(1) {
                let Some((target, _)) = rest.split_once(')') else {
                    continue;
                };
                let target = target
                    .split(['#', '?'])
                    .next()
                    .unwrap_or_default()
                    .replace("%20", " ");
                // `[Title](url)` and `path/to/x.md` are examples, not files.
                let named = target.rsplit('/').next().unwrap_or_default().contains('.')
                    && !target.contains("path/to/");
                let local = target.starts_with("./") || !target.starts_with(['/', '~', '.']);
                if named
                    && local
                    && !target.contains([':', '{', '}', '$', '*', '<', '>', '"', '|', '…'])
                {
                    out.push(target);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_that_claude_code_does_not_read() {
        assert!(is_broken("---\nname: x\nText"));
        assert!(is_broken("\n---\nname: x\n---\nText"));
        for fine in [
            "---\nname: x\n---\nText",
            "Text",
            "\nText\n---\nmore",
            "\n---\nA line\n",
            "",
        ] {
            assert!(!is_broken(fine), "{fine:?}");
        }
    }

    #[test]
    fn names() {
        for bad in ["a\u{200B}b", " a", "a  b", "a<b>", "a\u{a0}b"] {
            assert!(is_refused(bad), "{bad:?}");
        }
        assert!(!is_refused("My skill") && !is_plain_name("My skill"));
        assert!(!is_plain_name("a--b") && !is_plain_name("-a") && !is_plain_name("a_b"));
        assert!(is_plain_name("clean-code-2"));
    }

    #[test]
    fn links_to_own_files_only() {
        let text = "[a](docs/a.md) [b](https://example.com/b.md) [c](#c) `[d](d.md)` [e](./e%20f.md#x)\n\
                    ```\n[g](g.md)\n```\n[h](../h.md) [i]({name}.md) [j](mailto:x) [Title](url) [k](path/to/k.md)";
        assert_eq!(links(text), ["docs/a.md", "./e f.md"]);
    }
}
