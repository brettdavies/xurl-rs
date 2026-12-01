//! The `xr calls` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb, page_of};
use crate::cli::output;
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family { path: "calls" };

/// `xr calls get`.
pub const GET: Verb = Verb {
    name: "get",
    example_args: "8a6f1c2e",
    text_caption: "Who hosts a call, who is in it, and whether you may join (text)",
    json_caption: "As a JSON envelope",
};

/// The page under `xr calls --help`.
#[must_use]
pub fn root_page() -> String {
    const CALLS: &[Section<'static>] = &[("Look up a call (text)", &[Example::text(&GET)])];
    const SCHEDULED: &[Section<'static>] = &[
        (
            "The calls on your calendar this week (text)",
            &[Example::text(&scheduled_calls::LIST)],
        ),
        (
            "Schedule one, JSON envelope",
            &[Example::json(&scheduled_calls::ADD)],
        ),
    ];
    page_of(&[(&FAMILY, CALLS), (&scheduled_calls::FAMILY, SCHEDULED)])
}

/// The `xr calls scheduled` family.
pub mod scheduled_calls {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family {
        path: "calls scheduled",
    };

    /// `xr calls scheduled list`.
    pub const LIST: Verb = Verb {
        name: "list",
        example_args: "--start 2026-11-02T00:00:00Z --end 2026-11-09T00:00:00Z",
        text_caption: "The calls on your calendar in a week (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr calls scheduled get`.
    pub const GET: Verb = Verb {
        name: "get",
        example_args: "1849302018273645",
        text_caption: "A call with its invitees and their answers (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr calls scheduled add`.
    pub const ADD: Verb = Verb {
        name: "add",
        example_args: "--start 2026-11-02T16:00:00Z --title Standup --duration 15 --invite 2244994945",
        text_caption: "Schedule a 15-minute call and invite someone (text)",
        json_caption: "Schedule (JSON envelope)",
    };

    /// `xr calls scheduled update`.
    pub const UPDATE: Verb = Verb {
        name: "update",
        example_args: "1849302018273645 --start 2026-11-02T17:00:00Z",
        text_caption: "Move a call an hour later (text)",
        json_caption: "Move (JSON envelope)",
    };

    /// `xr calls scheduled cancel`.
    pub const CANCEL: Verb = Verb {
        name: "cancel",
        example_args: "1849302018273645 --force --no-interactive",
        text_caption: "Cancel a call with no prompt, as a script does (text)",
        json_caption: "Cancel (JSON envelope)",
    };

    /// `xr calls scheduled rsvp`.
    pub const RSVP: Verb = Verb {
        name: "rsvp",
        example_args: "1849302018273645 accepted",
        text_caption: "Accept an invitation (text)",
        json_caption: "Accept (JSON envelope)",
    };

    /// The page under `xr calls scheduled --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            (
                "The calls on your calendar in a week (text)",
                &[Example::text(&LIST)],
            ),
            (
                "Schedule a call, then move it, JSON envelope",
                &[Example::json(&ADD), Example::json(&UPDATE)],
            ),
            ("Answer an invitation (text)", &[Example::text(&RSVP)]),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// The page size `xr calls scheduled list` asks for when neither `-n` nor
/// `--limit` names one.
pub(crate) const SCHEDULED_CALLS_PAGE_SIZE: i32 = 20;

/// `xr calls` family subcommands.
#[derive(Subcommand, Debug)]
pub enum CallsCommands {
    /// Show an X call: its title, join policy, host, and who is in it
    #[command(after_help = FAMILY.verb_page(&GET))]
    Get {
        /// Call ID, as a scheduled call's `call_id` gives it; it is also the
        /// call's join secret
        #[arg(value_name = "CALL_ID")]
        call_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// The calls on your calendar: schedule, change, cancel, and answer them
    #[command(after_help = scheduled_calls::page())]
    Scheduled {
        /// `scheduled` verb to dispatch.
        #[command(subcommand)]
        action: ScheduledCallsCommands,
    },
}

/// `xr calls scheduled` verbs.
#[derive(Subcommand, Debug)]
pub enum ScheduledCallsCommands {
    /// List the calls on your calendar, earliest first
    #[command(after_help = scheduled_calls::FAMILY.verb_page(&scheduled_calls::LIST))]
    List {
        /// Calls still running at this time or starting after it (RFC 3339);
        /// X assumes now
        #[arg(long, value_name = "TIME")]
        start: Option<String>,
        /// Calls starting before this time (RFC 3339); X assumes 24 hours
        /// after `--start`
        #[arg(long, value_name = "TIME")]
        end: Option<String>,
        #[arg(
            short = 'n',
            long = "max-results",
            help = format!(
                "Number of calls (1-100); {SCHEDULED_CALLS_PAGE_SIZE} when neither this nor \
                 `--limit` is given. Overrides global `--limit` when set"
            )
        )]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Show a scheduled call, with its invitees and their answers
    #[command(after_help = scheduled_calls::FAMILY.verb_page(&scheduled_calls::GET))]
    Get {
        /// Scheduled call ID, as `xr calls scheduled list` prints it
        #[arg(value_name = "SCHEDULED_CALL_ID")]
        scheduled_call_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Schedule a call on your X Calls calendar and invite people to it
    ///
    /// The call exists at once: its `join_url` works from now. Invitees get
    /// an email unless `--no-notify` is given.
    #[command(after_help = scheduled_calls::FAMILY.verb_page(&scheduled_calls::ADD))]
    Add {
        /// When the call starts (RFC 3339 with a zone, such as
        /// 2026-11-02T16:00:00Z); not in the past
        #[arg(long, value_name = "TIME")]
        start: String,
        /// What the call is, and who is invited
        #[command(flatten)]
        details: CallDetailsArgs,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Move, rename, or re-invite a call you organize
    ///
    /// Only what the flags name changes; `--invite` replaces the invite
    /// list.
    #[command(after_help = scheduled_calls::FAMILY.verb_page(&scheduled_calls::UPDATE))]
    Update {
        /// Scheduled call ID, as `xr calls scheduled list` prints it
        #[arg(value_name = "SCHEDULED_CALL_ID")]
        scheduled_call_id: String,
        /// When the call, or the named occurrence, now starts (RFC 3339)
        #[arg(long, value_name = "TIME")]
        start: Option<String>,
        /// What the call is, and who is invited
        #[command(flatten)]
        details: CallDetailsArgs,
        /// Which occurrences of a recurring call change
        #[command(flatten)]
        occurrences: OccurrenceArgs,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Cancel a call you organize and take it off invitees' calendars
    #[command(after_help = scheduled_calls::FAMILY.verb_page(&scheduled_calls::CANCEL))]
    Cancel {
        /// Scheduled call ID, as `xr calls scheduled list` prints it
        #[arg(value_name = "SCHEDULED_CALL_ID")]
        scheduled_call_id: String,
        /// Which occurrences of a recurring call to cancel
        #[command(flatten)]
        occurrences: OccurrenceArgs,
        /// Send invitees no email about the cancellation
        #[arg(long)]
        no_notify: bool,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Answer an invitation to a scheduled call
    #[command(after_help = scheduled_calls::FAMILY.verb_page(&scheduled_calls::RSVP))]
    Rsvp {
        /// Scheduled call ID, as `xr calls scheduled list` prints it
        #[arg(value_name = "SCHEDULED_CALL_ID")]
        scheduled_call_id: String,
        /// Your answer
        #[arg(value_name = "ANSWER", value_enum)]
        answer: CallAnswer,
        /// Which occurrences of a recurring call the answer is for
        #[command(flatten)]
        occurrences: OccurrenceArgs,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}

/// What a scheduled call is and who it invites, as scheduling and
/// changing one both take them.
#[derive(clap::Args, Debug)]
pub struct CallDetailsArgs {
    /// The title invitees see (100 characters at most)
    #[arg(long, value_name = "TITLE")]
    pub title: Option<String>,
    /// What the call is about (1000 characters at most)
    #[arg(long, value_name = "DESCRIPTION")]
    pub description: Option<String>,
    /// How long the call lasts, in minutes (at most 44640, 31 days); X
    /// assumes 30
    #[arg(long, value_name = "MINUTES")]
    pub duration: Option<u32>,
    #[arg(long = "invite", value_name = "ACCOUNT", help = format!("Someone to invite; repeat for each person. {}", output::account_rule()))]
    pub invite: Vec<String>,
    /// The RFC 5545 RRULE to repeat the call by, such as
    /// FREQ=WEEKLY;BYDAY=MO
    #[arg(long, value_name = "RRULE")]
    pub recurrence: Option<String>,
    /// The IANA time zone the recurrence follows, such as America/Chicago
    #[arg(long, value_name = "ZONE")]
    pub time_zone: Option<String>,
    /// Send invitees no email about it
    #[arg(long)]
    pub no_notify: bool,
}

/// The occurrences of a recurring scheduled call a request names; with
/// neither flag, every occurrence.
#[derive(clap::Args, Debug)]
pub struct OccurrenceArgs {
    /// Which occurrences, counted from `--occurrence`: X assumes `all`
    /// without it and `this` with it
    #[arg(long, value_enum, value_name = "SCOPE")]
    pub scope: Option<CallScope>,
    /// The occurrence's original start (RFC 3339), as a listed call's
    /// `occurrence_start_time` gives it
    #[arg(long, value_name = "TIME")]
    pub occurrence: Option<String>,
}

/// Which occurrences of a recurring call a request applies to.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallScope {
    /// Every occurrence
    All,
    /// The named occurrence alone
    This,
    /// The named occurrence and every one after it
    ThisAndFollowing,
}

/// An answer to a scheduled-call invitation.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallAnswer {
    /// You will attend
    Accepted,
    /// You will not attend
    Declined,
    /// You might attend
    Tentative,
}
