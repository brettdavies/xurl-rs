use crate::common;

use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use super::{
    CliMockServer, api_env, api_env_with_bearer, mock_me_as_alice, populate_bearer_store,
    populate_oauth2_login, run, run_at, run_at_with, run_isolated, store_alice_account,
};

// ═══════════════════════════════════════════════════════════════════════════
// --force, --dry-run, --limit mutation-safety envelopes
//
// The `wiremock::Mock::expect(0)` calls below double as no-HTTP guards: any
// stray API call would fail the test when the mock-server drop checks the
// expectation. The dry-run-only tests need no mounted endpoints because the
// envelope path short-circuits before HTTP.
// ═══════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn test_search_global_limit_50_respected() {
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_bearer_store(&store);

    // `max_results=50` MUST appear on the query string when --limit 50 is set.
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .and(wiremock::matchers::query_param("max_results", "50"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": []
            })))
            .expect(1),
    )
    .await;

    let (code, _stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &["xr", "--limit", "50", "search", "x", "--auth", "app"],
    )
    .await;

    assert_eq!(code, 0, "search --limit 50 failed; stderr: {stderr}");
}

#[tokio::test]
async fn test_search_global_limit_500_clamped_to_100() {
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_bearer_store(&store);

    // 500 must be clamped to 100 before the API call.
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .and(wiremock::matchers::query_param("max_results", "100"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": []
            })))
            .expect(1),
    )
    .await;

    let (code, _stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &["xr", "--limit", "500", "search", "x", "--auth", "app"],
    )
    .await;

    assert_eq!(code, 0, "search --limit 500 must clamp; stderr: {stderr}");
}

#[tokio::test]
async fn test_search_per_cmd_max_results_overrides_global_limit() {
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_bearer_store(&store);

    // `-n 20` MUST take precedence over `--limit 80`.
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .and(wiremock::matchers::query_param("max_results", "20"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": []
            })))
            .expect(1),
    )
    .await;

    let (code, _stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &[
            "xr", "--limit", "80", "search", "x", "-n", "20", "--auth", "app",
        ],
    )
    .await;

    assert_eq!(
        code, 0,
        "per-cmd -n must override --limit; stderr: {stderr}"
    );
}

#[tokio::test]
async fn test_search_help_demonstrates_env_var_precedence() {
    let (code, stdout, stderr) = run_isolated(&["xr", "search", "--help"]).await;
    assert_eq!(code, 0, "expected 0 for search --help; stderr: {stderr}");
    assert!(
        stdout.contains("XURL_OUTPUT=json xr search"),
        "search --help must demo XURL_OUTPUT precedence; got:\n{stdout}"
    );
}

/// With the whole account stored beside the login, `whoami --cached`
/// answers from the store and sends nothing.
#[tokio::test]
async fn test_whoami_cached_answers_from_the_stored_account() {
    let ts = CliMockServer::new().await;
    mock_me_as_alice(&ts, 0).await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth2_login(&store, Some("alice"), None);
    store_alice_account(&store);

    let (code, stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &["xr", "--output", "json", "whoami", "--cached"],
    )
    .await;

    assert_eq!(code, 0, "stderr: {stderr}");
    let body: serde_json::Value = serde_json::from_str(stdout.trim()).expect("JSON on stdout");
    assert_eq!(
        body,
        serde_json::json!({
            "data": {"id": "42", "name": "Alice", "username": "alice"},
            "source": "cache"
        })
    );
}

/// A login stored with its id but not the names asks X once: the answer
/// says `source: "api"` and is stored, so the next `--cached` run answers
/// from the store.
#[tokio::test]
async fn test_whoami_cached_asks_once_for_an_account_the_store_lacks() {
    let ts = CliMockServer::new().await;
    mock_me_as_alice(&ts, 1).await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth2_login(&store, Some("alice"), Some("42"));
    let args = ["xr", "--output", "json", "whoami", "--cached"];

    let (code, first, stderr) = run_at_with(&store, &api_env(ts.uri()), &args).await;
    assert_eq!(code, 0, "stderr: {stderr}");
    let first: serde_json::Value = serde_json::from_str(first.trim()).expect("JSON on stdout");
    assert_eq!(first["source"], "api");
    assert_eq!(first["data"]["username"], "alice");

    let (code, second, stderr) = run_at_with(&store, &api_env(ts.uri()), &args).await;
    assert_eq!(code, 0, "stderr: {stderr}");
    let second: serde_json::Value = serde_json::from_str(second.trim()).expect("JSON on stdout");
    assert_eq!(second["source"], "cache");
    assert_eq!(second["data"]["name"], "Alice");
}

// ═══════════════════════════════════════════════════════════════════════════
// Env bearer token counts as the `app` scheme in shortcut auth resolution
// ═══════════════════════════════════════════════════════════════════════════

