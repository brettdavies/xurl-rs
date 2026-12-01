//! The rendering of a refused argv: usage errors, unknown commands, misplaced flags, schema names.

use std::ffi::OsString;
use std::io::Write;
use std::path::Path;

use clap::error::{ContextKind, ContextValue, ErrorKind};

use crate::cli::classify::{
    Classified, ROOT_COMMAND, classify, context_string, help_command_precedes, invoked_help,
    nearest_command, rejected_word, suggestion_for_rejected,
};
use crate::cli::envelope::{ErrorBody, Reason};
use crate::cli::hints::NextStep;
use crate::cli::output::{OutputConfig, OutputFormat};
use crate::cli::reparse::{
    color_choice, equals_form_hint, failing_command, lenient_cli, output_intent,
    parse_past_stray_words, parse_without_display_flags, raw_choice, resolved_command,
};
use crate::cli::settings::{self, Variables};
use crate::cli::{Cli, retired_verbs};
use xdk::error::{EXIT_GENERAL_ERROR, EXIT_SUCCESS, EXIT_USAGE_ERROR};

/// How clap closes a failure, naming no command.
const CLAP_HELP_FOOTER: &str = "For more information, try '--help'.";

/// Whether a clap error is a help or version display rather than a failure.
fn is_display(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    )
}

/// Renders a clap parse failure.
///
/// Help and version go to stdout at exit 0, except a help or version flag on a
/// word that names no command, which renders as the invocation does without
/// the flag: as that word does, or, when the invocation is a usage error of its
/// own (a repeated or unknown flag), as that error. A word clap rejected after
/// a root positional that names no command renders as that positional does
/// alone, so `xr suth status` reports `suth`; after a raw target, or beside a
/// raw-only flag, it is an unexpected argument. Any other unrecognized subcommand
/// takes the unknown-command rendering, carrying clap's own suggestion where
/// clap scored one. A flag spelling where clap wanted a command is an
/// unexpected argument instead, except `-h` or `--help` given to the `help`
/// command, which prints that command's page. Every other kind carries clap's
/// words in `xr`'s dialect, as the `Error:` line or the `invalid-args`
/// envelope.
pub(super) fn render_parse_error(
    error: &clap::Error,
    args: &[OsString],
    overrides: &xdk::config::EnvOverrides,
    variables: Variables<'_>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let rendered = error.to_string();
    let unknown_word = |cli: &Cli| match classify(cli) {
        Classified::UnknownCommand(word) => Some(word),
        Classified::Help | Classified::Raw => None,
    };
    let display = is_display(error.kind());
    let hidden_word = if display {
        match parse_without_display_flags(args) {
            Ok(cli) => unknown_word(&cli),
            Err(without_flag) => {
                if !is_display(without_flag.kind())
                    && lenient_cli(args)
                        .and_then(|cli| unknown_word(&cli))
                        .is_some()
                {
                    return render_parse_error(
                        &without_flag,
                        args,
                        overrides,
                        variables,
                        stdout,
                        stderr,
                    );
                }
                None
            }
        }
    } else {
        None
    };
    if hidden_word.is_none() && display {
        let _ = write!(stdout, "{rendered}");
        return EXIT_SUCCESS;
    }

    let out = provisional_output(args, overrides, variables);

    let rejected = rejected_word(error);
    let past_stray_words = rejected.as_ref().and_then(|_| parse_past_stray_words(args));
    let root_word = hidden_word.or_else(|| unknown_word(past_stray_words.as_ref()?));
    if let Some(word) = root_word {
        let suggestion = nearest_command(&word);
        return render_unknown_command(
            &word,
            Suggestion::nearest(suggestion.as_deref()),
            ROOT_COMMAND,
            &out,
            stderr,
        );
    }
    // clap scores a stray word against the commands even after a raw target,
    // where the caller meant a request and named no command.
    if past_stray_words.is_some()
        && error.kind() == ErrorKind::InvalidSubcommand
        && let Some(word) = &rejected
    {
        return render_invalid_args(&unexpected_argument(word, args), args, &out, stderr);
    }

    if error.kind() == ErrorKind::InvalidSubcommand
        && let Some(word) = context_string(error, ContextKind::InvalidSubcommand)
    {
        if !word.starts_with('-') {
            let command = failing_command(error, args);
            let nearest = suggestion_for_rejected(error, args, &word);
            let suggestion = Suggestion::for_word(&command, &word, nearest.as_deref());
            return render_unknown_command(&word, suggestion, &command, &out, stderr);
        }
        if matches!(word.as_str(), "-h" | "--help") && help_command_precedes(args, &word) {
            let _ = write!(stdout, "{}", help_command_page(args));
            return EXIT_SUCCESS;
        }
        let unexpected = crate::cli::parse::root().error(
            ErrorKind::UnknownArgument,
            format!("unexpected argument '{word}' found"),
        );
        return render_invalid_args(&unexpected, args, &out, stderr);
    }

    render_invalid_args(error, args, &out, stderr)
}

