//! The `xr news` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family { path: "news" };

/// `xr news search`.
pub const SEARCH: Verb = Verb {
    name: "search",
    example_args: "\"open source\" --max-age-hours 24",
    text_caption: "News stories from the last day about a topic (text)",
    json_caption: "As a JSON envelope",
};

/// `xr news get`.
pub const GET: Verb = Verb {
    name: "get",
    example_args: "1850000000000000000",
    text_caption: "Read one story, by id (text)",
    json_caption: "As a JSON envelope",
};

/// The page under `xr news --help`.
#[must_use]
pub fn page() -> String {
    const SECTIONS: &[Section<'static>] = &[
        ("Search news stories (text)", &[Example::text(&SEARCH)]),
        ("Read one story, JSON envelope", &[Example::json(&GET)]),
    ];
    FAMILY.page(SECTIONS)
}

/// `xr news` verbs.
#[derive(Subcommand, Debug)]
pub enum NewsCommands {
    /// Search news stories
    #[command(after_help = FAMILY.verb_page(&SEARCH))]
    Search {
        /// Search query
        query: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Only stories updated within this many hours, 1 to 720 (X's default
        /// is 168, one week)
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=720))]
        max_age_hours: Option<u32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Read one news story, by id
    #[command(after_help = FAMILY.verb_page(&GET))]
    Get {
        /// Story ID, as `xr news search` prints it
        #[arg(value_name = "STORY_ID")]
        story_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
