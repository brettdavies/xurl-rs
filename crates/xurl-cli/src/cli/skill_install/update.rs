//! `xr skill update` orchestration. Owns the replace-an-unedited-copy verb for
//! one host and for every host, plus the skip rule that keeps `--all` from
//! creating installations.

use std::fs;
use std::io::Write;
use std::path::Path;

use crate::cli::output::{OutputConfig, printable};

use super::bundle::{Occupant, remove, replace};
use super::{
    ACTION_UPDATE, DestinationStatus, InstallEnvelope, InstallError, InstallMultiEnvelope,
    REASON_NOT_INSTALLED, STATUS_DRY_RUN, STATUS_ERROR, STATUS_OK, STATUS_SKIPPED, SkillEnv,
    SkillHost, embedded, emit_envelope, emit_missing_host_envelope, host_envelope_str,
    render_envelope, render_multi, resolve_host,
};

/// Resolve one host's update outcome without emitting it. Replaces an unedited
/// copy of the skill at the destination with the one `xr` carries, and removes
/// an unedited copy at the host's legacy location, unless `dry_run` is set, so
/// the returned envelope reports what actually happened. Anything else at
/// either path is refused before a write, in a dry run and a real run alike.
///
/// The `action` field is `"skill-update"` so a consumer can tell update from
/// install at the JSON layer. Every other field mirrors the install envelope,
/// which is what lets [`run_update_multi`] aggregate hosts through the same
/// [`InstallMultiEnvelope`] that `skill install --all` uses.
fn compute_update_envelope(
    host: SkillHost,
    dry_run: bool,
    skill_env: &SkillEnv,
    out: &OutputConfig,
) -> InstallEnvelope {
    update_envelope(host, dry_run, skill_env)
        .with_next_step(out)
        .with_message()
}

/// The envelope before anything about the destination is known. Without a home
/// the destination cannot be resolved, so the template and its literal `~` are
/// the most specific thing to report.
fn unresolved(host: SkillHost) -> InstallEnvelope {
    InstallEnvelope {
        action: ACTION_UPDATE,
        host: host_envelope_str(host),
        install_dir: resolve_host(host).to_string(),
        destination_status: DestinationStatus::Absent.as_envelope_str(),
        status: STATUS_OK,
        would_succeed: None,
        exit_code: Some(0),
        reason: None,
        legacy_install_dir: None,
        refused_dir: None,
        message: None,
        next_step: None,
    }
}

fn update_envelope(host: SkillHost, dry_run: bool, skill_env: &SkillEnv) -> InstallEnvelope {
    let mut envelope = unresolved(host);
    let Ok(dest) = skill_env.destination(host) else {
        return envelope.refused(&InstallError::MissingHome, dry_run);
    };
    let occupant = Occupant::of(&dest);
    let legacy = skill_env.legacy_copy(host);
    envelope.install_dir = dest.display().to_string();
    envelope.destination_status = occupant.status().as_envelope_str();
    envelope.legacy_install_dir = legacy.as_ref().map(|path| path.display().to_string());

    let refusal = occupant
        .refusal()
        .map(|error| (error, dest.as_path(), occupant.clone()))
        .or_else(|| {
            let legacy = legacy.as_deref()?;
            let found = Occupant::of(legacy);
            Some((found.refusal()?, legacy, found))
        });
    if let Some((error, dir, found)) = refusal {
        return refuse(envelope, dir, &found, &error, dry_run);
    }

    if dry_run {
        envelope.status = STATUS_DRY_RUN;
        envelope.would_succeed = Some(true);
        return envelope;
    }

    if occupant == Occupant::Unedited {
        match replace(&dest) {
            Ok(None) => {}
            Ok(Some(staged)) => {
                envelope.message = Some(format!(
                    "The skill at {} is updated, but the copy it replaced could not be deleted. \
                     Delete {}, then run `xr skill update {}` again.",
                    dest.display(),
                    staged.display(),
                    envelope.host
                ));
                return envelope.refused(&InstallError::RemoveFailed, dry_run);
            }
            Err(left) => {
                // A copy edited since it was checked is back, and refused as such.
                let now = Occupant::of(&dest);
                if let Some(error) = now.refusal() {
                    return refuse(envelope, &dest, &now, &error, dry_run);
                }
                envelope.message = left.map(|old| {
                    format!(
                        "The swap at {} did not finish, and the copy that was there is now at {}. \
                         Move it back or delete it, then run this again.",
                        dest.display(),
                        old.display()
                    )
                });
                return envelope.refused(&InstallError::RemoveFailed, dry_run);
            }
        }
    } else if let Err(failed) = embedded::install_into(&dest) {
        envelope.message = Some(failed.message());
        return envelope.refused(&InstallError::WriteFailed, dry_run);
    }
    let Some(legacy) = legacy.as_deref() else {
        return envelope;
    };
    remove_legacy_copy(envelope, legacy, dry_run)
}

