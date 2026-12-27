//! Library (T-0076): titles in the listing, text only for listed files.

use std::fs;
use std::path::Path;

use tempfile::TempDir;
use tracr_app::environment::{self, Origin};
use tracr_app::library::{self, DocumentKind};

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn listed_files_can_be_read_and_nothing_else() {
    let dir = TempDir::new().unwrap();
    let (home, repo) = (dir.path().join(".claude"), dir.path().join("code/shop"));
    write(&home.join("CLAUDE.md"), "be kind");
    write(
        &home.join("skills/review/SKILL.md"),
        "---\nname: review\ndescription: d\n---\nBODY",
    );
    write(
        &home.join("plans/funny-words.md"),
        "\n# Move the shop\ntext",
    );
    write(&home.join("plans/no-title.md"), "text");
    write(&home.join("projects/-x-shop/memory/MEMORY.md"), "index");
    write(&home.join("projects/-x-shop/memory/topic.md"), "topic");
    write(&home.join("projects/-x-shop/s.jsonl"), "TRANSCRIPT");
    write(&home.join(".credentials.json"), "PRIVATE");
    write(&repo.join("CLAUDE.md"), "shop rules");
    write(
        &repo.join(".claude/agents/clerk.md"),
        "---\nname: clerk\ndescription: d\n---\n",
    );
    write(
        &repo.join(".claude/canon.md"),
        "## One\nkind: choice | date: 2026-01-01 | status: canon\nBecause.",
    );
    write(
        &repo.join(".mcp.json"),
        r#"{"mcpServers":{"till":{"command":"npx","args":["ARG"],"env":{"K":"VALUE"}}}}"#,
    );

    let roots = [home.clone()];
    let env = environment::read(&roots);
    let lib = library::read(&roots, std::slice::from_ref(&repo));

    let plans: Vec<&str> = lib.plans.iter().map(|p| p.name.as_str()).collect();
    assert!(
        plans.contains(&"Move the shop") && plans.contains(&"no-title.md"),
        "{plans:?}"
    );
    let kinds: Vec<_> = lib
        .memory
        .iter()
        .map(|d| (d.kind, d.project.as_deref()))
        .collect();
    assert_eq!(
        kinds,
        [
            (DocumentKind::Instructions, None),
            (DocumentKind::MemoryIndex, Some("-x-shop")),
            (DocumentKind::MemoryTopic, Some("-x-shop")),
            (DocumentKind::Instructions, Some("shop")),
        ]
    );
    assert_eq!(lib.agents[0].origin, Origin::Project("shop".into()));
    assert_eq!(lib.canons[0].records[0].title, "One");
    assert_eq!(lib.mcp_servers[0].name, "till");

    // The listing itself carries no text and no MCP argument or value.
    let json = serde_json::to_string(&(&lib.memory, &lib.plans, &lib.mcp_servers)).unwrap();
    for hidden in ["be kind", "shop rules", "ARG", "VALUE"] {
        assert!(!json.contains(hidden), "{hidden}");
    }

    let read = |p: &Path| library::document(&env, &lib, &p.display().to_string());
    assert!(
        read(&home.join("skills/review/SKILL.md"))
            .unwrap()
            .text
            .ends_with("BODY")
    );
    assert_eq!(read(&repo.join("CLAUDE.md")).unwrap().text, "shop rules");
    for other in [
        home.join(".credentials.json"),
        home.join("projects/-x-shop/s.jsonl"),
        home.join("skills/review/../../.credentials.json"),
        repo.join(".mcp.json"),
    ] {
        assert!(read(&other).is_err(), "{}", other.display());
    }

    write(&home.join("CLAUDE.md"), &"x".repeat(600 * 1024));
    let long = read(&home.join("CLAUDE.md")).unwrap();
    assert!(long.cut && long.text.len() == 512 * 1024);
}
