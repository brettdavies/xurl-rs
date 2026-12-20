//! The `xr broadcasts` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb, page_of};
use crate::cli::output;
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family {
    path: "broadcasts moderators",
};

/// `xr broadcasts moderators list`.
pub const LIST: Verb = Verb {
    name: "list",
    example_args: "",
    text_caption: "List your broadcast chat moderators (text)",
    json_caption: "As a JSON envelope",
};

/// `xr broadcasts moderators add`.
pub const ADD: Verb = Verb {
    name: "add",
    example_args: "@helper",
    text_caption: "Add a chat moderator (text)",
    json_caption: "Add (JSON envelope)",
};

/// `xr broadcasts moderators remove`.
pub const REMOVE: Verb = Verb {
    name: "remove",
    example_args: "@helper",
    text_caption: "Remove a chat moderator (text)",
    json_caption: "Remove (JSON envelope)",
};

/// The page under `xr broadcasts --help`.
#[must_use]
pub fn root_page() -> String {
    const MODERATORS: &[Section<'static>] = &[
        (
            "Who moderates your broadcast chats (text)",
            &[Example::text(&LIST)],
        ),
        (
            "Add and remove a moderator, JSON envelope",
            &[Example::json(&ADD), Example::json(&REMOVE)],
        ),
    ];
    const MUTES: &[Section<'static>] = &[(
        "Time someone out of every chat of your broadcasts, JSON envelope",
        &[Example::json(&broadcast_mutes::ADD)],
    )];
    const SOURCES: &[Section<'static>] = &[
        (
            "The ingest points you stream to (text)",
            &[Example::text(&broadcast_sources::LIST)],
        ),
        (
            "Create one, JSON envelope",
            &[Example::json(&broadcast_sources::ADD)],
        ),
    ];
    const YOURS: &[Section<'static>] = &[
        (
            "Your broadcasts (text)",
            &[Example::text(&broadcasts_own::LIST)],
        ),
        (
            "Delete one and its replay, JSON envelope",
            &[Example::json(&broadcasts_own::REMOVE)],
        ),
    ];
    const SCHEDULED: &[Section<'static>] = &[(
        "Schedule one, JSON envelope",
        &[Example::json(&broadcasts_scheduled::ADD)],
    )];
    const CHAT: &[Section<'static>] = &[(
        "A broadcast's chat, JSON envelope",
        &[Example::json(&broadcast_chat::HISTORY)],
    )];
    const COHOSTS: &[Section<'static>] = &[(
        "Who co-hosts one of your broadcasts, JSON envelope",
        &[Example::json(&broadcast_cohosts::LIST)],
    )];
    page_of(&[
        (&broadcasts_own::FAMILY, YOURS),
        (&broadcasts_scheduled::FAMILY, SCHEDULED),
        (&FAMILY, MODERATORS),
        (&broadcast_mutes::FAMILY, MUTES),
        (&broadcast_sources::FAMILY, SOURCES),
        (&broadcast_chat::FAMILY, CHAT),
        (&broadcast_cohosts::FAMILY, COHOSTS),
    ])
}

/// The page under `xr broadcasts moderators --help`.
#[must_use]
pub fn moderators_page() -> String {
    const SECTIONS: &[Section<'static>] = &[
        (
            "List your broadcast chat moderators (text)",
            &[Example::text(&LIST)],
        ),
        ("Add a moderator (JSON envelope)", &[Example::json(&ADD)]),
    ];
    FAMILY.page(SECTIONS)
}

/// The verbs at the top of `xr broadcasts`.
pub mod broadcasts_own {
    use super::{Family, Verb};

    /// The family every verb below belongs to.
    pub const FAMILY: Family = Family { path: "broadcasts" };

