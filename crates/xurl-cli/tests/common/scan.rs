//! The test-carrying source of the workspace, read as text for the guards that
//! scan it, and the few lexical steps those guards share.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use regex::Regex;

use super::{member_dirs, rust_files, workspace_name};

/// Test source text and where it starts in its file.
pub struct Scanned {
    /// Workspace-relative name of the file.
    pub file: String,
    pub text: String,
    /// The line of `file` at which `text` begins, counting from 1.
    pub first_line: usize,
}

impl Scanned {
    /// The line of `file` that byte `offset` of `text` falls on.
    pub fn line_of(&self, offset: usize) -> usize {
        self.first_line + self.text[..offset].matches('\n').count()
    }
}

/// Integration test files in full, plus the test-carrying region of each
/// source file, across every workspace member. A source file is read from its
/// inline `#[cfg(test)]` marker, or in full when its parent declares it as a
/// test-only module.
pub fn test_sources() -> Vec<Scanned> {
    let read = |path: &Path| {
        std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
    };
    let mut scanned = Vec::new();
    let mut sources = Vec::new();

    for member in member_dirs() {
        for path in rust_files(&member.join("tests")) {
            scanned.push(Scanned {
                file: workspace_name(&path),
                text: read(&path),
                first_line: 1,
            });
        }
        for path in rust_files(&member.join("src")) {
            let source = read(&path);
            sources.push((path, source));
        }
    }

    let test_module =
        Regex::new(r"#\[cfg\(test\)\]\s*(?:pub(?:\([^)]*\))? )?mod (\w+);").expect("the pattern");
    let test_only: BTreeSet<PathBuf> = sources
        .iter()
        .flat_map(|(path, source)| {
            let dir = path.parent().expect("a file has a parent").to_path_buf();
            let stem = path.file_stem().expect("a file has a stem").to_os_string();
            test_module
                .captures_iter(source)
                .map(move |m| {
                    let child = format!("{}.rs", &m[1]);
                    if stem == "mod" || stem == "lib" || stem == "main" {
                        dir.join(child)
                    } else {
                        dir.join(&stem).join(child)
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect();
    for (path, source) in sources {
        let offset = if test_only.contains(&path) {
            Some(0)
        } else {
            source.find("#[cfg(test)]")
        };
        if let Some(offset) = offset {
            scanned.push(Scanned {
                file: workspace_name(&path),
                text: source[offset..].to_string(),
                first_line: source[..offset].matches('\n').count() + 1,
            });
        }
    }
    scanned
}

/// The offset just past the string, character, or comment that opens at byte
/// `at` of `text`, or `None` when none does there.
fn past_literal(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let next = |i: usize| bytes.get(i).copied();
    match bytes[at] {
        b'/' if next(at + 1) == Some(b'/') => {
            Some(text[at..].find('\n').map_or(text.len(), |n| at + n))
        }
        b'/' if next(at + 1) == Some(b'*') => {
            let mut depth = 0usize;
            let mut i = at;
            while i < bytes.len() {
                if bytes[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else if bytes[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        return Some(i);
                    }
                } else {
                    i += 1;
                }
            }
            Some(text.len())
        }
        b'"' => {
            let mut i = at + 1;
            while i < bytes.len() {
                match bytes[i] {
                    b'\\' => i += 2,
                    b'"' => return Some(i + 1),
                    _ => i += 1,
                }
            }
            Some(text.len())
        }
        b'r' if at == 0 || !is_ident(bytes[at - 1]) => {
            let hashes = bytes[at + 1..].iter().take_while(|b| **b == b'#').count();
            if next(at + 1 + hashes) != Some(b'"') {
                return None;
            }
            let close = format!("\"{}", "#".repeat(hashes));
            let body = at + 2 + hashes;
            Some(
                text[body..]
                    .find(&close)
                    .map_or(text.len(), |n| body + n + close.len()),
            )
        }
        b'\'' => {
            let after = next(at + 1)?;
            if after == b'\\' {
                let close = text[at + 2..].find('\'')?;
                Some(at + 2 + close + 1)
            } else {
                let ch = text[at + 1..].chars().next()?;
                let end = at + 1 + ch.len_utf8();
                (next(end) == Some(b'\'')).then_some(end + 1)
            }
        }
        _ => None,
    }
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The offset of the `}` that closes the `{` at `open`, with the braces of
/// string and character literals and of comments left out of the count.
pub fn closing_brace(text: &str, open: usize) -> Option<usize> {
    debug_assert_eq!(text.as_bytes()[open], b'{');
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = open;
    while i < bytes.len() {
        if let Some(end) = past_literal(text, i) {
            i = end;
            continue;
        }
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The comma-separated items of `body` that sit at its own nesting level,
/// trimmed and with comments dropped, string and character literals kept whole.
pub fn top_level_items(body: &str) -> Vec<String> {
    let bytes = body.as_bytes();
    let mut items = Vec::new();
    let mut current = String::new();
    let (mut depth, mut i) = (0usize, 0usize);
    while i < bytes.len() {
        if let Some(end) = past_literal(body, i) {
            if !body[i..].starts_with('/') {
                current.push_str(&body[i..end]);
            }
            i = end;
            continue;
        }
        let ch = body[i..].chars().next().expect("inside the text");
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                items.push(std::mem::take(&mut current).trim().to_string());
                i += 1;
                continue;
            }
            _ => {}
        }
        current.push(ch);
        i += ch.len_utf8();
    }
    items.push(current.trim().to_string());
    items.retain(|item| !item.is_empty());
    items
}

/// The offset at which the expression that starts at `from` ends: the first
/// `;` at its own nesting level, or the bracket that closes the block around
/// it, or the end of `text`.
pub fn expression_end(text: &str, from: usize) -> usize {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = from;
    while i < bytes.len() {
        if let Some(end) = past_literal(text, i) {
            i = end;
            continue;
        }
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => return i,
            b')' | b']' | b'}' => depth -= 1,
            b';' if depth == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    text.len()
}
