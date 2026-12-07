//! The unknown-command contract: a mistyped command names the nearest real
//! one and exits as a usage error, in the same wording and the same envelope
//! whether clap or the classifier caught it and whether or not a help or
//! version flag follows it, before any config or store is read; a bare `xr`
//! prints help.
//!
//! Parallel-safe by construction, like `tests/all/cli_tests.rs`: every case runs
//! the library entrypoint against its own `TempDir`-rooted store and supplies
//! its environment as `EnvOverrides`, so nothing here reads or writes the
//! process environment.

use crate::common;

use clap::Parser;
use tempfile::TempDir;
use xdk::config::EnvOverrides;
use xurl::cli;
use xurl::cli::Cli;

// ═══════════════════════════════════════════════════════════════════════════
// Helpers
// ═══════════════════════════════════════════════════════════════════════════

/// Runs the entrypoint with a fresh tempdir-rooted store and no environment.
async fn run_isolated(args: &[&str]) -> (i32, String, String) {
    run_with_overrides(args, &common::offline()).await
}

/// Runs the entrypoint with `XURL_OUTPUT` supplied as data.
async fn run_with_output_env(args: &[&str], output: &str) -> (i32, String, String) {
    run_with_overrides(
        args,
        &EnvOverrides {
            output: Some(output.to_string()),
            ..common::offline()
        },
    )
    .await
}

async fn run_with_overrides(args: &[&str], overrides: &EnvOverrides) -> (i32, String, String) {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let code =
        cli::runner::run_with_overrides(args, &mut stdout, &mut stderr, &store, overrides).await;
    (
        code,
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

/// The text line without the color wrap.
///
/// `OutputConfig` resolves `--color auto` against the process stderr, which
/// is a terminal when the suite runs under `--nocapture`, so a text-mode
/// assertion compares the stripped line.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        for c in chars.by_ref() {
            if c == 'm' {
                break;
            }
        }
    }
    out
}

/// The envelope `stderr` carries, whichever structured format rendered it.
fn envelope(stderr: &str, format: &str) -> serde_json::Value {
    if format == "yaml" {
        return serde_saphyr::from_str(stderr).expect("stderr is a YAML envelope");
    }
    serde_json::from_str(stderr.trim()).expect("stderr is a JSON envelope")
}

/// Asserts the unknown-command rendering of a root-level word for `format`.
fn assert_unknown_command(stderr: &str, format: &str, word: &str, suggestion: Option<&str>) {
    assert_unknown_command_under(stderr, format, word, suggestion, "xr");
}

/// Asserts the unknown-command rendering of a word typed under `parent`.
///
/// Structured formats carry a `next_step` an agent can run as given: the help
/// of the nearest command, or of `parent` when nothing scored.
fn assert_unknown_command_under(
    stderr: &str,
    format: &str,
    word: &str,
    suggestion: Option<&str>,
    parent: &str,
) {
    if format == "text" {
        assert_eq!(
            plain(stderr).trim_end(),
            text_line(word, suggestion, parent)
        );
        return;
    }
    assert!(
        !plain(stderr).starts_with("Error:"),
        "{format} must render the envelope alone; got: {stderr}"
    );
    let v = envelope(stderr, format);
    assert_eq!(v["status"], "error", "{format}: {stderr}");
    assert_eq!(v["reason"], "unknown-command", "{format}: {stderr}");
    assert_eq!(v["exit_code"], 2, "{format}: {stderr}");
    assert_eq!(v["command"], word, "{format}: {stderr}");
    match suggestion {
        Some(expected) => assert_eq!(v["suggestion"], expected, "{format}: {stderr}"),
        None => assert!(
            v.get("suggestion").is_none(),
            "{format} carries no suggestion; got: {stderr}"
        ),
    }
    let step = &v["next_step"];
    assert_eq!(step["action"], "show-help", "{format}: {stderr}");
    let expected = match suggestion {
        Some(nearest) => format!("{parent} {nearest} --help"),
        None => format!("{parent} --help"),
    };
    assert_eq!(step["command"], expected.as_str(), "{format}: {stderr}");
    assert!(
        step.get("template").is_none(),
        "{format} runs as given; got: {stderr}"
    );
}

/// The text line for a word typed under `parent`, which names the nearest
/// command's help, or `parent`'s when nothing scored.
fn text_line(word: &str, suggestion: Option<&str>, parent: &str) -> String {
    match suggestion {
        Some(s) => format!(
            "Error: unknown command '{word}'. Did you mean '{s}'? Try '{parent} {s} --help'."
        ),
        None => format!("Error: unknown command '{word}'. Try '{parent} --help'."),
    }
}

/// Runs a mistyped word under `family` in JSON and in text, and asserts both
/// renderings name `nearest`.
async fn assert_family_suggestion(family: &[&str], parent: &str, word: &str, nearest: &str) {
    for format in ["json", "text"] {
        let mut args = vec!["xr", "--output", format];
        args.extend_from_slice(family);
        let (code, _stdout, stderr) = run_isolated(&args).await;
        assert_eq!(code, 2, "{format}; stderr: {stderr}");
        assert_unknown_command_under(&stderr, format, word, Some(nearest), parent);
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// The classifier path: a bare word that is not a command
// ═══════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn mistyped_command_names_the_nearest_one() {
    let (code, stdout, stderr) = run_isolated(&["xr", "whoam"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout stays empty: {stdout}");
    assert_eq!(
        plain(&stderr).trim_end(),
        "Error: unknown command 'whoam'. Did you mean 'whoami'? Try 'xr whoami --help'."
    );
}

#[tokio::test]
async fn mistyped_command_envelope_carries_command_and_suggestion() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--output", "json", "whoam"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command(&stderr, "json", "whoam", Some("whoami"));
}

#[tokio::test]
async fn the_output_flag_is_read_after_the_word_too() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "whoam", "--output", "json"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command(&stderr, "json", "whoam", Some("whoami"));
}

#[tokio::test]
async fn a_mistyped_command_is_matched_case_insensitively_and_echoed_verbatim() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--output", "json", "Whoam"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command(&stderr, "json", "Whoam", Some("whoami"));
}

#[tokio::test]
async fn a_word_near_nothing_gets_no_suggestion() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--output", "json", "zzzzzz"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command(&stderr, "json", "zzzzzz", None);

    let (code, _stdout, stderr) = run_isolated(&["xr", "zzzzzz"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_eq!(
        plain(&stderr).trim_end(),
        "Error: unknown command 'zzzzzz'. Try 'xr --help'."
    );
}

#[tokio::test]
async fn a_hostname_without_a_dot_is_an_unknown_command() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--output", "json", "localhost"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command(&stderr, "json", "localhost", None);
}

