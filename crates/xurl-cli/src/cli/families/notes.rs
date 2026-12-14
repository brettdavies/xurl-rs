//! The `xr notes` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family { path: "notes" };

/// `xr notes write`.
pub const WRITE: Verb = Verb {
    name: "write",
    example_args: "1585341984679469056 --text \"The photo is from 2019: https://example.com/source\" --classification misinformed_or_potentially_misleading --tag outdated_information --trustworthy-sources --test",
    text_caption: "Write a note in test mode (text)",
    json_caption: "Write (JSON envelope)",
};

/// `xr notes evaluate`.
pub const EVALUATE: Verb = Verb {
    name: "evaluate",
    example_args: "1585341984679469056 --text \"The photo is from 2019: https://example.com/source\"",
    text_caption: "Score a draft before writing it (text)",
    json_caption: "Score (JSON envelope)",
};

/// `xr notes eligible`.
pub const ELIGIBLE: Verb = Verb {
    name: "eligible",
    example_args: "-n 20 --test",
    text_caption: "Posts you could write a note on, in test mode (text)",
    json_caption: "As a JSON envelope",
};

/// `xr notes written`.
pub const WRITTEN: Verb = Verb {
    name: "written",
    example_args: "--test",
    text_caption: "The notes you wrote in test mode (text)",
    json_caption: "As a JSON envelope",
};

/// `xr notes quota`.
pub const QUOTA: Verb = Verb {
    name: "quota",
    example_args: "",
    text_caption: "How much of your writing limit is left (text)",
    json_caption: "As a JSON envelope",
};

/// `xr notes remove`.
pub const REMOVE: Verb = Verb {
    name: "remove",
    example_args: "1850000000000000002 --force --no-interactive",
    text_caption: "Delete a note without a prompt (text)",
    json_caption: "Delete (JSON envelope)",
};

/// The page under `xr notes --help`.
#[must_use]
pub fn page() -> String {
    const SECTIONS: &[Section<'static>] = &[
        (
            "Find a post, score a draft, then write it in test mode (text)",
            &[
                Example::text(&ELIGIBLE),
                Example::text(&EVALUATE),
                Example::text(&WRITE),
            ],
        ),
        (
            "The notes you wrote, JSON envelope",
            &[Example::json(&WRITTEN)],
        ),
        (
            "What is left of your writing limit (text)",
            &[Example::text(&QUOTA)],
        ),
    ];
    FAMILY.page(SECTIONS)
}

/// `xr notes` verbs.
#[derive(Subcommand, Debug)]
pub enum NotesCommands {
    /// Write a Community Note about a post
    #[command(after_help = FAMILY.verb_page(&WRITE))]
    Write {
        /// The post the note is about, by id or URL
        #[arg(value_name = "POST")]
        post: String,
        /// The note's text; X requires a source URL in it
        #[arg(long)]
        text: String,
        /// How the note classifies the post
        #[arg(long, value_parser = ["misinformed_or_potentially_misleading", "not_misleading"])]
        classification: String,
        /// Why the post may be misleading; repeat for several
        #[arg(long = "tag", value_name = "TAG", value_parser = [
            "disputed_claim_as_fact",
            "factual_error",
            "manipulated_media",
            "misinterpreted_satire",
            "missing_important_context",
            "other",
            "outdated_information",
        ])]
        tags: Vec<String>,
        /// The note cites trustworthy sources
        #[arg(long)]
        trustworthy_sources: bool,
        /// The note is about the post's media
        #[arg(long)]
        media_note: bool,
        /// Test mode, for an app X is still admitting to the program
        #[arg(long)]
        test: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Score a draft Community Note without writing it
    #[command(after_help = FAMILY.verb_page(&EVALUATE))]
    Evaluate {
        /// The post the note is about, by id or URL
        #[arg(value_name = "POST")]
        post: String,
        /// The note's text; X requires a source URL in it
        #[arg(long)]
        text: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List posts you could write a Community Note on
    #[command(after_help = FAMILY.verb_page(&ELIGIBLE))]
    Eligible {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Test mode, for an app X is still admitting to the program
        #[arg(long)]
        test: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the Community Notes you wrote
    #[command(after_help = FAMILY.verb_page(&WRITTEN))]
    Written {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Test mode, for an app X is still admitting to the program
        #[arg(long)]
        test: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Show your Community Note writing limit and what is left of it
    ///
    /// The limit is over a rolling 24 hours, and the notes you wrote in that
    /// time count against it. `can_write_notes` says whether X takes a note
    /// outside test mode now.
    #[command(after_help = FAMILY.verb_page(&QUOTA))]
    Quota {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Delete a Community Note you wrote
    #[command(after_help = FAMILY.verb_page(&REMOVE))]
    Remove {
        /// Note ID, as `xr notes written` prints it
        #[arg(value_name = "NOTE_ID")]
        note_id: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