/// The config an error is rendered under before the run has one: the format
/// the caller named in argv or a variable, and the color and raw choices
/// argv and its variables make.
///
/// Quiet and verbose are unparsed here, and neither changes an error
/// envelope, so the provisional config leaves both off.
fn provisional_output(
    args: &[OsString],
    overrides: &xdk::config::EnvOverrides,
    variables: Variables<'_>,
) -> OutputConfig {
    OutputConfig::new_with_no_color(
        output_intent(args, variables).unwrap_or(OutputFormat::Text),
        false,
        false,
        color_choice(args),
        raw_choice(args),
        overrides.no_color,
    )
}

/// A refusal of the output format or the page token as the `Error:` line or
/// the `invalid-args` envelope, in the format the caller named.
pub(super) fn render_refused(
    refused: &settings::Refused,
    args: &[OsString],
    overrides: &xdk::config::EnvOverrides,
    variables: Variables<'_>,
    stderr: &mut dyn Write,
) -> i32 {
    let out = provisional_output(args, overrides, variables);
    let command = invoked_help(args);
    let command = command.strip_suffix(" --help").unwrap_or(&command);
    if refused.from_variable {
        out.print_invalid_args_from_variable(stderr, &refused.body, "\n\n", command);
    } else {
        out.print_invalid_args(stderr, &refused.body, "\n\n", command);
    }
    EXIT_USAGE_ERROR
}

/// A clap failure in `xr`'s dialect, as the `Error:` line or the
/// `invalid-args` envelope.
///
/// The renderer supplies `Error:` in place of clap's `error: ` prefix, and a
/// pointer at the command the failure belongs to replaces clap's closing
/// line, which names none.
fn render_invalid_args(
    error: &clap::Error,
    args: &[OsString],
    out: &OutputConfig,
    stderr: &mut dyn Write,
) -> i32 {
    let rendered = error.to_string();
    let body = rendered
        .strip_prefix("error: ")
        .unwrap_or(&rendered)
        .trim_end();
    let body = body
        .strip_suffix(CLAP_HELP_FOOTER)
        .unwrap_or(body)
        .trim_end();
    let from_variable = crate::cli::conflict_source::refusal_for(error, args);
    let command = if from_variable.is_some() {
        resolved_command(args)
    } else {
        failing_command(error, args)
    };
    // clap puts its own tips between the error line and the usage line.
    let body = if let Some(refusal) = &from_variable {
        refusal.replacing(body)
    } else {
        match equals_form_hint(error, args, &command) {
            Some(hint) => match body.split_once("\n\nUsage:") {
                Some((failure, usage)) => {
                    format!("{failure}\n\n  tip: {hint}\n\nUsage:{usage}")
                }
                None => format!("{body}\n\n  tip: {hint}"),
            },
            None => body.to_string(),
        }
    };
    if from_variable.is_some() {
        out.print_invalid_args_from_variable(stderr, &body, "\n\n", &command);
    } else {
        out.print_invalid_args(stderr, &body, "\n\n", &command);
    }
    EXIT_USAGE_ERROR
}

/// clap's rejection of `word` as a stray argument at the root, built as clap
/// builds it for a word it scores against no command, usage line included.
fn unexpected_argument(word: &str, args: &[OsString]) -> clap::Error {
    let mut cmd = crate::cli::parse::root();
    if let Some(bin) = args.first().and_then(|arg| Path::new(arg).file_name()) {
        cmd = cmd.bin_name(bin.to_string_lossy().into_owned());
    }
    let usage = cmd.render_usage();
    let mut error = clap::Error::new(ErrorKind::UnknownArgument).with_cmd(&cmd);
    error.insert(
        ContextKind::InvalidArg,
        ContextValue::String(word.to_string()),
    );
    error.insert(ContextKind::Usage, ContextValue::StyledStr(usage));
    error
}

/// The `help` command's own page. clap renders it through `xr help help`, so
/// the page matches that invocation byte for byte.
fn help_command_page(args: &[OsString]) -> String {
    let bin = args
        .first()
        .cloned()
        .unwrap_or_else(|| OsString::from(ROOT_COMMAND));
    crate::cli::parse::try_cli([bin, "help".into(), "help".into()])
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default()
}

