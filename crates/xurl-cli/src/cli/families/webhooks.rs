//! The `xr webhooks` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use crate::cli::output;
use clap::Subcommand;
use xdk::api::shortcuts::WEBHOOK_URL_MAX_CHARS;
use xdk::webhooks::CHECKPOINT_SHAPE;

/// The family every page below belongs to.
pub const FAMILY: Family = Family { path: "webhooks" };

/// `xr webhooks list`.
pub const LIST: Verb = Verb {
    name: "list",
    example_args: "",
    text_caption: "List the webhooks registered for the app (text)",
    json_caption: "As a JSON envelope",
};

/// `xr webhooks add`.
pub const ADD: Verb = Verb {
    name: "add",
    example_args: "https://example.com/webhooks/x",
    text_caption: "Register a URL; X sends its CRC check there first (text)",
    json_caption: "Register (JSON envelope)",
};

/// `xr webhooks validate`.
pub const VALIDATE: Verb = Verb {
    name: "validate",
    example_args: "1146654567674912769",
    text_caption: "Ask X to send its CRC check to a webhook again (text)",
    json_caption: "Check again (JSON envelope)",
};

/// `xr webhooks remove`.
pub const REMOVE: Verb = Verb {
    name: "remove",
    example_args: "1146654567674912769 --force --no-interactive",
    text_caption: "Delete a webhook with no prompt, as a script does (text)",
    json_caption: "Delete (JSON envelope)",
};

/// `xr webhooks listen`.
pub const LISTEN: Verb = Verb {
    name: "listen",
    example_args: "--port 8080",
    text_caption: "Answer X's CRC check and print each event as a JSON line (text notices)",
    json_caption: "With a JSON line when the listener is up",
};

/// `xr webhooks replay`.
pub const REPLAY: Verb = Verb {
    name: "replay",
    example_args: "1146654567674912769 --from 202601150000 --to 202601151200",
    text_caption: "Deliver twelve hours of past events again (text)",
    json_caption: "Replay (JSON envelope)",
};

/// The page under `xr webhooks --help`.
#[must_use]
pub fn root_page() -> String {
    const SECTIONS: &[Section<'static>] = &[
        (
            "Which webhooks the app has registered (text)",
            &[Example::text(&LIST)],
        ),
        (
            "Register a URL, then ask X to check it again, JSON envelope",
            &[Example::json(&ADD), Example::json(&VALIDATE)],
        ),
        (
            "Replay a window of past events (text)",
            &[Example::text(&REPLAY)],
        ),
        (
            "Receive events on a local port you expose at a public HTTPS URL",
            &[Example::text(&LISTEN)],
        ),
    ];
    FAMILY.page(SECTIONS)
}

/// The `xr webhooks subscriptions` family.
pub mod webhook_subscriptions {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family {
        path: "webhooks subscriptions",
    };

