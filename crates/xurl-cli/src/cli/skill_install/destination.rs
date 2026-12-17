//! Destination resolution and inspection. Owns the pre-write status
//! taxonomy and the path functions that resolve and vet an install directory.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::{
    InstallError, SkillHost, base_dir_env, config_dir_env, legacy_destination, resolve_host,
};

/// The environment a skill destination resolves against, as data.
///
/// A host's own config-directory variable, when set, relocates that host's
/// destination. Otherwise `~` expands against `skill_home`; failing that, a
/// base-directory variable the host follows relocates its prefix, and `~`
/// expands against `home`. An empty value counts as unset, and a value that is
/// `~` or starts with `~/` expands against `home` too, as a shell would.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkillEnv {
    /// `HOME`.
    pub home: Option<String>,
    /// `XURL_SKILL_HOME`, which stands in for `HOME` in skill destinations.
    pub skill_home: Option<String>,
    /// The host config- and base-directory variables that are set, by name.
    pub config_dirs: BTreeMap<String, String>,
}

impl SkillEnv {
    /// `host`'s install directory, resolved from its `~`-prefixed destination
    /// template.
    pub fn destination(&self, host: SkillHost) -> Result<PathBuf, InstallError> {
        let template = resolve_host(host);
        if let Some(dir) = self.relocated(template, config_dir_env(host))? {
            return Ok(dir);
        }
        if let Some(base) = self.skill_base()? {
            return Ok(below(&base, template));
        }
        if let Some(dir) = self.relocated(template, base_dir_env(host))? {
            return Ok(dir);
        }
        expand_tilde_with(template, self.home.as_deref())
    }

    /// The copy of the bundle at `host`'s legacy location, when one exists.
    /// That location expands against `skill_home`, then `home`; no host
    /// variable relocates it.
    pub fn legacy_copy(&self, host: SkillHost) -> Option<PathBuf> {
        let template = legacy_destination(host)?;
        let path = match self.skill_base().ok()? {
            Some(base) => below(&base, template),
            None => expand_tilde_with(template, self.home.as_deref()).ok()?,
        };
        if !path.exists() {
            return None;
        }
        // A skills directory linked to the other one makes both names one
        // copy, and removing the legacy one would remove the install.
        let installed = self
            .destination(host)
            .ok()
            .and_then(|dest| fs::canonicalize(dest).ok());
        (installed.is_none() || installed != fs::canonicalize(&path).ok()).then_some(path)
    }

    /// `template` with the `(var, replaces)` prefix swapped for `var`'s value,
    /// when that variable is set and not empty.
    fn relocated(
        &self,
        template: &str,
        entry: Option<(&str, &str)>,
    ) -> Result<Option<PathBuf>, InstallError> {
        let Some((var, replaces)) = entry else {
            return Ok(None);
        };
        let Some(dir) = self.config_dirs.get(var).filter(|dir| !dir.is_empty()) else {
            return Ok(None);
        };
        let rest = template
            .strip_prefix(replaces)
            .and_then(|rest| rest.strip_prefix('/'))
            .expect("build.rs checks that `replaces` is a directory prefix of the template");
        let base = expand_tilde_with(dir, self.home.as_deref())?;
        Ok(Some(base.join(rest)))
    }

    /// `XURL_SKILL_HOME` when it is set and not empty.
    fn skill_base(&self) -> Result<Option<PathBuf>, InstallError> {
        self.skill_home
            .as_deref()
            .filter(|dir| !dir.is_empty())
            .map(|dir| expand_tilde_with(dir, self.home.as_deref()))
            .transpose()
    }
}

/// Snapshot of what [`check_destination`] found at the resolved path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestinationStatus {
    /// Nothing exists at the resolved path.
    Absent,
    /// An empty directory exists; safe to write into.
    EmptyDir,
    /// A directory with at least one entry blocks the write.
    NonEmptyDir,
    /// A regular file (or device / socket / fifo) blocks the write.
    File,
}