/// The envelope of an update that leaves `dir` alone because of what it holds.
fn refuse(
    mut envelope: InstallEnvelope,
    dir: &Path,
    found: &Occupant,
    error: &InstallError,
    dry_run: bool,
) -> InstallEnvelope {
    envelope.refused_dir = Some(dir.display().to_string());
    envelope.message = Some(refusal_message(dir, found, envelope.host));
    envelope.refused(error, dry_run)
}

/// The sentence a refusal carries, the same for a dry run and a real run.
fn refusal_message(dir: &Path, occupant: &Occupant, host: &str) -> String {
    let is_link = fs::symlink_metadata(dir).is_ok_and(|metadata| metadata.is_symlink());
    let dir = dir.display();
    if is_link {
        return format!(
            "{dir} is a symbolic link, which `xr skill update` does not replace, so nothing was \
             changed. Remove the link, then run `xr skill update {host}` again."
        );
    }
    match occupant {
        Occupant::Edited(Some(differs)) => format!(
            "{dir} differs from the skill `xr` installed there, first at {}, so nothing was \
             changed. Move your changes elsewhere, then run `xr skill update {host}` again.",
            printable(differs)
        ),
        Occupant::NotADirectory => format!(
            "{dir} is a file, so nothing was changed. Move it elsewhere, then run `xr skill \
             update {host}` again."
        ),
        _ => format!(
            "{dir} is not a copy of the skill that `xr` installed, so nothing was changed. Move \
             it elsewhere, then run `xr skill update {host}` again."
        ),
    }
}

/// Removes the copy at the host's legacy location, once the skill at its
/// destination is in place.
fn remove_legacy_copy(
    mut envelope: InstallEnvelope,
    legacy: &Path,
    dry_run: bool,
) -> InstallEnvelope {
    envelope.message = match remove(legacy) {
        Ok(None) => return envelope,
        Ok(Some(staged)) => Some(format!(
            "The skill is updated, but the old copy at {} could not be deleted. Delete {}.",
            legacy.display(),
            staged.display()
        )),
        Err(Some(moved)) => Some(format!(
            "The old copy at {} is now at {}. Move it back or delete it, then run this again.",
            legacy.display(),
            moved.display()
        )),
        Err(None) => {
            let now = Occupant::of(legacy);
            if let Some(error) = now.refusal() {
                return refuse(envelope, legacy, &now, &error, dry_run);
            }
            None
        }
    };
    envelope.refused(&InstallError::RemoveFailed, dry_run)
}

/// The envelope for a host `--all` passes over because nothing is installed
/// there. Carries exit code 0: a host with no installation is not a failure.
fn skipped_envelope(host: SkillHost, skill_env: &SkillEnv, out: &OutputConfig) -> InstallEnvelope {
    let mut envelope = unresolved(host);
    if let Ok(dest) = skill_env.destination(host) {
        envelope.install_dir = dest.display().to_string();
    }
    envelope.status = STATUS_SKIPPED;
    envelope.reason = Some(REASON_NOT_INSTALLED);
    envelope.with_next_step(out)
}

/// Whether a host currently has something to update, at its destination or
/// its legacy location.
fn is_installed(host: SkillHost, skill_env: &SkillEnv) -> bool {
    skill_env.destination(host).is_ok_and(|dest| dest.exists())
        || skill_env.legacy_copy(host).is_some()
}

/// Run the update pipeline for a single host and emit its envelope.
pub fn run_update(
    host: SkillHost,
    dry_run: bool,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    skill_env: &SkillEnv,
) -> i32 {
    let env = compute_update_envelope(host, dry_run, skill_env, out);
    let rendered = render_envelope(&env, &out.format);
    emit_envelope(stdout, &rendered, &out.format);
    if env.status == STATUS_ERROR {
        env.exit_code.unwrap_or(1)
    } else {
        0
    }
}

