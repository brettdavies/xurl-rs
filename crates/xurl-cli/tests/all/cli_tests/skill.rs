use crate::common;

use std::path::Path;

use tempfile::TempDir;

use super::{run_at_with, run_isolated};

// ═══════════════════════════════════════════════════════════════════════════
// `xr skill install` — agent bundle distribution
// ═══════════════════════════════════════════════════════════════════════════
//
// Hermetic by construction: every invocation that touches the host map runs
// with `HOME` redirected to a fresh `TempDir`, so the tests never read or
// write the developer's real `~/.claude/skills/...`.

/// Helper: run `xr` with a caller-supplied home directory.
///
/// The value is injected through `EnvOverrides`, so the process `HOME` is
/// neither read nor written and these tests run alongside everything else.
async fn run_with_home(args: &[&str], home: Option<&str>) -> (i32, String, String) {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    run_at_with(
        &store,
        &xdk::config::EnvOverrides {
            home: home.map(str::to_string),
            ..common::offline()
        },
        args,
    )
    .await
}

#[tokio::test]
async fn skill_install_help_advertises_host_all_dry_run() {
    let (code, stdout, stderr) = run_isolated(&["xr", "skill", "install", "--help"]).await;
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("--all"),
        "--all missing from help: {stdout}"
    );
    assert!(
        stdout.contains("--dry-run"),
        "--dry-run missing from help: {stdout}"
    );
    assert!(
        stdout.contains("HOST") || stdout.contains("[HOST]") || stdout.contains("host"),
        "host arg missing from help: {stdout}"
    );
    assert!(
        stdout.contains("claude_code"),
        "claude_code possible value missing from help: {stdout}"
    );
}

#[tokio::test]
async fn skill_install_dry_run_emits_envelope_without_spawning_git() {
    let tmp = TempDir::new().expect("tempdir");
    let home = tmp.path().to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_with_home(
        &[
            "xr",
            "skill",
            "install",
            "claude_code",
            "--dry-run",
            "--output",
            "json",
        ],
        Some(&home),
    )
    .await;
    assert_eq!(code, 0, "expected 0 for dry-run; stderr: {stderr}");
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).expect("valid JSON envelope");
    assert_eq!(v["status"], "dry_run", "envelope: {v}");
    assert_eq!(v["host"], "claude_code");
    assert_eq!(v["would_succeed"], true);
    assert_eq!(v["exit_code"], 0);
    assert_eq!(v["action"], "skill-install");
    let preview = v["command_preview"]
        .as_str()
        .expect("command_preview string");
    assert!(
        preview.starts_with("git clone --depth 1 "),
        "command_preview shape unexpected: {preview}"
    );
    assert!(
        preview.contains("github.com/brettdavies/xurl-rs-skill.git"),
        "command_preview missing repo URL: {preview}"
    );
    let install_dir = v["install_dir"].as_str().expect("install_dir string");
    assert!(
        install_dir.contains(".claude/skills/xurl-rs"),
        "install_dir not under .claude/skills/xurl-rs: {install_dir}"
    );
    // The dry-run path must not have created the destination — it only
    // resolves and reports.
    assert!(
        !std::path::Path::new(install_dir).exists(),
        "dry-run created the destination directory: {install_dir}"
    );
}

#[tokio::test]
async fn skill_install_existing_non_empty_destination_errors() {
    let tmp = TempDir::new().expect("tempdir");
    let home = tmp.path().to_string_lossy().into_owned();
    // Pre-populate the destination so the conflict check fires.
    let dest = tmp.path().join(".claude").join("skills").join("xurl-rs");
    std::fs::create_dir_all(&dest).expect("mkdir -p dest");
    std::fs::write(dest.join("placeholder"), b"x").expect("write placeholder");

    let (code, stdout, stderr) = run_with_home(
        &["xr", "skill", "install", "claude_code", "--output", "json"],
        Some(&home),
    )
    .await;
    assert_eq!(code, 1, "expected 1 for dest-not-empty; stderr: {stderr}");
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).expect("valid JSON envelope");
    assert_eq!(v["status"], "error");
    assert_eq!(v["reason"], "destination-not-empty");
    assert_eq!(v["exit_code"], 1);
    assert_eq!(v["destination_status"], "non-empty-dir");
}

