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
    /// Shallow-clones the xurl-rs repository so the bundled `AGENTS.md` is
    /// discoverable to local agents. The destination is the host's skills
    /// directory: under the host's own config-directory variable when it is
    /// set, else under `XURL_SKILL_HOME`, else under a base-directory variable
    /// the host follows or `~` (ENVIRONMENT VARIABLES in `xr --help` lists
    /// every variable).
    #[command(after_help = "Examples:
  xr skill install claude_code                     # install bundle to Claude Code
  xr skill install claude_code --dry-run           # print the resolved git command without spawning
  xr skill install --all                           # install across every known host
  xr skill install codex --output json             # JSON envelope for agent consumption
  xr skill install --all --dry-run --output json   # multi-host dry-run envelope")]
    Install {
        /// Target host (e.g. claude_code, codex, cursor). Required unless `--all`.
        #[arg(value_parser = skill_host_parser())]
        host: Option<SkillHost>,

        /// Install into every known host in one invocation.
        #[arg(long, conflicts_with = "host")]
        all: bool,

        /// Print the resolved git command without spawning.
        #[arg(long)]
        dry_run: bool,
    },

    /// Refresh an existing skill-bundle install in place.
    ///
    /// Clones the bundle beside the destination and swaps the clone in once it
    /// succeeds, so a failed clone leaves the current install as it was. The
    /// swap replaces the whole directory, along with any file added to it. Only
    /// a clone of the bundle's repository is replaced: anything else at the
    /// destination is refused and left alone, and the `refused_dir` key names
    /// it. The destination and hardening surface are identical to `install`. A
    /// copy at a location the host still reads but xr does not install to, such
    /// as Codex's `~/.codex/skills/xurl-rs`, follows the same rule, is removed
    /// after the swap, and is named in `legacy_install_dir`. The envelope's
    /// `action` is `"skill-update"` so agents can distinguish from a first-time
    /// install.
    #[command(after_help = "Examples:
  xr skill update claude_code                      # refresh Claude Code's xurl-rs bundle
  xr skill update claude_code --dry-run            # show the resolved plan without touching disk
  xr skill update --all                            # refresh every known host
  xr skill update codex --output json              # JSON envelope for agent consumption")]
    Update {
        /// Target host (e.g. claude_code, codex, cursor). Required unless `--all`.
        #[arg(value_parser = skill_host_parser())]
        host: Option<SkillHost>,

        /// Update every known host in one invocation.
        #[arg(long, conflicts_with = "host")]
        all: bool,

        /// Print the resolved plan without removing or cloning.
        #[arg(long)]
        dry_run: bool,
    },
}
