//! The `xr stream` family: its clap declarations, and the `stream rules` examples.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use clap::Subcommand;

/// The `xr stream rules` family, which is also the page under
/// `xr stream --help`.
pub mod stream_rules {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family {
        path: "stream rules",
    };

    /// `xr stream rules list`.
    pub const LIST: Verb = Verb {
        name: "list",
        example_args: "",
        text_caption: "The filtered stream's rules (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr stream rules add`.
    pub const ADD: Verb = Verb {
        name: "add",
        example_args: "\"from:XDevelopers has:media\" --tag devs",
        text_caption: "Add a rule with a tag (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr stream rules add --validate-only`, on the family page.
    const CHECK: Verb = Verb {
        name: "add",
        example_args: "\"from:XDevelopers has:media\" --validate-only",
        text_caption: "Have X check a rule (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr stream rules remove`.
    pub const REMOVE: Verb = Verb {
        name: "remove",
        example_args: "1585341984679469056 --force --no-interactive",
        text_caption: "Remove a rule without asking (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr stream rules count`.
    pub const COUNT: Verb = Verb {
        name: "count",
        example_args: "",
        text_caption: "Your app's rules against X's caps (text)",
        json_caption: "As a JSON envelope",
    };

    /// The page under `xr stream rules --help` and `xr stream --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            ("List the rules (text)", &[Example::text(&LIST)]),
            (
                "Have X check a rule, then add it, JSON envelope",
                &[Example::json(&CHECK), Example::json(&ADD)],
            ),
            (
                "Remove a rule, and count the rest (text)",
                &[Example::text(&REMOVE), Example::text(&COUNT)],
            ),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// `xr stream` nouns.
#[derive(Subcommand, Debug)]
pub enum StreamCommands {
    /// List, add, remove, and count the rules that pick the stream's posts
    #[command(after_help = stream_rules::page())]
    Rules {
        /// `stream rules` verb to dispatch.
        #[command(subcommand)]
        action: StreamRulesCommands,
    },
}

/// `xr stream rules` verbs.
#[derive(Subcommand, Debug)]
pub enum StreamRulesCommands {
    /// List the filtered stream's rules
    #[command(after_help = stream_rules::FAMILY.verb_page(&stream_rules::LIST))]
    List {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Add a rule to the filtered stream
    #[command(after_help = stream_rules::FAMILY.verb_page(&stream_rules::ADD))]
    Add {
        /// The rule's filter expression, such as "from:XDevelopers has:media"
        value: String,
        /// A label for the rule; the stream marks each post with the tags of
        /// the rules it matched
        #[arg(long)]
        tag: Option<String>,
        /// Have X check the rule and save nothing (the endpoint's
        /// `dry_run`). This sends a request; `--dry-run` sends none
        #[arg(long)]
        validate_only: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Remove rules from the filtered stream, by id
    #[command(after_help = stream_rules::FAMILY.verb_page(&stream_rules::REMOVE))]
    Remove {
        /// Rule ids, as `xr stream rules list` prints them
        #[arg(value_name = "RULE_ID", required = true, num_args = 1..)]
        rule_ids: Vec<String>,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Have X check the removal and delete nothing (the endpoint's
        /// `dry_run`); it needs no confirmation. This sends a request;
        /// `--dry-run` sends none
        #[arg(long)]
        validate_only: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Count the rules your app and its project hold, against X's caps
    #[command(after_help = stream_rules::FAMILY.verb_page(&stream_rules::COUNT))]
    Count {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