impl DestinationStatus {
    /// Kebab-case identifier for the JSON envelope `destination_status` field.
    pub fn as_envelope_str(self) -> &'static str {
        match self {
            DestinationStatus::Absent => "absent",
            DestinationStatus::EmptyDir => "empty-dir",
            DestinationStatus::NonEmptyDir => "non-empty-dir",
            DestinationStatus::File => "file",
        }
    }
}

/// Expands a leading `~` or `~/` to `home`. Pure passthrough on inputs that
/// do not start with `~`. `MissingHome` only fires when the input actually
/// begins with `~` and `home` is `None` or empty. The caller supplies `home`
/// from the environment it resolved, so nothing here reads the process.
pub fn expand_tilde_with(template: &str, home: Option<&str>) -> Result<PathBuf, InstallError> {
    let needs_home = template == "~" || template.starts_with("~/");
    if !needs_home {
        return Ok(PathBuf::from(template));
    }
    let home = home
        .filter(|s| !s.is_empty())
        .ok_or(InstallError::MissingHome)?;
    if template == "~" {
        return Ok(PathBuf::from(home));
    }
    let rest = template
        .strip_prefix("~/")
        .expect("template starts with ~/ per the branch guard");
    let mut p = PathBuf::from(home);
    p.push(rest);
    Ok(p)
}

/// `template` with its leading `~` taken as `base`.
fn below(base: &Path, template: &str) -> PathBuf {
    match template.strip_prefix("~/") {
        Some(rest) => base.join(rest),
        None if template == "~" => base.to_path_buf(),
        None => PathBuf::from(template),
    }
}

/// Canonicalizes the path so a symlinked skills directory resolves to its
/// real target before the check runs. Returns `Absent`/`EmptyDir` on success;
/// `DestIsFile` for a regular file, `DestNotEmpty` for a populated directory.
pub fn check_destination(path: &Path) -> Result<DestinationStatus, InstallError> {
    match path.try_exists() {
        Ok(false) => return Ok(DestinationStatus::Absent),
        Ok(true) => {}
        Err(_) => return Err(InstallError::DestNotEmpty),
    }

    let canonical = fs::canonicalize(path).map_err(|_| InstallError::DestNotEmpty)?;
    let metadata = fs::metadata(&canonical).map_err(|_| InstallError::DestNotEmpty)?;

    if metadata.is_file() {
        return Err(InstallError::DestIsFile);
    }

    if metadata.is_dir() {
        let mut entries = fs::read_dir(&canonical).map_err(|_| InstallError::DestNotEmpty)?;
        if entries.next().is_some() {
            return Err(InstallError::DestNotEmpty);
        }
        return Ok(DestinationStatus::EmptyDir);
    }

    // Block / char devices, sockets, fifos — treat as a file conflict.
    Err(InstallError::DestIsFile)
}

#[cfg(test)]
mod tests {
    use super::super::{KNOWN_HOSTS, base_dir_env};
    use super::*;

    #[test]
    fn expand_tilde_replaces_leading_tilde_slash_with_home() {
        let got = expand_tilde_with("~/.claude/skills/xurl-rs", Some("/home/test"))
            .expect("HOME present + ~/ prefix should expand cleanly");
        assert_eq!(got, PathBuf::from("/home/test/.claude/skills/xurl-rs"));
    }

    #[test]
    fn expand_tilde_missing_home_only_when_input_starts_with_tilde() {
        let err = expand_tilde_with("~/anything", None)
            .expect_err("HOME unset + tilde input should be MissingHome");
        assert_eq!(err, InstallError::MissingHome);

        let err_empty =
            expand_tilde_with("~", Some("")).expect_err("HOME empty string is treated as unset");
        assert_eq!(err_empty, InstallError::MissingHome);
    }

