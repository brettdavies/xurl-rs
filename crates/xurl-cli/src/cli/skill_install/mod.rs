//! `xr skill install <host>` — write the skill `xr` carries into a host's
//! canonical skills directory, with no network and no git. `xr skill update`
//! fetches the bundle with a hardened `git clone`.
//!
//! Pipeline:
//!
//! ```text
//!   clap parse (host, --dry-run, --output)
//!         |
//!         v
//!   resolve_host(SkillHost) -> dest_template
//!         |
//!         v
//!   skill_env.destination(host)
//!     host config-dir var, else XURL_SKILL_HOME,
//!     else host base-dir var, else HOME
//!         |                   -- none set --> MissingHome (reason=home-not-set)
//!         v
//!      dry_run? --yes--> emit envelope (mode=dry-run, would_succeed)
//!         |
//!         no
//!         v
//!   check_destination()       -- conflict --> envelope(error, reason)
//!    (canonicalize)
//!         |
//!         v
//!   embedded::install_into(dest) -- failed write --> reason=io
//!         |
//!         v
//!      success envelope
//! ```
//!
//! Hardening surface:
//! - `GIT_HARDEN_FLAGS` — five `-c key=value` pairs (`credential.helper`,
//!   `core.askPass`, `protocol.allow=never`, `protocol.https.allow=always`,
//!   `http.followRedirects=false`).
//! - `GIT_HARDEN_ENV_REMOVE` — fourteen env vars stripped before spawn (SSH /
//!   proxy / askpass / exec-path / protocol / injected-config / template /
//!   repository-path / TLS-verification overrides).
//! - `GIT_HARDEN_ENV_SET` — `GIT_CONFIG_GLOBAL=/dev/null`,
//!   `GIT_CONFIG_SYSTEM=/dev/null`, `GIT_TERMINAL_PROMPT=0` — disable every
//!   layer of user-controlled git config and block credential prompts.

use std::io::Write;

use crate::cli::envelope::Reason;
use crate::cli::hints::NextStep;
use crate::cli::output::OutputConfig;
use crate::cli::rerun::CarriedStep;

mod bundle;
mod destination;
mod embedded;
mod git;
mod render;
mod update;

pub use destination::{DestinationStatus, SkillEnv, check_destination, expand_tilde_with};
pub use git::{
    GIT_HARDEN_ENV_REMOVE, GIT_HARDEN_ENV_SET, GIT_HARDEN_FLAGS, build_clone_command,
    format_clone_command,
};
pub use update::{run_update, run_update_multi};

use render::{emit_envelope, render_envelope, render_multi, render_structured};

// `SkillHost`, `KNOWN_HOSTS`, `resolve_host`, `host_envelope_str`,
// `config_dir_env`, `CONFIG_DIR_VARS`, `base_dir_env`, `BASE_DIR_VARS`, and
// `legacy_destination` are generated at build time from
// `src/cli/skill_install/skill.json`, which is where a host is added,
// removed, or given different variables.
#[allow(missing_docs)]
mod generated_hosts {
    include!(concat!(env!("OUT_DIR"), "/generated_hosts.rs"));
}

pub use generated_hosts::{
    BASE_DIR_VARS, CONFIG_DIR_VARS, KNOWN_HOSTS, SkillHost, base_dir_env, config_dir_env,
    host_envelope_str, legacy_destination, resolve_host,
};

/// Typed install error — closed set matching the envelope `reason` taxonomy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    /// Neither the host's config- or base-directory variable,
    /// `XURL_SKILL_HOME`, nor `$HOME` is set; cannot expand a `~` destination
    /// template.
    MissingHome,
    /// The resolved destination already holds files.
    DestNotEmpty,
    /// The resolved destination path exists as a regular file (or device /
    /// socket / fifo).
    DestIsFile,
    /// `git` was not found on `$PATH` when the spawn was attempted.
    GitNotFound,
    /// `git clone` exited with a non-zero status. `code` carries the
    /// observed exit code (1 when the process terminated without one).
    GitCloneFailed {
        /// Exit code reported by the failed `git clone` invocation.
        code: i32,
    },
    /// `skill update` could not swap a fresh clone in for the bundle at the
    /// destination, or remove the copy it replaced.
    RemoveFailed,
    /// `skill install` could not write the skill at the destination.
    WriteFailed,
}

