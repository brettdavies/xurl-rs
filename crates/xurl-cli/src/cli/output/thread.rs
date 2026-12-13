//! A thread for a person to read, and what its read left out.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{self, Write};

use xdk::api::{Thread, ThreadPost};
use xdk::error::Result;

use super::OutputConfig;

impl OutputConfig {
    /// Prints `thread`: an indented tree in text output, the document itself in
    /// every structured format.
    pub(crate) fn print_thread(&self, out: &mut dyn Write, thread: &Thread) -> Result<()> {
        if self.format.is_structured() {
            self.print_response(out, &serde_json::to_value(thread)?);
        } else {
            // A closed stdout ends the tree, as it ends any other response.
            let _ = write_tree(out, thread);
        }
        Ok(())
    }
}

/// What a person reading the tree is missing, one sentence for each.
pub(crate) fn thread_warnings(
    thread: &Thread,
    max_pages: u32,
    page_limit: u32,
    resumed: bool,
) -> Vec<String> {
    let meta = &thread.meta;
    let token = meta.next_token.as_deref().map(one_line);
    let mut warnings = Vec::new();
    if let Some(kind) = &meta.stopped_by {
        let mut warning =
            format!("the read stopped early ({kind}), so some of the conversation is missing.");
        if let Some(reset_at) = meta.reset_at {
            let at = xdk::time::utc_rfc3339(reset_at);
            let _ = write!(warning, " The rate limit resets at {at}.");
        }
        if let Some(token) = &token {
            let _ = write!(warning, " Rerun with --cursor {token} to continue.");
        }
        warnings.push(warning);
    } else if let Some(token) = &token {
        let resume = format!(
            "--cursor {token} for the older replies, which leaves out the newer ones printed here"
        );
        let ways = if max_pages < page_limit {
            let from_the_top = if resumed { " and no --cursor" } else { "" };
            format!(
                "a larger --max-pages (up to {page_limit}){from_the_top} for the whole tree, or with {resume}"
            )
        } else {
            resume
        };
        warnings.push(format!(
            "stopped at the page cap after {}, so the oldest replies are missing. Rerun with {ways}.",
            count(u64::from(meta.pages_fetched), "search page")
        ));
    }
    if meta.root_older_than_window == Some(true) {
        warnings.push(
            "the conversation started more than 7 days ago and recent search reaches back 7 \
             days, so older replies are missing."
                .to_string(),
        );
    }
    if thread.data.is_empty() {
        warnings.push(format!(
            "X did not return the conversation's first post ({}), so the posts read are listed as \
             orphans.",
            one_line(&meta.root_id)
        ));
    }
    for error in thread.errors.iter().flatten() {
        let said = [&error.detail, &error.title, &error.message, &error.r#type]
            .into_iter()
            .find_map(Option::as_deref);
        let said = said.map_or_else(|| "no detail".to_string(), one_line);
        warnings.push(format!(
            "X returned an error for part of the thread: {said}"
        ));
    }
    warnings
}

fn write_tree(out: &mut dyn Write, thread: &Thread) -> io::Result<()> {
    let names: HashMap<&str, &str> = thread
        .includes
        .iter()
        .flat_map(|includes| includes.users.iter().flatten())
        .map(|user| (user.id.as_str(), user.username.as_str()))
        .collect();
    let given = thread.meta.given_post_id.as_str();
    for entry in &thread.data {
        writeln!(out, "{}", line(entry, given, &names))?;
    }
    if !thread.orphans.is_empty() {
        writeln!(out, "Orphans (parent not returned):")?;
        for orphan in &thread.orphans {
            let parent = orphan.parent_id.as_deref();
            let parent = parent.map_or_else(|| "unknown".to_string(), one_line);
            writeln!(out, "parent {parent}")?;
            for entry in &orphan.data {
                writeln!(out, "{}", line(entry, given, &names))?;
            }
        }
    }
    writeln!(
        out,
        "{}, {}. Replies come from the last 7 days.",
        count(thread.meta.total_posts, "post"),
        count(u64::from(thread.meta.pages_fetched), "search page")
    )
}

/// One post on one line: the given post's marker, two spaces for each level of
/// depth, then the id, time, author, and text.
fn line(entry: &ThreadPost, given: &str, names: &HashMap<&str, &str>) -> String {
    let post = &entry.post;
    let marker = if post.id == given { '>' } else { ' ' };
    let indent = "  ".repeat(entry.depth as usize);
    let author = post.author_id.as_deref().and_then(|id| names.get(id));
    let parts = [
        post.created_at.as_deref().map(one_line),
        author.map(|name| format!("@{}", one_line(name))),
        Some(one_line(&post.text)),
    ];
    let mut line = format!("{marker} {indent}{}", one_line(&post.id));
    for part in parts.into_iter().flatten() {
        line.push(' ');
        line.push_str(&part);
    }
    line
}

/// `text` with each control character written as JSON escapes it, so what X
/// sent stays on one line and cannot drive the terminal.
fn one_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\n' => line.push_str("\\n"),
            '\r' => line.push_str("\\r"),
            '\t' => line.push_str("\\t"),
            control if control.is_control() => {
                let _ = write!(line, "\\u{:04x}", u32::from(control));
            }
            other => line.push(other),
        }
    }
    line
}

fn count(number: u64, thing: &str) -> String {
    let plural = if number == 1 { "" } else { "s" };
    format!("{number} {thing}{plural}")
}