    #[test]
    fn expand_tilde_no_tilde_passthrough() {
        let got = expand_tilde_with("/abs/path", Some("/home/test"))
            .expect("non-tilde input never errors");
        assert_eq!(got, PathBuf::from("/abs/path"));

        let got_no_home =
            expand_tilde_with("/abs/path", None).expect("non-tilde input ignores HOME");
        assert_eq!(got_no_home, PathBuf::from("/abs/path"));
    }

    #[test]
    fn check_destination_absent_for_nonexistent_path() {
        let tmp = tempfile::tempdir().expect("tempdir creation");
        let target = tmp.path().join("does-not-exist");
        let status = check_destination(&target).expect("absent path should be Ok(Absent)");
        assert_eq!(status, DestinationStatus::Absent);
    }

    #[test]
    fn check_destination_empty_dir() {
        let tmp = tempfile::tempdir().expect("tempdir creation");
        let status = check_destination(tmp.path()).expect("empty tempdir should be Ok(EmptyDir)");
        assert_eq!(status, DestinationStatus::EmptyDir);
    }

    #[test]
    fn check_destination_non_empty_dir_errors() {
        let tmp = tempfile::tempdir().expect("tempdir creation");
        std::fs::write(tmp.path().join("placeholder"), b"x").expect("write placeholder");
        let err = check_destination(tmp.path()).expect_err("populated dir should be DestNotEmpty");
        assert_eq!(err, InstallError::DestNotEmpty);
    }

    #[test]
    fn check_destination_regular_file_errors() {
        let tmp = tempfile::tempdir().expect("tempdir creation");
        let target = tmp.path().join("a-file");
        std::fs::write(&target, b"contents").expect("write file");
        let err = check_destination(&target).expect_err("file should be DestIsFile");
        assert_eq!(err, InstallError::DestIsFile);
    }

    /// The first host that documents a config-dir variable, with its variable.
    fn host_with_var() -> (SkillHost, &'static str, &'static str) {
        SkillHost::ALL
            .iter()
            .find_map(|&host| config_dir_env(host).map(|(var, replaces)| (host, var, replaces)))
            .expect("a host with a config-dir variable")
    }

    /// The first host that follows a base-directory variable, with its
    /// variable and the destination remainder below that variable's prefix.
    fn host_with_base_var() -> (SkillHost, &'static str, &'static str) {
        SkillHost::ALL
            .iter()
            .find_map(|&host| {
                let (var, replaces) = base_dir_env(host)?;
                let rest = resolve_host(host)
                    .strip_prefix(replaces)
                    .and_then(|rest| rest.strip_prefix('/'))
                    .expect("replaces is a directory prefix of the template");
                Some((host, var, rest))
            })
            .expect("a host with a base-directory variable")
    }

    fn env(home: Option<&str>, skill_home: Option<&str>, dirs: &[(&str, &str)]) -> SkillEnv {
        SkillEnv {
            home: home.map(String::from),
            skill_home: skill_home.map(String::from),
            config_dirs: dirs
                .iter()
                .map(|(var, dir)| ((*var).to_string(), (*dir).to_string()))
                .collect(),
        }
    }

    #[test]
    fn a_host_config_dir_resolves_without_home_and_wins_over_skill_home() {
        let (host, var, replaces) = host_with_var();
        let template = resolve_host(host);
        let rest = &template[replaces.len() + 1..];
        let got = env(None, Some("/skill"), &[(var, "/cfg")])
            .destination(host)
            .expect("a set host variable needs no home");
        assert_eq!(got, Path::new("/cfg").join(rest));
    }

    #[test]
    fn nothing_set_is_missing_home() {
        let (host, _, _) = host_with_var();
        let got = SkillEnv::default().destination(host);
        assert_eq!(got, Err(InstallError::MissingHome));
    }

