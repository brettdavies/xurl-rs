//! The `xr trends` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family { path: "trends" };

/// `xr trends place`.
pub const PLACE: Verb = Verb {
    name: "place",
    example_args: "1 -n 10",
    text_caption: "The top ten trends worldwide, WOEID 1 (text)",
    json_caption: "As a JSON envelope",
};

/// `xr trends personal`.
pub const PERSONAL: Verb = Verb {
    name: "personal",
    example_args: "",
    text_caption: "The trends X picks for you (text)",
    json_caption: "As a JSON envelope",
};

/// `xr trends locations`.
pub const LOCATIONS: Verb = Verb {
    name: "locations",
    example_args: "",
    text_caption: "Every place X reports trends for, with its WOEID (text)",
    json_caption: "As a JSON envelope",
};

/// The page under `xr trends --help`.
#[must_use]
pub fn page() -> String {
    const SECTIONS: &[Section<'static>] = &[
        (
            "Trends for a place, by its WOEID (text)",
            &[Example::text(&PLACE)],
        ),
        (
            "Your personalized trends, JSON envelope",
            &[Example::json(&PERSONAL)],
        ),
        (
            "The places that have trends, to find a WOEID (text)",
            &[Example::text(&LOCATIONS)],
        ),
    ];
    FAMILY.page(SECTIONS)
}

/// `xr trends` verbs.
#[derive(Subcommand, Debug)]
pub enum TrendsCommands {
    /// List the trends for a place, by its Yahoo WOEID (1 is worldwide)
    #[command(after_help = FAMILY.verb_page(&PLACE))]
    Place {
        /// The place's Yahoo Where On Earth ID, a positive integer
        #[arg(value_name = "WOEID", value_parser = clap::value_parser!(u32).range(1..))]
        woeid: u32,
        /// Number of trends (1-50; X's default is 20). Overrides global
        /// `--limit` when set.
        #[arg(short = 'n', long = "max-results", value_parser = clap::value_parser!(u32).range(1..=50))]
        max_results: Option<u32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the trends X picks for you
    #[command(after_help = FAMILY.verb_page(&PERSONAL))]
    Personal {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List every place X reports trends for, each with the WOEID `place` takes
    #[command(after_help = FAMILY.verb_page(&LOCATIONS))]
    Locations {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