#[tokio::test]
async fn a_swallowed_flag_value_is_reported_as_the_word_it_is() {
    // `--quiet false` no longer consumes `false`, so it falls through to the
    // positional and is classified there.
    let (code, _stdout, stderr) =
        run_isolated(&["xr", "--output", "json", "--quiet", "false"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command(&stderr, "json", "false", None);
}

#[tokio::test]
async fn classification_precedes_the_store_load() {
    let tmp = TempDir::new().expect("tempdir");
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    // The store path is a directory: any read of it fails loudly.
    let code = cli::runner::run_with_overrides(
        ["xr", "whoam"],
        &mut stdout,
        &mut stderr,
        tmp.path(),
        &common::offline(),
    )
    .await;
    let rendered = String::from_utf8_lossy(&stderr);
    assert_eq!(code, 2, "stderr: {rendered}");
    assert_eq!(
        plain(&rendered).trim_end(),
        "Error: unknown command 'whoam'. Did you mean 'whoami'? Try 'xr whoami --help'.",
        "nothing from the store loader precedes the line"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// The clap path: a word clap itself rejected
// ═══════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn help_for_a_mistyped_command_scores_it_against_the_root() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "help", "whoam"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_eq!(
        plain(&stderr).trim_end(),
        "Error: unknown command 'whoam'. Did you mean 'whoami'? Try 'xr whoami --help'."
    );
}

#[tokio::test]
async fn the_output_flag_is_read_before_the_word_on_the_clap_path() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--output", "json", "help", "whoam"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command(&stderr, "json", "whoam", Some("whoami"));
}

#[tokio::test]
async fn a_mistyped_verb_takes_claps_own_suggestion() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--output", "json", "auth", "statsu"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command_under(&stderr, "json", "statsu", Some("status"), "xr auth");
}

#[tokio::test]
async fn a_verb_near_nothing_gets_no_suggestion() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--output", "json", "auth", "whoam"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command_under(&stderr, "json", "whoam", None, "xr auth");
}

#[tokio::test]
async fn a_mistyped_nested_verb_steps_to_its_own_family() {
    let (code, _stdout, stderr) =
        run_isolated(&["xr", "--output", "json", "auth", "apps", "ad"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command_under(&stderr, "json", "ad", Some("add"), "xr auth apps");
}

/// When clap scores several verbs of a family against a mistyped one, the
/// suggestion and the help step name the highest score, not the lowest.
#[rstest::rstest]
#[case::wrong_auth_scheme(&["auth", "oath2"], "xr auth", "oath2", "oauth2")]
#[case::singular_beside_plural(&["auth", "aps"], "xr auth", "aps", "apps")]
#[case::nested_family(
    &["broadcasts", "sources", "regon"],
    "xr broadcasts sources",
    "regon",
    "region"
)]
#[case::hyphen_left_out(
    &["broadcasts", "sources", "streamkey"],
    "xr broadcasts sources",
    "streamkey",
    "stream-key"
)]
#[case::letter_dropped(
    &["broadcasts", "sources", "remve"],
    "xr broadcasts sources",
    "remve",
    "remove"
)]
#[case::a_longer_verb_scores_higher_but_is_no_slip(
    &["webhooks", "ada"],
    "xr webhooks",
    "ada",
    "add"
)]
#[tokio::test]
async fn a_mistyped_verb_names_the_closest_of_several_candidates(
    #[case] family: &[&str],
    #[case] parent: &str,
    #[case] word: &str,
    #[case] nearest: &str,
) {
    assert_family_suggestion(family, parent, word, nearest).await;
}

/// A word clap scores in its 0.7 to 0.8 band names a verb only when it opens
/// with the letter the verb does. `bearer` sits at 0.7 of `clear`, the verb
/// that wipes stored tokens, and `edit` at 0.778 of `redirect-uri`: neither is
/// a typo of the verb, so neither gets a suggestion.
#[rstest::rstest]
#[case::wipes_the_stored_tokens(&["auth", "bearer"], "xr auth", "bearer")]
#[case::unrelated_verb(&["auth", "apps", "edit"], "xr auth apps", "edit")]
#[tokio::test]
async fn a_word_in_claps_low_band_that_opens_differently_names_nothing(
    #[case] family: &[&str],
    #[case] parent: &str,
    #[case] word: &str,
) {
    for format in ["json", "text"] {
        let mut args = vec!["xr", "--output", format];
        args.extend_from_slice(family);
        let (code, _stdout, stderr) = run_isolated(&args).await;
        assert_eq!(code, 2, "{format}; stderr: {stderr}");
        assert_unknown_command_under(&stderr, format, word, None, parent);
    }
}

/// `rm` scores 0.778 of `remove`, below the root's 0.8, and is still the
/// shorthand that names it in every family that has the verb.
#[rstest::rstest]
#[case::apps(&["auth", "apps", "rm"], "xr auth apps")]
#[case::lists(&["lists", "rm"], "xr lists")]
#[case::sources(&["broadcasts", "sources", "rm"], "xr broadcasts sources")]
#[tokio::test]
async fn an_abbreviation_that_opens_like_the_verb_still_names_it(
    #[case] family: &[&str],
    #[case] parent: &str,
) {
    assert_family_suggestion(family, parent, "rm", "remove").await;
}

/// Verbs that score exactly alike cannot be told apart by similarity, so the
/// first declared is named, as on `dev`, and `get` stays ahead of `set`.
#[rstest::rstest]
#[case::oauth_without_its_digit(&["auth", "oauth"], "xr auth", "oauth", "oauth2")]
#[case::get_beside_set(
    &["auth", "apps", "redirect-uri", "yet"],
    "xr auth apps redirect-uri",
    "yet",
    "get"
)]
#[tokio::test]
async fn equally_close_verbs_name_the_first_declared(
    #[case] family: &[&str],
    #[case] parent: &str,
    #[case] word: &str,
    #[case] nearest: &str,
) {
    assert_family_suggestion(family, parent, word, nearest).await;
}