    /// `xr broadcasts list`.
    pub const LIST: Verb = Verb {
        name: "list",
        example_args: "",
        text_caption: "Your broadcasts (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr broadcasts get`.
    pub const GET: Verb = Verb {
        name: "get",
        example_args: "1YqKDqWqdPLGV",
        text_caption: "Read one broadcast, by id (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr broadcasts update`.
    pub const UPDATE: Verb = Verb {
        name: "update",
        example_args: "1YqKDqWqdPLGV --title \"Second take\" --chat-option 3",
        text_caption: "Rename a broadcast and limit its chat to verified accounts (text)",
        json_caption: "Update (JSON envelope)",
    };

    /// `xr broadcasts remove`.
    pub const REMOVE: Verb = Verb {
        name: "remove",
        example_args: "1YqKDqWqdPLGV --force --no-interactive",
        text_caption: "Delete a broadcast and its replay without a prompt (text)",
        json_caption: "Delete (JSON envelope)",
    };
}

/// The `xr broadcasts scheduled` family.
pub mod broadcasts_scheduled {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family {
        path: "broadcasts scheduled",
    };

    /// `xr broadcasts scheduled list`.
    pub const LIST: Verb = Verb {
        name: "list",
        example_args: "",
        text_caption: "Your scheduled broadcasts (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr broadcasts scheduled get`.
    pub const GET: Verb = Verb {
        name: "get",
        example_args: "1850000000000000001",
        text_caption: "Read one scheduled broadcast, by id (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr broadcasts scheduled add`.
    pub const ADD: Verb = Verb {
        name: "add",
        example_args: "--source 9012345678901234567 --start 2026-11-02T16:00:00Z --title \"Launch day\"",
        text_caption: "Schedule a broadcast from a stream source (text)",
        json_caption: "Schedule (JSON envelope)",
    };

    /// `xr broadcasts scheduled update`.
    pub const UPDATE: Verb = Verb {
        name: "update",
        example_args: "1850000000000000001 --start 2026-11-02T17:00:00Z --end 2026-11-02T18:00:00Z",
        text_caption: "Move a scheduled broadcast; X takes both times (text)",
        json_caption: "Move (JSON envelope)",
    };

    /// `xr broadcasts scheduled cancel`.
    pub const CANCEL: Verb = Verb {
        name: "cancel",
        example_args: "1850000000000000001 --force --no-interactive",
        text_caption: "Cancel a scheduled broadcast without a prompt (text)",
        json_caption: "Cancel (JSON envelope)",
    };

    /// The page under `xr broadcasts scheduled --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            ("Your scheduled broadcasts (text)", &[Example::text(&LIST)]),
            (
                "Schedule one, then move it, JSON envelope",
                &[Example::json(&ADD), Example::json(&UPDATE)],
            ),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// The `xr broadcasts chat` family.
pub mod broadcast_chat {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family {
        path: "broadcasts chat",
    };

    /// `xr broadcasts chat history`.
    pub const HISTORY: Verb = Verb {
        name: "history",
        example_args: "1YqKDqWqdPLGV -n 50",
        text_caption: "A broadcast's chat (text)",
        json_caption: "As a JSON envelope",
    };

    /// The page under `xr broadcasts chat --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            ("A broadcast's chat (text)", &[Example::text(&HISTORY)]),
            ("As a JSON envelope", &[Example::json(&HISTORY)]),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// The `xr broadcasts cohosts` family.
pub mod broadcast_cohosts {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family {
        path: "broadcasts cohosts",
    };

    /// `xr broadcasts cohosts list`.
    pub const LIST: Verb = Verb {
        name: "list",
        example_args: "1YqKDqWqdPLGV",
        text_caption: "Who co-hosts a broadcast, and who is on air (text)",
        json_caption: "As a JSON envelope",
    };

    /// The page under `xr broadcasts cohosts --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            (
                "Who co-hosts a broadcast, and who is on air (text)",
                &[Example::text(&LIST)],
            ),
            ("As a JSON envelope", &[Example::json(&LIST)]),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// The `xr broadcasts mutes` family.
pub mod broadcast_mutes {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family {
        path: "broadcasts mutes",
    };

    /// `xr broadcasts mutes list`.
    pub const LIST: Verb = Verb {
        name: "list",
        example_args: "",
        text_caption: "Who is muted in your broadcast chats, and until when (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr broadcasts mutes add`.
    pub const ADD: Verb = Verb {
        name: "add",
        example_args: "@troll --until 2026-11-02T17:00:00Z",
        text_caption: "Time someone out of every chat of your broadcasts (text)",
        json_caption: "Time out (JSON envelope)",
    };

    /// `xr broadcasts mutes remove`.
    pub const REMOVE: Verb = Verb {
        name: "remove",
        example_args: "@troll",
        text_caption: "Unmute someone (text)",
        json_caption: "Unmute (JSON envelope)",
    };

    /// `xr broadcasts mutes add`, as the moderator of a live broadcast.
    const ADD_BY_BROADCAST: Verb = Verb {
        example_args: "@troll --broadcast 1DXxyRYNejbKM",
        ..ADD
    };

    /// `xr broadcasts mutes add`, as the moderator of a named host.
    const ADD_BY_HOST: Verb = Verb {
        example_args: "@troll --host @jack",
        ..ADD
    };

    /// `xr broadcasts mutes remove`, as the moderator of a live broadcast.
    const REMOVE_BY_BROADCAST: Verb = Verb {
        example_args: "@troll --broadcast 1DXxyRYNejbKM",
        ..REMOVE
    };

    /// `xr broadcasts mutes remove`, as the moderator of a named host.
    const REMOVE_BY_HOST: Verb = Verb {
        example_args: "@troll --host @jack",
        ..REMOVE
    };

    /// The page under `xr broadcasts mutes add --help`.
    #[must_use]
    pub fn add_page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            (ADD.text_caption, &[Example::text(&ADD)]),
            (ADD.json_caption, &[Example::json(&ADD)]),
            (
                "As a moderator, in another host's chats (text)",
                &[
                    Example::text(&ADD_BY_BROADCAST),
                    Example::text(&ADD_BY_HOST),
                ],
            ),
        ];
        FAMILY.page(SECTIONS)
    }

    /// The page under `xr broadcasts mutes remove --help`.
    #[must_use]
    pub fn remove_page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            (REMOVE.text_caption, &[Example::text(&REMOVE)]),
            (REMOVE.json_caption, &[Example::json(&REMOVE)]),
            (
                "As a moderator, in another host's chats (text)",
                &[
                    Example::text(&REMOVE_BY_BROADCAST),
                    Example::text(&REMOVE_BY_HOST),
                ],
            ),
        ];
        FAMILY.page(SECTIONS)
    }

    /// The page under `xr broadcasts mutes --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            (
                "Who is muted in your broadcast chats (text)",
                &[Example::text(&LIST)],
            ),
            (
                "Time someone out, then let them back, JSON envelope",
                &[Example::json(&ADD), Example::json(&REMOVE)],
            ),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// The `xr broadcasts sources` family.
pub mod broadcast_sources {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family {
        path: "broadcasts sources",
    };

    /// `xr broadcasts sources list`.
    pub const LIST: Verb = Verb {
        name: "list",
        example_args: "",
        text_caption: "List your stream sources (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr broadcasts sources get`.
    pub const GET: Verb = Verb {
        name: "get",
        example_args: "9012345678901234567",
        text_caption: "Show a source and whether it is receiving video (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr broadcasts sources stream-key`.
    pub const STREAM_KEY: Verb = Verb {
        name: "stream-key",
        example_args: "9012345678901234567",
        text_caption: "Show a source's stream key, a credential (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr broadcasts sources region`.
    pub const REGION: Verb = Verb {
        name: "region",
        example_args: "",
        text_caption: "The ingest region to pass to add --region (text)",
        json_caption: "As a JSON object",
    };

    /// `xr broadcasts sources add`.
    pub const ADD: Verb = Verb {
        name: "add",
        example_args: "\"Studio A\" --region us-east-1",
        text_caption: "Create a source; stream to its rtmps_url with its stream_key (text)",
        json_caption: "Create (JSON envelope)",
    };

    /// `xr broadcasts sources update`.
    pub const UPDATE: Verb = Verb {
        name: "update",
        example_args: "9012345678901234567 --name \"Studio B\"",
        text_caption: "Rename a source (text)",
        json_caption: "Rename (JSON envelope)",
    };

    /// `xr broadcasts sources remove`.
    pub const REMOVE: Verb = Verb {
        name: "remove",
        example_args: "9012345678901234567 --force --no-interactive",
        text_caption: "Delete a source with no prompt, as a script does (text)",
        json_caption: "Delete (JSON envelope)",
    };

    /// The page under `xr broadcasts sources --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            ("Your stream sources (text)", &[Example::text(&LIST)]),
            (
                "Find the nearest region, create a source there, then check it is receiving video, JSON",
                &[
                    Example::json(&REGION),
                    Example::json(&ADD),
                    Example::json(&GET),
                ],
            ),
            (
                "Read a source's stream key again, JSON",
                &[Example::json(&STREAM_KEY)],
            ),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// `xr broadcasts` family subcommands.
#[derive(Subcommand, Debug)]
pub enum BroadcastsCommands {
    /// List your broadcasts
    #[command(after_help = broadcasts_own::FAMILY.verb_page(&broadcasts_own::LIST))]
    List {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Read one broadcast, by id
    #[command(after_help = broadcasts_own::FAMILY.verb_page(&broadcasts_own::GET))]
    Get {
        /// Broadcast ID, as `xr broadcasts list` prints it
        #[arg(value_name = "BROADCAST_ID")]
        broadcast_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Change the title of one of your broadcasts, or who can chat
    ///
    /// X takes the change before the broadcast starts, while it is live, and after it ends, and
    /// refuses it for a broadcast that was deleted or moderated. A field you leave out keeps its
    /// value.
    #[command(after_help = broadcasts_own::FAMILY.verb_page(&broadcasts_own::UPDATE))]
    Update {
        /// Broadcast ID, as `xr broadcasts list` prints it
        #[arg(value_name = "BROADCAST_ID")]
        broadcast_id: String,
        /// New title
        #[arg(long)]
        title: Option<String>,
        /// Who can chat, 0 to 6: 0 default, 1 chat off, 2 everyone, 3 verified accounts, 4 accounts
        /// you follow, 5 your subscribers, 6 accounts followed by an account you follow
        #[arg(long = "chat-option", value_name = "N")]
        chat_option: Option<u8>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Delete one of your broadcasts and its replay
    ///
    /// X deletes a scheduled or ended broadcast, and refuses a running one.
    #[command(after_help = broadcasts_own::FAMILY.verb_page(&broadcasts_own::REMOVE))]
    Remove {
        /// Broadcast ID, as `xr broadcasts list` prints it
        #[arg(value_name = "BROADCAST_ID")]
        broadcast_id: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Schedule broadcasts and change or cancel them
    #[command(after_help = broadcasts_scheduled::page())]
    Scheduled {
        /// `scheduled` verb to dispatch.
        #[command(subcommand)]
        action: ScheduledBroadcastsCommands,
    },
    /// Read a broadcast's chat
    #[command(after_help = broadcast_chat::page())]
    Chat {
        /// `chat` verb to dispatch.
        #[command(subcommand)]
        action: BroadcastChatCommands,
    },
    /// Read who co-hosts one of your broadcasts
    #[command(after_help = broadcast_cohosts::page())]
    Cohosts {
        /// `cohosts` verb to dispatch.
        #[command(subcommand)]
        action: BroadcastCohostsCommands,
    },
    /// Manage who moderates your broadcast chats
    #[command(after_help = moderators_page())]
    Moderators {
        /// `moderators` verb to dispatch.
        #[command(subcommand)]
        action: ModeratorsCommands,
    },
    /// Mute people in every chat of your broadcasts
    #[command(after_help = broadcast_mutes::page())]
    Mutes {
        /// `mutes` verb to dispatch.
        #[command(subcommand)]
        action: MutesCommands,
    },
    /// Manage the RTMP and RTMPS ingest points you stream to
    ///
    /// `add` answers a source's stream key and `stream-key` reads it again; `list`, `get`, and
    /// `update` carry none.
    #[command(after_help = broadcast_sources::page())]
    Sources {
        /// `sources` verb to dispatch.
        #[command(subcommand)]
        action: SourcesCommands,
    },
}

/// `xr broadcasts scheduled` verbs.
#[derive(Subcommand, Debug)]
pub enum ScheduledBroadcastsCommands {
    /// List your scheduled broadcasts
    #[command(after_help = broadcasts_scheduled::FAMILY.verb_page(&broadcasts_scheduled::LIST))]
    List {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Read one scheduled broadcast, by id
    #[command(after_help = broadcasts_scheduled::FAMILY.verb_page(&broadcasts_scheduled::GET))]
    Get {
        /// Scheduled broadcast ID, as `xr broadcasts scheduled list` prints it
        #[arg(value_name = "SCHEDULED_ID")]
        scheduled_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Schedule a broadcast from one of your stream sources
    #[command(after_help = broadcasts_scheduled::FAMILY.verb_page(&broadcasts_scheduled::ADD))]
    Add {
        /// Stream source ID, as `xr broadcasts sources list` prints it
        #[arg(long, value_name = "SOURCE_ID", value_parser = clap::builder::NonEmptyStringValueParser::new())]
        source: String,
        /// When the broadcast starts (RFC 3339 with a zone, such as
        /// 2026-11-02T16:00:00Z)
        #[arg(long, value_name = "TIME")]
        start: String,
        /// When the broadcast ends (RFC 3339); open-ended when unset
        #[arg(long, value_name = "TIME")]
        end: Option<String>,
        /// The broadcast's title
        #[arg(long)]
        title: Option<String>,
        /// What the broadcast is about
        #[arg(long)]
        description: Option<String>,
        /// Let people watch the broadcast after it ends
        #[arg(long)]
        replay: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Move a scheduled broadcast, or change its details
    ///
    /// X takes both times on every change.
    #[command(after_help = broadcasts_scheduled::FAMILY.verb_page(&broadcasts_scheduled::UPDATE))]
    Update {
        /// Scheduled broadcast ID, as `xr broadcasts scheduled list` prints it
        #[arg(value_name = "SCHEDULED_ID")]
        scheduled_id: String,
        /// When the broadcast starts (RFC 3339 with a zone)
        #[arg(long, value_name = "TIME")]
        start: String,
        /// When the broadcast ends (RFC 3339 with a zone)
        #[arg(long, value_name = "TIME")]
        end: String,
        /// Stream source ID to take video from instead
        #[arg(long, value_name = "SOURCE_ID")]
        source: Option<String>,
        /// The broadcast's title
        #[arg(long)]
        title: Option<String>,
        /// What the broadcast is about
        #[arg(long)]
        description: Option<String>,
        /// Let people watch the broadcast after it ends
        #[arg(long)]
        replay: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Cancel a scheduled broadcast
    #[command(after_help = broadcasts_scheduled::FAMILY.verb_page(&broadcasts_scheduled::CANCEL))]
    Cancel {
        /// Scheduled broadcast ID, as `xr broadcasts scheduled list` prints it
        #[arg(value_name = "SCHEDULED_ID")]
        scheduled_id: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}

/// `xr broadcasts chat` verbs.
#[derive(Subcommand, Debug)]
pub enum BroadcastChatCommands {
    /// List a broadcast's chat
    #[command(after_help = broadcast_chat::FAMILY.verb_page(&broadcast_chat::HISTORY))]
    History {
        /// Broadcast ID, as `xr broadcasts list` prints it
        #[arg(value_name = "BROADCAST_ID")]
        broadcast_id: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}

/// `xr broadcasts cohosts` verbs.
#[derive(Subcommand, Debug)]
pub enum BroadcastCohostsCommands {
    /// List the co-hosts of one of your broadcasts: who accepted, and who is on air
    ///
    /// X lists each co-host by user id, and leaves out a co-host who was removed.
    #[command(after_help = broadcast_cohosts::FAMILY.verb_page(&broadcast_cohosts::LIST))]
    List {
        /// Broadcast ID, as `xr broadcasts list` prints it
        #[arg(value_name = "BROADCAST_ID")]
        broadcast_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}

/// `xr broadcasts sources` verbs.
#[derive(Subcommand, Debug)]
pub enum SourcesCommands {
    /// List your stream sources
    #[command(after_help = broadcast_sources::FAMILY.verb_page(&broadcast_sources::LIST))]
    List {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Show one stream source, and whether it is receiving video
    ///
    /// The answer carries no stream key; `xr broadcasts sources stream-key <SOURCE_ID>` reads it.
    #[command(after_help = broadcast_sources::FAMILY.verb_page(&broadcast_sources::GET))]
    Get {
        /// Source ID, as `xr broadcasts sources list` prints it
        #[arg(value_name = "SOURCE_ID")]
        source_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Show a stream source's stream key, a credential
    ///
    /// The stream key is a credential: whoever holds it can stream to the source. Keep it out of
    /// logs you share. To hand it to a program without printing it, pipe `--output json` through
    /// `jaq -r .data.stream_key`. It needs the `broadcast.read` and `broadcast.write` scopes, or an
    /// `OAuth1` login.
    #[command(after_help = broadcast_sources::FAMILY.verb_page(&broadcast_sources::STREAM_KEY))]
    StreamKey {
        /// Source ID, as `xr broadcasts sources list` prints it
        #[arg(value_name = "SOURCE_ID")]
        source_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Show the ingest region nearest the X server that answers
    ///
    /// Pass it to `xr broadcasts sources add --region`.
    #[command(after_help = broadcast_sources::FAMILY.verb_page(&broadcast_sources::REGION))]
    Region {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Create a stream source
    ///
    /// Point an encoder at its `rtmps_url` with its `stream_key`. `list`, `get`, and
    /// `update` do not carry the key; `xr broadcasts sources stream-key <SOURCE_ID>`
    /// reads it again.
    #[command(after_help = broadcast_sources::FAMILY.verb_page(&broadcast_sources::ADD))]
    Add {
        /// A label for the source
        #[arg(value_name = "NAME")]
        name: String,
        /// Ingest region: us-east-1, us-east-2, us-west-1, us-west-2,
        /// ca-central-1, sa-east-1, eu-west-1, eu-west-2, eu-west-3,
        /// eu-central-1, eu-north-1, ap-south-1, ap-southeast-1,
        /// ap-southeast-2, ap-northeast-1, or ap-northeast-2;
        /// `xr broadcasts sources region` names the nearest
        #[arg(long, value_name = "REGION")]
        region: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Rename a stream source
    #[command(after_help = broadcast_sources::FAMILY.verb_page(&broadcast_sources::UPDATE))]
    Update {
        /// Source ID, as `xr broadcasts sources list` prints it
        #[arg(value_name = "SOURCE_ID")]
        source_id: String,
        /// The new label
        #[arg(long, value_name = "NAME")]
        name: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Delete a stream source; an encoder sending to it is no longer received
    #[command(after_help = broadcast_sources::FAMILY.verb_page(&broadcast_sources::REMOVE))]
    Remove {
        /// Source ID, as `xr broadcasts sources list` prints it
        #[arg(value_name = "SOURCE_ID")]
        source_id: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}

/// `xr broadcasts moderators` verbs.
#[derive(Subcommand, Debug)]
pub enum ModeratorsCommands {
    /// List your broadcast chat moderators
    #[command(after_help = FAMILY.verb_page(&LIST))]
    List {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Add a broadcast chat moderator
    #[command(after_help = FAMILY.verb_page(&ADD))]
    Add {
        #[arg(value_name = "ACCOUNT", help = format!("The account to add. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Remove a broadcast chat moderator
    #[command(after_help = FAMILY.verb_page(&REMOVE))]
    Remove {
        #[arg(value_name = "ACCOUNT", help = format!("The account to remove. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}

/// `xr broadcasts mutes` verbs.
#[derive(Subcommand, Debug)]
pub enum MutesCommands {
    /// List who is muted in your broadcast chats, and until when
    #[command(after_help = broadcast_mutes::FAMILY.verb_page(&broadcast_mutes::LIST))]
    List {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Mute someone in every chat of your broadcasts
    ///
    /// A moderator passes `--broadcast`, naming a live (`RUNNING`) broadcast, or
    /// `--host`, naming the host, live or not, to mute them in every chat of
    /// that host instead.
    #[command(after_help = broadcast_mutes::add_page())]
    Add {
        #[arg(value_name = "ACCOUNT", help = format!("The account to mute. {}", output::account_rule()))]
        target_username: String,
        /// When the mute ends (RFC 3339 with a zone); for good when unset
        #[arg(long, value_name = "TIME")]
        until: Option<String>,
        /// A live (`RUNNING`) broadcast you moderate: mute them in its host's chats
        #[arg(long, value_name = "BROADCAST_ID")]
        broadcast: Option<String>,
        #[arg(long, value_name = "ACCOUNT", conflicts_with = "broadcast", help = format!("A host you moderate, live or not: mute them in that host's chats. {}", output::host_account_rule()))]
        host: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Unmute someone in your broadcast chats
    ///
    /// A moderator passes `--broadcast`, naming a live (`RUNNING`) broadcast, or
    /// `--host`, naming the host, live or not, to unmute them in every chat of
    /// that host instead.
    #[command(after_help = broadcast_mutes::remove_page())]
    Remove {
        #[arg(value_name = "ACCOUNT", help = format!("The account to unmute. {}", output::account_rule()))]
        target_username: String,
        /// A live (`RUNNING`) broadcast you moderate: unmute them in its host's chats
        #[arg(long, value_name = "BROADCAST_ID")]
        broadcast: Option<String>,
        #[arg(long, value_name = "ACCOUNT", conflicts_with = "broadcast", help = format!("A host you moderate, live or not: unmute them in that host's chats. {}", output::host_account_rule()))]
        host: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