/// `XURL_BEARER_TOKEN=… xr search "x"` on an empty store must resolve the
/// bearer from the environment and reach the endpoint, not exit 77.
#[tokio::test]
async fn test_env_bearer_resolves_shortcut_on_empty_store() {
    use wiremock::matchers::header;
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .and(header("Authorization", "Bearer env-bearer-value"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [{"id": "1", "text": "hello"}],
                "meta": {"result_count": 1}
            })))
            .expect(1),
    )
    .await;

    let (code, stdout, stderr) = run_at_with(
        &store,
        &api_env_with_bearer(ts.uri(), "env-bearer-value"),
        &["xr", "search", "hello"],
    )
    .await;

    assert_eq!(
        code, 0,
        "search with the env bearer on an empty store must succeed; stderr: {stderr}; stdout: {stdout}"
    );
    assert!(
        !store.exists(),
        "resolving the env bearer must not write the store"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Boolean flags with an optional value require `=` for that value; the
// parse-level cases live in `src/cli/parse_tests.rs`
// ═══════════════════════════════════════════════════════════════════════════

/// `xr --quiet whoami` on an empty store reaches `whoami` and its auth
/// error, not the raw-mode "No URL provided" path.
#[tokio::test]
#[serial_test::parallel]
async fn test_quiet_whoami_reaches_whoami() {
    let (code, _stdout, stderr) = run_isolated(&["xr", "--quiet", "whoami"]).await;
    assert_eq!(
        code, 77,
        "whoami on an empty store exits 77; stderr: {stderr}"
    );
    assert!(
        !stderr.contains("No URL provided"),
        "the command word must not be consumed as the flag value; stderr: {stderr}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// The no-credentials error carries a next step, in both modes
// ═══════════════════════════════════════════════════════════════════════════

/// The JSON baseline. Every key the no-credentials envelope carries today
/// must survive byte-identical, and `next_step` must be the only addition.
#[tokio::test]
async fn test_no_credentials_envelope_keeps_every_existing_key() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let (code, _stdout, stderr) = run_at(&store, &["xr", "--output", "json", "whoami"]).await;
    assert_eq!(code, 77, "stderr: {stderr}");
    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr is a JSON envelope");
    let obj = v.as_object().expect("an object");

    assert_eq!(obj["status"], "error", "got: {v}");
    assert_eq!(obj["reason"], "auth-required", "got: {v}");
    assert_eq!(obj["exit_code"], 77, "got: {v}");
    assert_eq!(
        obj["message"], "Auth Error: NoAuthMethod: no authentication method available",
        "the human message is unchanged; got: {v}"
    );

    let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec!["exit_code", "message", "next_step", "reason", "status"],
        "next_step is the only addition to the envelope; got: {v}"
    );
}

/// Text mode on an empty store points at registration.
#[tokio::test]
async fn test_hint_empty_store_names_registration() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let (code, _stdout, stderr) = run_at(&store, &["xr", "whoami"]).await;
    assert_eq!(code, 77, "stderr: {stderr}");
    assert!(
        stderr.contains("Auth Error: NoAuthMethod"),
        "the error line is unchanged; got: {stderr}"
    );
    assert!(
        stderr.contains("xr auth apps add"),
        "and is followed by the registration line; got: {stderr}"
    );
}

/// A credentialed app that is not the target is named with `--app`.
#[tokio::test]
async fn test_hint_names_the_credentialed_alternative() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut ts = TokenStore::new_with_path(store.to_str().expect("utf-8"));
    ts.add_app("work", "WORK-CLIENT-ID", "WORK-SECRET")
        .expect("add work");
    ts.add_app("blank", "", "").expect("add blank");

    let (code, _stdout, stderr) = run_at(&store, &["xr", "--app", "blank", "whoami"]).await;
    assert_eq!(code, 77, "stderr: {stderr}");
    assert!(
        stderr.contains("--app work"),
        "the hint names the app that can sign in; got: {stderr}"
    );
}

/// Exported client credentials mean sign-in, not registration, even with an
/// empty store: the snapshot carries what the environment supplied.
#[tokio::test]
async fn test_hint_env_client_id_names_sign_in() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let env = xdk::config::EnvOverrides {
        client_id: Some("ENV-CLIENT-ID".to_string()),
        client_secret: Some("ENV-CLIENT-SECRET".to_string()),
        ..common::offline()
    };

    let (code, _stdout, stderr) = run_at_with(&store, &env, &["xr", "whoami"]).await;
    assert_eq!(code, 77, "stderr: {stderr}");
    assert!(stderr.contains("xr auth oauth2"), "got: {stderr}");
    assert!(!stderr.contains("apps add"), "got: {stderr}");
}