impl InstallError {
    /// Kebab-case identifier for the envelope `reason` field.
    pub fn reason(&self) -> &'static str {
        match self {
            InstallError::MissingHome => "home-not-set",
            InstallError::DestNotEmpty => "destination-not-empty",
            InstallError::DestIsFile => "destination-is-file",
            InstallError::GitNotFound => "git-not-found",
            InstallError::GitCloneFailed { .. } => "git-clone-failed",
            InstallError::RemoveFailed => "remove-failed",
            InstallError::WriteFailed => "io",
        }
    }

    /// The exit code a run that fails this way ends on.
    fn exit_code(&self) -> i32 {
        match self {
            InstallError::GitCloneFailed { code } => *code,
            _ => 1,
        }
    }
}

/// Result envelope shared by both `--output text` and `--output json`.
/// Uniform across success and error paths per the project envelope rules.
#[derive(Debug, Clone, serde::Serialize)]
pub struct InstallEnvelope {
    /// Action discriminator: `"skill-install"` or `"skill-update"`.
    pub action: &'static str,
    /// Target host slug (e.g. `"claude_code"`).
    pub host: &'static str,
    /// Resolved destination path, with `~` expanded or a host config- or
    /// base-directory variable applied.
    pub install_dir: String,
    /// The `git clone` command `skill update` runs (hardening flags omitted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command_preview: Option<String>,
    /// Pre-clone state of `install_dir` per [`DestinationStatus`].
    pub destination_status: &'static str,
    /// Outcome discriminator: `"ok"`, `"error"`, or `"dry_run"`.
    pub status: &'static str,
    /// Dry-run-only: would the install have succeeded?
    #[serde(skip_serializing_if = "Option::is_none")]
    pub would_succeed: Option<bool>,
    /// Process exit code for the install run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// Kebab-case error reason from [`InstallError::reason`]; `None` on success.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    /// A copy of the bundle found at a location other than `install_dir` that
    /// the host still reads, such as Codex's deprecated `~/.codex/skills`.
    /// `skill update` removes it and installs at `install_dir`; `skill
    /// install` leaves it in place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_install_dir: Option<String>,
    /// The directory `skill update` refused to replace because it holds
    /// something other than the bundle: `install_dir` or
    /// `legacy_install_dir`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused_dir: Option<String>,
    /// What went wrong and how to clear it, on a failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// What to do about [`Self::reason`]; `None` on success.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_step: Option<CarriedStep>,
}

impl InstallEnvelope {
    /// Fills [`Self::next_step`] from the failure this envelope reports.
    ///
    /// A destination that already holds files is `skill update`'s to look
    /// at, since it replaces a bundle and refuses anything else, and a host
    /// with nothing installed is `skill install`'s to fill, so those two name
    /// the sibling verb. That refusal from `skill update` itself has no
    /// sibling left to name. A clone that failed is tried again. The rest are
    /// the machine's state, which no `xr` command changes, and a failed write
    /// also names the README section on the skill.
    fn with_next_step(mut self, out: &OutputConfig) -> Self {
        let host = self.host;
        let action = self.action;
        let step = self.reason.and_then(|reason| match reason {
            "destination-not-empty" if action == ACTION_UPDATE => Some(NextStep::fix_input(None)),
            "destination-not-empty" => {
                Some(NextStep::run_command(format!("xr skill update {host}")))
            }
            REASON_NOT_INSTALLED => Some(NextStep::run_command(format!("xr skill install {host}"))),
            "git-clone-failed" => Some(NextStep::retry(None)),
            "home-not-set" | "destination-is-file" | "git-not-found" | "remove-failed" => {
                Some(NextStep::fix_input(None))
            }
            "io" => Some(NextStep::fix_input(Some(SKILL_DOCS.to_string()))),
            _ => None,
        });
        self.next_step = step.map(|step| out.carry(step));
        self
    }