/// Multi-host wrapper for update. When `all` is set, refreshes every entry in
/// [`KNOWN_HOSTS`](super::KNOWN_HOSTS) that has an existing destination and
/// reports the rest as skipped, aggregating all of them into one
/// [`InstallMultiEnvelope`] exactly as `skill install --all` does. Otherwise
/// dispatches to [`run_update`] for the single host.
pub fn run_update_multi(
    host: Option<SkillHost>,
    all: bool,
    dry_run: bool,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    skill_env: &SkillEnv,
) -> i32 {
    if all {
        let installations = SkillHost::ALL
            .iter()
            .map(|h| {
                if is_installed(*h, skill_env) {
                    compute_update_envelope(*h, dry_run, skill_env, out)
                } else {
                    skipped_envelope(*h, skill_env, out)
                }
            })
            .collect();
        let multi = InstallMultiEnvelope::of(ACTION_UPDATE, dry_run, installations);
        let rendered = render_multi(&multi, &out.format);
        let _ = writeln!(stdout, "{rendered}");
        return multi.process_exit_code();
    }
    let Some(host) = host else {
        return emit_missing_host_envelope(ACTION_UPDATE, out, stdout);
    };
    run_update(host, dry_run, out, stdout, skill_env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::output::OutputFormat;
    use crate::cli::skill_install::expand_tilde_with;
    use tempfile::TempDir;

    fn first_host() -> SkillHost {
        SkillHost::ALL[0]
    }

    fn plain() -> OutputConfig {
        OutputConfig::new(
            OutputFormat::Text,
            false,
            false,
            crate::cli::ColorChoice::Never,
        )
    }

    /// A skill environment with only `HOME`, at `home`.
    fn at(home: &TempDir) -> SkillEnv {
        SkillEnv {
            home: home.path().to_str().map(String::from),
            ..SkillEnv::default()
        }
    }

    #[test]
    fn update_dry_run_reports_the_update_action_and_would_succeed() {
        let home = TempDir::new().expect("tempdir");
        let env = compute_update_envelope(first_host(), true, &at(&home), &plain());

        assert_eq!(env.action, "skill-update");
        assert_eq!(env.status, "dry_run");
        assert_eq!(env.would_succeed, Some(true));
        assert_eq!(env.exit_code, Some(0));
        assert_eq!(env.reason, None);
    }

    #[test]
    fn skipped_envelope_carries_the_not_installed_reason_and_a_zero_exit() {
        let home = TempDir::new().expect("tempdir");
        let env = skipped_envelope(first_host(), &at(&home), &plain());

        assert_eq!(env.action, "skill-update");
        assert_eq!(env.status, "skipped");
        assert_eq!(env.reason, Some("not-installed"));
        assert_eq!(env.exit_code, Some(0));
        assert_eq!(env.destination_status, "absent");
    }

    #[test]
    fn update_all_skips_every_uninstalled_host_and_still_succeeds() {
        let home = TempDir::new().expect("tempdir");
        let out = OutputConfig::new(
            OutputFormat::Json,
            false,
            false,
            crate::cli::ColorChoice::Never,
        );
        let mut stdout = Vec::new();

        let code = run_update_multi(None, true, true, &out, &mut stdout, &at(&home));
        assert_eq!(code, 0);

        let rendered = String::from_utf8(stdout).expect("utf8");
        let value: serde_json::Value = serde_json::from_str(&rendered).expect("one json object");

        assert_eq!(value["action"], "skill-update");
        assert_eq!(value["exit_code"], 0);
        let installations = value["installations"]
            .as_array()
            .expect("installations array");
        assert_eq!(installations.len(), SkillHost::ALL.len());
        for entry in installations {
            assert_eq!(entry["status"], "skipped");
            assert_eq!(entry["reason"], "not-installed");
        }
    }

    #[test]
    fn update_all_refreshes_an_installed_host_and_skips_the_others() {
        let home = TempDir::new().expect("tempdir");
        let installed = first_host();
        let dest_template = resolve_host(installed);
        let dest = expand_tilde_with(dest_template, home.path().to_str())
            .expect("home is set in the test");
        std::fs::create_dir_all(&dest).expect("create destination");

        let out = OutputConfig::new(
            OutputFormat::Json,
            false,
            false,
            crate::cli::ColorChoice::Never,
        );
        let mut stdout = Vec::new();
        let code = run_update_multi(None, true, true, &out, &mut stdout, &at(&home));
        assert_eq!(code, 0);

        let rendered = String::from_utf8(stdout).expect("utf8");
        let value: serde_json::Value = serde_json::from_str(&rendered).expect("one json object");
        let installations = value["installations"]
            .as_array()
            .expect("installations array");

        let installed_str = host_envelope_str(installed);
        let refreshed = installations
            .iter()
            .find(|e| e["host"] == installed_str)
            .expect("the installed host appears");
        assert_eq!(refreshed["status"], "dry_run");
        assert_eq!(refreshed["reason"], serde_json::Value::Null);

        let skipped = installations.len() - 1;
        assert_eq!(
            installations
                .iter()
                .filter(|e| e["status"] == "skipped")
                .count(),
            skipped
        );
    }
}
