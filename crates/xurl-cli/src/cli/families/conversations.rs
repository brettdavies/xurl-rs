//! The `xr conversations` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use crate::cli::output;
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family {
    path: "conversations",
};

/// `xr conversations start`.
pub const START: Verb = Verb {
    name: "start",
    example_args: "@alice @bob --text \"Plans for Friday?\"",
    text_caption: "Start a group with two people and send the first message (text)",
    json_caption: "Start (JSON envelope)",
};

/// `xr conversations send`.
pub const SEND: Verb = Verb {
    name: "send",
    example_args: "1580705921830768643 \"Running late\"",
    text_caption: "Send into a conversation, by id (text)",
    json_caption: "Send (JSON envelope)",
};

/// `xr conversations history`.
pub const HISTORY: Verb = Verb {
    name: "history",
    example_args: "1580705921830768643 -n 50",
    text_caption: "The messages in a conversation, by id (text)",
    json_caption: "As a JSON envelope",
};

/// `xr conversations with`.
pub const WITH: Verb = Verb {
    name: "with",
    example_args: "@alice",
    text_caption: "The messages between you and one person (text)",
    json_caption: "As a JSON envelope",
};

/// The page under `xr conversations --help`.
#[must_use]
pub fn page() -> String {
    const SECTIONS: &[Section<'static>] = &[
        (
            "Start a group, then send into it (text)",
            &[Example::text(&START), Example::text(&SEND)],
        ),
        (
            "Read a conversation, JSON envelope",
            &[Example::json(&HISTORY), Example::json(&WITH)],
        ),
    ];
    FAMILY.page(SECTIONS)
}

/// The `xr dm-events` family.
pub mod dm_events {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family { path: "dm-events" };

    /// `xr dm-events get`.
    pub const GET: Verb = Verb {
        name: "get",
        example_args: "1580705921830768647",
        text_caption: "Read one direct message, by event id (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr dm-events remove`.
    pub const REMOVE: Verb = Verb {
        name: "remove",
        example_args: "1580705921830768647 --force --no-interactive",
        text_caption: "Delete one of your direct messages without a prompt (text)",
        json_caption: "Delete (JSON envelope)",
    };

    /// The page under `xr dm-events --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            ("Read one direct message (text)", &[Example::text(&GET)]),
            (
                "Delete one without a prompt, JSON envelope",
                &[Example::json(&REMOVE)],
            ),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// `xr conversations` verbs.
#[derive(Subcommand, Debug)]
pub enum ConversationsCommands {
    /// Start a group conversation and send its first message
    #[command(after_help = FAMILY.verb_page(&START))]
    Start {
        #[arg(value_name = "PARTICIPANT", required = true, num_args = 1.., help = format!("The people to start it with besides you, 2 to 49. {}", output::account_rule()))]
        participants: Vec<String>,
        /// The first message
        #[arg(long)]
        text: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Send a message into a conversation, by id
    #[command(after_help = FAMILY.verb_page(&SEND))]
    Send {
        /// Conversation ID, as `xr dms` prints it
        #[arg(value_name = "CONVERSATION_ID")]
        conversation_id: String,
        /// Message text
        text: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the messages in a conversation, by id
    #[command(after_help = FAMILY.verb_page(&HISTORY))]
    History {
        /// Conversation ID, as `xr dms` prints it
        #[arg(value_name = "CONVERSATION_ID")]
        conversation_id: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the messages between you and one person
    #[command(after_help = FAMILY.verb_page(&WITH))]
    With {
        #[arg(value_name = "ACCOUNT", help = format!("The other person. {}", output::account_rule()))]
        target_username: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}

/// `xr dm-events` verbs.
#[derive(Subcommand, Debug)]
pub enum DmEventsCommands {
    /// Read one direct message, by event id
    #[command(after_help = dm_events::FAMILY.verb_page(&dm_events::GET))]
    Get {
        /// Event ID, as `xr dms` prints it
        #[arg(value_name = "EVENT_ID")]
        event_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Delete one of your direct messages, by event id
    #[command(after_help = dm_events::FAMILY.verb_page(&dm_events::REMOVE))]
    Remove {
        /// Event ID, as `xr dms` prints it
        #[arg(value_name = "EVENT_ID")]
        event_id: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
