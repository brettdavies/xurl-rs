use crate::common;

use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use super::{
    CliMockServer, api_env, mock_me_as_alice, populate_oauth1_store, populate_oauth2_login,
    run_at_with,
};

// ═══════════════════════════════════════════════════════════════════════════
// `resolve_my_user_id` and its --username fallback
//
// Drives the `like` shortcut through wiremock to verify the resolver picks
// `/2/users/by/username/<u>` when `-u` is non-empty and `/2/users/me` when
// empty. A single shortcut is representative because all 18 engagement
// handlers route through the same resolver.
// ═══════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn test_like_with_username_flag_calls_lookup_by_username() {
    // `-u alice` routes through `/2/users/by/username/alice`; the resolved id
    // (67890) drives the like POST. `expect(1)` on each mock fails the test
    // (on server drop) if either endpoint is hit zero times or > 1.
    //
    // Uses OAuth1 because `POST /2/users/{id}/likes` accepts OAuth1 + OAuth2
    // per the spec matrix but rejects Bearer (v2.0.0 enforcement).
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth1_store(&store);

    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/by/username/alice"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"id": "67890", "username": "alice", "name": "Alice"}
            })))
            .expect(1),
    )
    .await;
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/users/67890/likes"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"liked": true}
            })))
            .expect(1),
    )
    .await;

    let (code, stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &["xr", "like", "12345", "-u", "alice", "--auth", "oauth1"],
    )
    .await;

    assert_eq!(code, 0, "like failed; stderr: {stderr}; stdout: {stdout}");
}

#[tokio::test]
async fn test_like_without_username_flag_calls_me() {
    // No `-u` → empty `opts.username` → resolver hits `/2/users/me`.
    // OAuth1 because both `/2/users/me` and the like POST accept it but
    // reject Bearer under v2.0.0 enforcement.
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth1_store(&store);

    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"id": "111", "username": "self", "name": "Self"}
            })))
            .expect(1),
    )
    .await;
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/users/111/likes"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"liked": true}
            })))
            .expect(1),
    )
    .await;

    let (code, stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &["xr", "like", "12345", "--auth", "oauth1"],
    )
    .await;

    assert_eq!(code, 0, "like failed; stderr: {stderr}; stdout: {stdout}");
}

#[tokio::test]
async fn test_like_with_username_flag_lookup_404() {
    // `-u alice` + 404 from lookup → resolver bubbles the transport error up
    // and the like POST is never issued. Mock the lookup only; if anything
    // else hits the server, wiremock returns 404 by default and the test
    // still surfaces a non-zero exit.
    //
    // Uses OAuth1 because the like-flow endpoints reject Bearer under v2.0.0
    // enforcement, and reaching the 404 path requires validation to yield.
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth1_store(&store);

    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/by/username/alice"))
            .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
                "title": "Not Found",
                "detail": "Could not find user with username: [alice]",
                "status": 404,
                "type": "https://api.x.com/2/problems/resource-not-found"
            })))
            .expect(1),
    )
    .await;

    let (code, _stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &["xr", "like", "12345", "-u", "alice", "--auth", "oauth1"],
    )
    .await;

    assert_ne!(
        code, 0,
        "expected non-zero exit when lookup 404s; stderr: {stderr}"
    );
}

#[tokio::test]
async fn test_like_with_empty_username_falls_back_to_me() {
    // `-u ""` collapses through `CommonFlags::to_call_options()` to an empty
    // `opts.username`, which falls into the `/me` branch. Documents the
    // current contract: a future change that treats `Some("")` differently
    // from `None` is intentional, not accidental.
    //
    // OAuth1 because `/2/users/me` + `/2/users/{id}/likes` accept it but
    // reject Bearer under v2.0.0 enforcement.
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth1_store(&store);

    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"id": "222", "username": "self", "name": "Self"}
            })))
            .expect(1),
    )
    .await;
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/users/222/likes"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"liked": true}
            })))
            .expect(1),
    )
    .await;

    let (code, stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &["xr", "like", "12345", "-u", "", "--auth", "oauth1"],
    )
    .await;

    assert_eq!(code, 0, "like failed; stderr: {stderr}; stdout: {stdout}");
}

#[tokio::test]
async fn test_like_with_at_prefix_username_strips_at() {
    // `lookup_user`'s internal `resolve_username` strips a leading `@` before
    // building the path. The mock matches the bare handle; if the strip were
    // skipped, wiremock would 404 the `@alice` request and exit would be
    // non-zero.
    //
    // OAuth1 because `/2/users/by/username/{username}` + the like POST accept
    // it but reject Bearer under v2.0.0 enforcement.
    let ts = CliMockServer::new().await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth1_store(&store);

    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/by/username/alice"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"id": "333", "username": "alice", "name": "Alice"}
            })))
            .expect(1),
    )
    .await;
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/users/333/likes"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"liked": true}
            })))
            .expect(1),
    )
    .await;

    let (code, stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &["xr", "like", "12345", "-u", "@alice", "--auth", "oauth1"],
    )
    .await;

    assert_eq!(code, 0, "like failed; stderr: {stderr}; stdout: {stdout}");
}

