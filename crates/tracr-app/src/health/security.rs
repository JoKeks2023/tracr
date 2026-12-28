//! What makes the setup less safe than it could be.

use serde_json::Value;

use super::settings::parse_rule;
use super::{Finding, Severity, finding};
use crate::environment::{Environment, Origin, Raw, all_fields, host_of, is_plain_http};

/// Settings that open the sandbox again (settings-reference, "Sandbox settings").
const SANDBOX_HOLES: [&str; 5] = [
    "filesystem.disabled",
    "enableWeakerNestedSandbox",
    "enableWeakerNetworkIsolation",
    "allowAppleEvents",
    "network.allowAllUnixSockets",
];

/// Programs that run whatever they are given.
const RUNNERS: [&str; 29] = [
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "python",
    "python3",
    "node",
    "deno",
    "ruby",
    "perl",
    "php",
    "osascript",
    "eval",
    "sudo",
    "env",
    "ssh",
    "npx",
    "bunx",
    "uvx",
    "npm exec",
    "pnpm dlx",
    "pnpm exec",
    "yarn dlx",
    "uv run",
    "docker exec",
    "devbox run",
    "direnv exec",
    "mise exec",
];

const SECRET_NAMES: [&str; 6] = [
    "_TOKEN",
    "_SECRET",
    "_PASSWORD",
    "_API_KEY",
    "_ACCESS_KEY",
    "_PRIVATE_KEY",
];

/// Safeguards the user switched on (T-0085) that something took out again.
pub(crate) fn safeguards(data_dir: &std::path::Path, roots: &[std::path::PathBuf]) -> Vec<Finding> {
    let (file, gone) = crate::hardening::missing(data_dir, roots).unwrap_or_default();
    gone.iter()
        .map(|rule| finding("SEC-10", Severity::Warning, rule, Some(&file), None))
        .collect()
}

pub(super) fn check(env: &Environment, raw: &Raw, f: &mut Vec<Finding>) {
    for s in &raw.settings {
        let Some(v) = &s.value else { continue };
        let path = Some(s.path.as_path());
        // Claude Code takes this mode from the user's file only, not from a local one.
        if s.name == "settings.json" && v["permissions"]["defaultMode"] == "bypassPermissions" {
            f.push(finding(
                "SEC-01",
                Severity::Error,
                "permissions.defaultMode",
                path,
                None,
            ));
        }
        let sandbox = &v["sandbox"];
        if sandbox["enabled"] == true {
            for key in SANDBOX_HOLES {
                if key.split('.').fold(sandbox, |v, k| &v[k]) == true {
                    let name = format!("sandbox.{key}");
                    f.push(finding("SEC-05", Severity::Warning, &name, path, None));
                }
            }
        }
        if v["enableAllProjectMcpServers"] == true {
            f.push(finding(
                "SEC-06",
                Severity::Warning,
                "enableAllProjectMcpServers",
                path,
                None,
            ));
        }
        for (name, value) in v["env"].as_object().into_iter().flatten() {
            if value.as_str().is_some_and(|value| is_secret(name, value)) {
                f.push(finding("SEC-08", Severity::Warning, name, path, None));
            }
        }
    }
    for p in env.permissions.iter().filter(|p| p.list == "allow") {
        let Some((tool, content)) = parse_rule(&p.rule) else {
            continue;
        };
        if tool != "Bash" {
            continue;
        }
        let file = Some(std::path::Path::new(&p.file));
        match content {
            None | Some("*") => f.push(finding("SEC-02", Severity::Error, &p.rule, file, None)),
            Some(c) if is_wide(c) => {
                f.push(finding("SEC-03", Severity::Warning, &p.rule, file, None))
            }
            _ => {}
        }
    }
    for root in &raw.roots {
        let own = root.display().to_string();
        let protected = env
            .permissions
            .iter()
            .filter(|p| p.list == "deny" && p.file.starts_with(&own))
            .filter_map(|p| parse_rule(&p.rule))
            .any(|(tool, content)| {
                matches!(tool, "Read" | "*")
                    && content.is_none_or(|c| c == "*" || c.contains(".env"))
            });
        if !protected {
            let file = root.join("settings.json");
            let file = file.is_file().then_some(file.as_path());
            f.push(finding(
                "SEC-04",
                Severity::Warning,
                "permissions.deny",
                file,
                None,
            ));
        }
    }
    for s in env.mcp_servers.iter().filter(|s| s.active && s.plain_http) {
        f.push(finding(
            "SEC-07",
            Severity::Warning,
            &s.name,
            None,
            s.target.clone(),
        ));
    }
    for h in env.hooks.iter().filter(|h| h.active) {
        if let Some(url) = h.handler.0.get("url").and_then(Value::as_str)
            && is_plain_http(url)
        {
            let file = Some(std::path::Path::new(&h.file));
            f.push(finding(
                "SEC-07",
                Severity::Warning,
                &h.event,
                file,
                host_of(url),
            ));
        }
    }
    // Claude Code ignores the field in agents of a plugin.
    for a in env.agents.iter().filter(|a| a.origin == Origin::User) {
        let mode = std::fs::read_to_string(&a.path)
            .ok()
            .and_then(|t| all_fields(&t).remove("permissionMode"));
        if mode.as_deref() == Some("bypassPermissions") {
            let file = Some(std::path::Path::new(&a.path));
            f.push(finding("SEC-09", Severity::Warning, &a.name, file, None));
        }
    }
}

