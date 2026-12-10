use xurl::cli;

use super::{assert_invalid_args_envelope, run_isolated};

// ═══════════════════════════════════════════════════════════════════════════
// Basic CLI sanity tests
// ═══════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn test_invalid_flag() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--definitely-not-a-real-flag"]).await;
    assert_ne!(code, 0, "expected non-zero exit for invalid flag");
    assert!(
        stderr.contains("Error: unexpected argument '--definitely-not-a-real-flag' found"),
        "stderr should carry the Error: line: {stderr}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// JSON envelope on clap parse failure + --json/--jsonl/--raw aliases
// ═══════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn test_clap_error_emits_envelope_under_json_alias() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--bogus-flag", "--json"]).await;
    assert_eq!(code, 2, "EX_USAGE expected: {stderr}");
    assert_invalid_args_envelope(&stderr);
}

#[tokio::test]
async fn test_clap_error_emits_envelope_under_jsonl_alias() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--bogus-flag", "--jsonl"]).await;
    assert_eq!(code, 2, "EX_USAGE expected: {stderr}");
    assert_invalid_args_envelope(&stderr);
}

#[tokio::test]
async fn test_clap_error_falls_back_to_text_without_json_intent() {
    // No --output json, no --json, no XURL_OUTPUT: the text rendering.
    let (code, _stdout, stderr) = run_isolated(&["xr", "--bogus-flag"]).await;
    assert_eq!(code, 2);
    assert!(
        serde_json::from_str::<serde_json::Value>(stderr.trim()).is_err(),
        "without JSON intent, stderr should not be JSON: {stderr}"
    );
    assert!(
        stderr.contains("Error: unexpected argument '--bogus-flag' found"),
        "stderr: {stderr}"
    );
}

#[tokio::test]
async fn test_json_after_output_wins() {
    let (code, stdout, stderr) =
        run_isolated(&["xr", "--output", "yaml", "--json", "version"]).await;
    assert_eq!(code, 0, "the last typed spelling wins: {stderr}");
    assert!(stdout.starts_with("{\n"), "JSON, not YAML: {stdout}");
}

#[tokio::test]
async fn test_jsonl_after_json_wins() {
    let (code, stdout, stderr) = run_isolated(&["xr", "--json", "--jsonl", "version"]).await;
    assert_eq!(code, 0, "the last typed spelling wins: {stderr}");
    assert!(
        stdout.starts_with("{\"name\""),
        "JSONL, one line, not JSON: {stdout}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// --force, --dry-run, --limit mutation-safety envelopes
//
// The `wiremock::Mock::expect(0)` calls below double as no-HTTP guards: any
// stray API call would fail the test when the mock-server drop checks the
// expectation. The dry-run-only tests need no mounted endpoints because the
// envelope path short-circuits before HTTP.
// ═══════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn test_root_help_lists_env_vars_and_exit_codes() {
    let (code, stdout, stderr) = run_isolated(&["xr", "--help"]).await;
    assert_eq!(code, 0, "expected 0 for --help; stderr: {stderr}");
    assert!(
        stdout.contains("ENVIRONMENT VARIABLES:"),
        "root --help must include ENVIRONMENT VARIABLES section; got:\n{stdout}"
    );
    assert!(
        stdout.contains("EXIT CODES:"),
        "root --help must include EXIT CODES section; got:\n{stdout}"
    );
    // Every env var the binary reads at the root level must appear.
    for env_var in [
        "XURL_OUTPUT",
        "XURL_QUIET",
        "XURL_NO_INTERACTIVE",
        "XURL_TIMEOUT",
        "XURL_COLOR",
        "XURL_VERBOSE",
        "XURL_APP",
        "REDIRECT_URI",
    ] {
        assert!(
            stdout.contains(env_var),
            "root --help must document {env_var}; got:\n{stdout}"
        );
    }
    assert!(
        stdout.contains("TTY behavior:") || stdout.contains("not a TTY"),
        "root --help must call out TTY-aware behavior; got:\n{stdout}"
    );
}

/// The heading every global flag carries on every help page.
const GLOBAL_HEADING: &str = "Global Options";

/// A root argument is global exactly when it sits under the global heading,
/// so a flag added later as global cannot land among a command's own options.
#[test]
fn every_global_flag_and_only_a_global_flag_carries_the_global_heading() {
    use clap::CommandFactory;
    let root = cli::Cli::command();
    let misplaced: Vec<String> = root
        .get_arguments()
        .filter(|arg| arg.is_global_set() != (arg.get_help_heading() == Some(GLOBAL_HEADING)))
        .map(|arg| arg.get_id().to_string())
        .collect();
    assert!(
        misplaced.is_empty(),
        "these root arguments are global without the {GLOBAL_HEADING:?} heading, or carry it \
         without being global: {misplaced:?}"
    );
}