    /// `xr webhooks subscriptions count`.
    pub const COUNT: Verb = Verb {
        name: "count",
        example_args: "",
        text_caption: "How many subscriptions the app holds and may hold (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr webhooks subscriptions list`.
    pub const LIST: Verb = Verb {
        name: "list",
        example_args: "1146654567674912769",
        text_caption: "List the accounts a webhook receives activity for (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr webhooks subscriptions add`.
    pub const ADD: Verb = Verb {
        name: "add",
        example_args: "1146654567674912769",
        text_caption: "Subscribe your account's activity to a webhook (text)",
        json_caption: "Subscribe (JSON envelope)",
    };

    /// `xr webhooks subscriptions check`.
    pub const CHECK: Verb = Verb {
        name: "check",
        example_args: "1146654567674912769",
        text_caption: "Is your account subscribed to this webhook (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr webhooks subscriptions remove`.
    pub const REMOVE: Verb = Verb {
        name: "remove",
        example_args: "1146654567674912769 2244994945 --force --no-interactive",
        text_caption: "End an account's subscription with no prompt, as a script does (text)",
        json_caption: "Unsubscribe (JSON envelope)",
    };

    /// The page under `xr webhooks subscriptions --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            (
                "Subscribe your account, then confirm it (text)",
                &[Example::text(&ADD), Example::text(&CHECK)],
            ),
            (
                "Who a webhook receives activity for, JSON envelope",
                &[Example::json(&LIST)],
            ),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// The `xr webhooks stream-links` family.
pub mod webhook_stream_links {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family {
        path: "webhooks stream-links",
    };

    /// `xr webhooks stream-links list`.
    pub const LIST: Verb = Verb {
        name: "list",
        example_args: "",
        text_caption: "List the webhooks the filtered stream delivers to (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr webhooks stream-links add`.
    pub const ADD: Verb = Verb {
        name: "add",
        example_args: "1146654567674912769",
        text_caption: "Deliver the filtered stream to a webhook (text)",
        json_caption: "Link (JSON envelope)",
    };

    /// `xr webhooks stream-links remove`.
    pub const REMOVE: Verb = Verb {
        name: "remove",
        example_args: "1146654567674912769 --force --no-interactive",
        text_caption: "Stop delivering to a webhook with no prompt, as a script does (text)",
        json_caption: "Unlink (JSON envelope)",
    };

    /// The page under `xr webhooks stream-links --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            (
                "Deliver the filtered stream to a webhook (text)",
                &[Example::text(&ADD)],
            ),
            (
                "Where the filtered stream delivers, JSON envelope",
                &[Example::json(&LIST)],
            ),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// `xr webhooks` verbs.
#[derive(Subcommand, Debug)]
pub enum WebhooksCommands {
    /// List the webhooks registered for the app
    #[command(after_help = FAMILY.verb_page(&LIST))]
    List {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Register a webhook URL
    ///
    /// X sends its CRC check to the URL before it answers, so the request
    /// succeeds only while a receiver is reachable there.
    #[command(after_help = FAMILY.verb_page(&ADD))]
    Add {
        #[arg(
            value_name = "URL",
            help = format!(
                "The public HTTPS URL X delivers events to, with no port \
                 ({WEBHOOK_URL_MAX_CHARS} characters at most)"
            )
        )]
        url: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Ask X to send its CRC check to a webhook again
    #[command(after_help = FAMILY.verb_page(&VALIDATE))]
    Validate {
        /// Webhook ID, as `xr webhooks list` prints it
        #[arg(value_name = "WEBHOOK_ID")]
        webhook_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Delete a webhook; its subscriptions stop delivering
    #[command(after_help = FAMILY.verb_page(&REMOVE))]
    Remove {
        /// Webhook ID, as `xr webhooks list` prints it
        #[arg(value_name = "WEBHOOK_ID")]
        webhook_id: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Account Activity subscriptions: whose activity a webhook receives
    #[command(after_help = webhook_subscriptions::page())]
    Subscriptions {
        /// `subscriptions` verb to dispatch.
        #[command(subcommand)]
        action: WebhookSubscriptionsCommands,
    },
    /// Filtered-stream links: deliver the posts your stream rules match to a webhook
    #[command(name = "stream-links", after_help = webhook_stream_links::page())]
    StreamLinks {
        /// `stream-links` verb to dispatch.
        #[command(subcommand)]
        action: WebhookStreamLinksCommands,
    },
    /// Receive webhook deliveries on a local address
    ///
    /// Answers X's CRC check and prints each event X delivers, once its
    /// signature verifies, as one JSON line on stdout. X delivers only to a
    /// public HTTPS URL with no port, so expose the local address through a
    /// tunnel or reverse proxy of your own and register that URL with
    /// `xr webhooks add`. This command opens no tunnel and sends nothing to X.
    /// It runs until interrupted, or until `--max-events` events have printed.
    ///
    /// Once up, it hands out a signed sample delivery to prove the wiring
    /// before X sends anything: `test_command`, a curl invocation, and
    /// `test_request`, the same request as data, on the JSON `listening`
    /// line, or the curl invocation on stderr in text. The sample's body
    /// carries `"xr_test_event": true`.
    #[command(
        after_help = FAMILY.verb_page(&LISTEN),
        group = clap::ArgGroup::new("target").args(["forward", "program"]).multiple(true)
    )]
    Listen {
        /// Local port to listen on; 0 takes any free port
        #[arg(long, short = 'p', default_value_t = 8080)]
        port: u16,
        /// Local address to bind
        #[arg(long, value_name = "ADDRESS", default_value = "127.0.0.1")]
        bind: std::net::IpAddr,
        /// Request path to answer on
        #[arg(long, default_value = xdk::webhooks::DEFAULT_PATH)]
        path: String,
        /// Which of the app's secrets X signs with. Unset, the OAuth2 client
        /// secret when the app has one, else the OAuth1 consumer secret
        #[arg(long, value_enum)]
        secret: Option<SigningSecret>,
        /// Also print a POST that carries no signature, for a local test
        /// with curl. A POST with a wrong signature is refused either way
        #[arg(long)]
        allow_unsigned: bool,
        /// Exit 0 once this many events have printed
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
        max_events: Option<u64>,
        /// Also POST each verified event to this http or https URL, after X
        /// has its answer: the body and signature header as X sent them, an
        /// Idempotency-Key, and each -H. Each delivery is reported on stderr
        #[arg(long, value_name = "URL")]
        forward: Option<String>,
        /// A header for each forward, as 'Name: Value'; repeat for more. Its
        /// value is never printed
        #[arg(
            short = 'H',
            long = "header",
            value_name = "NAME: VALUE",
            requires = "forward"
        )]
        header: Vec<String>,
        /// Seconds one forward attempt may take before it is tried again
        /// (four attempts, 1, 2, then 4 seconds apart). Unset, 30
        #[arg(
            long,
            value_name = "SECS",
            requires = "target",
            value_parser = clap::value_parser!(u64).range(1..)
        )]
        forward_timeout: Option<u64>,
        /// A program to run once per verified event, after `--`, with the
        /// event's body on its stdin and XR_EVENT_SHA256 set to the key a
        /// --forward target gets. No shell runs it; its stdout and stderr go
        /// to stderr. A run past --forward-timeout is stopped with everything
        /// it started
        #[arg(last = true, value_name = "PROGRAM")]
        program: Vec<String>,
        #[arg(
            long,
            value_name = "FILE",
            help = format!(
                "Record, at most once a minute, when the oldest event not yet delivered to every \
                 target arrived (the newest event when none is waiting), so `xr webhooks replay \
                 --from-checkpoint` can request what a stop missed. The file holds \
                 {CHECKPOINT_SHAPE}"
            )
        )]
        checkpoint: Option<std::path::PathBuf>,
    },
    /// Deliver a past window of events to a webhook again
    #[command(after_help = FAMILY.verb_page(&REPLAY))]
    Replay {
        /// Webhook ID, as `xr webhooks list` prints it
        #[arg(value_name = "WEBHOOK_ID")]
        webhook_id: String,
        /// Start of the window: twelve digits, `yyyymmddhhmm` in UTC
        #[arg(
            long,
            value_name = "YYYYMMDDHHMM",
            requires = "to",
            required_unless_present = "from_checkpoint"
        )]
        from: Option<String>,
        /// End of the window: twelve digits, `yyyymmddhhmm` in UTC
        #[arg(
            long,
            value_name = "YYYYMMDDHHMM",
            requires = "from",
            required_unless_present = "from_checkpoint"
        )]
        to: Option<String>,
        #[arg(
            long,
            value_name = "FILE",
            conflicts_with_all = ["from", "to"],
            help = format!(
                "Request the window from the minute `xr webhooks listen --checkpoint` recorded to \
                 the current minute, at most the 24 hours X replays. Replayed events reach the \
                 targets again, repeats included. The file holds {CHECKPOINT_SHAPE}"
            )
        )]
        from_checkpoint: Option<std::path::PathBuf>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}