#[tokio::test]
async fn the_next_step_names_xr_whatever_the_binary_is_called() {
    let (code, _stdout, stderr) =
        run_isolated(&["xurl-rs", "--output", "json", "auth", "statsu"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command_under(&stderr, "json", "statsu", Some("status"), "xr auth");
}

/// The `next_step` command runs as given, from any detection path, and prints
/// a help page.
#[rstest::rstest]
#[case::root_word(&["xr", "--output", "json", "whoam"])]
#[case::root_word_near_nothing(&["xr", "--output", "json", "zzzzzz"])]
#[case::help_flag(&["xr", "--output", "json", "bookmarsk", "--help"])]
#[case::help_command(&["xr", "--output", "json", "help", "whoam"])]
#[case::version_flag(&["xr", "--output", "json", "bookmarsk", "--version"])]
#[case::word_after_the_word(&["xr", "--output", "json", "suth", "status"])]
#[case::verb(&["xr", "--output", "json", "auth", "statsu"])]
#[case::nested_verb(&["xr", "--output", "json", "auth", "apps", "ad"])]
#[tokio::test]
async fn the_next_step_runs_as_given(#[case] args: &[&str]) {
    let (_, _, stderr) = run_isolated(args).await;
    let v = envelope(&stderr, "json");
    let step = v["next_step"]["command"]
        .as_str()
        .unwrap_or_else(|| panic!("args {args:?} carry a runnable step; got: {v}"));
    let argv: Vec<&str> = step.split_whitespace().collect();
    let (code, stdout, stderr) = run_isolated(&argv).await;
    assert_eq!(code, 0, "step {step:?}; stderr: {stderr}");
    let target = step
        .strip_suffix(" --help")
        .unwrap_or_else(|| panic!("step {step:?} asks for help"));
    assert!(
        stdout.contains(&format!("Usage: {target}")),
        "step {step:?} prints the page of {target}; stdout: {stdout}"
    );
}

/// Asked for its own help, the `help` command prints its page, as
/// `xr help help` does.
#[rstest::rstest]
#[case::long(&["xr", "help", "--help"])]
#[case::short(&["xr", "help", "-h"])]
#[case::after_a_command(&["xr", "help", "whoami", "--help"])]
#[tokio::test]
async fn the_help_command_asked_for_help_prints_its_own_page(#[case] args: &[&str]) {
    let (_, page, _) = run_isolated(&["xr", "help", "help"]).await;
    assert!(page.contains("Usage: xr help"), "the page itself: {page}");
    let (code, stdout, stderr) = run_isolated(args).await;
    assert_eq!(code, 0, "args {args:?}; stderr: {stderr}");
    assert_eq!(stdout, page, "args {args:?}");
    assert!(stderr.is_empty(), "args {args:?}; stderr: {stderr}");
}

/// A flag spelling where clap wanted a command is an unexpected argument:
/// never an unknown command, and never a suggestion to run `help`.
#[rstest::rstest]
#[case::long_after_the_separator(&["--", "bookmarsk", "--help"], "--help")]
#[case::short_after_the_separator(&["--", "bookmarsk", "-h"], "-h")]
#[case::any_flag_after_the_separator(&["--", "bookmarsk", "--frob"], "--frob")]
#[case::any_flag_under_help(&["help", "--frob"], "--frob")]
#[tokio::test]
async fn a_flag_where_a_command_goes_is_an_unexpected_argument(
    #[case] rest: &[&str],
    #[case] flag: &str,
) {
    let mut args = vec!["xr"];
    args.extend(rest);
    let (code, stdout, stderr) = run_isolated(&args).await;
    assert_eq!(code, 2, "args {args:?}; stderr: {stderr}");
    assert!(stdout.is_empty(), "args {args:?}; stdout: {stdout}");
    let text = plain(&stderr);
    assert!(
        text.contains(&format!("unexpected argument '{flag}' found")),
        "args {args:?}; stderr: {stderr}"
    );
    assert!(
        !text.contains("command") && !text.contains("'help'"),
        "args {args:?} names no command; stderr: {stderr}"
    );

    let mut json = vec!["xr", "--output", "json"];
    json.extend(rest);
    let (code, _stdout, stderr) = run_isolated(&json).await;
    assert_eq!(code, 2, "args {json:?}; stderr: {stderr}");
    let v = envelope(&stderr, "json");
    assert_eq!(v["reason"], "invalid-args", "args {json:?}; got: {v}");
    assert!(v.get("command").is_none(), "args {json:?}; got: {v}");
}

/// The words clap scores itself keep clap's answer: a word under the `help`
/// command, scored against the root, and a mistyped verb under a real command,
/// scored against that command's verbs.
#[rstest::rstest]
#[case::help_command(
    &["xr", "help", "suth"],
    "Error: unknown command 'suth'. Did you mean 'auth'? Try 'xr auth --help'."
)]
#[case::verb(
    &["xr", "auth", "sttus"],
    "Error: unknown command 'sttus'. Did you mean 'status'? Try 'xr auth status --help'."
)]
#[tokio::test]
async fn a_word_clap_scored_keeps_claps_answer(#[case] args: &[&str], #[case] line: &str) {
    let (code, stdout, stderr) = run_isolated(args).await;
    assert_eq!(code, 2, "args {args:?}; stderr: {stderr}");
    assert!(stdout.is_empty(), "args {args:?}; stdout: {stdout}");
    assert_eq!(plain(&stderr).trim_end(), line, "args {args:?}");
}

// ═══════════════════════════════════════════════════════════════════════════
// Words after a mistyped command
// ═══════════════════════════════════════════════════════════════════════════

/// clap takes a mistyped command as the root positional and rejects the word
/// after it, but the unknown command is still the first word: the invocation
/// renders as that word does alone, whether or not clap scored the word it
/// rejected and wherever a help flag sits.
#[rstest::rstest]
#[case::clap_scored_the_next_word(&["suth", "status"], "suth", Some("auth"))]
#[case::clap_scored_nothing(&["suth", "qqqq"], "suth", Some("auth"))]
#[case::near_nothing(&["zzzz", "status"], "zzzz", None)]
#[case::several_words(&["suth", "status", "now"], "suth", Some("auth"))]
#[case::help_flag_after_the_words(&["suth", "status", "--help"], "suth", Some("auth"))]
#[case::help_flag_between_the_words(&["suth", "--help", "status"], "suth", Some("auth"))]
#[tokio::test]
async fn a_word_after_a_mistyped_command_does_not_hide_it(
    #[case] rest: &[&str],
    #[case] word: &str,
    #[case] suggestion: Option<&str>,
) {
    let mut args = vec!["xr"];
    args.extend(rest);
    let (code, stdout, stderr) = run_isolated(&args).await;
    assert_eq!(code, 2, "args {args:?}; stderr: {stderr}");
    assert!(stdout.is_empty(), "args {args:?}; stdout: {stdout}");
    assert_eq!(
        plain(&stderr).trim_end(),
        text_line(word, suggestion, "xr"),
        "args {args:?}"
    );
    assert_eq!(
        (code, stdout, stderr),
        run_isolated(&["xr", word]).await,
        "args {args:?} render exactly as {word} alone"
    );
}