/// Renders raw-only flags given ahead of a command word: `invalid-args`,
/// with the invocation that moves them after the word as its step when one
/// exists, and the command's help otherwise. The message and the step name
/// the same invocation.
pub(super) fn render_misplaced_flags(
    misplaced: &crate::cli::misplaced_flags::Misplaced,
    args: &[OsString],
    out: &OutputConfig,
    stderr: &mut dyn Write,
) -> i32 {
    let quoted: Vec<String> = misplaced
        .flags
        .iter()
        .map(|flag| format!("'{flag}'"))
        .collect();
    let (named, verb, pronoun) = match quoted.as_slice() {
        [one] => (one.clone(), "comes", "it"),
        [first, second] => (format!("{first} and {second}"), "come", "them"),
        [rest @ .., last] => (format!("{}, and {last}", rest.join(", ")), "come", "them"),
        [] => (String::new(), "comes", "it"),
    };
    let problem = format!(
        "{named} {verb} before the command word, where only a raw request reads {pronoun}."
    );
    let (message, next_step) = match &misplaced.moved {
        Some(moved) => {
            let step = out.carry(NextStep::fix_input_with(moved.clone()));
            let run = step.command.as_deref().unwrap_or(moved);
            (format!("{problem} Run: {run}"), step)
        }
        None => {
            let help = invoked_help(args);
            (
                format!("{problem} Try '{help}'."),
                out.carry(NextStep::show_help(help)),
            )
        }
    };
    out.emit_error_envelope(
        stderr,
        ErrorBody {
            reason: Reason::InvalidArgs,
            exit_code: EXIT_USAGE_ERROR,
            message: Some(message),
            next_step: Some(next_step),
            ..ErrorBody::default()
        },
    );
    EXIT_USAGE_ERROR
}

/// Renders what `xr schema` refused. A word that names no command takes
/// the refusal `xr help` gives it; an old name or a scope word is
/// `invalid-args` with the invocation that works as its step, when one
/// exists; a fault in the registry names the issue tracker; anything else is
/// the value refusal every command gives.
pub(super) fn render_schema_refusal(
    refusal: crate::cli::commands::schema::Refusal,
    args: &[OsString],
    out: &OutputConfig,
    stderr: &mut dyn Write,
) -> i32 {
    use crate::cli::commands::schema::{Refusal, invocation};
    let (given, problem, run) = match refusal {
        Refusal::UnknownCommand {
            word,
            suggestion,
            under,
        } => {
            return render_unknown_command(
                &word,
                Suggestion::for_word(&under, &word, suggestion.as_deref()),
                &under,
                out,
                stderr,
            );
        }
        Refusal::Invalid(error) => {
            let hint = match error {
                xdk::error::Error::Internal(_) => crate::cli::hints::general_hint(&error, ""),
                _ => None,
            }
            .unwrap_or_else(|| crate::cli::hints::show_help_hint(&invoked_help(args)));
            out.print_refusal(stderr, &error, None, &hint);
            return EXIT_GENERAL_ERROR;
        }
        Refusal::PathMiss {
            path,
            segment,
            known,
            template,
        } => {
            let has = if known.is_empty() {
                "it has no properties".to_string()
            } else {
                format!("it has {}", known.join(", "))
            };
            let step = out.carry(NextStep::fix_input_template(template));
            let template = step.template.clone().unwrap_or_default();
            out.emit_error_envelope(
                stderr,
                ErrorBody {
                    reason: Reason::InvalidArgs,
                    exit_code: EXIT_USAGE_ERROR,
                    message: Some(format!(
                        "no property '{segment}' in '{path}'; {has}. Fill in <property> and run: {template}"
                    )),
                    path: Some(path),
                    known_properties: Some(known),
                    next_step: Some(step),
                    ..ErrorBody::default()
                },
            );
            return EXIT_USAGE_ERROR;
        }
        Refusal::OldName { given, command } => {
            let problem = format!(
                "'{given}' is a name `xr schema` no longer takes; it takes the command's words."
            );
            (given, problem, Some(invocation(command)))
        }
        Refusal::ScopeWord(word) => {
            let flag = format!("--{word}");
            let alone = crate::cli::parse::try_cli(["xr", "schema", flag.as_str()]).is_ok();
            let problem = format!(
                "'{word}' names a scope of `xr schema`, not a command; it is the flag {flag}."
            );
            (word, problem, alone.then(|| format!("xr schema {flag}")))
        }
    };
    let (message, next_step) = match run {
        Some(run) => {
            let step = out.carry(NextStep::fix_input_with(run));
            let run = step.command.clone().unwrap_or_default();
            (format!("{problem} Run: {run}"), step)
        }
        None => (
            format!("{problem} Try 'xr schema --help'."),
            out.carry(NextStep::show_help("xr schema --help".to_string())),
        ),
    };
    out.emit_error_envelope(
        stderr,
        ErrorBody {
            reason: Reason::InvalidArgs,
            exit_code: EXIT_USAGE_ERROR,
            message: Some(message),
            command: Some(given),
            next_step: Some(next_step),
            ..ErrorBody::default()
        },
    );
    EXIT_USAGE_ERROR
}

