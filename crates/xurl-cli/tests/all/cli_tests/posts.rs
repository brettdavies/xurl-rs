use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use super::{
    CliMockServer, api_env, parse_json, populate_bearer_store, populate_oauth1_store, run_at,
    run_at_with, run_isolated, spawn_with_env,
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
async fn test_delete_no_interactive_without_force_emits_confirmation_required_envelope() {
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth1_store(&store);

    // Mount the delete endpoint with expect(0) — verifies no HTTP fires.
    ts.mount(
        Mock::given(method("DELETE"))
            .and(path("/2/tweets/12345"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0),
    )
    .await;

    let (code, _stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &[
            "xr",
            "--no-interactive",
            "--output",
            "json",
            "delete",
            "12345",
            "--auth",
            "oauth1",
        ],
    )
    .await;

    assert_eq!(
        code, 1,
        "delete without --force under --no-interactive must exit 1; stderr: {stderr}"
    );
    // The envelope goes to stderr per `print_confirmation_required`.
    let envelope: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr is valid JSON envelope");
    assert_eq!(envelope["status"], "error");
    assert_eq!(envelope["reason"], "confirmation-required");
    assert_eq!(envelope["exit_code"], 1);
}

#[tokio::test]
async fn test_delete_force_no_interactive_calls_api_and_succeeds() {
    // `DELETE /2/tweets/{id}` accepts OAuth1 + OAuth2 but rejects Bearer
    // per the spec matrix (v2.0.0 enforcement). Seed an OAuth1 store and
    // pass `--auth oauth1` to clear validation.
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth1_store(&store);

    ts.mount(
        Mock::given(method("DELETE"))
            .and(path("/2/tweets/12345"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"deleted": true}
            })))
            .expect(1),
    )
    .await;

    let (code, stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &[
            "xr", "--output", "json", "delete", "12345", "--force", "--auth", "oauth1",
        ],
    )
    .await;

    assert_eq!(
        code, 0,
        "delete --force --no-interactive must exit 0; stderr: {stderr}; stdout: {stdout}"
    );
    let v = parse_json(&stdout);
    assert_eq!(v["data"]["deleted"], serde_json::Value::Bool(true));
}

#[tokio::test]
async fn test_post_dry_run_emits_envelope_and_skips_api() {
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth1_store(&store);

    // No HTTP must fire.
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/tweets"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0),
    )
    .await;

    let (code, stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &[
            "xr",
            "--dry-run",
            "--output",
            "json",
            "post",
            "Hello",
            "--auth",
            "oauth1",
        ],
    )
    .await;

    assert_eq!(
        code, 0,
        "post --dry-run must exit 0; stderr: {stderr}; stdout: {stdout}"
    );
    let v = parse_json(&stdout);
    assert_eq!(v["status"], "dry_run");
    assert_eq!(v["would_succeed"], serde_json::Value::Bool(true));
    assert_eq!(v["exit_code"], 0);
    assert_eq!(v["command"], "post");
    assert_eq!(
        v["auth"],
        serde_json::json!({"app": "myapp", "scheme": "oauth1"}),
        "{v}"
    );
    assert_eq!(v["body"], "Hello");
}

#[tokio::test]
async fn test_post_empty_body_dry_run_reports_empty_body_reason() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_bearer_store(&store);

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--dry-run",
            "--output",
            "json",
            "post",
            "",
            "--auth",
            "app",
        ],
    )
    .await;

    assert_eq!(
        code, 0,
        "post '' --dry-run must exit 0 (envelope, not error); stderr: {stderr}; stdout: {stdout}"
    );
    let v = parse_json(&stdout);
    assert_eq!(v["status"], "dry_run");
    assert_eq!(v["would_succeed"], serde_json::Value::Bool(false));
    assert_eq!(v["rule"], "empty-body");
    assert_eq!(v["exit_code"], 1);
}

/// clap reads `XURL_DRY_RUN` from the process at parse time, which
/// `EnvOverrides` does not feed. The binding is proven in a child that holds
/// the variable, so no test running beside this one sees it.
#[tokio::test(flavor = "multi_thread")]
async fn test_xurl_dry_run_env_var_engages_dry_run() {
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth1_store(&store);

    // No HTTP must fire.
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/tweets"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0),
    )
    .await;

    let (code, stdout, stderr) = spawn_with_env(
        &store,
        ts.uri(),
        &[("XURL_DRY_RUN", "1")],
        &["--output", "json", "post", "Hi", "--auth", "oauth1"],
    );

    assert_eq!(
        code, 0,
        "XURL_DRY_RUN=1 must engage dry-run; stderr: {stderr}; stdout: {stdout}"
    );
    let v = parse_json(&stdout);
    assert_eq!(
        v["status"], "dry_run",
        "the env binding, not the flag, must have engaged dry-run"
    );
}

/// With nothing stored the dry run says what the real run would stop on,
/// and sends nothing to find out.
#[tokio::test]
async fn test_dry_run_with_no_credential_reports_auth_required() {
    let (code, stdout, stderr) =
        run_isolated(&["xr", "--dry-run", "--output", "json", "post", "Hello"]).await;

    assert_eq!(code, 0, "a dry run answers at exit 0; stderr: {stderr}");
    let v = parse_json(&stdout);
    assert_eq!(v["status"], "dry_run", "{v}");
    assert_eq!(v["would_succeed"], false, "{v}");
    assert_eq!(v["exit_code"], 77, "{v}");
    assert_eq!(v["reason"], "auth-required", "{v}");
    assert_eq!(v["command"], "post", "{v}");
    assert_eq!(v["body"], "Hello", "{v}");
}
