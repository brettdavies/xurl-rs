//! The `xr lists` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb, page_of};
use crate::cli::output;
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family { path: "lists" };

/// `xr lists list`.
pub const LIST: Verb = Verb {
    name: "list",
    example_args: "",
    text_caption: "Lists you own (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists followed`.
pub const FOLLOWED: Verb = Verb {
    name: "followed",
    example_args: "",
    text_caption: "Lists you follow (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists memberships`.
pub const MEMBERSHIPS: Verb = Verb {
    name: "memberships",
    example_args: "",
    text_caption: "Lists you are a member of (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists pinned`.
pub const PINNED: Verb = Verb {
    name: "pinned",
    example_args: "",
    text_caption: "Lists you have pinned (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists get`.
pub const GET: Verb = Verb {
    name: "get",
    example_args: "1146654567674912769",
    text_caption: "Read one list, by id (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists posts`.
pub const POSTS: Verb = Verb {
    name: "posts",
    example_args: "1146654567674912769 -n 50",
    text_caption: "Posts from a list's members (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists followers`.
pub const FOLLOWERS: Verb = Verb {
    name: "followers",
    example_args: "1146654567674912769",
    text_caption: "Who follows a list (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists add`.
pub const ADD: Verb = Verb {
    name: "add",
    example_args: "Rustaceans --description \"People who write Rust\" --private",
    text_caption: "Create a private list (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists update`.
pub const UPDATE: Verb = Verb {
    name: "update",
    example_args: "1146654567674912769 --name \"Rust people\" --public",
    text_caption: "Rename a list and make it public (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists remove`.
pub const REMOVE: Verb = Verb {
    name: "remove",
    example_args: "1146654567674912769 --force --no-interactive",
    text_caption: "Delete a list without a prompt (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists follow`.
pub const FOLLOW: Verb = Verb {
    name: "follow",
    example_args: "1146654567674912769",
    text_caption: "Follow a list (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists unfollow`.
pub const UNFOLLOW: Verb = Verb {
    name: "unfollow",
    example_args: "1146654567674912769",
    text_caption: "Stop following a list (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists pin`.
pub const PIN: Verb = Verb {
    name: "pin",
    example_args: "1146654567674912769",
    text_caption: "Pin a list (text)",
    json_caption: "As a JSON envelope",
};

/// `xr lists unpin`.
pub const UNPIN: Verb = Verb {
    name: "unpin",
    example_args: "1146654567674912769",
    text_caption: "Unpin a list (text)",
    json_caption: "As a JSON envelope",
};

/// The page under `xr lists --help`.
#[must_use]
pub fn page() -> String {
    const LISTS: &[Section<'static>] = &[
        (
            "Your lists, and the posts in one (text)",
            &[Example::text(&LIST), Example::text(&POSTS)],
        ),
        (
            "Create a list, then follow and pin another, JSON envelope",
            &[
                Example::json(&ADD),
                Example::json(&FOLLOW),
                Example::json(&PIN),
            ],
        ),
    ];
    const MEMBERS: &[Section<'static>] = &[(
        "Add an account to a list, JSON envelope",
        &[Example::json(&list_members::ADD)],
    )];
    page_of(&[(&FAMILY, LISTS), (&list_members::FAMILY, MEMBERS)])
}

/// The `xr lists members` family.
pub mod list_members {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family {
        path: "lists members",
    };

    /// `xr lists members list`.
    pub const LIST: Verb = Verb {
        name: "list",
        example_args: "1146654567674912769",
        text_caption: "The accounts on a list (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr lists members add`.
    pub const ADD: Verb = Verb {
        name: "add",
        example_args: "1146654567674912769 @XDevelopers",
        text_caption: "Add an account to a list you own (text)",
        json_caption: "As a JSON envelope",
    };

    /// `xr lists members remove`.
    pub const REMOVE: Verb = Verb {
        name: "remove",
        example_args: "1146654567674912769 @XDevelopers",
        text_caption: "Take an account off a list (text)",
        json_caption: "As a JSON envelope",
    };

    /// The page under `xr lists members --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            ("The accounts on a list (text)", &[Example::text(&LIST)]),
            (
                "Add and take off an account, JSON envelope",
                &[Example::json(&ADD), Example::json(&REMOVE)],
            ),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// `xr lists` verbs.
#[derive(Subcommand, Debug)]
pub enum ListsCommands {
    /// List the lists you own
    #[command(after_help = FAMILY.verb_page(&LIST))]
    List {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        #[arg(long = "of", value_name = "ACCOUNT", help = format!("The account whose own lists to read (default: you). {}", output::account_rule()))]
        of: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the lists you follow
    #[command(after_help = FAMILY.verb_page(&FOLLOWED))]
    Followed {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        #[arg(long = "of", value_name = "ACCOUNT", help = format!("The account whose followed lists to read (default: you). {}", output::account_rule()))]
        of: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the lists you are a member of
    #[command(after_help = FAMILY.verb_page(&MEMBERSHIPS))]
    Memberships {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        #[arg(long = "of", value_name = "ACCOUNT", help = format!("The account whose list memberships to read (default: you). {}", output::account_rule()))]
        of: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the lists you have pinned
    #[command(after_help = FAMILY.verb_page(&PINNED))]
    Pinned {
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Read one list, by id
    #[command(after_help = FAMILY.verb_page(&GET))]
    Get {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the posts from a list's members
    #[command(after_help = FAMILY.verb_page(&POSTS))]
    Posts {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List who follows a list
    #[command(after_help = FAMILY.verb_page(&FOLLOWERS))]
    Followers {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// The accounts on a list, and adding or taking one off
    #[command(after_help = list_members::page())]
    Members {
        /// `members` verb to dispatch.
        #[command(subcommand)]
        action: ListMembersCommands,
    },
    /// Create a list
    #[command(after_help = FAMILY.verb_page(&ADD))]
    Add {
        /// The list's name, 1 to 25 characters
        #[arg(value_name = "NAME")]
        name: String,
        /// What the list is for, at most 100 characters
        #[arg(long)]
        description: Option<String>,
        /// Only you can see the list
        #[arg(long)]
        private: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Rename a list, or change its description or privacy
    ///
    /// Only what the flags name changes.
    #[command(after_help = FAMILY.verb_page(&UPDATE))]
    Update {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        /// New name, 1 to 25 characters
        #[arg(long)]
        name: Option<String>,
        /// New description, at most 100 characters
        #[arg(long)]
        description: Option<String>,
        /// Make the list private
        #[arg(long, conflicts_with = "public")]
        private: bool,
        /// Make the list public
        #[arg(long)]
        public: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Delete a list you own
    #[command(after_help = FAMILY.verb_page(&REMOVE))]
    Remove {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Follow a list
    #[command(after_help = FAMILY.verb_page(&FOLLOW))]
    Follow {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Stop following a list
    #[command(after_help = FAMILY.verb_page(&UNFOLLOW))]
    Unfollow {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Pin a list
    #[command(after_help = FAMILY.verb_page(&PIN))]
    Pin {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Unpin a list
    #[command(after_help = FAMILY.verb_page(&UNPIN))]
    Unpin {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}

/// `xr lists members` verbs.
#[derive(Subcommand, Debug)]
pub enum ListMembersCommands {
    /// List the accounts on a list
    #[command(after_help = list_members::FAMILY.verb_page(&list_members::LIST))]
    List {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Add an account to a list you own
    #[command(after_help = list_members::FAMILY.verb_page(&list_members::ADD))]
    Add {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        #[arg(value_name = "ACCOUNT", help = format!("The account to add to the list. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Take an account off a list you own
    #[command(after_help = list_members::FAMILY.verb_page(&list_members::REMOVE))]
    Remove {
        /// List ID, as `xr lists list` prints it
        #[arg(value_name = "LIST_ID")]
        list_id: String,
        #[arg(value_name = "ACCOUNT", help = format!("The account to remove from the list. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