/// A store the loader could not read sends the reader to the file, naming it.
#[tokio::test]
async fn test_hint_unreadable_store_names_the_path() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join("store-as-directory");
    std::fs::create_dir(&store).expect("seed a directory");

    let (code, _stdout, stderr) = run_at(&store, &["xr", "whoami"]).await;
    assert_eq!(code, 77, "stderr: {stderr}");
    assert!(
        stderr.contains(store.to_str().expect("utf-8 path")),
        "the hint names the store path; got: {stderr}"
    );
    assert!(
        !stderr.contains("apps add"),
        "a damaged store is not a missing registration; got: {stderr}"
    );
}

/// `--quiet` suppresses the advice and never the error.
#[tokio::test]
async fn test_hint_is_suppressed_under_quiet() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let (code, _stdout, stderr) = run_at(&store, &["xr", "whoami", "--quiet"]).await;
    assert_eq!(code, 77, "stderr: {stderr}");
    assert!(stderr.contains("Auth Error: NoAuthMethod"), "got: {stderr}");
    assert!(
        !stderr.contains("apps add"),
        "quiet drops the hint lines; got: {stderr}"
    );
}

/// The hint reaches every structured format, and none of them leak prose.
#[rstest::rstest]
#[case::json("json")]
#[case::jsonl("jsonl")]
#[case::yaml("yaml")]
#[tokio::test]
async fn test_hint_reaches_every_structured_format(#[case] format: &str) {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let (code, _stdout, stderr) = run_at(&store, &["xr", "--output", format, "whoami"]).await;
    assert_eq!(code, 77, "format {format}; stderr: {stderr}");
    assert!(
        stderr.contains("next_step") && stderr.contains("register-app"),
        "the {format} envelope carries the step; got: {stderr}"
    );
    assert!(
        !stderr.contains("Register an app first"),
        "prose stays out of the structured rendering; got: {stderr}"
    );
}

/// A grandfathered spaced app name is quoted wherever a hint prints it.
#[tokio::test]
async fn test_hint_quotes_a_spaced_app_name() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    std::fs::write(
        &store,
        "apps:\n  my app:\n    client_id: SPACED-ID\n    client_secret: SPACED-SECRET\n  blank:\n    client_id: ''\n    client_secret: ''\ndefault_app: blank\n",
    )
    .expect("seed a store holding a spaced name");

    let (code, _stdout, stderr) = run_at(&store, &["xr", "--output", "json", "whoami"]).await;
    assert_eq!(code, 77, "stderr: {stderr}");
    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr is a JSON envelope");
    let command = v["next_step"]["command"].as_str().expect("a command");
    assert!(
        command.contains("'my app'"),
        "a name a shell would split is quoted; got: {command}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// The post-sign-in 403 names the enrollment fix
// ═══════════════════════════════════════════════════════════════════════════

/// Runs a shortcut against a mock returning `body` with the given status.
async fn run_against_canned_response(status: u16, body: &str) -> (i32, String, String) {
    let ts = CliMockServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body)),
    )
    .await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    run_at_with(
        &store,
        &api_env_with_bearer(ts.uri(), "env-bearer-value"),
        &["xr", "--output", "json", "search", "hello"],
    )
    .await
}

/// The JSON baseline: a canned 403 keeps every key it carries today and
/// gains `next_step` as the only addition.
#[tokio::test]
async fn test_enrollment_403_envelope_keeps_every_existing_key() {
    let body = r#"{"title":"Unsupported Authentication","detail":"Your client is not enrolled: client-not-enrolled","status":403}"#;
    let (code, _stdout, stderr) = run_against_canned_response(403, body).await;
    assert_ne!(code, 0, "stderr: {stderr}");

    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr is a JSON envelope");
    let obj = v.as_object().expect("an object");
    assert_eq!(obj["status"], "error", "got: {v}");
    assert!(
        obj["message"]
            .as_str()
            .unwrap()
            .contains("client-not-enrolled")
    );

    let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec!["exit_code", "message", "next_step", "reason", "status"],
        "next_step is the only addition; got: {v}"
    );
    assert_eq!(obj["next_step"]["action"], "enroll-app", "got: {v}");
    assert!(obj["next_step"]["docs"].is_string(), "got: {v}");
    assert!(
        obj["next_step"]["command"].is_null(),
        "no command; got: {v}"
    );
    assert!(
        obj["next_step"]["template"].is_null(),
        "no template; got: {v}"
    );
}