    /// Fills [`Self::message`] on a failure that has no sentence of its own,
    /// or a dry run's report of one.
    fn with_message(mut self) -> Self {
        if self.is_failure() && self.message.is_none() {
            self.message = render::failure_message(&self);
        }
        self
    }

    /// This envelope as a run that `error` ends, and a dry run's report of
    /// the run it would end.
    fn refused(mut self, error: &InstallError, dry_run: bool) -> Self {
        self.status = refused_status(dry_run);
        self.would_succeed = dry_run.then_some(false);
        self.exit_code = Some(error.exit_code());
        self.reason = Some(error.reason());
        self
    }

    /// Whether this reports a failure: a real run's, or the one a dry run says
    /// its real run would end on.
    fn is_failure(&self) -> bool {
        self.status == STATUS_ERROR || self.would_succeed == Some(false)
    }
}

/// The `status` of a run that failed: the error of a real run, and a dry run's
/// own, which reports the refusal in its other keys.
fn refused_status(dry_run: bool) -> &'static str {
    if dry_run {
        STATUS_DRY_RUN
    } else {
        STATUS_ERROR
    }
}

/// Multi-host envelope for `--all` invocations.
#[derive(Debug, Clone, serde::Serialize)]
pub struct InstallMultiEnvelope {
    /// Action discriminator: `"skill-install"` or `"skill-update"`.
    pub action: &'static str,
    /// Aggregate outcome: `"ok"`, `"error"`, or `"dry_run"`.
    pub status: &'static str,
    /// Dry-run-only: would the run succeed on every host?
    #[serde(skip_serializing_if = "Option::is_none")]
    pub would_succeed: Option<bool>,
    /// One [`InstallEnvelope`] per host, in [`KNOWN_HOSTS`] order.
    pub installations: Vec<InstallEnvelope>,
    /// Worst exit code observed across [`Self::installations`]; on a dry run,
    /// the worst its real run would end on.
    pub exit_code: i32,
    /// On a failure, the `reason` of the host with the worst exit code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    /// On a failure, which hosts failed and why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// On a failure, the step of the host with the worst exit code. Each entry
    /// in [`Self::installations`] carries its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_step: Option<CarriedStep>,
}

impl InstallMultiEnvelope {
    /// Aggregates the hosts of one `--all` run. The first host with the worst
    /// exit code speaks for the run at the top level.
    fn of(action: &'static str, dry_run: bool, installations: Vec<InstallEnvelope>) -> Self {
        let failed: Vec<&InstallEnvelope> = installations
            .iter()
            .filter(|env| env.is_failure())
            .collect();
        let worst = failed
            .iter()
            .rev()
            .max_by_key(|env| env.exit_code.unwrap_or(1));
        let status = match worst {
            _ if dry_run => STATUS_DRY_RUN,
            Some(_) => STATUS_ERROR,
            None => STATUS_OK,
        };
        let message = worst.map(|_| render::hosts_failed_message(&failed, installations.len()));
        let exit_code = worst.map_or(0, |env| env.exit_code.unwrap_or(1));
        let reason = worst.and_then(|env| env.reason);
        let next_step = worst.and_then(|env| env.next_step.clone());
        let would_succeed = dry_run.then_some(worst.is_none());
        Self {
            action,
            status,
            would_succeed,
            installations,
            exit_code,
            reason,
            message,
            next_step,
        }
    }

    /// The code the process ends on. A dry run answers at 0 whatever it found,
    /// and reports the real run's code in [`Self::exit_code`].
    fn process_exit_code(&self) -> i32 {
        if self.status == STATUS_DRY_RUN {
            0
        } else {
            self.exit_code
        }
    }
}

/// The README section on installing and updating the skill.
const SKILL_DOCS: &str =
    "https://github.com/brettdavies/xurl-rs/blob/main/crates/xurl-cli/README.md#skill-bundle";

