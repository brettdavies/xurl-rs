//! The `xr bookmark-folders` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family {
    path: "bookmark-folders",
};

/// `xr bookmark-folders list`.
pub const LIST: Verb = Verb {
    name: "list",
    example_args: "",
    text_caption: "List the folders you sort bookmarks into (text)",
    json_caption: "As a JSON envelope",
};

/// `xr bookmark-folders posts`.
pub const POSTS: Verb = Verb {
    name: "posts",
    example_args: "1146654567674912769",
    text_caption: "List the posts in a folder, by id (text)",
    json_caption: "As a JSON envelope",
};

/// `xr bookmark-folders add`.
pub const ADD: Verb = Verb {
    name: "add",
    example_args: "\"Reading list\"",
    text_caption: "Create a folder (text)",
    json_caption: "Create (JSON envelope)",
};

/// The page under `xr bookmark-folders --help`.
#[must_use]
pub fn page() -> String {
    const SECTIONS: &[Section<'static>] = &[
        ("Your bookmark folders (text)", &[Example::text(&LIST)]),
        (
            "Create one, then list the posts in one, JSON envelope",
            &[Example::json(&ADD), Example::json(&POSTS)],
        ),
    ];
    FAMILY.page(SECTIONS)
}

/// `xr bookmark-folders` verbs.
#[derive(Subcommand, Debug)]
pub enum BookmarkFoldersCommands {
    /// List the folders you sort bookmarks into
    #[command(after_help = FAMILY.verb_page(&LIST))]
    List {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the posts in one of your bookmark folders, by id
    #[command(after_help = FAMILY.verb_page(&POSTS))]
    Posts {
        /// Folder ID, as `xr bookmark-folders list` prints it
        #[arg(value_name = "FOLDER_ID")]
        folder_id: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Create a bookmark folder
    #[command(after_help = FAMILY.verb_page(&ADD))]
    Add {
        /// The folder's name, 1 to 25 characters
        #[arg(value_name = "NAME")]
        name: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
