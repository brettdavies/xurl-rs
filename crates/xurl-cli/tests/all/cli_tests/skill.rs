use crate::common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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
        stdout.contains(
            "[possible values: antigravity, claude, codex, copilot, cursor, droid, hermes, openclaw, opencode]"
        ),
        "the nine hosts are missing from help: {stdout}"
    );
}

#[tokio::test]
async fn skill_install_dry_run_reports_the_destination_and_writes_nothing() {
    let tmp = TempDir::new().expect("tempdir");
    let home = tmp.path().to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_with_home(
        &[
            "xr",
            "skill",
            "install",
            "claude",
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
    assert_eq!(v["host"], "claude");
    assert_eq!(v["would_succeed"], true);
    assert_eq!(v["exit_code"], 0);
    assert_eq!(v["action"], "skill-install");
    let install_dir = v["install_dir"].as_str().expect("install_dir string");
    assert!(
        install_dir.contains(".claude/skills/xurl-rs"),
        "install_dir not under .claude/skills/xurl-rs: {install_dir}"
    );
    assert_eq!(
        std::fs::read_dir(tmp.path())
            .expect("read the home")
            .count(),
        0,
        "a dry run writes nothing"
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
        &["xr", "skill", "install", "claude", "--output", "json"],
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
async fn skill_install_dry_run_text_names_the_directory_it_would_write() {
    let tmp = TempDir::new().expect("tempdir");
    let home = tmp.path().to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_with_home(
        &["xr", "skill", "install", "claude", "--dry-run"],
        Some(&home),
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    let dest = tmp.path().join(".claude").join("skills").join("xurl-rs");
    assert_eq!(
        stdout.trim(),
        format!("Would write the xurl-rs skill into {}", dest.display())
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
        &["xr", "skill", "install", "claude", "--output", "json"],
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

/// The `~`-prefixed destination template the manifest gives `host`.
fn install_template(manifest: &serde_json::Value, host: &str) -> String {
    manifest["destinations"][host]
        .as_str()
        .expect("a destination string")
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
    let entries = manifest["base_dir_env"]
        .as_object()
        .expect("base_dir_env map");
    assert!(
        !entries.is_empty(),
        "a host that follows a base-directory variable"
    );
    for (host, entry) in entries {
        let var = entry["var"].as_str().expect("var");
        let replaces = entry["replaces"].as_str().expect("replaces");
        let template = install_template(&manifest, host);
        let base = TempDir::new().expect("tempdir");
        let skill_home = TempDir::new().expect("tempdir");
        let args = ["skill", "install", host, "--dry-run", "--output", "json"];

        let under_base = install_dir_of(common::xr().env(var, base.path()).args(args));
        let rest = if replaces == "~" {
            template.strip_prefix("~/")
        } else {
            template
                .strip_prefix(replaces)
                .and_then(|r| r.strip_prefix('/'))
        }
        .expect("replaces is a directory prefix of the template");
        assert_eq!(
            under_base,
            base.path().join(rest).to_string_lossy(),
            "{host}: {var}"
        );

        let under_skill_home = install_dir_of(
            common::xr()
                .env(var, base.path())
                .env("XURL_SKILL_HOME", skill_home.path())
                .args(args),
        );
        let home_rest = template.strip_prefix("~/").expect("~/ template");
        assert_eq!(
            under_skill_home,
            skill_home.path().join(home_rest).to_string_lossy(),
            "{host}: XURL_SKILL_HOME replaces the whole home, {var} included"
        );
    }
}

// ── What an install writes ─────────────────────────────────────────────────

/// Every file under `dir`, by `/`-separated relative path.
fn files_under(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).expect("read_dir") {
            let path = entry.expect("entry").path();
            let name = path.file_name().expect("a name").to_string_lossy();
            let relative = format!("{prefix}{name}");
            if path.is_dir() {
                walk(&path, &format!("{relative}/"), out);
            } else {
                out.insert(relative, std::fs::read(&path).expect("read"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, "", &mut out);
    out
}

/// The skill's files as the repository holds them.
fn skill_sources() -> BTreeMap<String, Vec<u8>> {
    files_under(&common::workspace_root().join("crates/xurl-cli/skills/xurl-rs"))
}

/// The built `xr`, installing under `skill_home`.
fn install(skill_home: &Path, host: &str) -> assert_cmd::Command {
    let mut cmd = common::xr();
    cmd.env("XURL_SKILL_HOME", skill_home)
        .args(["skill", "install", host, "--output", "json"]);
    cmd
}

#[test]
fn an_install_writes_every_skill_file_and_the_record_without_git() {
    let skill_home = TempDir::new().expect("tempdir");
    let no_git = TempDir::new().expect("tempdir");

    let out = install(skill_home.path(), "claude")
        .env("PATH", no_git.path())
        .output()
        .expect("run xr");

    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let dest = skill_home.path().join(".claude/skills/xurl-rs");
    let mut installed = files_under(&dest);
    let record = installed
        .remove(".xr-skill.json")
        .expect("the install record");
    let sources = skill_sources();
    assert_eq!(
        installed.keys().collect::<Vec<_>>(),
        sources.keys().collect::<Vec<_>>()
    );
    for (path, bytes) in &sources {
        assert!(
            installed[path] == *bytes,
            "{path} differs from the repository's"
        );
    }

    let record: serde_json::Value = serde_json::from_slice(&record).expect("a JSON record");
    assert_eq!(record["xr_version"], env!("CARGO_PKG_VERSION"));
    let recorded: BTreeMap<String, String> =
        serde_json::from_value(record["files"].clone()).expect("path to hash");
    let hashed: BTreeMap<String, String> = sources
        .iter()
        .map(|(path, bytes)| (path.clone(), common::sha256_hex(bytes)))
        .collect();
    assert_eq!(recorded, hashed);

    #[cfg(unix)]
    for path in sources.keys() {
        use std::os::unix::fs::PermissionsExt as _;

        let mode = std::fs::metadata(dest.join(path))
            .expect("metadata")
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o100 != 0,
            path.starts_with("scripts/") && path.ends_with(".sh"),
            "{path} has mode {mode:o}"
        );
    }
}

#[test]
fn an_installed_skill_names_the_version_of_the_xr_that_wrote_it() {
    let skill_home = TempDir::new().expect("tempdir");

    install(skill_home.path(), "codex").assert().code(0);

    let skill = std::fs::read_to_string(skill_home.path().join(".agents/skills/xurl-rs/SKILL.md"))
        .expect("the installed SKILL.md");
    let version = format!("  xr-version: \"{}\"", env!("CARGO_PKG_VERSION"));
    let frontmatter = skill.split("---").nth(1).expect("frontmatter");
    assert!(frontmatter.contains("\nmetadata:\n"), "{frontmatter}");
    assert!(
        frontmatter.lines().any(|line| line == version),
        "{frontmatter}"
    );
}

#[test]
fn install_all_writes_every_host_and_fills_an_empty_directory() {
    let skill_home = TempDir::new().expect("tempdir");
    let manifest = skill_manifest();
    let under_home = |host: &str| -> PathBuf {
        let template = install_template(&manifest, host);
        skill_home
            .path()
            .join(template.strip_prefix("~/").expect("~/ template"))
    };
    std::fs::create_dir_all(under_home("claude")).expect("an empty destination");

    common::xr()
        .env("XURL_SKILL_HOME", skill_home.path())
        .args(["skill", "install", "--all", "--output", "json"])
        .assert()
        .code(0);

    for &host in xurl::cli::skill_install::KNOWN_HOSTS {
        let dest = under_home(host);
        assert!(dest.join("SKILL.md").is_file(), "{host}: {dest:?}");
        assert!(dest.join(".xr-skill.json").is_file(), "{host}: {dest:?}");
        let siblings = std::fs::read_dir(dest.parent().expect("a parent"))
            .expect("read the skills directory")
            .count();
        assert_eq!(siblings, 1, "{host}: a staging directory is left behind");
    }
}

/// The envelope of an install that could not write, after checking the parts
/// every failed write shares.
#[cfg(unix)]
fn failed_write(skill_home: &Path) -> serde_json::Value {
    let out = install(skill_home, "claude").output().expect("run xr");
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("JSON envelope");
    assert_eq!(v["status"], "error", "{v}");
    assert_eq!(v["reason"], "io", "{v}");
    assert_eq!(v["exit_code"], 1, "{v}");
    assert_eq!(v["next_step"]["action"], "fix-input", "{v}");
    assert!(
        v["next_step"]["docs"]
            .as_str()
            .is_some_and(|docs| docs.ends_with("#skill-bundle")),
        "{v}"
    );
    v
}

/// Makes `dir` read-only, and says whether that stops this process writing in
/// it. A process that may write anyway (root) cannot be refused this way.
#[cfg(unix)]
fn lock(dir: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;

    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o500)).expect("lock");
    std::fs::create_dir(dir.join("probe")).is_err()
}

#[cfg(unix)]
fn unlock(dir: &Path) {
    use std::os::unix::fs::PermissionsExt as _;

    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).expect("unlock");
}

#[cfg(unix)]
#[test]
fn a_read_only_parent_is_io_naming_the_destination() {
    let skill_home = TempDir::new().expect("tempdir");
    let parent = skill_home.path().join(".claude/skills");
    std::fs::create_dir_all(&parent).expect("the skills directory");
    if !lock(&parent) {
        return;
    }

    let v = failed_write(skill_home.path());

    let dest = parent.join("xurl-rs");
    assert!(
        v["message"]
            .as_str()
            .is_some_and(|message| message.starts_with(&format!("{} ", dest.display()))),
        "{v}"
    );
    assert_eq!(std::fs::read_dir(&parent).expect("read_dir").count(), 0);
    unlock(&parent);
}

#[cfg(unix)]
#[test]
fn a_parent_that_cannot_be_created_is_io_naming_the_nearest_that_exists() {
    let skill_home = TempDir::new().expect("tempdir");
    if !lock(skill_home.path()) {
        return;
    }

    let v = failed_write(skill_home.path());

    let nearest = format!("{} ", skill_home.path().display());
    assert!(
        v["message"]
            .as_str()
            .is_some_and(|message| message.starts_with(&nearest)),
        "{v}"
    );
    unlock(skill_home.path());
}

/// A dangling link reads as nothing there until the last rename meets it, so
/// the files are already staged when the write fails.
#[cfg(unix)]
#[test]
fn a_failed_swap_leaves_no_staging_directory() {
    let skill_home = TempDir::new().expect("tempdir");
    let parent = skill_home.path().join(".claude/skills");
    std::fs::create_dir_all(&parent).expect("the skills directory");
    let dest = parent.join("xurl-rs");
    std::os::unix::fs::symlink(skill_home.path().join("gone"), &dest).expect("a dangling link");

    failed_write(skill_home.path());

    let left: Vec<_> = std::fs::read_dir(&parent)
        .expect("read_dir")
        .map(|entry| entry.expect("entry").path())
        .collect();
    assert_eq!(left, std::slice::from_ref(&dest));
    assert!(
        std::fs::symlink_metadata(&dest)
            .expect("the link stays")
            .is_symlink()
    );
}

/// What `xr skill <verb> <host>` printed, under a scratch skill home.
fn host_word(verb: &str, word: &str) -> (Option<i32>, String, String) {
    let skill_home = TempDir::new().expect("tempdir");
    let out = common::xr()
        .env("XURL_SKILL_HOME", skill_home.path())
        .args(["skill", verb, word])
        .output()
        .expect("run xr");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A host name `xr` once took is a word it does not know, answered as any
/// other unknown word is: clap's refusal, which may carry its own similar-value
/// tip, and no message of `xr`'s that names a replacement.
#[rstest::rstest]
#[case::the_old_claude("claude_code")]
#[case::the_old_droid("factory")]
#[case::kiro("kiro")]
fn a_retired_host_name_is_refused_like_any_unknown_word(#[case] retired: &str) {
    for verb in ["install", "update"] {
        let (code, stdout, stderr) = host_word(verb, retired);
        let (unknown_code, unknown_stdout, unknown_stderr) = host_word(verb, "bogus_host");

        assert_eq!(code, Some(2), "{verb} {retired}: {stderr}");
        assert_eq!(code, unknown_code, "{verb} {retired}");
        assert_eq!(stdout, unknown_stdout, "{verb} {retired}");
        assert!(
            stderr.starts_with(&format!("Error: invalid value '{retired}' for '[HOST]'")),
            "{verb} {retired}: {stderr}"
        );
        let without_tip = |text: &str| {
            text.lines()
                .filter(|line| {
                    !line.trim().is_empty()
                        && !line.trim_start().starts_with("tip: a similar value exists")
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(
            without_tip(&stderr).replace(retired, "WORD"),
            without_tip(&unknown_stderr).replace("bogus_host", "WORD"),
            "{verb} {retired}: the refusal differs from an unknown word's"
        );
    }
}

/// `kiro` is no host, so neither `--all` verb touches what an earlier `xr`
/// installed under `~/.kiro`.
#[test]
fn a_copy_under_the_dropped_kiro_folder_is_left_alone() {
    let skill_home = TempDir::new().expect("tempdir");
    let kiro = skill_home.path().join(".kiro/skills/xurl-rs");
    std::fs::create_dir_all(&kiro).expect("the old install");
    std::fs::write(kiro.join("SKILL.md"), "an earlier xr wrote this\n").expect("a file");

    for args in [
        ["skill", "install", "--all", "--output", "json"],
        ["skill", "update", "--all", "--output", "json"],
    ] {
        let out = common::xr()
            .env("XURL_SKILL_HOME", skill_home.path())
            .args(args)
            .output()
            .expect("run xr");
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("JSON envelope");
        let hosts: Vec<&str> = v["installations"]
            .as_array()
            .expect("installations")
            .iter()
            .filter_map(|entry| entry["host"].as_str())
            .collect();
        assert!(!hosts.contains(&"kiro"), "{args:?}: {hosts:?}");
    }

    assert_eq!(
        std::fs::read_to_string(kiro.join("SKILL.md")).expect("the file"),
        "an earlier xr wrote this\n"
    );
    assert_eq!(std::fs::read_dir(&kiro).expect("read").count(), 1);
}