/// Text mode quotes the body's detail line and points at the recipe.
#[tokio::test]
async fn test_enrollment_403_text_quotes_the_detail() {
    let ts = CliMockServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .respond_with(ResponseTemplate::new(403).set_body_string(
                r#"{"detail":"Your client is not enrolled: client-not-enrolled","status":403}"#,
            )),
    )
    .await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let (code, _stdout, stderr) = run_at_with(
        &store,
        &api_env_with_bearer(ts.uri(), "env-bearer-value"),
        &["xr", "search", "hello"],
    )
    .await;
    assert_ne!(code, 0, "stderr: {stderr}");
    assert!(
        stderr.contains("Your client is not enrolled"),
        "the detail line is quoted; got: {stderr}"
    );
    assert!(
        stderr.contains("X Platform Enrollment"),
        "and the recipe is named; got: {stderr}"
    );
}

/// The body X sends for `client-not-enrolled` does not say whether the app
/// lacks a package or the endpoint needs a higher access level, so the text
/// names both; the envelope keeps X's body as `message` and the same step.
#[tokio::test]
async fn test_not_enrolled_403_names_both_causes() {
    let body = r#"{"client_id":"1","detail":"When authenticating requests to the X API v2 endpoints, you must use keys and tokens from a developer App that is attached to a Project.","reason":"client-not-enrolled","required_enrollment":"Appropriate Level of API Access","title":"Client Forbidden","type":"https://api.x.com/2/problems/client-forbidden"}"#;
    let ts = CliMockServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .respond_with(ResponseTemplate::new(403).set_body_string(body)),
    )
    .await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let (code, _stdout, stderr) = run_at_with(
        &store,
        &api_env_with_bearer(ts.uri(), "env-bearer-value"),
        &["xr", "search", "hello"],
    )
    .await;
    assert_ne!(code, 0, "stderr: {stderr}");
    for part in [
        "X answered client-not-enrolled: When authenticating requests",
        "the app is not enrolled in a package that serves this endpoint",
        "the endpoint needs a higher X access level than the app's package, such as Enterprise",
        "If `xr whoami` works under the same app and login, the access level is the likelier cause",
        "X Platform Enrollment: https://github.com/brettdavies/xurl-rs#x-platform-enrollment",
    ] {
        assert!(stderr.contains(part), "missing {part:?}; got: {stderr}");
    }
    assert!(
        !stderr.contains("Pay-per-use package and the Production environment"),
        "the old single-cause advice is gone; got: {stderr}"
    );

    let (code, _stdout, stderr) = run_against_canned_response(403, body).await;
    assert_ne!(code, 0, "stderr: {stderr}");
    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr is a JSON envelope");
    assert_eq!(v["message"], body, "X's body stays the message; got: {v}");
    assert_eq!(v["next_step"]["action"], "enroll-app", "got: {v}");
    assert_eq!(
        v["next_step"]["docs"], "https://github.com/brettdavies/xurl-rs#x-platform-enrollment",
        "got: {v}"
    );
}

/// The other marker fires too, and a body with no detail simply omits the
/// quote.
#[tokio::test]
async fn test_enrollment_403_without_detail_omits_the_quote() {
    let ts = CliMockServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .respond_with(
                ResponseTemplate::new(403).set_body_string(r#"{"title":"client-forbidden"}"#),
            ),
    )
    .await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let (code, _stdout, stderr) = run_at_with(
        &store,
        &api_env_with_bearer(ts.uri(), "env-bearer-value"),
        &["xr", "search", "hello"],
    )
    .await;
    assert_ne!(code, 0, "stderr: {stderr}");
    assert!(stderr.contains("Troubleshooting"), "got: {stderr}");
    assert!(
        stderr.contains("Pay-per-use package and the Production environment"),
        "a refusal that is not client-not-enrolled keeps its advice; got: {stderr}"
    );
    assert!(
        !stderr.contains("higher X access level"),
        "and does not name the access-level cause; got: {stderr}"
    );
}

/// A 403 that is not an enrollment refusal carries no hint.
#[tokio::test]
async fn test_unrelated_403_carries_no_hint() {
    let body = r#"{"title":"Forbidden","detail":"You cannot like your own post","status":403}"#;
    let (code, _stdout, stderr) = run_against_canned_response(403, body).await;
    assert_ne!(code, 0, "stderr: {stderr}");
    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr is a JSON envelope");
    assert!(
        v.get("next_step").is_none(),
        "only an enrollment refusal gets the hint; got: {v}"
    );
}

