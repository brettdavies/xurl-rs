/// Response formatting — JSON pretty-printing with syntax highlighting.
///
/// Mirrors the Go `utils.FormatAndPrintResponse` function, producing
/// colorized JSON output to a caller-supplied writer.
use std::io::{self, Write};

use colored::Colorize;

/// Formats a JSON value with syntax highlighting and writes it to `out`.
///
/// # Errors
///
/// Returns any I/O error from writing to `out`. The typical caller
/// (`OutputConfig::print_response`) treats this best-effort and ignores
/// the error so a closed pipe doesn't abort the program.
pub(super) fn format_response(out: &mut dyn Write, value: &serde_json::Value) -> io::Result<()> {
    let pretty = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
    colorize_json(out, &pretty)
}

/// Writes a JSON string to `out` with line-by-line syntax highlighting.
fn colorize_json(out: &mut dyn Write, json_str: &str) -> io::Result<()> {
    for line in json_str.lines() {
        let trimmed = line.trim();

        if matches!(trimmed, "{" | "}" | "[" | "]" | "," | "}," | "],") {
            writeln!(out, "{}", line.white().bold())?;
            continue;
        }

        if let Some(colon_pos) = key_colon(line) {
            let key = &line[..colon_pos];
            let value = line[colon_pos + 1..].trim();

            write!(out, "{}", key.cyan().bold())?;
            write!(out, ":")?;

            if value.ends_with('{') || value.ends_with('[') {
                let without_bracket = value.trim_end_matches(['{', '[']);
                if !without_bracket.is_empty() {
                    write!(out, "{without_bracket}")?;
                }
                let bracket = &value[without_bracket.len()..];
                writeln!(out, "{}", bracket.white().bold())?;
                continue;
            }

            if value.ends_with('}')
                || value.ends_with(']')
                || value.ends_with("},")
                || value.ends_with("],")
            {
                let last_bracket = value.rfind(['}', ']']).unwrap_or(value.len());

                if last_bracket > 0 {
                    let before = &value[..last_bracket];
                    let bracket_part = &value[last_bracket..];
                    write_colorized_value(out, before)?;
                    write!(out, "{}", bracket_part.white().bold())?;
                    writeln!(out)?;
                } else {
                    writeln!(out, "{}", value.white().bold())?;
                }
                continue;
            }

            write_colorized_value_ln(out, value)?;
        } else {
            write_colorized_value_ln(out, line)?;
        }
    }
    Ok(())
}

/// The index of the `:` after the quoted key that opens a `"key": value` line.
/// A key or a string element can hold a colon, so the key ends at its closing
/// quote, and a line that opens with no such key has none.
fn key_colon(line: &str) -> Option<usize> {
    let start = line.len() - line.trim_start().len();
    let mut chars = line[start..].char_indices();
    if chars.next()?.1 != '"' {
        return None;
    }
    let mut escaped = false;
    for (offset, ch) in chars {
        match ch {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => {
                let end = start + offset + 1;
                return line[end..].starts_with(':').then_some(end);
            }
            _ => {}
        }
    }
    None
}

/// Writes a value with color based on its JSON type, with newline.
fn write_colorized_value_ln(out: &mut dyn Write, value: &str) -> io::Result<()> {
    write_colorized_value(out, value)?;
    writeln!(out)
}

/// Writes a value with color based on its JSON type.
fn write_colorized_value(out: &mut dyn Write, value: &str) -> io::Result<()> {
    let trimmed = value.trim();

    if (trimmed.starts_with('"') && trimmed.ends_with('"'))
        || (trimmed.starts_with('"') && trimmed.ends_with("\","))
    {
        write!(out, "{}", value.green())
    } else if matches!(trimmed, "true" | "false" | "true," | "false,") {
        write!(out, "{}", value.magenta())
    } else if matches!(trimmed, "null" | "null,") {
        write!(out, "{}", value.red())
    } else if trimmed.starts_with('{') || trimmed.starts_with('[') {
        write!(out, "{}", value.white().bold())
    } else {
        write!(out, "{}", value.yellow())
    }
}
