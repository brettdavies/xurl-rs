//! What an invocation is asking for, decided without touching the world.
//!
//! Every function here is pure: it reads a parsed [`Cli`], an argv slice, or a
//! clap error, and returns a decision. The runner owns the writers, the exit
//! codes, and the rendering; this module owns the question of what the caller
//! meant. That split is what lets classification run ahead of the config and
//! the token store, so a mistyped command never waits on a file read.

use std::ffi::OsString;

use clap::ValueEnum;
use clap::error::{ContextKind, ContextValue, ErrorKind};

use crate::cli::output::OutputFormat;
use crate::cli::{Cli, ColorChoice, parse};

/// Jaro score a candidate must beat to be offered as the nearest command.
/// Above clap's 0.7: at 0.7 a short command word such as `calls` matches
/// unrelated words (`localhost` scores 0.785, `false` 0.733), while a one- or
/// two-character typo of a command scores 0.9 or more.
const SUGGESTION_THRESHOLD: f64 = 0.8;

/// The name every hint gives the binary, however it was invoked.
pub(crate) const ROOT_COMMAND: &str = "xr";

/// The help invocation of the command `args` names: `xr --help` for a raw
/// request, `xr media alt-text --help` for a subcommand.
pub(crate) fn invoked_help<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> String {
    let mut path = vec![ROOT_COMMAND.to_string()];
    if let Ok(matches) = parse::try_matches(args.iter().map(AsRef::as_ref), std::convert::identity)
    {
        let mut current = &matches;
        while let Some((name, sub)) = current.subcommand() {
            path.push(name.to_string());
            current = sub;
        }
    }
    format!("{} --help", path.join(" "))
}

/// What an invocation is asking for, once clap has parsed it.
pub(crate) enum Classified {
    /// Nothing to run: the root help answers it.
    Help,
    /// A word that names neither a command nor a raw target.
    UnknownCommand(String),
    /// A raw request, or a subcommand that dispatches normally.
    Raw,
}

/// Classifies a parsed invocation, reading no config and no store.
///
/// Running after the parse rather than over argv is what keeps this free of
/// the pre-parse pitfalls: clap has already consumed `help`, `--`, and every
/// value-taking flag, and global flags and aliases resolved with it.
pub(crate) fn classify(cli: &Cli) -> Classified {
    if cli.command.is_some() {
        return Classified::Raw;
    }
    // Their presence says the caller means a request, so the positional
    // stays a URL.
    let raw_only_flag = raw_only_flag_given(cli);

    let Some(word) = cli.url.as_deref() else {
        return if raw_only_flag {
            Classified::Raw
        } else {
            Classified::Help
        };
    };
    if word.starts_with("http://") || word.starts_with("https://") || word.starts_with('/') {
        return Classified::Raw;
    }
    if raw_only_flag {
        return Classified::Raw;
    }
    if is_command_word(word) {
        return Classified::UnknownCommand(word.to_string());
    }
    Classified::Raw
}

/// Whether the root carries a flag that only raw mode reads. clap parses
/// root flags only ahead of a command word, so beside a command, one of
/// these reached the root and no command reads it.
pub(crate) fn raw_only_flag_given(cli: &Cli) -> bool {
    cli.method.is_some()
        || !cli.headers.is_empty()
        || cli.data.is_some()
        || cli.auth_type.is_some()
        || cli.username.is_some()
        || cli.file.is_some()
        || cli.trace
        || cli.stream
}

/// The login `-u` names, on the command the invocation runs or on a raw
/// request; `None` when the invocation does not parse or names none.
pub(crate) fn requested_login<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> Option<String> {
    let matches =
        parse::try_matches(args.iter().map(AsRef::as_ref), std::convert::identity).ok()?;
    let mut current = &matches;
    while let Some((_, sub)) = current.subcommand() {
        current = sub;
    }
    current
        .try_get_one::<String>("username")
        .ok()
        .flatten()
        .filter(|login| !login.is_empty())
        .cloned()
}

/// The deepest parsed command of `args`, or `None` when they do not parse.
fn parsed_leaf<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> Option<(Vec<String>, clap::ArgMatches)> {
    let matches =
        parse::try_matches(args.iter().map(AsRef::as_ref), std::convert::identity).ok()?;
    let mut words = Vec::new();
    let mut current = &matches;
    while let Some((name, sub)) = current.subcommand() {
        words.push(name.to_string());
        current = sub;
    }
    Some((words, current.clone()))
}