/// `--quiet` keeps the error line and drops the advice.
#[tokio::test]
async fn test_enrollment_403_hint_is_suppressed_under_quiet() {
    let ts = CliMockServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .respond_with(ResponseTemplate::new(403).set_body_string(
                r#"{"detail":"Your client is not enrolled: client-not-enrolled","status":403}"#,
            )),
    )
    .await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let (code, _stdout, stderr) = run_at_with(
        &store,
        &api_env_with_bearer(ts.uri(), "env-bearer-value"),
        &["xr", "search", "hello", "--quiet"],
    )
    .await;
    assert_ne!(code, 0, "stderr: {stderr}");
    assert!(
        !stderr.contains("X Platform Enrollment"),
        "quiet drops the advice; got: {stderr}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// The transport keeps what it received, and a rate limit says when to retry
// ═══════════════════════════════════════════════════════════════════════════

mod rate_limit_and_body_handling {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, ResponseTemplate};

    use super::{CliMockServer, run};
    use crate::common::bounded::within;

    const SEARCH: &str = "/2/tweets/search/recent";
    const RATE_LIMIT_DOCS: &str = "https://docs.x.com/resources/fundamentals/rate-limits";

    fn now_secs() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after epoch")
            .as_secs()
    }

    fn too_many_requests() -> ResponseTemplate {
        ResponseTemplate::new(429).set_body_json(serde_json::json!({
            "title": "Too Many Requests", "status": 429
        }))
    }

    async fn searches(ts: &CliMockServer) -> usize {
        ts.server
            .received_requests()
            .await
            .expect("request recording is on")
            .iter()
            .filter(|request| request.url.path() == SEARCH)
            .count()
    }

    fn envelope(stderr: &str) -> serde_json::Value {
        serde_json::from_str(stderr.trim())
            .unwrap_or_else(|e| panic!("stderr is not a JSON envelope ({e}): {stderr}"))
    }

    /// A 429 that names its reset says when to retry, as a delay and as a
    /// time, and names the step.
    #[tokio::test]
    async fn a_rate_limited_envelope_says_when_to_retry() {
        let ts = CliMockServer::new().await;
        // 2100-01-01T00:00:00Z, far enough ahead that the delay is not in doubt.
        let reset: u64 = 4_102_444_800;
        ts.mount(Mock::given(method("GET")).and(path(SEARCH)).respond_with(
            too_many_requests().insert_header("x-rate-limit-reset", reset.to_string()),
        ))
        .await;

        let (code, _stdout, stderr) = run(&ts, &["--output", "json", "search", "hi"]).await;

        assert_eq!(code, 3, "stderr: {stderr}");
        let v = envelope(&stderr);
        assert_eq!(v["reason"], "rate-limited", "got: {v}");
        assert_eq!(v["retry_at"], "2100-01-01T00:00:00Z", "got: {v}");
        let delay = v["retry_after_secs"].as_u64().expect("retry_after_secs");
        let expected = reset - now_secs();
        assert!(
            (expected..=expected + 5).contains(&delay),
            "retry_after_secs {delay} is the seconds until the reset, about {expected}"
        );
        assert_eq!(
            v["next_step"],
            serde_json::json!({"action": "wait-and-retry", "docs": RATE_LIMIT_DOCS}),
            "got: {v}"
        );
        assert_eq!(searches(&ts).await, 1, "the default never retries");
    }

    /// Text mode states both times in a sentence.
    #[tokio::test]
    async fn a_rate_limited_error_in_text_mode_states_both_times() {
        let ts = CliMockServer::new().await;
        ts.mount(
            Mock::given(method("GET")).and(path(SEARCH)).respond_with(
                too_many_requests().insert_header("x-rate-limit-reset", "4102444800"),
            ),
        )
        .await;

        let (code, _stdout, stderr) = run(&ts, &["search", "hi"]).await;

        assert_eq!(code, 3, "stderr: {stderr}");
        assert!(stderr.contains("2100-01-01T00:00:00Z"), "got: {stderr}");
        assert!(stderr.contains(" seconds"), "got: {stderr}");
        assert!(stderr.contains(RATE_LIMIT_DOCS), "got: {stderr}");
    }

    #[tokio::test]
    async fn wait_on_rate_limit_retries_once_after_the_reset() {
        let ts = CliMockServer::new().await;
        ts.mount(
            Mock::given(method("GET"))
                .and(path(SEARCH))
                .respond_with(
                    too_many_requests()
                        .insert_header("x-rate-limit-reset", (now_secs() + 1).to_string()),
                )
                .up_to_n_times(1),
        )
        .await;
        ts.mount(Mock::given(method("GET")).and(path(SEARCH)).respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [{"id": "1", "text": "hi"}],
                "meta": {"result_count": 1}
            })),
        ))
        .await;

        let (code, stdout, stderr) = run(
            &ts,
            &["--output", "json", "--wait-on-rate-limit", "search", "hi"],
        )
        .await;

        assert_eq!(code, 0, "stderr: {stderr}");
        assert!(
            stdout.contains("\"hi\""),
            "the retried search printed: {stdout}"
        );
        assert_eq!(searches(&ts).await, 2);
    }

    #[tokio::test]
    async fn a_reset_past_the_ceiling_fails_at_once() {
        let ts = CliMockServer::new().await;
        ts.mount(Mock::given(method("GET")).and(path(SEARCH)).respond_with(
            too_many_requests().insert_header("x-rate-limit-reset", (now_secs() + 600).to_string()),
        ))
        .await;

        let started = std::time::Instant::now();
        let (code, _stdout, stderr) = within(
            "a search whose reset is past the ceiling",
            run(
                &ts,
                &[
                    "--output",
                    "json",
                    "--wait-on-rate-limit",
                    "--rate-limit-max-wait",
                    "5",
                    "search",
                    "hi",
                ],
            ),
        )
        .await;

        assert_eq!(code, 3, "stderr: {stderr}");
        assert_eq!(envelope(&stderr)["reason"], "rate-limited");
        assert_eq!(searches(&ts).await, 1);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(3),
            "nothing waited"
        );
    }

    /// Without the flag a 429 fails at once, even when its reset is a second
    /// away.
    #[tokio::test]
    async fn the_default_never_retries() {
        let ts = CliMockServer::new().await;
        ts.mount(Mock::given(method("GET")).and(path(SEARCH)).respond_with(
            too_many_requests().insert_header("x-rate-limit-reset", (now_secs() + 1).to_string()),
        ))
        .await;

        let (code, _stdout, stderr) = run(&ts, &["--output", "json", "search", "hi"]).await;

        assert_eq!(code, 3, "stderr: {stderr}");
        assert_eq!(searches(&ts).await, 1);
    }
}

