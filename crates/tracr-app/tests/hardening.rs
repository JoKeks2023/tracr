//! Safeguards in Claude Code's settings (T-0085): only on request, with a
//! copy first, and only what tracr added is taken back.

use std::fs;

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::hardening::{set, state};

fn read(p: &std::path::Path) -> Value {
    serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn a_safeguard_adds_its_rules_and_takes_back_only_those() {
    let dir = TempDir::new().unwrap();
    let (data, settings) = (dir.path().join("data"), dir.path().join("settings.json"));
    fs::create_dir_all(&data).unwrap();
    let before = json!({"model": "x", "permissions": {"ask": ["Bash(git push -f *)"], "allow": ["Read"]}, "env": {"A": "1"}});
    fs::write(&settings, before.to_string()).unwrap();

    // Looking changes nothing.
    let s = state(&data, &settings).unwrap();
    let push = s.iter().find(|s| s.id == "force_push").unwrap();
    let flags = |s: &tracr_app::hardening::Safeguard| -> Vec<(bool, bool)> {
        s.rules.iter().map(|r| (r.set, r.ours)).collect()
    };
    assert_eq!(flags(push), [(false, false), (true, false)]);
    assert_eq!(read(&settings), before);
    assert!(fs::read_dir(&data).unwrap().next().is_none());

    set(&data, &settings, "force_push", true, 1).unwrap();
    set(&data, &settings, "env_files", true, 2).unwrap();
    let v = read(&settings);
    assert_eq!(
        v["permissions"]["ask"],
        json!(["Bash(git push -f *)", "Bash(git push --force *)"])
    );
    assert_eq!(v["permissions"]["deny"][0], "Read(//**/.env)");
    let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["model", "permissions", "env"], "the order stays");
    let copy = data.join("backups/claude-settings.safeguards.1.json");
    assert_eq!(read(&copy), before);
    let s = state(&data, &settings).unwrap();
    let push = s.iter().find(|s| s.id == "force_push").unwrap();
    assert_eq!(flags(push), [(true, true), (true, false)]);

    // A rule you removed by hand shows as missing, and comes back once.
    let mut v = read(&settings);
    v["permissions"]["deny"].as_array_mut().unwrap().remove(0);
    fs::write(&settings, v.to_string()).unwrap();
    let s = state(&data, &settings).unwrap();
    assert_eq!(flags(&s[0])[0], (false, true));
    set(&data, &settings, "env_files", true, 3).unwrap();
    set(&data, &settings, "env_files", true, 4).unwrap();
    assert_eq!(
        read(&settings)["permissions"]["deny"]
            .as_array()
            .unwrap()
            .len(),
        4
    );

    set(&data, &settings, "env_files", false, 5).unwrap();
    set(&data, &settings, "force_push", false, 6).unwrap();
    let v = read(&settings);
    assert_eq!(v["permissions"]["deny"], json!([]));
    assert_eq!(v["permissions"]["ask"], json!(["Bash(git push -f *)"]));
    assert_eq!(v["permissions"]["allow"], json!(["Read"]));
    assert!(set(&data, &settings, "force_push", false, 7).is_err());
    assert!(set(&data, &settings, "unheard_of", true, 7).is_err());
}

#[test]
fn a_rule_that_is_denied_is_not_asked_for_too() {
    let dir = TempDir::new().unwrap();
    let settings = dir.path().join("settings.json");
    fs::write(
        &settings,
        json!({"permissions": {"deny": ["Bash(sudo *)"]}}).to_string(),
    )
    .unwrap();
    set(dir.path(), &settings, "admin", true, 1).unwrap();
    assert_eq!(read(&settings)["permissions"]["ask"], json!([]));
    let s = state(dir.path(), &settings).unwrap();
    let admin = s.iter().find(|s| s.id == "admin").unwrap();
    assert!(admin.rules[0].set && !admin.rules[0].ours);
}

#[test]
fn settings_that_cannot_be_read_are_left_alone() {
    let dir = TempDir::new().unwrap();
    let settings = dir.path().join("settings.json");
    for text in ["{ not json", "[]", "{\"permissions\": {\"ask\": 1}}"] {
        fs::write(&settings, text).unwrap();
        assert!(set(dir.path(), &settings, "admin", true, 1).is_err());
        assert_eq!(fs::read_to_string(&settings).unwrap(), text);
    }
}

#[cfg(unix)]
#[test]
fn a_link_stays_a_link_and_the_file_keeps_its_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new().unwrap();
    let (real, link) = (
        dir.path().join("real.json"),
        dir.path().join("settings.json"),
    );
    fs::write(&real, "{}").unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    set(dir.path(), &link, "admin", true, 1).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(read(&real)["permissions"]["ask"], json!(["Bash(sudo *)"]));
    let mode = fs::metadata(&real).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}