/// The credential facts of the invocation `args` runs: the words of the
/// command it names (empty for a raw request), the scheme `--auth` named, and
/// whether `--of` named another account. `None` when `args` do not parse.
pub(crate) fn invoked_credential<S: AsRef<std::ffi::OsStr>>(
    args: &[S],
) -> Option<InvokedCredential> {
    let (words, leaf) = parsed_leaf(args)?;
    let named = |id: &str| {
        leaf.try_get_one::<String>(id)
            .ok()
            .flatten()
            .filter(|value| !value.is_empty())
            .cloned()
    };
    let request = words
        .is_empty()
        .then(|| named("url"))
        .flatten()
        .map(|url| RawRequest {
            method: named("method").unwrap_or_else(|| "GET".to_string()),
            path: request_path(&url).to_string(),
        });
    Some(InvokedCredential {
        command: words.join(" "),
        auth: named("auth_type"),
        of: named("of").is_some(),
        request,
    })
}

/// The path of `url`, an absolute path or an absolute http(s) URL, without
/// its host, query, or fragment.
fn request_path(url: &str) -> &str {
    let path = match url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    {
        Some(rest) => rest.find('/').map_or("", |at| &rest[at..]),
        None => url,
    };
    path.split(['?', '#']).next().unwrap_or(path)
}

/// What an invocation says about the credential its requests go out under.
pub(crate) struct InvokedCredential {
    /// The command's words, space-separated; empty for a raw request.
    pub(crate) command: String,
    /// The scheme `--auth` named.
    pub(crate) auth: Option<String>,
    /// Whether `--of` named another account.
    pub(crate) of: bool,
    /// The method and path of a raw request; `None` for a command, and for
    /// a raw invocation that names no URL.
    pub(crate) request: Option<RawRequest>,
}

/// The method and path a raw request names.
pub(crate) struct RawRequest {
    pub(crate) method: String,
    pub(crate) path: String,
}

/// Whether the whole token reads as a command name: a letter, then letters,
/// digits, or hyphens.
fn is_command_word(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The nearest root command to `word`, when one scores above the threshold.
pub(crate) fn nearest_command(word: &str) -> Option<String> {
    nearest(word, &root_candidates())
}

/// The nearest candidate to `word`, when one scores above the threshold.
///
/// Jaro rather than Jaro-Winkler, which clap avoids for subcommands because
/// the prefix weight over-favors a shared opening (clap-rs/clap#4660).
pub(crate) fn nearest(word: &str, candidates: &[String]) -> Option<String> {
    let word = word.to_lowercase();
    candidates
        .iter()
        .map(|candidate| (strsim::jaro(&word, candidate), candidate))
        .filter(|(score, _)| *score > SUGGESTION_THRESHOLD)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, candidate)| candidate.clone())
}

/// Every name a root subcommand answers to.
fn root_candidates() -> Vec<String> {
    let cmd = parse::root();
    let mut names: Vec<String> = cmd
        .get_subcommands()
        .flat_map(|sub| {
            std::iter::once(sub.get_name().to_string())
                .chain(sub.get_all_aliases().map(String::from))
        })
        .collect();
    // clap generates the `help` subcommand while building the command, so it
    // is absent from the declarations read above.
    names.push("help".to_string());
    names
}

/// The suggestion for a word clap itself rejected.
///
/// clap's own score comes first. Where clap left the word unscored and an
/// argv token `help` precedes it, the word is scored against the root
/// commands, which is the `xr help WORD` path.
pub(crate) fn suggestion_for_rejected(
    error: &clap::Error,
    args: &[OsString],
    word: &str,
) -> Option<String> {
    clap_suggestion(error).or_else(|| {
        help_command_precedes(args, word)
            .then(|| nearest_command(word))
            .flatten()
    })
}

/// Whether an argv token `help` comes before `word`: the `xr help ...` form,
/// where clap's `help` command rejected the word.
pub(crate) fn help_command_precedes(args: &[OsString], word: &str) -> bool {
    args.iter()
        .take_while(|a| a.to_string_lossy() != word)
        .any(|a| a.to_string_lossy() == "help")
}

/// The word clap stopped at when it found no place for it: an unrecognized
/// subcommand or an unexpected argument, either one a word rather than a flag
/// spelling.
pub(crate) fn rejected_word(error: &clap::Error) -> Option<String> {
    let kind = match error.kind() {
        ErrorKind::InvalidSubcommand => ContextKind::InvalidSubcommand,
        ErrorKind::UnknownArgument => ContextKind::InvalidArg,
        _ => return None,
    };
    context_string(error, kind).filter(|word| !word.starts_with('-'))
}

/// clap's own suggestion for an unrecognized subcommand, where it scored one.
///
/// clap lists the verbs it scored above 0.7 from least to most similar and
/// keeps no scores, so the list's first entry is the farthest. The nearest is
/// found by scoring the list again with the function clap scores by.
fn clap_suggestion(error: &clap::Error) -> Option<String> {
    let candidates = match error.get(ContextKind::SuggestedSubcommand)? {
        ContextValue::String(value) => std::slice::from_ref(value),
        ContextValue::Strings(values) => values.as_slice(),
        _ => return None,
    };
    let word = context_string(error, ContextKind::InvalidSubcommand)?;
    highest_scoring(&word, candidates)
}