/// `xr thread`: the tree a person reads, and what the read left out.
mod thread {
    use serde_json::{Value, json};
    use wiremock::matchers::{method, path, query_param, query_param_is_missing};
    use wiremock::{Mock, ResponseTemplate};

    use tempfile::TempDir;

    use super::{CliMockServer, api_env, populate_oauth2_login, run, run_at_with};
    use crate::envelope_schema_tests::violation;

    const SEARCH: &str = "/2/tweets/search/recent";

    /// A post of conversation 100, created `minute` minutes into an hour long
    /// before the search window, replying to `parent`.
    fn post(id: &str, minute: u32, parent: Option<&str>) -> Value {
        let mut post = json!({
            "id": id,
            "text": format!("post {id}"),
            "conversation_id": "100",
            "created_at": format!("2021-01-06T10:{minute:02}:00.000Z"),
        });
        if let Some(parent) = parent {
            post["referenced_posts"] = json!([{"type": "replied_to", "id": parent}]);
        }
        post
    }

    async fn mount_post(ts: &CliMockServer, id: &str, body: Value) {
        ts.mount(
            Mock::given(method("GET"))
                .and(path(format!("/2/tweets/{id}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(body)),
        )
        .await;
    }

    /// The search page a request carrying `token` as its cursor gets.
    async fn mount_page(ts: &CliMockServer, token: Option<&str>, answer: ResponseTemplate) {
        let page = Mock::given(method("GET")).and(path(SEARCH));
        let page = match token {
            Some(token) => page.and(query_param("pagination_token", token)),
            None => page.and(query_param_is_missing("pagination_token")),
        };
        ts.mount(page.respond_with(answer)).await;
    }

    fn page(posts: &[Value], next_token: Option<&str>) -> ResponseTemplate {
        let mut body = json!({"data": posts, "meta": {}});
        if let Some(token) = next_token {
            body["meta"]["next_token"] = json!(token);
        }
        ResponseTemplate::new(200).set_body_json(body)
    }

    /// The root, a reply to it (101, the post asked for), a reply to that, a
    /// second reply to the root, and a reply whose parent was not returned.
    async fn conversation() -> CliMockServer {
        let ts = CliMockServer::new().await;
        let given = post("101", 1, Some("100"));
        mount_post(&ts, "101", json!({"data": given.clone()})).await;
        mount_post(&ts, "100", json!({"data": post("100", 0, None)})).await;
        let replies = [
            post("105", 5, Some("999")),
            post("103", 3, Some("100")),
            post("102", 2, Some("101")),
            given,
        ];
        mount_page(&ts, None, page(&replies, None)).await;
        ts
    }

    async fn requests_sent(ts: &CliMockServer) -> usize {
        let received = ts.server.received_requests().await;
        received.expect("requests recorded").len()
    }

    #[tokio::test]
    async fn the_text_tree_indents_by_depth_and_marks_the_given_post() {
        let ts = conversation().await;

        let (code, stdout, stderr) = run(&ts, &["thread", "101"]).await;

        assert_eq!(code, 0, "stderr: {stderr}");
        assert_eq!(
            stdout,
            "  100 2021-01-06T10:00:00.000Z post 100\n\
             >   101 2021-01-06T10:01:00.000Z post 101\n      \
             102 2021-01-06T10:02:00.000Z post 102\n    \
             103 2021-01-06T10:03:00.000Z post 103\n\
             Orphans (parent not returned):\n\
             parent 999\n  \
             105 2021-01-06T10:05:00.000Z post 105\n\
             5 posts, 1 search page. Replies come from the last 7 days.\n"
        );
        assert!(
            stderr.contains("started more than 7 days ago"),
            "an old conversation is said to be old: {stderr}"
        );
    }

    #[tokio::test]
    async fn a_post_url_is_read_as_its_id_and_authors_are_named() {
        let ts = CliMockServer::new().await;
        let mut root = post("100", 0, None);
        root["author_id"] = json!("7");
        let users = json!({"users": [{"id": "7", "username": "jack", "name": "Jack"}]});
        mount_post(&ts, "100", json!({"data": root, "includes": users})).await;
        mount_page(&ts, None, page(&[], None)).await;

        let url = "https://x.com/jack/status/100";
        let (code, stdout, stderr) = run(&ts, &["thread", url, "--authors"]).await;

        assert_eq!(code, 0, "stderr: {stderr}");
        assert!(
            stdout.starts_with("> 100 2021-01-06T10:00:00.000Z @jack post 100\n"),
            "the tree was: {stdout}"
        );
    }

    #[tokio::test]
    async fn what_x_sent_stays_on_one_line_with_its_control_characters_escaped() {
        let ts = CliMockServer::new().await;
        let mut root = post("100", 0, None);
        root["text"] = json!("red \u{1b}[31m\nsecond line\u{9b}");
        mount_post(&ts, "100", json!({"data": root})).await;
        mount_page(&ts, None, page(&[], None)).await;

        let (code, stdout, stderr) = run(&ts, &["thread", "100"]).await;

        assert_eq!(code, 0, "stderr: {stderr}");
        assert_eq!(
            stdout,
            "> 100 2021-01-06T10:00:00.000Z red \\u001b[31m\\nsecond line\\u009b\n\
             1 post, 1 search page. Replies come from the last 7 days.\n"
        );
    }

    #[tokio::test]
    async fn a_post_that_is_no_id_or_url_is_refused_before_any_request() {
        let ts = CliMockServer::new().await;

        let (code, _stdout, stderr) = run(&ts, &["--output", "json", "thread", "abc"]).await;

        assert_ne!(code, 0, "stderr: {stderr}");
        let envelope: Value = serde_json::from_str(&stderr).expect("one error document");
        assert_eq!(envelope["rule"], "invalid-post-id", "{stderr}");
        assert_eq!(requests_sent(&ts).await, 0);
    }

    #[tokio::test]
    async fn a_page_cap_outside_1_to_25_is_refused_before_any_request() {
        let ts = CliMockServer::new().await;

        for pages in ["0", "26"] {
            let args = ["--output", "json", "thread", "100", "--max-pages", pages];
            let (code, _stdout, stderr) = run(&ts, &args).await;

            assert_eq!(code, 2, "--max-pages {pages}: {stderr}");
            let envelope: Value = serde_json::from_str(&stderr).expect("one error document");
            assert_eq!(envelope["reason"], "invalid-args", "{stderr}");
        }
        assert_eq!(requests_sent(&ts).await, 0);
    }

    #[tokio::test]
    async fn the_page_cap_warns_with_both_ways_on() {
        let ts = CliMockServer::new().await;
        mount_post(&ts, "100", json!({"data": post("100", 0, None)})).await;
        let newest = [post("103", 3, Some("100"))];
        mount_page(&ts, None, page(&newest, Some("p2"))).await;
        let older = [post("102", 2, Some("100"))];
        mount_page(&ts, Some("p2"), page(&older, Some("p3"))).await;

        let (code, stdout, stderr) = run(&ts, &["thread", "100", "--max-pages", "2"]).await;

        assert_eq!(code, 0, "stderr: {stderr}");
        assert!(
            stdout.ends_with("3 posts, 2 search pages. Replies come from the last 7 days.\n"),
            "the tree was: {stdout}"
        );
        assert!(
            stderr.contains("stopped at the page cap after 2 search pages")
                && stderr.contains("a larger --max-pages (up to 25)")
                && stderr.contains("--cursor p3"),
            "the warning was: {stderr}"
        );
        assert_eq!(requests_sent(&ts).await, 3, "the post and two pages");

        let resumed = ["thread", "100", "--cursor", "p2", "--max-pages", "1"];
        let (code, _stdout, stderr) = run(&ts, &resumed).await;

        assert_eq!(code, 0, "stderr: {stderr}");
        assert!(
            stderr.contains("a larger --max-pages (up to 25) and no --cursor for the whole tree"),
            "the warning was: {stderr}"
        );
    }

    #[tokio::test]
    async fn a_read_a_429_stopped_prints_what_it_has_and_warns_once() {
        let ts = CliMockServer::new().await;
        mount_post(&ts, "100", json!({"data": post("100", 0, None)})).await;
        let newest = [post("103", 3, Some("100"))];
        mount_page(&ts, None, page(&newest, Some("p2"))).await;
        let limited = ResponseTemplate::new(429)
            .insert_header("x-rate-limit-reset", "4102444800")
            .set_body_json(json!({"title": "Too Many Requests"}));
        mount_page(&ts, Some("p2"), limited).await;

        let (code, stdout, stderr) = run(&ts, &["thread", "100"]).await;

        assert_eq!(code, 0, "stderr: {stderr}");
        assert!(
            stdout.contains("103 2021-01-06T10:03:00.000Z post 103"),
            "the tree was: {stdout}"
        );
        let stopped: Vec<&str> = stderr
            .lines()
            .filter(|line| line.contains("stopped early"))
            .collect();
        assert_eq!(stopped.len(), 1, "stderr: {stderr}");
        assert!(
            stopped[0].contains("(rate-limited)")
                && stopped[0].contains("resets at 2100-01-01T00:00:00Z")
                && stopped[0].contains("--cursor p2"),
            "the warning was: {}",
            stopped[0]
        );
        assert!(!stderr.contains("page cap"), "stderr: {stderr}");
    }

    #[tokio::test]
    async fn a_401_on_the_first_request_names_the_credential_and_its_step() {
        let ts = CliMockServer::new().await;
        ts.mount(
            Mock::given(method("GET"))
                .and(path("/2/tweets/100"))
                .respond_with(ResponseTemplate::new(401).set_body_json(json!({"status": 401}))),
        )
        .await;
        let tmp = TempDir::new().expect("tempdir");
        let store = tmp.path().join(".xurl");
        populate_oauth2_login(&store, Some("alice"), None);

        let args = ["xr", "--output", "json", "thread", "100"];
        let (code, _stdout, stderr) = run_at_with(&store, &api_env(ts.uri()), &args).await;

        assert_eq!(code, 77, "stderr: {stderr}");
        let envelope: Value = serde_json::from_str(&stderr).expect("one error document");
        assert_eq!(envelope["auth"]["username"], "alice", "{stderr}");
        assert_eq!(envelope["next_step"]["action"], "sign-in", "{stderr}");
    }

    #[tokio::test]
    async fn a_refused_root_warns_with_what_x_said() {
        let ts = CliMockServer::new().await;
        mount_post(&ts, "101", json!({"data": post("101", 1, Some("100"))})).await;
        let refusal = json!({"errors": [{
            "title": "Not Found Error",
            "detail": "Could not find tweet with id: [100].",
            "resource_id": "100",
        }]});
        mount_post(&ts, "100", refusal).await;
        mount_page(&ts, None, page(&[post("101", 1, Some("100"))], None)).await;

        let (code, stdout, stderr) = run(&ts, &["thread", "101"]).await;

        assert_eq!(code, 0, "stderr: {stderr}");
        assert!(
            stdout.contains("parent 100\n> 101 "),
            "the tree was: {stdout}"
        );
        assert!(
            stderr.contains(
                "X returned an error for part of the thread: Could not find tweet with id: [100]."
            ),
            "stderr: {stderr}"
        );
        assert!(
            stderr.contains("did not return the conversation's first post (100)"),
            "stderr: {stderr}"
        );

        let (code, printed, stderr) =
            run(&ts, &["--dry-run", "--output", "json", "thread", "101"]).await;

        assert_eq!(code, 0, "stderr: {stderr}");
        let quote: Value = serde_json::from_str(&printed).expect("a dry run");
        assert_eq!(quote["response_schema"], "xr schema thread --full");
    }

    #[tokio::test]
    async fn the_json_document_matches_its_published_schema_and_carries_the_warnings() {
        let ts = conversation().await;
        let (code, printed, stderr) = run(&ts, &["schema", "thread", "--full"]).await;
        assert_eq!(code, 0, "stderr: {stderr}");
        let schema: Value = serde_json::from_str(&printed).expect("a schema");

        let (code, stdout, stderr) = run(&ts, &["--output", "json", "thread", "101"]).await;

        assert_eq!(code, 0, "stderr: {stderr}");
        let thread: Value = serde_json::from_str(&stdout).expect("one document");
        assert_eq!(violation(&thread, &schema, &schema), None);
        assert_eq!(thread["meta"]["given_post_id"], "101");
        let closing: Value = serde_json::from_str(&stderr).expect("one closing document");
        assert!(
            closing["warnings"][0]["message"]
                .as_str()
                .is_some_and(|message| message.contains("more than 7 days ago")),
            "stderr: {stderr}"
        );
    }
}