/// A name that says "secret" with a value that is one, not a reference to one.
fn is_secret(name: &str, value: &str) -> bool {
    let name = name.to_ascii_uppercase();
    SECRET_NAMES.iter().any(|s| name.ends_with(s))
        && value.len() >= 12
        && !value.contains(char::is_whitespace)
        && !value.starts_with(['$', '/', '~'])
        && !value.contains("://")
}

/// The `*` of a Bash rule stands where it lets through more than one command
/// with its options: before the subcommand, or after a program that runs others.
fn is_wide(content: &str) -> bool {
    let text = match content.strip_suffix(":*") {
        Some(start) => format!("{start} *"),
        None => content.to_owned(),
    };
    let words: Vec<&str> = text.split_whitespace().collect();
    let Some(star) = words.iter().position(|w| w.contains('*')) else {
        return false;
    };
    let program = |w: &str| w.rsplit('/').next().unwrap_or(w).to_owned();
    if star == 0 {
        // `python*`, or any program at all.
        return words.len() > 1
            || RUNNERS.contains(&program(words[0].trim_end_matches('*')).as_str());
    }
    let mut start = vec![program(words[0])];
    start.extend(words[1..star].iter().map(|w| (*w).to_owned()));
    if words[star] == "*" && star + 1 == words.len() {
        let code = start.len() == 2 && matches!(start[1].as_str(), "-c" | "-e" | "-lc");
        return RUNNERS.contains(&start.join(" ").as_str())
            || (code && RUNNERS.contains(&start[0].as_str()));
    }
    let named = words[1..star].iter().any(|w| !w.starts_with('-'));
    !named && words[star + 1..].iter().any(|w| !w.contains('*'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_rules_are_told_from_ordinary_ones() {
        for wide in [
            "git * main",
            "git -C * status *",
            "* --version",
            "python *",
            "python3:*",
            "python*",
            "bash -c *",
            "/bin/bash *",
            "npx *",
            "docker exec *",
            "devbox run *",
            "sudo:*",
        ] {
            assert!(is_wide(wide), "{wide}");
        }
        for fine in [
            "git log *",
            "git log * main",
            "npm run build",
            "npm run:*",
            "ls*",
            "ls *",
            "cargo test:*",
            "python -m pytest *",
            "docker compose *",
            "npm run * --silent",
        ] {
            assert!(!is_wide(fine), "{fine}");
        }
    }

    #[test]
    fn only_a_literal_value_under_a_telling_name_is_a_secret() {
        assert!(is_secret("API_TOKEN", "abcdefghijkl0"));
        assert!(!is_secret("CLAUDE_CODE_MAX_OUTPUT_TOKENS", "abcdefghijkl0"));
        assert!(!is_secret("API_TOKEN", "short"));
        assert!(!is_secret("API_TOKEN", "${FROM_THE_SHELL}"));
        assert!(!is_secret("API_TOKEN", "op://vault/item/field"));
    }
}