/// Most single-letter edits (a letter changed, left out, added, or swapped
/// with its neighbor) between a mistyped word and the verb it is named for
/// when clap's score is all there is to go on.
const MAX_SLIPS: usize = 2;

/// Whether a candidate that scored `score` against `word` is worth naming.
///
/// clap offers every verb above 0.7, where root words need
/// [`SUGGESTION_THRESHOLD`], and between the two Jaro cannot tell a typo from
/// a resemblance: `bdd` scores 0.778 of `add`, and so does `edit` of
/// `redirect-uri`. In that band a verb is named only for [`MAX_SLIPS`] edits
/// or for an abbreviation, so `clear`, which wipes stored tokens, is no
/// longer named for `bearer`, nor `redirect-uri` for `edit`.
fn worth_naming(word: &str, candidate: &str, score: f64) -> bool {
    score > SUGGESTION_THRESHOLD
        || strsim::osa_distance(word, candidate) <= MAX_SLIPS
        || abbreviates(word, candidate)
}

/// Whether `word` is `candidate` with letters left out after its first, the
/// shorthand `rm` is for `remove`.
fn abbreviates(word: &str, candidate: &str) -> bool {
    let mut remaining = candidate.chars();
    word.chars().next() == candidate.chars().next()
        && word.chars().all(|letter| remaining.any(|c| c == letter))
}

/// The candidate with the highest Jaro score against `word`, among those
/// [`worth_naming`]. Of candidates that score exactly alike, the first one in
/// `candidates` is named: a tie carries no sign of which the caller meant, and
/// clap lists tied verbs in declaration order, so `get` is never traded for
/// the write verb `set`.
fn highest_scoring(word: &str, candidates: &[String]) -> Option<String> {
    let mut best: Option<(f64, &String)> = None;
    for candidate in candidates {
        let score = strsim::jaro(word, candidate);
        if !worth_naming(word, candidate, score) {
            continue;
        }
        if best.is_none_or(|(top, _)| score > top) {
            best = Some((score, candidate));
        }
    }
    best.map(|(_, candidate)| candidate.clone())
}