#[rstest::rstest]
#[case::text("text")]
#[case::json("json")]
#[case::jsonl("jsonl")]
#[case::yaml("yaml")]
#[case::csv("csv")]
#[case::tsv("tsv")]
#[tokio::test]
async fn a_word_after_a_mistyped_command_renders_in_every_format(
    #[case] format: &str,
    #[values(true, false)] flag_first: bool,
) {
    let args = if flag_first {
        vec!["xr", "--output", format, "suth", "status"]
    } else {
        vec!["xr", "suth", "status", "--output", format]
    };
    let (code, stdout, stderr) = run_isolated(&args).await;
    assert_eq!(code, 2, "args {args:?}; stderr: {stderr}");
    assert!(stdout.is_empty(), "args {args:?}; stdout: {stdout}");
    assert_unknown_command(&stderr, format, "suth", Some("auth"));
}

// ═══════════════════════════════════════════════════════════════════════════
// What stays a raw request
// ═══════════════════════════════════════════════════════════════════════════

/// After a raw target, or with a raw-only flag anywhere in argv, the caller
/// meant a request, so a word after the target is an unexpected argument and
/// never a command: `invalid-args`, rendered as clap renders a stray word it
/// scores against no command (`qqqq`), whether or not clap scored this one.
#[rstest::rstest]
#[case::path(&["/2/users/me", "extra"])]
#[case::url(&["https://api.x.com/2/users/me", "extra"])]
#[case::dotted_host(&["example.com", "extra"])]
#[case::raw_only_flag_before_the_words(&["-X", "POST", "suth", "status"])]
#[case::raw_only_flag_after_the_words(&["suth", "status", "-X", "POST"])]
#[case::raw_only_flag_and_a_path(&["-d", "{}", "/2/tweets", "status"])]
#[tokio::test]
async fn a_word_after_a_raw_target_is_an_unexpected_argument(#[case] rest: &[&str]) {
    let stray = rest
        .iter()
        .copied()
        .find(|word| matches!(*word, "extra" | "status"))
        .expect("each case names its stray word");
    let mut args = vec!["xr"];
    args.extend(rest);
    let (code, stdout, stderr) = run_isolated(&args).await;
    assert_eq!(code, 2, "args {args:?}; stderr: {stderr}");
    assert!(stdout.is_empty(), "args {args:?}; stdout: {stdout}");
    let unscored: Vec<&str> = args
        .iter()
        .map(|word| if *word == stray { "qqqq" } else { word })
        .collect();
    let (_, _, unscored_stderr) = run_isolated(&unscored).await;
    assert_eq!(
        plain(&stderr),
        plain(&unscored_stderr).replace("'qqqq'", &format!("'{stray}'")),
        "args {args:?} render as clap's rejection of an unscored word"
    );
    assert!(
        plain(&stderr).starts_with(&format!("Error: unexpected argument '{stray}' found")),
        "args {args:?}; stderr: {stderr}"
    );

    let mut json = vec!["xr", "--output", "json"];
    json.extend(rest);
    let (code, _stdout, stderr) = run_isolated(&json).await;
    assert_eq!(code, 2, "args {json:?}; stderr: {stderr}");
    let v = envelope(&stderr, "json");
    assert_eq!(v["reason"], "invalid-args", "args {json:?}; got: {v}");
    assert_eq!(v["exit_code"], 2, "args {json:?}; got: {v}");
    assert_eq!(
        v["next_step"],
        serde_json::json!({"action": "show-help", "command": "xr --help"}),
        "args {json:?}; got: {v}"
    );
    assert!(v.get("command").is_none(), "args {json:?}; got: {v}");
    assert!(v.get("suggestion").is_none(), "args {json:?}; got: {v}");
    let message = v["message"].as_str().expect("the message is a string");
    assert!(
        message.starts_with(&format!("unexpected argument '{stray}' found")),
        "args {json:?}; got: {v}"
    );
}

#[rstest::rstest]
#[case::dotted_host(&["xr", "--output", "json", "example.com"])]
#[case::port_and_path(&["xr", "--output", "json", "localhost:8080/x"])]
#[case::leading_digit(&["xr", "--output", "json", "123"])]
#[case::method_flag(&["xr", "--output", "json", "-X", "POST", "whoam"])]
#[case::data_flag(&["xr", "--output", "json", "-d", "{}", "whoam"])]
#[case::trace_flag(&["xr", "--output", "json", "-t", "whoam"])]
#[case::stream_flag(&["xr", "--output", "json", "-s", "whoam"])]
#[tokio::test]
async fn a_raw_target_keeps_the_url_error(#[case] args: &[&str]) {
    let (code, _stdout, stderr) = run_isolated(args).await;
    assert_eq!(code, 1, "args {args:?}; stderr: {stderr}");
    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr is a JSON envelope");
    assert_eq!(v["reason"], "invalid-url", "args {args:?}; got: {v}");
}

// ═══════════════════════════════════════════════════════════════════════════
// A bare invocation
// ═══════════════════════════════════════════════════════════════════════════

#[rstest::rstest]
#[case::bare(&["xr"])]
#[case::quiet(&["xr", "-q"])]
#[tokio::test]
async fn a_bare_invocation_prints_help(#[case] args: &[&str]) {
    let (code, stdout, stderr) = run_isolated(args).await;
    assert_eq!(code, 0, "args {args:?}; stderr: {stderr}");
    assert!(
        stdout.contains("Usage: xr") && stdout.contains("Commands:"),
        "args {args:?}; stdout: {stdout}"
    );
    assert!(stderr.is_empty(), "args {args:?}; stderr: {stderr}");
}