    #[test]
    fn a_base_dir_var_stands_in_only_while_skill_home_is_unset() {
        let (host, var, rest) = host_with_base_var();
        let home_rest = resolve_host(host).strip_prefix("~/").expect("~/ template");

        let base_only = env(None, None, &[(var, "/base")]).destination(host);
        assert_eq!(base_only, Ok(Path::new("/base").join(rest)));

        let with_skill_home = env(Some("/home"), Some("/skill"), &[(var, "/base")]);
        assert_eq!(
            with_skill_home.destination(host),
            Ok(Path::new("/skill").join(home_rest)),
            "XURL_SKILL_HOME replaces the whole home, base-directory variables included"
        );

        let empty_base = env(Some("/home"), None, &[(var, "")]).destination(host);
        assert_eq!(empty_base, Ok(Path::new("/home").join(home_rest)));
    }

    #[test]
    fn a_host_config_dir_wins_over_its_base_dir_var() {
        let Some((host, config_var, base_var)) = SkillHost::ALL
            .iter()
            .find_map(|&host| Some((host, config_dir_env(host)?.0, base_dir_env(host)?.0)))
        else {
            return;
        };
        let (_, replaces) = config_dir_env(host).expect("checked above");
        let rest = resolve_host(host)
            .strip_prefix(replaces)
            .and_then(|rest| rest.strip_prefix('/'))
            .expect("replaces is a directory prefix of the template");
        let got = env(
            Some("/home"),
            None,
            &[(config_var, "/cfg"), (base_var, "/base")],
        )
        .destination(host);
        assert_eq!(got, Ok(Path::new("/cfg").join(rest)));
    }

    fn host(key: &str) -> SkillHost {
        SkillHost::from_key(key).unwrap_or_else(|| panic!("{key} is a known host"))
    }

    #[test]
    fn each_host_resolves_to_the_folder_its_product_reads() {
        let table = [
            ("antigravity", "/h/.gemini/antigravity-cli/skills/xurl-rs"),
            ("claude", "/h/.claude/skills/xurl-rs"),
            ("codex", "/h/.agents/skills/xurl-rs"),
            ("copilot", "/h/.copilot/skills/xurl-rs"),
            ("cursor", "/h/.cursor/skills/xurl-rs"),
            ("droid", "/h/.factory/skills/xurl-rs"),
            ("hermes", "/h/.hermes/skills/xurl-rs"),
            ("openclaw", "/h/.openclaw/skills/xurl-rs"),
            ("opencode", "/h/.config/opencode/skills/xurl-rs"),
        ];
        let at_home = env(Some("/h"), None, &[]);

        for (key, folder) in table {
            assert_eq!(
                at_home.destination(host(key)),
                Ok(PathBuf::from(folder)),
                "{key}"
            );
        }
        let keys: Vec<&str> = table.iter().map(|(key, _)| *key).collect();
        assert_eq!(KNOWN_HOSTS, keys.as_slice(), "the hosts `xr` knows");
    }

    #[test]
    fn a_hosts_own_variable_stands_in_for_its_hidden_directory() {
        let table = [
            ("copilot", "COPILOT_HOME", "/c/skills/xurl-rs"),
            ("hermes", "HERMES_HOME", "/c/skills/xurl-rs"),
            ("openclaw", "OPENCLAW_STATE_DIR", "/c/skills/xurl-rs"),
        ];

        for (key, var, folder) in table {
            let got = env(Some("/h"), Some("/skill"), &[(var, "/c")]).destination(host(key));
            assert_eq!(got, Ok(PathBuf::from(folder)), "{key}");
        }
    }

    #[test]
    fn openclaw_state_dir_wins_over_openclaw_home_and_over_skill_home() {
        let claw = host("openclaw");
        let both = [
            ("OPENCLAW_STATE_DIR", "/state"),
            ("OPENCLAW_HOME", "/clawhome"),
        ];

        let got = env(Some("/h"), None, &both).destination(claw);
        assert_eq!(got, Ok(PathBuf::from("/state/skills/xurl-rs")));

        let with_skill_home = env(Some("/h"), Some("/skill"), &both).destination(claw);
        assert_eq!(
            with_skill_home,
            Ok(PathBuf::from("/state/skills/xurl-rs")),
            "a host's own variable wins over XURL_SKILL_HOME"
        );
    }

