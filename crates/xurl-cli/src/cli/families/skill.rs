//! The `xr skill` family's clap declarations.

use crate::cli::SkillHost;
use crate::cli::skill_install::KNOWN_HOSTS;
use clap::Subcommand;

/// Parses a `<host>` argument: the possible-values list is what help and
/// completions render, and what `KNOWN_HOSTS` accepts is exactly what
/// `SkillHost::from_key` maps, so the fallible step never fires.
fn skill_host_parser() -> impl clap::builder::TypedValueParser<Value = SkillHost> {
    use clap::builder::TypedValueParser as _;

    clap::builder::PossibleValuesParser::new(KNOWN_HOSTS).try_map(|name: String| {
        SkillHost::from_key(&name).ok_or_else(|| format!("unknown host {name:?}"))
    })
}

/// `skill` subcommand variants.
#[derive(Subcommand, Debug)]
pub enum SkillCmd {
    /// Install the skill bundle into a host's canonical skills directory.
    ///
    /// Writes the skill that `xr` carries, with no network access. A directory
    /// that already holds something is refused, and `skill update` replaces an
    /// unedited copy there. The destination is the host's skills directory: under
    /// the host's own config-directory variable when it is set, else under
    /// `XURL_SKILL_HOME`, else under a base-directory variable the host follows
    /// or `~` (ENVIRONMENT VARIABLES in `xr --help` lists every variable).
    #[command(after_help = concat!(
        "Hosts:\n",
        include_str!(concat!(env!("OUT_DIR"), "/skill_hosts_help.txt")),
        "\nExamples:
  xr skill install claude                          # install bundle to Claude Code
  xr skill install claude --dry-run                # say where it would be written
  xr skill install --all                           # install across every known host
  xr skill install codex --output json             # JSON envelope for agent consumption
  xr skill install --all --dry-run --output json   # multi-host dry-run envelope"
    ))]
    Install {
        /// Target host (e.g. claude, codex, cursor). Required unless `--all`.
        #[arg(value_parser = skill_host_parser())]
        host: Option<SkillHost>,

        /// Install into every known host in one invocation.
        #[arg(long, conflicts_with = "host")]
        all: bool,

        /// Report where the skill would be written, without writing it.
        #[arg(long)]
        dry_run: bool,
    },

    /// Replace an installed copy of the skill with the one this `xr` carries.
    ///
    /// The new copy is written beside the destination and swapped in once it is
    /// complete, so a failed write leaves the current install as it was. Only
    /// an unedited copy is replaced: one `xr` installed with no file changed or
    /// added since, or an unedited clone of the repository an earlier `xr`
    /// installed from. Anything else at the destination is refused and left
    /// alone, and the `refused_dir` key names it. A host with nothing installed
    /// gets the skill, except under `--all`, which skips it. The destination is
    /// the one `install` writes to. A copy at a location the host still reads
    /// but xr does not install to, such as Codex's `~/.codex/skills/xurl-rs`,
    /// follows the same rule, is removed after the swap, and is named in
    /// `legacy_install_dir`. The envelope's `action` is `"skill-update"` so
    /// agents can distinguish from a first-time install.
    #[command(after_help = concat!(
        "Hosts:\n",
        include_str!(concat!(env!("OUT_DIR"), "/skill_hosts_help.txt")),
        "\nExamples:
  xr skill update claude                           # replace Claude Code's copy
  xr skill update claude --dry-run                 # say what it would do, changing nothing
  xr skill update --all                            # refresh every installed copy
  xr skill update codex --output json              # JSON envelope for agent consumption"
    ))]
    Update {
        /// Target host (e.g. claude, codex, cursor). Required unless `--all`.
        #[arg(value_parser = skill_host_parser())]
        host: Option<SkillHost>,

        /// Update every known host in one invocation.
        #[arg(long, conflicts_with = "host")]
        all: bool,

        /// Report what would be done, without changing anything.
        #[arg(long)]
        dry_run: bool,
    },
}