#[tokio::test]
async fn skill_install_all_dry_run_lists_every_host() {
    let tmp = TempDir::new().expect("tempdir");
    let home = tmp.path().to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_with_home(
        &[
            "xr",
            "skill",
            "install",
            "--all",
            "--dry-run",
            "--output",
            "json",
        ],
        Some(&home),
    )
    .await;
    assert_eq!(code, 0, "expected 0 for --all dry-run; stderr: {stderr}");
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).expect("valid JSON envelope");
    assert_eq!(v["status"], "dry_run");
    assert_eq!(v["action"], "skill-install");
    let arr = v["installations"]
        .as_array()
        .expect("installations is an array");
    let host_names: Vec<&str> = arr
        .iter()
        .map(|e| e["host"].as_str().expect("host string"))
        .collect();
    for expected in xurl::cli::skill_install::KNOWN_HOSTS {
        assert!(
            host_names.contains(expected),
            "host {expected} missing from --all envelope; got {host_names:?}"
        );
    }
}

#[tokio::test]
async fn skill_install_dry_run_text_output_is_single_line_command() {
    let tmp = TempDir::new().expect("tempdir");
    let home = tmp.path().to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_with_home(
        &["xr", "skill", "install", "claude_code", "--dry-run"],
        Some(&home),
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    let line = stdout.trim();
    assert!(
        line.starts_with("git clone --depth 1 "),
        "text dry-run output shape unexpected: {line}"
    );
    assert!(
        line.contains("xurl-rs-skill.git"),
        "text dry-run missing repo URL: {line}"
    );
}

#[tokio::test]
async fn skill_install_dest_is_regular_file_errors() {
    let tmp = TempDir::new().expect("tempdir");
    let home = tmp.path().to_string_lossy().into_owned();
    // Plant a regular file at the destination path.
    let dest_parent = tmp.path().join(".claude").join("skills");
    std::fs::create_dir_all(&dest_parent).expect("mkdir -p parent");
    std::fs::write(dest_parent.join("xurl-rs"), b"i'm a file").expect("write file");

    let (code, stdout, stderr) = run_with_home(
        &["xr", "skill", "install", "claude_code", "--output", "json"],
        Some(&home),
    )
    .await;
    assert_eq!(code, 1, "stderr: {stderr}");
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).expect("valid JSON envelope");
    assert_eq!(v["status"], "error");
    assert_eq!(v["reason"], "destination-is-file");
    assert_eq!(v["destination_status"], "file");
}

/// The skill manifest the build generates the host table from.
fn skill_manifest() -> serde_json::Value {
    let path = common::workspace_root().join("crates/xurl-cli/src/cli/skill_install/skill.json");
    let text = std::fs::read_to_string(&path).expect("skill.json must be readable");
    serde_json::from_str(&text).expect("skill.json must parse")
}

/// The `~`-prefixed destination template in `host`'s install command.
fn install_template(manifest: &serde_json::Value, host: &str) -> String {
    let cmd = manifest["install"][host]
        .as_str()
        .expect("install command string");
    cmd.split_whitespace()
        .last()
        .expect("install command ends in its destination")
        .to_string()
}

/// `host -> install_dir` from `skill install --all --dry-run`, with `vars`
/// added to the hermetic environment.
fn dry_run_install_dirs(vars: &[(&str, &Path)]) -> std::collections::BTreeMap<String, String> {
    let mut cmd = common::xr();
    for (key, value) in vars {
        cmd.env(key, value);
    }
    let out = cmd
        .args(["skill", "install", "--all", "--dry-run", "--output", "json"])
        .output()
        .expect("run xr");
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "expected a JSON envelope ({e}); stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    v["installations"]
        .as_array()
        .expect("installations array")
        .iter()
        .map(|e| {
            (
                e["host"].as_str().expect("host").to_string(),
                e["install_dir"].as_str().expect("install_dir").to_string(),
            )
        })
        .collect()
}

