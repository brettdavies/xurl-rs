//! The `xr communities` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family {
    path: "communities",
};

/// `xr communities search`.
pub const SEARCH: Verb = Verb {
    name: "search",
    example_args: "rust",
    text_caption: "Communities about a topic (text)",
    json_caption: "As a JSON envelope",
};

/// `xr communities get`.
pub const GET: Verb = Verb {
    name: "get",
    example_args: "1146654567674912769",
    text_caption: "Read one community, by id (text)",
    json_caption: "As a JSON envelope",
};

/// The page under `xr communities --help`.
#[must_use]
pub fn page() -> String {
    const SECTIONS: &[Section<'static>] = &[
        ("Search communities (text)", &[Example::text(&SEARCH)]),
        ("Read one community, JSON envelope", &[Example::json(&GET)]),
    ];
    FAMILY.page(SECTIONS)
}

/// `xr communities` verbs.
#[derive(Subcommand, Debug)]
pub enum CommunitiesCommands {
    /// Search communities
    #[command(after_help = FAMILY.verb_page(&SEARCH))]
    Search {
        /// Search query
        query: String,
        /// Number of results (10-100; a lower value is raised to 10, X's
        /// minimum). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Read one community, by id
    #[command(after_help = FAMILY.verb_page(&GET))]
    Get {
        /// Community ID, as `xr communities search` prints it
        #[arg(value_name = "COMMUNITY_ID")]
        community_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
