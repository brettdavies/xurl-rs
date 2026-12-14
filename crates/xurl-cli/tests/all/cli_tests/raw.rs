use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use super::{
    CliMockServer, api_env, api_env_with_bearer, populate_oauth1_store, run, run_at, run_at_with,
    spawn_with_env,
};

// ═══════════════════════════════════════════════════════════════════════════
// Boolean flags with an optional value require `=` for that value; the
// parse-level cases live in `src/cli/parse_tests.rs`
// ═══════════════════════════════════════════════════════════════════════════

/// Mounts the bearer-capable search endpoint returning a compact JSON body.
async fn mock_search(ts: &CliMockServer) {
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(r#"{"data":[{"id":"1","text":"hi"}]}"#),
            ),
    )
    .await;
}

const SEARCH_PATH: &str = "/2/tweets/search/recent?query=hi";

/// An env-provided true is read through the value parser and `--flag=false`
/// still overrides it, for each of the six env-backed boolean flags.
#[tokio::test]
async fn test_env_true_then_equals_false_verbose() {
    let ts = CliMockServer::new().await;
    mock_search(&ts).await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let env = [("XURL_VERBOSE", "true")];

    let (code, _, stderr) = spawn_with_env(&store, ts.uri(), &env, &["--auth", "app", SEARCH_PATH]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stderr.contains("> GET"),
        "env true must enable verbose; stderr: {stderr}"
    );

    let (code, _, stderr) = spawn_with_env(
        &store,
        ts.uri(),
        &env,
        &["--verbose=false", "--auth", "app", SEARCH_PATH],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        !stderr.contains("> GET"),
        "--verbose=false must clear it; stderr: {stderr}"
    );
}

#[tokio::test]
async fn test_env_true_then_equals_false_quiet() {
    let ts = CliMockServer::new().await;
    mock_search(&ts).await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let env = [("XURL_QUIET", "true"), ("XURL_VERBOSE", "true")];

    let (code, _, stderr) = spawn_with_env(&store, ts.uri(), &env, &["--auth", "app", SEARCH_PATH]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        !stderr.contains("> GET"),
        "env quiet must silence verbose; stderr: {stderr}"
    );

    let (code, _, stderr) = spawn_with_env(
        &store,
        ts.uri(),
        &env,
        &["--quiet=false", "--auth", "app", SEARCH_PATH],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stderr.contains("> GET"),
        "--quiet=false must clear it; stderr: {stderr}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// The no-credentials error carries a next step, in both modes
// ═══════════════════════════════════════════════════════════════════════════

/// An app already holding tokens turns the hint into a rerun of this very
/// invocation with `--app` inserted.
#[tokio::test]
async fn test_hint_reruns_the_invocation_against_the_signed_in_app() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut ts = TokenStore::new_with_path(store.to_str().expect("utf-8"));
    ts.add_app("work", "WORK-CLIENT-ID", "WORK-SECRET")
        .expect("add work");
    ts.save_oauth2_token_for_app("work", "alice", "AT", "RT", 1_900_000_000)
        .expect("save_oauth2");
    ts.add_app("blank", "", "").expect("add blank");
    ts.set_default_app("blank").expect("set default");

    // A raw URL has no endpoint matrix entry, so this reaches the generic
    // no-credentials error rather than the wrong-app envelope.
    let (code, _stdout, stderr) =
        run_at(&store, &["xr", "--output", "json", "/2/some/unmapped/path"]).await;
    assert_eq!(code, 77, "stderr: {stderr}");
    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr is a JSON envelope");
    assert_eq!(v["next_step"]["action"], "select-app", "got: {v}");
    let command = v["next_step"]["command"].as_str().expect("a command");
    assert!(command.contains("--app work"), "got: {command}");
    assert!(
        command.contains("/2/some/unmapped/path"),
        "the rerun keeps the original target; got: {command}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// The transport keeps what it received, and a rate limit says when to retry
// ═══════════════════════════════════════════════════════════════════════════

mod rate_limit_and_body_handling {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, ResponseTemplate};

    use super::{CliMockServer, run};

    /// A 200 whose body is not JSON is the response: raw mode prints it.
    #[tokio::test]
    async fn a_raw_request_prints_a_success_body_that_is_not_json() {
        let ts = CliMockServer::new().await;
        ts.mount(
            Mock::given(method("GET"))
                .and(path("/2/plain"))
                .respond_with(ResponseTemplate::new(200).set_body_string("ok")),
        )
        .await;

        let (code, stdout, stderr) = run(&ts, &["--auth", "app", "/2/plain"]).await;

        assert_eq!(code, 0, "stderr: {stderr}");
        assert_eq!(stdout, "ok\n");
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// A malformed URL is an invalid URL, on every path
// ═══════════════════════════════════════════════════════════════════════════

mod malformed_urls {
    use tempfile::TempDir;

    use super::{CliMockServer, api_env, api_env_with_bearer, populate_oauth1_store, run_at_with};

    /// A URL with a valid scheme that no parser accepts: the bracket opens an
    /// IPv6 host and never closes.
    const MALFORMED: &str = "http://[bad";

    fn envelope(stderr: &str) -> serde_json::Value {
        serde_json::from_str(stderr.trim())
            .unwrap_or_else(|e| panic!("stderr is not a JSON envelope ({e}): {stderr}"))
    }

    async fn requests(ts: &CliMockServer) -> usize {
        ts.server
            .received_requests()
            .await
            .expect("request recording is on")
            .len()
    }

    #[tokio::test]
    async fn a_malformed_raw_url_is_invalid_url_before_any_request() {
        let ts = CliMockServer::new().await;
        let tmp = TempDir::new().expect("tempdir");
        let store = tmp.path().join(".xurl");

        let (code, _stdout, stderr) = run_at_with(
            &store,
            &api_env_with_bearer(ts.uri(), "env-bearer"),
            &["xr", "--output", "json", "--auth", "app", MALFORMED],
        )
        .await;

        assert_eq!(code, 1, "stderr: {stderr}");
        let v = envelope(&stderr);
        assert_eq!(v["reason"], "invalid-url", "got: {v}");
        assert!(
            v["message"].as_str().expect("message").contains(MALFORMED),
            "the message names the URL: {v}"
        );
        assert_eq!(requests(&ts).await, 0);
    }

    /// OAuth1 parses the URL to sign it. The failure is the URL's, not the
    /// credential's.
    #[tokio::test]
    async fn a_malformed_raw_url_under_oauth1_is_invalid_url_not_auth_required() {
        let ts = CliMockServer::new().await;
        let tmp = TempDir::new().expect("tempdir");
        let store = tmp.path().join(".xurl");
        populate_oauth1_store(&store);

        let (code, _stdout, stderr) = run_at_with(
            &store,
            &api_env(ts.uri()),
            &["xr", "--output", "json", "--auth", "oauth1", MALFORMED],
        )
        .await;

        assert_eq!(code, 1, "stderr: {stderr}");
        assert_eq!(envelope(&stderr)["reason"], "invalid-url", "got: {stderr}");
        assert_eq!(requests(&ts).await, 0);
    }
}