#[test]
fn each_host_config_dir_env_wins_over_skill_home_for_its_own_host() {
    let manifest = skill_manifest();
    let entries = manifest["config_dir_env"]
        .as_object()
        .expect("skill.json carries a config_dir_env entry for every host");
    let skill_home = TempDir::new().expect("tempdir");
    let config_root = TempDir::new().expect("tempdir");
    let host_dirs: Vec<(String, std::path::PathBuf)> = entries
        .iter()
        .filter_map(|(host, entry)| {
            entry["var"]
                .as_str()
                .map(|var| (var.to_string(), config_root.path().join(host)))
        })
        .collect();
    assert!(
        !host_dirs.is_empty(),
        "at least one host documents a config-dir variable"
    );
    let mut vars: Vec<(&str, &Path)> = vec![("XURL_SKILL_HOME", skill_home.path())];
    vars.extend(
        host_dirs
            .iter()
            .map(|(var, dir)| (var.as_str(), dir.as_path())),
    );
    let dirs = dry_run_install_dirs(&vars);

    for (host, entry) in entries {
        let template = install_template(&manifest, host);
        let expected = match entry["var"].as_str() {
            Some(_) => {
                let replaces = entry["replaces"]
                    .as_str()
                    .expect("replaces for a host with a var");
                let rest = template
                    .strip_prefix(replaces)
                    .and_then(|r| r.strip_prefix('/'))
                    .expect("replaces is a directory prefix of the template");
                config_root.path().join(host).join(rest)
            }
            None => skill_home
                .path()
                .join(template.strip_prefix("~/").expect("~/ template")),
        };
        assert_eq!(
            dirs.get(host).map(String::as_str),
            Some(expected.to_string_lossy().as_ref()),
            "host {host}"
        );
    }
}

/// `install_dir` from a `skill install ... --dry-run --output json` run.
fn install_dir_of(cmd: &mut assert_cmd::Command) -> String {
    let out = cmd.output().expect("run xr");
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("JSON envelope");
    v["install_dir"].as_str().expect("install_dir").to_string()
}

#[test]
fn a_base_dir_env_applies_only_while_skill_home_is_unset() {
    let manifest = skill_manifest();
    let (host, entry) = manifest["base_dir_env"]
        .as_object()
        .expect("base_dir_env map")
        .iter()
        .next()
        .expect("a host that follows a base-directory variable");
    assert_eq!(entry["var"], "XDG_CONFIG_HOME", "the variable set below");
    let replaces = entry["replaces"].as_str().expect("replaces");
    let template = install_template(&manifest, host);
    let base = TempDir::new().expect("tempdir");
    let skill_home = TempDir::new().expect("tempdir");
    let args = ["skill", "install", host, "--dry-run", "--output", "json"];

    let under_base = install_dir_of(common::xr().env("XDG_CONFIG_HOME", base.path()).args(args));
    let rest = template
        .strip_prefix(replaces)
        .and_then(|r| r.strip_prefix('/'))
        .expect("replaces is a directory prefix of the template");
    assert_eq!(under_base, base.path().join(rest).to_string_lossy());

    let under_skill_home = install_dir_of(
        common::xr()
            .env("XDG_CONFIG_HOME", base.path())
            .env("XURL_SKILL_HOME", skill_home.path())
            .args(args),
    );
    let home_rest = template.strip_prefix("~/").expect("~/ template");
    assert_eq!(
        under_skill_home,
        skill_home.path().join(home_rest).to_string_lossy(),
        "XURL_SKILL_HOME replaces the whole home, XDG_CONFIG_HOME included"
    );
}
