//! The `xr drafts` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family { path: "drafts" };

/// `xr drafts list`.
pub const LIST: Verb = Verb {
    name: "list",
    example_args: "-n 10",
    text_caption: "Your ten newest drafts (text)",
    json_caption: "List (JSON envelope)",
};

/// `xr drafts add`.
pub const ADD: Verb = Verb {
    name: "add",
    example_args: "\"Launch day photos\" --media-id 1850000000000000020 --reply-to 1585341984679469056",
    text_caption: "Save a reply with a photo as a draft (text)",
    json_caption: "Add (JSON envelope)",
};

/// `xr drafts remove`.
pub const REMOVE: Verb = Verb {
    name: "remove",
    example_args: "1850000000000000011 --force --no-interactive",
    text_caption: "Delete a draft without a prompt (text)",
    json_caption: "Remove (JSON envelope)",
};

/// The page under `xr drafts --help`.
#[must_use]
pub fn page() -> String {
    const SECTIONS: &[Section<'static>] = &[
        ("Your drafts (text)", &[Example::text(&LIST)]),
        (
            "Save a reply with a photo as a draft (text)",
            &[Example::text(&ADD)],
        ),
        (
            "Delete one without a prompt, JSON envelope",
            &[Example::json(&REMOVE)],
        ),
    ];
    FAMILY.page(SECTIONS)
}

/// `xr drafts` verbs.
#[derive(Subcommand, Debug)]
pub enum DraftsCommands {
    /// List your post drafts, newest first
    ///
    /// A draft that lists `unsupported_content` holds more than this listing shows.
    /// Leave it alone unless its owner asks.
    #[command(after_help = FAMILY.verb_page(&LIST))]
    List {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Save a post draft without publishing it
    ///
    /// X keeps a draft's text, media, and the post it replies to.
    #[command(after_help = FAMILY.verb_page(&ADD))]
    Add {
        /// The text of the draft
        text: String,
        /// Media ID(s) to attach (repeatable)
        #[arg(long = "media-id")]
        media_ids: Vec<String>,
        /// The post the draft replies to: its id or URL
        #[arg(long = "reply-to", value_name = "POST")]
        reply_to: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Delete a post draft
    ///
    /// The whole draft goes, any part `xr drafts list` does not show included, and it cannot be
    /// restored. X answers `deleted: true` for an id that is not one of your drafts.
    #[command(after_help = FAMILY.verb_page(&REMOVE))]
    Remove {
        /// Draft ID, as `xr drafts list` prints it
        #[arg(value_name = "DRAFT_ID")]
        draft_id: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
