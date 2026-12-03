//! The `xr articles` family.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use clap::Subcommand;

/// The family every page below belongs to.
pub const FAMILY: Family = Family { path: "articles" };

/// `xr articles draft`.
pub const DRAFT: Verb = Verb {
    name: "draft",
    example_args: "--title \"Why Rust\" --body-file why-rust.md",
    text_caption: "Save a draft from a text file (text)",
    json_caption: "Save (JSON envelope)",
};

/// `xr articles publish`.
pub const PUBLISH: Verb = Verb {
    name: "publish",
    example_args: "1850000000000000003 --force --no-interactive",
    text_caption: "Publish a draft without a prompt (text)",
    json_caption: "Publish (JSON envelope)",
};

/// The page under `xr articles --help`.
#[must_use]
pub fn page() -> String {
    const SECTIONS: &[Section<'static>] = &[
        (
            "Save a draft from a text file (text)",
            &[Example::text(&DRAFT)],
        ),
        (
            "Publish it without a prompt, JSON envelope",
            &[Example::json(&PUBLISH)],
        ),
    ];
    FAMILY.page(SECTIONS)
}

/// `xr articles` verbs.
#[derive(Subcommand, Debug)]
pub enum ArticlesCommands {
    /// Save a draft X Article from a plain-text body
    ///
    /// A blank line ends a paragraph. A line that starts with `#`, `##`, or
    /// `###` and a space is a header (X articles have two header levels, so
    /// `###` reads as `##`), `-` a list item, `1.` a numbered item, and `>` a
    /// quote.
    #[command(after_help = FAMILY.verb_page(&DRAFT))]
    Draft {
        /// The article's title
        #[arg(long)]
        title: String,
        /// The file holding the body, or `-` to read it from stdin
        #[arg(long, value_name = "PATH")]
        body_file: String,
        /// The media id of an uploaded image to show above the article
        #[arg(long, value_name = "MEDIA_ID")]
        cover: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Publish a draft X Article
    #[command(after_help = FAMILY.verb_page(&PUBLISH))]
    Publish {
        /// Article ID, as `xr articles draft` prints it
        #[arg(value_name = "ARTICLE_ID")]
        article_id: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}
