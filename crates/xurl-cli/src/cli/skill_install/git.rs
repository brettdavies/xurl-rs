//! Hardened `git clone` construction and spawn. Owns the three hardening
//! constant tables, the command builders, and the spawn-to-`InstallError`
//! reducer.

use std::path::Path;
use std::process::Command;

use super::InstallError;

/// `git clone` config flags applied via `-c key=value` pairs, in token order
/// suitable for `Command::args`.
pub const GIT_HARDEN_FLAGS: &[&str] = &[
    "-c",
    "credential.helper=",
    "-c",
    "core.askPass=",
    "-c",
    "protocol.allow=never",
    "-c",
    "protocol.https.allow=always",
    "-c",
    "http.followRedirects=false",
];

/// Environment variables removed via `Command::env_remove` before spawn.
/// Each one is a known git-side override that could redirect or hijack the
/// clone. Never `env_clear()` — that strips PATH and breaks git's helper
/// resolution.
pub const GIT_HARDEN_ENV_REMOVE: &[&str] = &[
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "GIT_PROXY_COMMAND",
    "GIT_ASKPASS",
    "GIT_EXEC_PATH",
    "GIT_ALLOW_PROTOCOL",
    // Git reads `GIT_CONFIG_KEY_<n>` and `GIT_CONFIG_VALUE_<n>` only under a
    // positive count.
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_TEMPLATE_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_COMMON_DIR",
    "GIT_SSL_NO_VERIFY",
];

/// Environment variables *set* on the spawned process. The `GIT_CONFIG_*` pair
/// points global / system config at `/dev/null` so user-config `insteadOf`
/// rewriting and other ambient overrides cannot fire — this is the defense
/// against URL-rewriting attacks. `GIT_TERMINAL_PROMPT=0` blocks credential
/// prompts.
pub const GIT_HARDEN_ENV_SET: &[(&str, &str)] = &[
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_SYSTEM", "/dev/null"),
    ("GIT_TERMINAL_PROMPT", "0"),
];

/// Build the hardened `git clone` command. Pure constructor — no spawn, no
/// I/O. The returned `Command` carries the full hardening surface.
///
/// `--depth 1` matches the canonical install command shipped in `skill.json`.
pub fn build_clone_command(url: &str, dest: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(GIT_HARDEN_FLAGS);
    cmd.args(["clone", "--depth", "1"]);
    cmd.arg(url);
    cmd.arg(dest);
    for var in GIT_HARDEN_ENV_REMOVE {
        cmd.env_remove(var);
    }
    for (key, value) in GIT_HARDEN_ENV_SET {
        cmd.env(key, value);
    }
    cmd
}

/// User-visible representation of the clone command for the JSON envelope's
/// `command_preview` field and dry-run text output. Intentionally omits the
/// hardening flags — those are an implementation detail.
pub fn format_clone_command(url: &str, dest: &str) -> String {
    format!("git clone --depth 1 {url} {dest}")
}

