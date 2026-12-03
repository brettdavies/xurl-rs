//! The `xr usage` family: its clap declarations and help.

use crate::cli::CommonFlags;
use clap::Subcommand;

/// `xr usage` examples — paired text + JSON.
pub(in crate::cli) const USAGE_HELP: &str = "\
Examples:
  Show API usage (text):
    xr usage
  Show API usage (JSON envelope, machine-parseable cap data):
    xr usage --output json
  Quiet + JSON for clean agent consumption:
    xr usage --quiet --output json
";

/// Examples block for `xr usage credits --help`.
const USAGE_CREDITS_HELP: &str = "\
Examples:
  Your credits-based usage:
    xr usage credits --output json

  With an explicit app:
    xr usage credits --app mydev --output json
";

/// `xr usage` family subcommands.
#[derive(Subcommand, Debug)]
pub enum UsageCommands {
    /// Show credits-based usage for the project
    #[command(after_help = USAGE_CREDITS_HELP)]
    Credits {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
