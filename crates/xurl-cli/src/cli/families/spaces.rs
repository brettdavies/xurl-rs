//! The `xr spaces` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use crate::cli::output;
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family { path: "spaces" };

/// `xr spaces search`.
pub const SEARCH: Verb = Verb {
    name: "search",
    example_args: "rust --state live",
    text_caption: "Live Spaces about a topic (text)",
    json_caption: "As a JSON envelope",
};

/// `xr spaces get`.
pub const GET: Verb = Verb {
    name: "get",
    example_args: "1DXxyRYNejbKM 1YpKkgVgQwvGj",
    text_caption: "Read two Spaces, by id (text)",
    json_caption: "As a JSON envelope",
};

/// `xr spaces by-creator`.
pub const BY_CREATOR: Verb = Verb {
    name: "by-creator",
    example_args: "@XDevelopers @jack",
    text_caption: "The Spaces two accounts created (text)",
    json_caption: "As a JSON envelope",
};

/// `xr spaces posts`.
pub const POSTS: Verb = Verb {
    name: "posts",
    example_args: "1DXxyRYNejbKM",
    text_caption: "The posts shared in a Space (text)",
    json_caption: "As a JSON envelope",
};

/// The page under `xr spaces --help`.
#[must_use]
pub fn page() -> String {
    const SECTIONS: &[Section<'static>] = &[
        ("Find live Spaces (text)", &[Example::text(&SEARCH)]),
        (
            "Read Spaces by id or by creator, JSON envelope",
            &[Example::json(&GET), Example::json(&BY_CREATOR)],
        ),
        (
            "The posts shared in a Space (text)",
            &[Example::text(&POSTS)],
        ),
    ];
    FAMILY.page(SECTIONS)
}

/// `xr spaces` verbs.
#[derive(Subcommand, Debug)]
pub enum SpacesCommands {
    /// Search Spaces by keyword
    #[command(after_help = FAMILY.verb_page(&SEARCH))]
    Search {
        /// Search query
        query: String,
        /// Only Spaces in this state (X's default is all)
        #[arg(long, value_parser = ["live", "scheduled", "all"])]
        state: Option<String>,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Read 1 to 100 Spaces by id in one request
    #[command(after_help = FAMILY.verb_page(&GET))]
    Get {
        /// Space ids, such as 1DXxyRYNejbKM, 1 to 100
        #[arg(value_name = "SPACE_ID", required = true, num_args = 1..)]
        space_ids: Vec<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the Spaces 1 to 100 accounts created, in one request
    #[command(after_help = FAMILY.verb_page(&BY_CREATOR))]
    ByCreator {
        #[arg(value_name = "ACCOUNT", required = true, num_args = 1.., help = format!("The accounts whose Spaces to read, 1 to 100, in any mix. {}", output::account_rule()))]
        accounts: Vec<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the posts shared in a Space
    #[command(after_help = FAMILY.verb_page(&POSTS))]
    Posts {
        /// Space ID, as `xr spaces search` prints it
        #[arg(value_name = "SPACE_ID")]
        space_id: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