const ACTION_INSTALL: &str = "skill-install";
const ACTION_UPDATE: &str = "skill-update";
const STATUS_DRY_RUN: &str = "dry_run";
const STATUS_OK: &str = "ok";
const STATUS_ERROR: &str = "error";
const STATUS_SKIPPED: &str = "skipped";

/// Reason paired with [`STATUS_SKIPPED`] when `skill update --all` passes over a
/// host whose destination does not exist. Update refreshes what is installed;
/// installing everywhere is what `skill install --all` is for.
const REASON_NOT_INSTALLED: &str = "not-installed";

/// Compute the envelope without writing (dry-run) or, in a real run, after
/// writing the skill. A copy at the host's legacy location is named in the
/// envelope and left in place.
pub fn compute_install_envelope(
    host: SkillHost,
    dry_run: bool,
    skill_env: &SkillEnv,
    out: &OutputConfig,
) -> InstallEnvelope {
    let mut envelope = install_envelope(host, dry_run, skill_env);
    envelope.legacy_install_dir = skill_env
        .legacy_copy(host)
        .map(|path| path.display().to_string());
    envelope.with_next_step(out).with_message()
}

fn install_envelope(host: SkillHost, dry_run: bool, skill_env: &SkillEnv) -> InstallEnvelope {
    let mut envelope = InstallEnvelope {
        action: ACTION_INSTALL,
        host: host_envelope_str(host),
        // Without a home the destination cannot be resolved, so the template
        // and its literal `~` are the most specific thing to report.
        install_dir: resolve_host(host).to_string(),
        command_preview: None,
        destination_status: DestinationStatus::Absent.as_envelope_str(),
        status: STATUS_OK,
        would_succeed: None,
        exit_code: Some(0),
        reason: None,
        legacy_install_dir: None,
        refused_dir: None,
        message: None,
        next_step: None,
    };

    let Ok(dest) = skill_env.destination(host) else {
        return envelope.refused(&InstallError::MissingHome, dry_run);
    };
    envelope.install_dir = dest.display().to_string();

    match check_destination(&dest) {
        Ok(status) => envelope.destination_status = status.as_envelope_str(),
        Err(error) => {
            let status = if error == InstallError::DestIsFile {
                DestinationStatus::File
            } else {
                DestinationStatus::NonEmptyDir
            };
            envelope.destination_status = status.as_envelope_str();
            return envelope.refused(&error, dry_run);
        }
    }

    if dry_run {
        envelope.status = STATUS_DRY_RUN;
        envelope.would_succeed = Some(true);
    } else if let Err(failed) = embedded::install_into(&dest) {
        envelope.message = Some(format!(
            "{} could not be written: {}. Check the permissions and free space there, then run \
             this again.",
            failed.path.display(),
            failed.source
        ));
        return envelope.refused(&InstallError::WriteFailed, dry_run);
    }
    envelope
}

/// Orchestrate the install pipeline for a single host. Writes the envelope to
/// `stdout` and returns the exit code.
pub fn run_install(
    host: SkillHost,
    dry_run: bool,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    skill_env: &SkillEnv,
) -> i32 {
    let envelope = compute_install_envelope(host, dry_run, skill_env, out);
    let rendered = render_envelope(&envelope, &out.format);
    let _ = writeln!(stdout, "{rendered}");
    if envelope.status == STATUS_ERROR {
        envelope.exit_code.unwrap_or(1)
    } else {
        0
    }
}

/// Multi-host wrapper: when `all` is set, iterates every entry in
/// [`KNOWN_HOSTS`]; otherwise dispatches to [`run_install`] for the single
/// host. Per-host failures are reported in the result stream but do not abort
/// the run — the exit code is the worst observed.
pub fn run_install_multi(
    host: Option<SkillHost>,
    all: bool,
    dry_run: bool,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    skill_env: &SkillEnv,
) -> i32 {
    if all {
        return run_for_all_hosts(dry_run, out, stdout, skill_env);
    }
    let Some(host) = host else {
        return emit_missing_host_envelope(out, stdout);
    };
    run_install(host, dry_run, out, stdout, skill_env)
}