// ═══════════════════════════════════════════════════════════════════════════
// --force, --dry-run, --limit mutation-safety envelopes
//
// The `wiremock::Mock::expect(0)` calls below double as no-HTTP guards: any
// stray API call would fail the test when the mock-server drop checks the
// expectation. The dry-run-only tests need no mounted endpoints because the
// envelope path short-circuits before HTTP.
// ═══════════════════════════════════════════════════════════════════════════

/// Mounts the like endpoint for the account with id 42, expecting `times`
/// calls: the id in the path is the one the command resolved.
async fn mock_like_as_42(ts: &CliMockServer, times: u64) {
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/users/42/likes"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"data": {"liked": true}})),
            )
            .expect(times),
    )
    .await;
}

/// A command that acts as the caller needs the caller's id. With the id
/// stored beside the login, it goes straight to its own request.
#[tokio::test]
async fn test_a_stored_id_spares_the_me_lookup() {
    let ts = CliMockServer::new().await;
    mock_me_as_alice(&ts, 0).await;
    mock_like_as_42(&ts, 1).await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth2_login(&store, Some("alice"), Some("42"));

    let (code, _stdout, stderr) =
        run_at_with(&store, &api_env(ts.uri()), &["xr", "like", "1234567890"]).await;

    assert_eq!(code, 0, "stderr: {stderr}");
}

/// Without a stored id the command asks once, and stores the answer, so the
/// command after it does not ask.
#[tokio::test]
async fn test_the_first_me_lookup_is_the_last() {
    let ts = CliMockServer::new().await;
    mock_me_as_alice(&ts, 1).await;
    mock_like_as_42(&ts, 2).await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth2_login(&store, Some("alice"), None);

    for _ in 0..2 {
        let (code, _stdout, stderr) =
            run_at_with(&store, &api_env(ts.uri()), &["xr", "like", "1234567890"]).await;
        assert_eq!(code, 0, "stderr: {stderr}");
    }
}

/// `--username` picks a stored login, and that login's stored id is the
/// caller's: no lookup of the handle is sent.
#[tokio::test]
async fn test_a_stored_id_spares_the_lookup_under_username() {
    let ts = CliMockServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/by/username/work"))
            .respond_with(ResponseTemplate::new(404))
            .expect(0),
    )
    .await;
    mock_like_as_42(&ts, 1).await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth2_login(&store, Some("work"), Some("42"));

    let (code, _stdout, stderr) = run_at_with(
        &store,
        &api_env(ts.uri()),
        &["xr", "like", "1234567890", "--username", "work"],
    )
    .await;

    assert_eq!(code, 0, "stderr: {stderr}");
}

/// An `OAuth1` access pair has no sign-in or refresh to learn its account
/// at, so the first command that asks stores the answer beside the pair.
#[tokio::test]
async fn test_an_oauth1_login_asks_who_it_is_once() {
    let ts = CliMockServer::new().await;
    mock_me_as_alice(&ts, 1).await;
    mock_like_as_42(&ts, 2).await;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth1_store(&store);

    for _ in 0..2 {
        let (code, _stdout, stderr) =
            run_at_with(&store, &api_env(ts.uri()), &["xr", "like", "1234567890"]).await;
        assert_eq!(code, 0, "stderr: {stderr}");
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Env bearer token counts as the `app` scheme in shortcut auth resolution
// ═══════════════════════════════════════════════════════════════════════════

/// With the env bearer set, an empty active app, and credentials stored on
/// another app, a user-context endpoint still names the other app: the env
/// bearer counts as available but does not hide the wrong-app recovery hint.
#[tokio::test]
async fn test_env_bearer_keeps_wrong_app_hint_on_user_context_endpoint() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut ts = TokenStore::new_with_path(store.to_str().expect("utf-8"));
    ts.add_app("work", "WORK-CLIENT-ID", "WORK-SECRET")
        .expect("add work");
    ts.save_oauth2_token_for_app("work", "alice", "ACCESS", "REFRESH", 1_900_000_000)
        .expect("save_oauth2");
    // A credential-less app that is the active one: registration promotes
    // past such a default, so this state has to be built on purpose.
    ts.add_app("blank", "", "").expect("add blank");
    ts.set_default_app("blank").expect("set_default_app");

    let env = xdk::config::EnvOverrides {
        bearer_token: Some("env-bearer-value".to_string()),
        ..common::offline()
    };
    let (code, _stdout, stderr) =
        run_at_with(&store, &env, &["xr", "--output", "json", "like", "12345"]).await;
    assert_eq!(code, 2, "wrong-app mismatch exits 2; stderr: {stderr}");
    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr is a JSON envelope");
    assert_eq!(v["reason"], "auth-method-mismatch", "envelope: {v}");
    assert_eq!(
        v["other_apps_with_creds"],
        serde_json::json!(["work"]),
        "the wrong-app hint must survive the env bearer; envelope: {v}"
    );
    assert_eq!(
        v["available_in_app"],
        serde_json::json!(["app"]),
        "available_in_app stays truthful about the env bearer; envelope: {v}"
    );
    assert!(
        v["message"].as_str().unwrap_or("").contains("--app"),
        "text names the --app recovery; envelope: {v}"
    );
}