/// The command a clap failure belongs to, read from the usage line clap
/// attached: its words up to the first placeholder or flag, so `Usage: xr
/// auth [OPTIONS] <COMMAND>` gives `xr auth`. clap names the binary as it was
/// invoked (`xurl-rs` under the Homebrew alias, `xr.exe` on Windows), so the
/// first word gives way to [`ROOT_COMMAND`]. `None` when clap attached no
/// usage, as it does for an invalid value.
pub(crate) fn usage_command(error: &clap::Error) -> Option<String> {
    let usage = error.get(ContextKind::Usage)?.to_string();
    let mut words = usage
        .trim_start()
        .strip_prefix("Usage:")?
        .split_whitespace()
        .take_while(|word| !word.starts_with(['[', '<', '-']));
    words.next()?;
    Some(
        std::iter::once(ROOT_COMMAND)
            .chain(words)
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// One string of clap error context.
pub(crate) fn context_string(error: &clap::Error, kind: ContextKind) -> Option<String> {
    match error.get(kind)? {
        ContextValue::String(value) => Some(value.clone()),
        _ => None,
    }
}

/// The color choice the caller named before clap parsed anything.
///
/// Read from the unparsed argv, because on the clap error path no `Cli`
/// exists, and clap stops at the token it rejected, so a `--color` after that
/// token reaches no parse. The last valid choice named wins.
pub(crate) fn color_intent(args: &[OsString]) -> Option<ColorChoice> {
    let mut found = None;
    let mut iter = args.iter().peekable();
    while let Some(a) = iter.next() {
        let s = a.to_string_lossy();
        let value = if s == "--color" {
            iter.peek().map(|next| next.to_string_lossy())
        } else {
            s.strip_prefix("--color=")
                .map(|rest| rest.to_string().into())
        };
        if let Some(choice) = value.and_then(|v| ColorChoice::from_str(&v, false).ok()) {
            found = Some(choice);
        }
    }
    found
}

/// Whether the caller named `--raw` before clap parsed anything.
///
/// Read from the unparsed argv for the reason [`color_intent`] is. A bare
/// `--raw` means true; `--raw=<value>` reads the value the way clap's
/// `FalseyValueParser` does, so an empty value or a false literal means false
/// and anything else means true. The last one named wins.
pub(crate) fn raw_intent(args: &[OsString]) -> Option<bool> {
    let mut found = None;
    for a in args {
        let s = a.to_string_lossy();
        if s == "--raw" {
            found = Some(true);
        } else if let Some(value) = s.strip_prefix("--raw=") {
            let value = value.to_lowercase();
            found = Some(!(value.is_empty() || FALSE_LITERALS.contains(&value.as_str())));
        }
    }
    found
}

/// The spellings clap's `FalseyValueParser` reads as false, compared after
/// lowercasing.
const FALSE_LITERALS: [&str; 6] = ["n", "no", "f", "false", "off", "0"];

/// The format a usage error takes for the spelling the caller gave
/// `--output` or `XURL_OUTPUT`.
///
/// A spelling that names a structured format renders in it. One that names
/// none (`toml`, `xml`) still asked for structure, so it renders as JSON, the
/// format every structured caller reads. `text` in any case, and no value at
/// all, asked for none and return `None`.
pub(crate) fn rendering_format(value: &str) -> Option<OutputFormat> {
    structured_format(value).or_else(|| {
        (!value.is_empty() && !value.eq_ignore_ascii_case("text")).then_some(OutputFormat::Json)
    })
}

/// The structured format a spelling names, if any.
///
/// The spellings are the value enum's, `yml` included, so a usage error is
/// rendered in the format the caller named however they spelled it.
fn structured_format(value: &str) -> Option<OutputFormat> {
    match value.to_ascii_lowercase().as_str() {
        "json" => Some(OutputFormat::Json),
        "jsonl" => Some(OutputFormat::Jsonl),
        "ndjson" => Some(OutputFormat::Ndjson),
        "yaml" | "yml" => Some(OutputFormat::Yaml),
        "csv" => Some(OutputFormat::Csv),
        "tsv" => Some(OutputFormat::Tsv),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use clap::error::{ContextKind, ContextValue, ErrorKind};

    use super::{
        SUGGESTION_THRESHOLD, abbreviates, clap_suggestion, rendering_format, worth_naming,
    };
    use crate::cli::output::OutputFormat;

    fn invalid_subcommand(word: &str, suggested: ContextValue) -> clap::Error {
        let mut error = clap::Error::new(ErrorKind::InvalidSubcommand);
        error.insert(
            ContextKind::InvalidSubcommand,
            ContextValue::String(word.to_string()),
        );
        error.insert(ContextKind::SuggestedSubcommand, suggested);
        error
    }

    #[test]
    fn a_single_suggestion_clap_scored_is_named_when_it_is_close_enough() {
        let single = invalid_subcommand("remov", ContextValue::String("remove".to_string()));
        assert_eq!(clap_suggestion(&single).as_deref(), Some("remove"));

        let several = invalid_subcommand(
            "remov",
            ContextValue::Strings(vec!["remove".to_string(), "rename".to_string()]),
        );
        assert_eq!(clap_suggestion(&several).as_deref(), Some("remove"));

        let none = invalid_subcommand("remov", ContextValue::None);
        assert_eq!(clap_suggestion(&none), None);
    }

    #[test]
    fn an_abbreviation_is_the_verbs_letters_in_order_from_its_first() {
        assert!(abbreviates("rm", "remove"));
        assert!(abbreviates("remove", "remove"));
        assert!(!abbreviates("rz", "remove"));
        assert!(!abbreviates("mr", "remove"));
        assert!(!abbreviates("emove", "remove"));
    }

    #[test]
    fn a_score_in_clap_band_names_a_verb_only_above_the_threshold_or_for_a_slip() {
        let unrelated = ("qqqqqqq", "remove");
        assert!(worth_naming(
            unrelated.0,
            unrelated.1,
            SUGGESTION_THRESHOLD + 0.01
        ));
        assert!(!worth_naming(
            unrelated.0,
            unrelated.1,
            SUGGESTION_THRESHOLD
        ));
        assert!(!worth_naming(
            unrelated.0,
            unrelated.1,
            SUGGESTION_THRESHOLD - 0.01
        ));
        assert!(worth_naming("remvoe", "remove", 0.0));
        assert!(worth_naming("rm", "remove", 0.0));
    }

    #[test]
    fn every_structured_spelling_names_its_own_format() {
        for (spelling, format) in [
            ("json", OutputFormat::Json),
            ("jsonl", OutputFormat::Jsonl),
            ("ndjson", OutputFormat::Ndjson),
            ("yaml", OutputFormat::Yaml),
            ("yml", OutputFormat::Yaml),
            ("csv", OutputFormat::Csv),
            ("tsv", OutputFormat::Tsv),
        ] {
            assert_eq!(
                rendering_format(spelling),
                Some(format.clone()),
                "{spelling}"
            );
            assert_eq!(
                rendering_format(&spelling.to_uppercase()),
                Some(format),
                "{spelling} in capitals"
            );
        }
        assert_eq!(rendering_format("toml"), Some(OutputFormat::Json));
        assert_eq!(rendering_format("text"), None);
        assert_eq!(rendering_format("TEXT"), None);
        assert_eq!(rendering_format(""), None);
    }
}