/// Render a per-host envelope sequence as a single multi envelope.
fn run_for_all_hosts(
    dry_run: bool,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    skill_env: &SkillEnv,
) -> i32 {
    let installations = SkillHost::ALL
        .iter()
        .map(|host| compute_install_envelope(*host, dry_run, skill_env, out))
        .collect();
    let multi = InstallMultiEnvelope::of(ACTION_INSTALL, dry_run, installations);
    let rendered = render_multi(&multi, &out.format);
    let _ = writeln!(stdout, "{rendered}");
    multi.process_exit_code()
}

/// Emit a hint envelope listing the known hosts. Returned when neither a host
/// nor `--all` is supplied.
fn emit_missing_host_envelope(out: &OutputConfig, stdout: &mut dyn Write) -> i32 {
    if out.format.is_structured() {
        let json = serde_json::json!({
            "action": ACTION_INSTALL,
            "status": "error",
            "reason": Reason::MissingHost,
            "exit_code": 2,
            "message": "missing target host; pass <host> or --all",
            "known_hosts": KNOWN_HOSTS,
            "next_step": out.carry(NextStep::show_help("xr skill install --help".to_string())),
        });
        let _ = writeln!(stdout, "{}", render_structured(&json, &out.format));
    } else {
        let _ = writeln!(
            stdout,
            "error: missing target host; pass <host> or --all\nsupported hosts:"
        );
        for h in KNOWN_HOSTS {
            let _ = writeln!(stdout, "  {h}");
        }
    }
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_known_host_key_round_trips_through_from_key() {
        for &expected in KNOWN_HOSTS {
            let parsed = SkillHost::from_key(expected)
                .unwrap_or_else(|| panic!("KNOWN_HOSTS entry {expected:?} not parseable"));
            assert_eq!(host_envelope_str(parsed), expected);
        }
        assert_eq!(SkillHost::from_key("no_such_host"), None);
    }

    #[test]
    fn known_hosts_matches_all_in_count_and_order() {
        let variant_names: Vec<&str> = SkillHost::ALL
            .iter()
            .map(|host| host_envelope_str(*host))
            .collect();
        assert_eq!(
            variant_names,
            KNOWN_HOSTS.to_vec(),
            "SkillHost::ALL and KNOWN_HOSTS must stay in lockstep",
        );
    }

    #[test]
    fn resolve_host_returns_the_manifest_destination_for_every_variant() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("skill.json")).expect("the manifest is valid JSON");

        for &host_name in KNOWN_HOSTS {
            let host = SkillHost::from_key(host_name)
                .unwrap_or_else(|| panic!("KNOWN_HOSTS entry {host_name:?} unparseable"));

            assert_eq!(
                manifest["destinations"][host_name].as_str(),
                Some(resolve_host(host)),
                "destination mismatch for {host_name}"
            );
        }
    }

    #[test]
    fn install_names_a_legacy_copy_and_leaves_it_in_place() {
        let home = tempfile::TempDir::new().expect("tempdir");
        let host = SkillHost::ALL
            .iter()
            .copied()
            .find(|&host| legacy_destination(host).is_some())
            .expect("a host with a legacy location");
        let legacy = expand_tilde_with(
            legacy_destination(host).expect("found above"),
            home.path().to_str(),
        )
        .expect("home is set in the test");
        std::fs::create_dir_all(&legacy).expect("create the legacy copy");
        let skill_env = SkillEnv {
            home: home.path().to_str().map(String::from),
            ..SkillEnv::default()
        };

        let envelope = compute_install_envelope(
            host,
            true,
            &skill_env,
            &OutputConfig::new(
                crate::cli::output::OutputFormat::Text,
                false,
                false,
                crate::cli::ColorChoice::Never,
            ),
        );
        assert_eq!(envelope.legacy_install_dir.as_deref(), legacy.to_str());
        assert!(legacy.exists(), "install leaves the legacy copy alone");
    }
}