/// The app secret `xr webhooks listen` answers and verifies with.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SigningSecret {
    /// The app's `OAuth2` client secret
    Oauth2,
    /// The app's `OAuth1` consumer secret (API Secret Key)
    Oauth1,
}

/// `xr webhooks subscriptions` verbs.
#[derive(Subcommand, Debug)]
pub enum WebhookSubscriptionsCommands {
    /// Count the subscriptions the app holds and may hold
    #[command(after_help = webhook_subscriptions::FAMILY.verb_page(&webhook_subscriptions::COUNT))]
    Count {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the accounts whose activity a webhook receives
    #[command(after_help = webhook_subscriptions::FAMILY.verb_page(&webhook_subscriptions::LIST))]
    List {
        /// Webhook ID, as `xr webhooks list` prints it
        #[arg(value_name = "WEBHOOK_ID")]
        webhook_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Subscribe your account's activity to a webhook
    ///
    /// X bills each event it then delivers to the webhook.
    #[command(after_help = webhook_subscriptions::FAMILY.verb_page(&webhook_subscriptions::ADD))]
    Add {
        /// Webhook ID, as `xr webhooks list` prints it
        #[arg(value_name = "WEBHOOK_ID")]
        webhook_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Say whether your account's activity is subscribed to a webhook
    #[command(after_help = webhook_subscriptions::FAMILY.verb_page(&webhook_subscriptions::CHECK))]
    Check {
        /// Webhook ID, as `xr webhooks list` prints it
        #[arg(value_name = "WEBHOOK_ID")]
        webhook_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// End an account's subscription to a webhook
    #[command(after_help = webhook_subscriptions::FAMILY.verb_page(&webhook_subscriptions::REMOVE))]
    Remove {
        /// Webhook ID, as `xr webhooks list` prints it
        #[arg(value_name = "WEBHOOK_ID")]
        webhook_id: String,
        #[arg(value_name = "ACCOUNT", help = format!("The subscribed account, by username or by the user id `subscriptions list` prints. {}", output::account_rule()))]
        account: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}

/// `xr webhooks stream-links` verbs.
#[derive(Subcommand, Debug)]
pub enum WebhookStreamLinksCommands {
    /// List the webhooks the app's filtered stream delivers to
    ///
    /// X's docs list this endpoint as Enterprise only: https://docs.x.com/x-api/webhooks/stream/introduction
    #[expect(
        rustdoc::bare_urls,
        reason = "clap prints this doc comment as help text, where an autolink's angle brackets would show"
    )]
    #[command(after_help = webhook_stream_links::FAMILY.verb_page(&webhook_stream_links::LIST))]
    List {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Deliver the app's filtered stream to a webhook
    ///
    /// X bills each post it then delivers to the webhook.
    ///
    /// X's docs list this endpoint as Enterprise only: https://docs.x.com/x-api/webhooks/stream/introduction
    #[expect(
        rustdoc::bare_urls,
        reason = "clap prints this doc comment as help text, where an autolink's angle brackets would show"
    )]
    #[command(after_help = webhook_stream_links::FAMILY.verb_page(&webhook_stream_links::ADD))]
    Add {
        /// Webhook ID, as `xr webhooks list` prints it
        #[arg(value_name = "WEBHOOK_ID")]
        webhook_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Stop delivering the app's filtered stream to a webhook
    ///
    /// X's docs list this endpoint as Enterprise only: https://docs.x.com/x-api/webhooks/stream/introduction
    #[expect(
        rustdoc::bare_urls,
        reason = "clap prints this doc comment as help text, where an autolink's angle brackets would show"
    )]
    #[command(after_help = webhook_stream_links::FAMILY.verb_page(&webhook_stream_links::REMOVE))]
    Remove {
        /// Webhook ID, as `xr webhooks list` prints it
        #[arg(value_name = "WEBHOOK_ID")]
        webhook_id: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