#[tokio::test]
async fn a_bare_invocation_under_structured_intent_is_a_usage_error() {
    let (code, stdout, stderr) = run_isolated(&["xr", "--output", "json"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout stays empty: {stdout}");
    let v = envelope(&stderr, "json");
    assert_eq!(v["reason"], "invalid-args", "got: {v}");
    assert_eq!(v["exit_code"], 2, "got: {v}");
}

#[tokio::test]
async fn a_raw_only_flag_alone_still_asks_for_a_url() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "-X", "POST"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert!(
        plain(&stderr).contains("No URL provided"),
        "stderr: {stderr}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// A help or version flag
// ═══════════════════════════════════════════════════════════════════════════

#[rstest::rstest]
#[case::near_bookmarks("bookmarsk", Some("bookmarks"))]
#[case::near_whoami("whoam", Some("whoami"))]
#[case::near_nothing("zzzzzz", None)]
#[tokio::test]
async fn a_help_or_version_flag_does_not_hide_a_mistyped_command(
    #[case] word: &str,
    #[case] suggestion: Option<&str>,
    #[values("--help", "-h", "--version", "-V")] flag: &str,
) {
    let (code, stdout, stderr) = run_isolated(&["xr", word, flag]).await;
    assert_eq!(code, 2, "{word} {flag}; stdout: {stdout}; stderr: {stderr}");
    assert!(stdout.is_empty(), "{word} {flag} prints no help: {stdout}");
    assert_eq!(
        plain(&stderr).trim_end(),
        text_line(word, suggestion, "xr"),
        "{word} {flag}"
    );
    assert_eq!(
        (code, stdout, stderr),
        run_isolated(&["xr", word]).await,
        "{word} {flag} renders exactly as {word} alone"
    );

    let (code, _stdout, stderr) = run_isolated(&["xr", "--output", "json", word, flag]).await;
    assert_eq!(code, 2, "json, {word} {flag}; stderr: {stderr}");
    assert_unknown_command(&stderr, "json", word, suggestion);
}

/// The flag's place in argv changes nothing: ahead of the word, it still
/// renders as the word does alone.
#[rstest::rstest]
#[case::help("-h")]
#[case::version("--version")]
#[case::version_short("-V")]
#[tokio::test]
async fn a_display_flag_ahead_of_the_word_does_not_hide_it(#[case] flag: &str) {
    assert_eq!(
        run_isolated(&["xr", flag, "bookmarsk"]).await,
        run_isolated(&["xr", "bookmarsk"]).await,
        "{flag} bookmarsk"
    );
}

/// Every other help or version display is clap's own rendering at exit 0:
/// no command at all, a real command, a nested family, a URL, and a raw-only
/// flag.
#[rstest::rstest]
#[case::root_long(&["xr", "--help"])]
#[case::root_short(&["xr", "-h"])]
#[case::root_under_structured_intent(&["xr", "--output", "json", "--help"])]
#[case::help_subcommand(&["xr", "help"])]
#[case::help_subcommand_with_a_command(&["xr", "help", "whoami"])]
#[case::command_long(&["xr", "whoami", "--help"])]
#[case::command_short(&["xr", "whoami", "-h"])]
#[case::nested_family(&["xr", "auth", "apps", "--help"])]
#[case::missing_subcommand(&["xr", "auth"])]
#[case::url(&["xr", "/2/users/me", "--help"])]
#[case::raw_only_flag(&["xr", "-X", "POST", "bookmarsk", "--help"])]
#[case::command_missing_its_argument(&["xr", "post", "--help"])]
#[case::repeated_flag_without_a_word(&["xr", "--raw", "--help", "--raw=false"])]
#[case::version(&["xr", "--version"])]
#[case::version_short(&["xr", "-V"])]
#[case::version_under_structured_intent(&["xr", "--output", "json", "--version"])]
#[case::version_after_a_url(&["xr", "/2/users/me", "--version"])]
#[tokio::test]
async fn every_other_help_or_version_display_is_claps_own(#[case] args: &[&str]) {
    let display = Cli::try_parse_from(args)
        .expect_err("clap displays help or the version")
        .to_string();
    let (code, stdout, stderr) = run_isolated(args).await;
    assert_eq!(code, 0, "args {args:?}; stderr: {stderr}");
    assert_eq!(stdout, display, "args {args:?}");
    assert!(stderr.is_empty(), "args {args:?}; stderr: {stderr}");
}

/// A help or version flag on a word that names no command renders as the
/// invocation does without the flag, and when that invocation is a usage error
/// of its own (a repeated flag, an unknown flag), it renders that error rather
/// than the root help at exit 0.
#[rstest::rstest]
#[case::repeated_flag(
    &["xr", "--output", "json", "--raw", "bookmarsk", "--help", "--raw=false"],
    "cannot be used multiple times"
)]
#[case::repeated_flag_short_help(
    &["xr", "--output", "json", "--raw", "bookmarsk", "-h", "--raw=false"],
    "cannot be used multiple times"
)]
#[case::repeated_flag_version(
    &["xr", "--output", "json", "--raw", "bookmarsk", "--version", "--raw=false"],
    "cannot be used multiple times"
)]
#[case::unknown_flag(
    &["xr", "--output", "json", "bookmarsk", "--help", "--bogus-flag"],
    "unexpected argument '--bogus-flag' found"
)]
#[tokio::test]
async fn a_display_flag_beside_another_usage_error_renders_that_error(
    #[case] args: &[&str],
    #[case] expected: &str,
) {
    let (code, stdout, stderr) = run_isolated(args).await;
    assert_eq!(code, 2, "args {args:?}; stdout: {stdout}; stderr: {stderr}");
    assert!(stdout.is_empty(), "args {args:?}; stdout: {stdout}");
    let v = envelope(&stderr, "json");
    assert_eq!(
        v["reason"], "invalid-args",
        "args {args:?}; stderr: {stderr}"
    );
    let message = v["message"].as_str().expect("the message is a string");
    assert!(
        message.contains(expected),
        "args {args:?}; stderr: {stderr}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Color on the parse-error path
// ═══════════════════════════════════════════════════════════════════════════

const RED: &str = "\u{1b}[31mError: ";

/// `--color` reaches a rendering clap's failure hands the runner, wherever
/// the flag sits in argv, as it does for an error raised after the parse.
#[rstest::rstest]
#[case::help_flag_path(&["xr", "--color", "always", "bookmarsk", "--help"])]
#[case::help_flag_path_flag_last(&["xr", "bookmarsk", "-h", "--color=always"])]
#[case::clap_rejection(&["xr", "--color", "always", "auth", "statsu"])]
#[case::clap_rejection_flag_after_the_word(&["xr", "auth", "statsu", "--color", "always"])]
#[case::clap_text(&["xr", "--color", "always", "--bogus-flag"])]
#[case::version_flag_path(&["xr", "--color", "always", "bookmarsk", "--version"])]
#[tokio::test]
async fn an_explicit_color_flag_reaches_the_parse_error_rendering(#[case] args: &[&str]) {
    let (code, _stdout, stderr) = run_isolated(args).await;
    assert_eq!(code, 2, "args {args:?}; stderr: {stderr}");
    assert!(stderr.starts_with(RED), "args {args:?}; stderr: {stderr:?}");

    let never: Vec<&str> = args
        .iter()
        .map(|a| match *a {
            "always" => "never",
            "--color=always" => "--color=never",
            other => other,
        })
        .collect();
    let (code, _stdout, stderr) = run_isolated(&never).await;
    assert_eq!(code, 2, "args {never:?}; stderr: {stderr}");
    assert!(
        !stderr.contains('\u{1b}'),
        "args {never:?}; stderr: {stderr:?}"
    );
}

#[tokio::test]
async fn no_color_outranks_an_explicit_color_flag_on_the_parse_error_path() {
    let (code, _stdout, stderr) = run_with_overrides(
        &["xr", "--color", "always", "auth", "statsu"],
        &EnvOverrides {
            no_color: true,
            ..common::offline()
        },
    )
    .await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert!(!stderr.contains('\u{1b}'), "stderr: {stderr:?}");
}

/// `XURL_COLOR` reaches the parse-error path through clap's `env` binding,
/// which reads the process rather than the injected overrides.
#[rstest::rstest]
#[case::help_flag_path(&["bookmarsk", "--help"])]
#[case::clap_rejection(&["auth", "statsu"])]
fn the_color_env_var_reaches_the_parse_error_rendering(#[case] args: &[&str]) {
    let output = common::xr()
        .env("XURL_COLOR", "always")
        .args(args)
        .output()
        .expect("spawn xr");
    assert_eq!(output.status.code(), Some(2), "args {args:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with(RED), "args {args:?}; stderr: {stderr:?}");
}

// ═══════════════════════════════════════════════════════════════════════════
// Raw on the parse-error path
// ═══════════════════════════════════════════════════════════════════════════

/// `--raw` compacts every envelope a clap failure hands the runner, wherever
/// the flag sits in argv, as it does for an error raised after the parse;
/// `--raw=false` in its place keeps the pretty form.
#[rstest::rstest]
#[case::nested_unknown_command(&["xr", "--output", "json", "--raw", "auth", "zzz"])]
#[case::flag_after_the_word(&["xr", "auth", "zzz", "--output", "json", "--raw"])]
#[case::help_flag_path(&["xr", "--output", "json", "--raw", "bookmarsk", "--help"])]
#[case::missing_argument(&["xr", "--output", "json", "--raw", "post"])]
#[case::unknown_flag(&["xr", "--output", "json", "--raw", "--bogus-flag"])]
#[case::explicit_value(&["xr", "--output", "json", "--raw=yes", "auth", "zzz"])]
#[case::explicit_value_any_case(&["xr", "--output", "json", "--raw=TRUE", "auth", "zzz"])]
#[tokio::test]
async fn raw_compacts_the_parse_error_envelope(#[case] args: &[&str]) {
    let (code, _stdout, stderr) = run_isolated(args).await;
    assert_eq!(code, 2, "args {args:?}; stderr: {stderr}");
    assert_eq!(
        stderr.trim_end().lines().count(),
        1,
        "args {args:?}; stderr: {stderr}"
    );
    envelope(&stderr, "json");

    let undone: Vec<&str> = args
        .iter()
        .map(|a| {
            if a.starts_with("--raw") {
                "--raw=false"
            } else {
                a
            }
        })
        .collect();
    let (code, _stdout, stderr) = run_isolated(&undone).await;
    assert_eq!(code, 2, "args {undone:?}; stderr: {stderr}");
    assert!(
        stderr.trim_end().lines().count() > 1,
        "args {undone:?}; stderr: {stderr}"
    );
}

/// A `--raw` value reads the way clap reads it after a successful parse: an
/// empty value and the false literals, in any case, mean false.
#[rstest::rstest]
#[case::empty("--raw=")]
#[case::zero("--raw=0")]
#[case::off_any_case("--raw=OFF")]
#[case::no("--raw=no")]
#[tokio::test]
async fn a_false_raw_value_keeps_the_parse_error_envelope_pretty(#[case] flag: &str) {
    let (code, _stdout, stderr) =
        run_isolated(&["xr", "--output", "json", flag, "auth", "zzz"]).await;
    assert_eq!(code, 2, "{flag}; stderr: {stderr}");
    assert!(
        stderr.trim_end().lines().count() > 1,
        "{flag}; stderr: {stderr}"
    );
    envelope(&stderr, "json");
}

/// `--raw` strips color from the text rendering even when `--color always`
/// asks for it, as the flag's help promises.
#[rstest::rstest]
#[case::clap_rejection(&["xr", "--color", "always", "--raw", "auth", "zzz"])]
#[case::clap_text(&["xr", "--color", "always", "--bogus-flag", "--raw"])]
#[tokio::test]
async fn raw_strips_color_from_the_parse_error_text(#[case] args: &[&str]) {
    let (code, _stdout, stderr) = run_isolated(args).await;
    assert_eq!(code, 2, "args {args:?}; stderr: {stderr}");
    assert!(
        stderr.starts_with("Error: "),
        "args {args:?}; stderr: {stderr:?}"
    );
    assert!(
        !stderr.contains('\u{1b}'),
        "args {args:?}; stderr: {stderr:?}"
    );
}

/// `XURL_RAW` reaches the parse-error path through clap's `env` binding,
/// which reads the process rather than the injected overrides.
#[test]
fn the_raw_env_var_reaches_the_parse_error_rendering() {
    let output = common::xr()
        .env("XURL_RAW", "true")
        .env("XURL_OUTPUT", "json")
        .args(["auth", "zzz"])
        .output()
        .expect("spawn xr");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stderr.trim_end().lines().count(), 1, "stderr: {stderr}");
    envelope(&stderr, "json");
}

/// `XURL_JSON` and `XURL_JSONL` pick the envelope for a failure clap raises
/// under a subcommand, as they do for one at the root.
#[rstest::rstest]
#[case::json("XURL_JSON", "json")]
#[case::jsonl("XURL_JSONL", "jsonl")]
fn the_json_alias_env_vars_reach_the_parse_error_rendering(
    #[case] var: &str,
    #[case] format: &str,
) {
    let output = common::xr()
        .env(var, "true")
        .args(["auth", "zzz"])
        .output()
        .expect("spawn xr");
    assert_eq!(output.status.code(), Some(2), "{var}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let v = envelope(&stderr, format);
    assert_eq!(v["reason"], "unknown-command", "{var}: {stderr}");
    assert_eq!(v["command"], "zzz", "{var}: {stderr}");
}

// ═══════════════════════════════════════════════════════════════════════════
// Every format, from either source
// ═══════════════════════════════════════════════════════════════════════════

#[rstest::rstest]
#[case::text("text")]
#[case::json("json")]
#[case::jsonl("jsonl")]
#[case::ndjson("ndjson")]
#[case::yaml("yaml")]
#[case::csv("csv")]
#[case::tsv("tsv")]
#[tokio::test]
async fn unknown_command_renders_in_every_format(
    #[case] format: &str,
    #[values(None, Some("--help"), Some("-h"))] help: Option<&str>,
) {
    let mut args = vec!["xr", "--output", format, "whoam"];
    args.extend(help);
    let (code, stdout, stderr) = run_isolated(&args).await;
    assert_eq!(code, 2, "flag source, {format}, {help:?}; stderr: {stderr}");
    assert!(stdout.is_empty(), "{format}, {help:?}; stdout: {stdout}");
    assert_unknown_command(&stderr, format, "whoam", Some("whoami"));
}

/// `XURL_OUTPUT` reaches the classifier through clap's `env` binding, which
/// reads the process rather than the injected overrides, so this half of the
/// contract is proven against a spawned binary.
#[rstest::rstest]
#[case::text("text")]
#[case::json("json")]
#[case::jsonl("jsonl")]
#[case::ndjson("ndjson")]
#[case::yaml("yaml")]
#[case::csv("csv")]
#[case::tsv("tsv")]
fn unknown_command_reads_the_output_env_var(
    #[case] format: &str,
    #[values(None, Some("--help"), Some("-h"))] help: Option<&str>,
) {
    let output = common::xr()
        .env("XURL_OUTPUT", format)
        .arg("whoam")
        .args(help)
        .output()
        .expect("spawn xr");
    assert_eq!(output.status.code(), Some(2), "{format}, {help:?}");
    assert!(output.stdout.is_empty(), "{format}, {help:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_unknown_command(&stderr, format, "whoam", Some("whoami"));
}

#[rstest::rstest]
#[case::text("text")]
#[case::json("json")]
#[case::jsonl("jsonl")]
#[case::ndjson("ndjson")]
#[case::yaml("yaml")]
#[case::csv("csv")]
#[case::tsv("tsv")]
#[tokio::test]
async fn invalid_args_renders_in_every_format(#[case] format: &str) {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--output", format, "--frobnicate"]).await;
    assert_eq!(code, 2, "flag source, {format}; stderr: {stderr}");
    assert_invalid_args(&stderr, format);

    let (code, _stdout, stderr) = run_with_output_env(&["xr", "--frobnicate"], format).await;
    assert_eq!(code, 2, "env source, {format}; stderr: {stderr}");
    assert_invalid_args(&stderr, format);
}

/// `yml` names the YAML rendering on the parse-error path too, where the
/// value never reaches clap's own parser.
#[tokio::test]
async fn the_yml_spelling_still_picks_the_yaml_rendering() {
    let (code, _stdout, stderr) = run_with_output_env(&["xr", "--frobnicate"], "yml").await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_invalid_args(&stderr, "yaml");
}

#[tokio::test]
async fn the_json_alias_picks_the_json_rendering() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--json", "--frobnicate"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_invalid_args(&stderr, "json");
}

/// Asserts the `invalid-args` rendering of a root-level `--frobnicate`: clap's
/// words in `xr`'s dialect, with no `error:` prefix inside the message.
fn assert_invalid_args(stderr: &str, format: &str) {
    let opening = "unexpected argument '--frobnicate' found";
    let closing = "Try 'xr --help'.";
    if format == "text" {
        let text = plain(stderr);
        assert!(
            text.starts_with(&format!("Error: {opening}")),
            "text: {stderr}"
        );
        assert!(text.trim_end().ends_with(closing), "text: {stderr}");
        return;
    }
    let v = envelope(stderr, format);
    assert_eq!(v["status"], "error", "{format}: {stderr}");
    assert_eq!(v["reason"], "invalid-args", "{format}: {stderr}");
    assert_eq!(v["exit_code"], 2, "{format}: {stderr}");
    let message = v["message"].as_str().expect("the message is a string");
    assert!(message.starts_with(opening), "{format}: {stderr}");
    assert!(message.ends_with(closing), "{format}: {stderr}");
}

// ═══════════════════════════════════════════════════════════════════════════
// One dialect, whoever raised the error
// ═══════════════════════════════════════════════════════════════════════════

/// Every text error opens with `Error:` and closes by pointing at the help of
/// the command it belongs to, whether clap or `xr` raised it.
#[rstest::rstest]
#[case::root_flag(&["xr", "--bogus-flag"], "unexpected argument '--bogus-flag' found", "Try 'xr --help'.")]
#[case::command_argument(&["xr", "whoami", "extra"], "unexpected argument 'extra' found", "Try 'xr whoami --help'.")]
#[case::family_flag(&["xr", "auth", "--frob"], "unexpected argument '--frob' found", "Try 'xr auth --help'.")]
#[case::invalid_value(&["xr", "skill", "install", "bogus_host"], "invalid value 'bogus_host' for '[HOST]'", "Try 'xr skill install --help'.")]
#[case::unknown_verb(&["xr", "auth", "statsu"], "unknown command 'statsu'. Did you mean 'status'?", "Try 'xr auth status --help'.")]
#[case::unknown_verb_near_nothing(&["xr", "auth", "whoam"], "unknown command 'whoam'.", "Try 'xr auth --help'.")]
#[case::unknown_nested_verb(&["xr", "auth", "apps", "ad"], "unknown command 'ad'. Did you mean 'add'?", "Try 'xr auth apps add --help'.")]
#[case::unknown_root_word(&["xr", "whoam"], "unknown command 'whoam'. Did you mean 'whoami'?", "Try 'xr whoami --help'.")]
#[case::no_url(&["xr", "-X", "POST"], "No URL provided.", "Try 'xr --help'.")]
#[tokio::test]
async fn every_text_error_speaks_one_dialect(
    #[case] args: &[&str],
    #[case] opening: &str,
    #[case] closing: &str,
) {
    let (code, _stdout, stderr) = run_isolated(args).await;
    assert_ne!(code, 0, "args {args:?}; stderr: {stderr}");
    let text = plain(&stderr);
    let text = text.trim_end();
    assert!(
        text.starts_with(&format!("Error: {opening}")),
        "args {args:?}; stderr: {stderr}"
    );
    assert!(text.ends_with(closing), "args {args:?}; stderr: {stderr}");
    assert!(
        !text.contains("For more information") && !text.contains("error: "),
        "args {args:?} carries no second dialect; stderr: {stderr}"
    );
}

/// The pointer names `xr` however the binary was invoked. clap takes the
/// command in its usage line from `argv[0]`, which is `xurl-rs` under the
/// Homebrew alias and can carry `.exe` on Windows.
#[rstest::rstest]
#[case::verb(&["auth", "statsu"], "Try 'xr auth status --help'.")]
#[case::argument(&["whoami", "extra"], "Try 'xr whoami --help'.")]
#[case::invalid_value(&["skill", "install", "bogus_host"], "Try 'xr skill install --help'.")]
#[tokio::test]
async fn the_pointer_names_xr_whatever_the_binary_is_called(
    #[case] rest: &[&str],
    #[case] closing: &str,
    #[values("xurl-rs", "/usr/local/bin/xurl-rs", "xr.exe")] bin: &str,
) {
    let mut args = vec![bin];
    args.extend(rest);
    let (code, _stdout, stderr) = run_isolated(&args).await;
    assert_eq!(code, 2, "args {args:?}; stderr: {stderr}");
    assert!(
        plain(&stderr).trim_end().ends_with(closing),
        "args {args:?}; stderr: {stderr}"
    );
}

#[tokio::test]
async fn a_structured_parse_error_names_the_command_it_belongs_to() {
    let (code, _stdout, stderr) =
        run_isolated(&["xr", "--output", "json", "whoami", "extra"]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    let v = envelope(&stderr, "json");
    assert_eq!(v["reason"], "invalid-args", "got: {v}");
    let message = v["message"].as_str().expect("the message is a string");
    assert!(
        message.starts_with("unexpected argument 'extra' found"),
        "got: {v}"
    );
    assert!(message.ends_with("Try 'xr whoami --help'."), "got: {v}");
}

// ═══════════════════════════════════════════════════════════════════════════
// A retired word: a command renamed under its family
// ═══════════════════════════════════════════════════════════════════════════

const SCHEDULED: &str = "1850000000000000001";

/// A renamed verb names its replacement however the caller reached it, and
/// nothing past the parse runs.
#[rstest::rstest]
#[case::invocation(&["xr", "--output", "json", "broadcasts", "scheduled", "remove", SCHEDULED])]
#[case::help_flag(&["xr", "--output", "json", "broadcasts", "scheduled", "remove", "--help"])]
#[case::help_command(&["xr", "--output", "json", "help", "broadcasts", "scheduled", "remove"])]
#[case::dry_run(&["xr", "--output", "json", "--dry-run", "broadcasts", "scheduled", "remove", SCHEDULED])]
#[case::alias_binary(&["xurl-rs", "--output", "json", "broadcasts", "scheduled", "remove", SCHEDULED])]
#[case::schema(&["xr", "--output", "json", "schema", "broadcasts", "scheduled", "remove"])]
#[tokio::test]
async fn a_retired_word_names_its_replacement(#[case] args: &[&str]) {
    let (code, stdout, stderr) = run_isolated(args).await;
    assert_eq!(code, 2, "args {args:?}; stderr: {stderr}");
    assert!(stdout.is_empty(), "args {args:?}; stdout: {stdout}");
    assert_unknown_command_under(
        &stderr,
        "json",
        "remove",
        Some("cancel"),
        "xr broadcasts scheduled",
    );
}

#[tokio::test]
async fn a_retired_word_says_what_replaced_it() {
    let (code, _stdout, stderr) =
        run_isolated(&["xr", "broadcasts", "scheduled", "remove", SCHEDULED]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_eq!(
        plain(&stderr).trim_end(),
        "Error: unknown command 'remove': 'cancel' replaced it. \
         Try 'xr broadcasts scheduled cancel --help'."
    );
    let (_, _, stderr) = run_isolated(&[
        "xr",
        "--output",
        "json",
        "broadcasts",
        "scheduled",
        "remove",
        SCHEDULED,
    ])
    .await;
    assert_eq!(
        envelope(&stderr, "json")["message"],
        "unknown command 'remove': 'cancel' replaced it. \
         Try 'xr broadcasts scheduled cancel --help'."
    );
}

#[tokio::test]
async fn a_typo_of_the_replacement_still_reads_as_a_typo() {
    let (code, _stdout, stderr) =
        run_isolated(&["xr", "broadcasts", "scheduled", "cancle", SCHEDULED]).await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_eq!(
        plain(&stderr).trim_end(),
        "Error: unknown command 'cancle'. Did you mean 'cancel'? \
         Try 'xr broadcasts scheduled cancel --help'."
    );
}

/// `live` was dropped rather than renamed, so nothing replaces it.
#[tokio::test]
async fn a_dropped_word_is_an_unknown_command() {
    let (code, _stdout, stderr) = run_isolated(&[
        "xr",
        "--output",
        "json",
        "broadcasts",
        "scheduled",
        "live",
        SCHEDULED,
    ])
    .await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command_under(&stderr, "json", "live", None, "xr broadcasts scheduled");
}

/// Ending a broadcast and taking part in its chat belong to the app that
/// drives the live session, so no command answers those verbs and none
/// replaces them.
#[tokio::test]
async fn a_live_session_verb_is_an_unknown_command() {
    const BROADCAST: &str = "1YqKDqWqdPLGV";
    let closed_port = EnvOverrides {
        api_base_url: Some("http://127.0.0.1:9".into()),
        ..common::offline()
    };
    for (args, word, parent) in [
        (&["end", BROADCAST][..], "end", "xr broadcasts"),
        (
            &["chat", "send", BROADCAST, "Welcome!"][..],
            "send",
            "xr broadcasts chat",
        ),
        (
            &["chat", "remove", BROADCAST, "1700000000001"][..],
            "remove",
            "xr broadcasts chat",
        ),
        (
            &["chat", "mute", BROADCAST, "@troll"][..],
            "mute",
            "xr broadcasts chat",
        ),
        (
            &["chat", "unmute", BROADCAST, "@troll"][..],
            "unmute",
            "xr broadcasts chat",
        ),
    ] {
        let mut argv = vec!["xr", "--output", "json", "--dry-run", "broadcasts"];
        argv.extend(args);
        let (code, _stdout, stderr) = run_with_overrides(&argv, &closed_port).await;
        assert_eq!(code, 2, "{argv:?}: {stderr}");
        assert_unknown_command_under(&stderr, "json", word, None, parent);
    }
}

/// A row belongs to one family: `remove` elsewhere is still a command.
#[tokio::test]
async fn a_retired_word_stays_a_command_in_other_families() {
    let (code, stdout, stderr) = run_with_overrides(
        &[
            "xr",
            "--output",
            "json",
            "--dry-run",
            "lists",
            "remove",
            "123",
            "--force",
        ],
        &EnvOverrides {
            api_base_url: Some("http://127.0.0.1:9".into()),
            ..common::offline()
        },
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).expect("dry-run JSON");
    assert_eq!(v["status"], "dry_run", "got: {v}");
    assert_eq!(v["command"], "lists-remove", "got: {v}");
}

/// The sibling nearest `rename` by spelling is `remove`, the delete verb, so
/// only the row keeps a caller who renamed a source off the delete page.
#[tokio::test]
async fn a_retired_word_never_points_at_its_nearest_sibling() {
    let (code, _stdout, stderr) = run_isolated(&[
        "xr",
        "--output",
        "json",
        "broadcasts",
        "sources",
        "rename",
        "9012345678901234567",
        "Studio B",
    ])
    .await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_unknown_command_under(
        &stderr,
        "json",
        "rename",
        Some("update"),
        "xr broadcasts sources",
    );
}