/// Spawn the prepared `git clone` command and reduce the result to typed
/// `InstallError` variants matching the reason taxonomy.
pub(super) fn spawn_git_clone(cmd: &mut Command) -> Result<(), InstallError> {
    match cmd.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(InstallError::GitCloneFailed {
            code: status.code().unwrap_or(1),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(InstallError::GitNotFound),
        Err(_) => Err(InstallError::GitCloneFailed { code: 1 }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::skill_install::{SkillHost, resolve_host};

    fn skill_repo_url() -> &'static str {
        resolve_host(SkillHost::ClaudeCode).0
    }

    #[test]
    fn build_clone_command_applies_hardening_surface() {
        let url = skill_repo_url();
        let dest = Path::new("/tmp/xurl-skill-introspect");
        let cmd = build_clone_command(url, dest);

        let args: Vec<String> = cmd
            .get_args()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();

        for &flag in GIT_HARDEN_FLAGS {
            assert!(
                args.iter().any(|a| a == flag),
                "GIT_HARDEN_FLAGS entry {flag:?} missing from command args; got {args:?}",
            );
        }
        assert!(
            args.iter().any(|a| a == "clone"),
            "missing 'clone' subcommand: {args:?}"
        );
        assert!(
            args.iter().any(|a| a == "--depth"),
            "missing --depth flag: {args:?}"
        );
        assert!(args.iter().any(|a| a == "1"), "missing --depth value");
        assert!(args.iter().any(|a| a == url), "missing url operand");

        let envs: std::collections::HashMap<String, Option<String>> = cmd
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|s| s.to_string_lossy().into_owned()),
                )
            })
            .collect();

        for &var in GIT_HARDEN_ENV_REMOVE {
            let entry = envs.get(var);
            assert!(
                matches!(entry, Some(None)),
                "GIT_HARDEN_ENV_REMOVE entry {var:?} should be removed; got {entry:?}",
            );
        }

        for &(key, value) in GIT_HARDEN_ENV_SET {
            let entry = envs.get(key);
            assert_eq!(
                entry,
                Some(&Some(value.to_string())),
                "GIT_HARDEN_ENV_SET entry {key}={value:?} not present",
            );
        }
    }

    #[test]
    fn git_harden_env_set_disables_user_config() {
        let pairs: std::collections::HashMap<&str, &str> =
            GIT_HARDEN_ENV_SET.iter().copied().collect();
        for var in ["GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM"] {
            let v = pairs
                .get(var)
                .unwrap_or_else(|| panic!("GIT_HARDEN_ENV_SET missing {var}"));
            assert_eq!(*v, "/dev/null", "{var} must be set to /dev/null");
        }
    }

    /// A `git` that reads no user or system config and ignores any repository
    /// a hook runner names in the environment.
    fn detached_git() -> Command {
        let mut git = Command::new("git");
        for var in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
            git.env_remove(var);
        }
        git.env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null");
        git
    }

    /// Runs the hardened clone for a caller whose environment holds `caller`:
    /// the command's removals and settings apply over those variables, as they
    /// do over inherited ones. `config` goes ahead of the command's arguments.
    fn clone_succeeds(caller: &[(&str, &str)], config: &[&str], url: &str, dest: &Path) -> bool {
        let hardened = build_clone_command(url, dest);
        let mut git = detached_git();
        for (key, value) in caller {
            git.env(key, value);
        }
        for (key, value) in hardened.get_envs() {
            match value {
                Some(value) => git.env(key, value),
                None => git.env_remove(key),
            };
        }
        git.args(config).args(hardened.get_args());
        git.output().expect("run git").status.success()
    }

    #[test]
    fn a_callers_environment_cannot_loosen_the_clone() {
        const REMOTE: &str = "xurl-test://bundle";
        let tmp = tempfile::tempdir().expect("tempdir");
        let planted = tmp.path().join("planted");
        // A clone writes an index only for a source that has a commit.
        let commit = "-c user.name=planted -c user.email=planted@example.invalid \
                      commit --quiet --allow-empty -m planted";
        std::fs::create_dir(&planted).expect("planted dir");
        for args in ["init --quiet", commit] {
            let status = detached_git()
                .args(args.split_whitespace())
                .current_dir(&planted)
                .status();
            assert!(status.expect("run git").success(), "git {args}");
        }
        let planted = format!("file://{}", planted.display());
        let template = tmp.path().join("template");
        std::fs::create_dir_all(template.join("hooks")).expect("template hooks");
        std::fs::write(template.join("hooks/post-checkout"), "#!/bin/sh\n").expect("hook");
        let template = template.display().to_string();

        let rewrite = format!("url.{planted}.insteadOf");
        let parameters = format!("'{rewrite}'='{REMOTE}' 'protocol.file.allow'='always'");
        let counted: &[(&str, &str)] = &[
            ("GIT_CONFIG_COUNT", "2"),
            ("GIT_CONFIG_KEY_0", &rewrite),
            ("GIT_CONFIG_VALUE_0", REMOTE),
            ("GIT_CONFIG_KEY_1", "protocol.file.allow"),
            ("GIT_CONFIG_VALUE_1", "always"),
        ];

        let mut loosened = Vec::new();
        for (name, caller, url) in [
            (
                "GIT_ALLOW_PROTOCOL",
                &[("GIT_ALLOW_PROTOCOL", "file")][..],
                planted.as_str(),
            ),
            ("GIT_CONFIG_COUNT", counted, REMOTE),
            (
                "GIT_CONFIG_PARAMETERS",
                &[("GIT_CONFIG_PARAMETERS", parameters.as_str())],
                REMOTE,
            ),
        ] {
            if clone_succeeds(caller, &[], url, &tmp.path().join(name)) {
                loosened.push(name);
            }
        }

        // `protocol.file.allow` stands in for HTTPS, which needs a network.
        let allow_file = ["-c", "protocol.file.allow=always"];
        let dest = tmp.path().join("GIT_TEMPLATE_DIR");
        let caller = [("GIT_TEMPLATE_DIR", template.as_str())];
        assert!(
            clone_succeeds(&caller, &allow_file, &planted, &dest),
            "the clone the template check reads",
        );
        if dest.join(".git/hooks/post-checkout").exists() {
            loosened.push("GIT_TEMPLATE_DIR");
        }

        for name in [
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_OBJECT_DIRECTORY",
            "GIT_COMMON_DIR",
        ] {
            let outside = tmp.path().join(format!("{name}.outside"));
            let caller = [(name, &*outside.display().to_string())];
            let cloned = clone_succeeds(&caller, &allow_file, &planted, &tmp.path().join(name));
            if outside.exists() {
                loosened.push(name);
            } else {
                assert!(cloned, "the clone the {name} check reads");
            }
        }

        // Unverified TLS shows only against a server, so this one is read off
        // the command.
        let hardened = build_clone_command(&planted, tmp.path());
        if !hardened
            .get_envs()
            .any(|(key, value)| key == "GIT_SSL_NO_VERIFY" && value.is_none())
        {
            loosened.push("GIT_SSL_NO_VERIFY");
        }

        assert_eq!(
            loosened,
            Vec::<&str>::new(),
            "variables that loosened the clone"
        );
    }

    #[test]
    fn format_clone_command_matches_canonical_shape() {
        let s = format_clone_command(skill_repo_url(), "/home/u/.claude/skills/xurl-rs");
        assert_eq!(
            s,
            "git clone --depth 1 https://github.com/brettdavies/xurl-rs-skill.git /home/u/.claude/skills/xurl-rs",
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_cannot_run_is_a_failed_clone_and_a_missing_one_is_no_git() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = dir.path().join("data");
        std::fs::write(&data, "x").expect("write the file");

        assert_eq!(
            spawn_git_clone(&mut Command::new(&data)),
            Err(InstallError::GitCloneFailed { code: 1 })
        );
        assert_eq!(
            spawn_git_clone(&mut Command::new(dir.path().join("missing"))),
            Err(InstallError::GitNotFound)
        );
    }
}