    #[test]
    fn openclaw_home_stands_in_for_the_home_directory_below_skill_home() {
        let claw = host("openclaw");
        let home = [("OPENCLAW_HOME", "/clawhome")];

        let got = env(Some("/h"), None, &home).destination(claw);
        assert_eq!(got, Ok(PathBuf::from("/clawhome/.openclaw/skills/xurl-rs")));

        let with_skill_home = env(Some("/h"), Some("/skill"), &home).destination(claw);
        assert_eq!(
            with_skill_home,
            Ok(PathBuf::from("/skill/.openclaw/skills/xurl-rs"))
        );
    }

    #[test]
    fn a_leading_tilde_in_a_variable_stands_for_home() {
        type Case = (
            &'static str,
            Option<&'static str>,
            &'static [(&'static str, &'static str)],
            &'static str,
        );
        let cases: [Case; 6] = [
            (
                "claude",
                None,
                &[("CLAUDE_CONFIG_DIR", "~/cfg")],
                "/h/cfg/skills/xurl-rs",
            ),
            (
                "claude",
                None,
                &[("CLAUDE_CONFIG_DIR", "~")],
                "/h/skills/xurl-rs",
            ),
            (
                "claude",
                Some("~/sandbox"),
                &[],
                "/h/sandbox/.claude/skills/xurl-rs",
            ),
            ("claude", Some("~"), &[], "/h/.claude/skills/xurl-rs"),
            (
                "openclaw",
                None,
                &[("OPENCLAW_HOME", "~/c")],
                "/h/c/.openclaw/skills/xurl-rs",
            ),
            (
                "opencode",
                None,
                &[("XDG_CONFIG_HOME", "~/xdg")],
                "/h/xdg/opencode/skills/xurl-rs",
            ),
        ];

        for (key, skill_home, dirs, folder) in cases {
            let got = env(Some("/h"), skill_home, dirs).destination(host(key));
            assert_eq!(
                got,
                Ok(PathBuf::from(folder)),
                "{key} {skill_home:?} {dirs:?}"
            );
        }
    }

    #[test]
    fn a_leading_tilde_in_a_variable_with_no_home_is_missing_home() {
        let claude = host("claude");
        let by_skill_home = env(None, Some("~/s"), &[]).destination(claude);
        assert_eq!(by_skill_home, Err(InstallError::MissingHome));

        let by_host_var = env(None, None, &[("CLAUDE_CONFIG_DIR", "~/c")]).destination(claude);
        assert_eq!(by_host_var, Err(InstallError::MissingHome));
    }

    #[test]
    fn a_tilde_that_does_not_lead_the_value_stays_as_given() {
        let claude = host("claude");
        let got = env(Some("/h"), Some("/a/~/b"), &[]).destination(claude);
        assert_eq!(got, Ok(PathBuf::from("/a/~/b/.claude/skills/xurl-rs")));

        let named = env(Some("/h"), None, &[("CLAUDE_CONFIG_DIR", "~root/c")]).destination(claude);
        assert_eq!(named, Ok(PathBuf::from("~root/c/skills/xurl-rs")));
    }

    #[test]
    fn the_legacy_copy_is_found_below_a_tilde_skill_home() {
        let tmp = tempfile::tempdir().expect("tempdir creation");
        let legacy = tmp.path().join("sb/.codex/skills/xurl-rs");
        std::fs::create_dir_all(&legacy).expect("create the legacy copy");
        let home = tmp.path().to_str().expect("a UTF-8 temp path");

        let got = env(Some(home), Some("~/sb"), &[]).legacy_copy(host("codex"));
        assert_eq!(got, Some(legacy));
    }
}