/// The command an unknown word's pointer names, and why it names it.
#[derive(Clone, Copy)]
pub(super) enum Suggestion<'a> {
    /// Nothing scored close enough to name.
    Nothing,
    /// The nearest real command by spelling: a guess at a typo.
    Nearest(&'a str),
    /// The command that replaced a word its family retired.
    Replacement(&'a str),
}

impl<'a> Suggestion<'a> {
    pub(super) fn nearest(name: Option<&'a str>) -> Self {
        name.map_or(Self::Nothing, Self::Nearest)
    }

    /// The word that replaced `word` when `command`'s family retired it, and
    /// the nearest name by spelling otherwise.
    fn for_word(command: &str, word: &str, nearest: Option<&'a str>) -> Self {
        match retired_verbs::replacement(command, word) {
            Some(replacement) => Self::Replacement(replacement),
            None => Self::nearest(nearest),
        }
    }

    fn name(self) -> Option<&'a str> {
        match self {
            Self::Nothing => None,
            Self::Nearest(name) | Self::Replacement(name) => Some(name),
        }
    }
}

/// The one rendering both detection paths use.
///
/// Text mode gets the sentence, pointing at the help of the suggested command
/// under `command`, the one the word was typed under, or at the help of
/// `command` itself when nothing scored close enough. Every structured mode
/// gets the envelope with the offending word in `command`, the suggested name
/// in `suggestion`, absent when there is none, and a `next_step` that runs the
/// same help page. A replacement reads as one, not as a guess at a typo.
///
/// The pointer names a help page rather than the corrected invocation: the
/// suggestion can be a guess, and the corrected invocation of a write command
/// would act on it.
pub(super) fn render_unknown_command(
    word: &str,
    suggestion: Suggestion<'_>,
    command: &str,
    out: &OutputConfig,
    stderr: &mut dyn Write,
) -> i32 {
    let target = match suggestion.name() {
        Some(name) => format!("{command} {name}"),
        None => command.to_string(),
    };
    let message = match suggestion {
        Suggestion::Nothing => format!("unknown command '{word}'. Try '{target} --help'."),
        Suggestion::Nearest(name) => {
            format!("unknown command '{word}'. Did you mean '{name}'? Try '{target} --help'.")
        }
        Suggestion::Replacement(name) => {
            format!("unknown command '{word}': '{name}' replaced it. Try '{target} --help'.")
        }
    };
    out.emit_error_envelope(
        stderr,
        ErrorBody {
            reason: Reason::UnknownCommand,
            exit_code: EXIT_USAGE_ERROR,
            message: Some(message),
            command: Some(word.to_string()),
            suggestion: suggestion.name().map(str::to_string),
            next_step: Some(out.carry(NextStep::show_help(format!("{target} --help")))),
            ..ErrorBody::default()
        },
    );
    EXIT_USAGE_ERROR
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::ColorChoice;

    /// A command the registry resolves but holds no schema for is a fault in
    /// xr, so its refusal points at the issue tracker rather than at a help
    /// page the caller can do nothing with.
    #[test]
    fn a_broken_schema_registry_reports_an_internal_fault() {
        let out = OutputConfig::new(OutputFormat::Json, false, false, ColorChoice::Never);
        let mut stderr = Vec::new();
        let code = render_schema_refusal(
            crate::cli::commands::schema::Refusal::Invalid(xdk::error::Error::Internal(
                "no schema registered for 'post'".into(),
            )),
            &["xr", "schema", "post"].map(OsString::from),
            &out,
            &mut stderr,
        );
        let envelope: serde_json::Value =
            serde_json::from_slice(&stderr).expect("a JSON error envelope");
        assert_eq!(code, EXIT_GENERAL_ERROR);
        assert_eq!(envelope["reason"], "internal");
        assert_eq!(envelope["next_step"]["action"], "report-issue");
    }
}
