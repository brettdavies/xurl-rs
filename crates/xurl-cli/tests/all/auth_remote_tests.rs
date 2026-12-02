//! Integration tests for the headless (`--no-browser`) OAuth2 PKCE flow.
//!
//! Tests the two-step no-browser flow: step 1 generates the auth URL and persists
//! PKCE state; step 2 accepts the redirect URL, exchanges the code for a token,
//! and saves it to the token store.

use crate::common;

use std::collections::BTreeMap;

use tempfile::TempDir;
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use xdk::auth::Auth;
use xdk::auth::pending;
use xdk::config::{Config, EnvOverrides};
use xdk::store::{App, TokenStore};

// ── Test helpers ───────────────────────────────────────────────────────

struct TestServer {
    server: MockServer,
    uri: String,
}

impl TestServer {
    async fn new() -> Self {
        let server = MockServer::start().await;
        let uri = server.uri();
        Self { server, uri }
    }

    async fn mount(&self, mock: Mock) {
        mock.mount(&self.server).await;
    }

    fn uri(&self) -> &str {
        &self.uri
    }
}

/// Builds an `Auth` on the temp-dir store it will carry, so construction never
/// resolves the real `~/.xurl`.
fn auth_for(cfg: &Config, token_store: TokenStore) -> Auth {
    let store_path = token_store.file_path.clone();
    Auth::new_with_store_path_and_overrides(cfg, &store_path, &EnvOverrides::default())
        .with_token_store(token_store)
}

fn http() -> reqwest::Client {
    reqwest::Client::new()
}

fn create_test_config(base_url: &str) -> Config {
    // `Config` has `pub(crate)` resolver fields that external callers cannot
    // name in a struct literal; start from `Config::from_overrides` with no
    // overrides, which reads no environment, and assign the public fields
    // explicitly. The resolver fields are overwritten when the `Auth` is
    // built downstream.
    let mut cfg = Config::from_overrides(&EnvOverrides::default());
    cfg.client_id = "test-client-id".to_string();
    cfg.client_secret = "test-client-secret".to_string();
    cfg.redirect_uri = "http://localhost:8080/callback".to_string();
    cfg.auth_url = "https://x.com/i/oauth2/authorize".to_string();
    cfg.token_url = format!("{base_url}/2/oauth2/token");
    cfg.api_base_url = base_url.to_string();
    cfg.info_url = format!("{base_url}/2/users/me");
    cfg.app_name = String::new();
    cfg
}

fn create_test_auth(base_url: &str, tmp: &TempDir) -> Auth {
    let cfg = create_test_config(base_url);
    let mut store = TokenStore::new_with_path(&tmp.path().join(".xurl").to_string_lossy());
    store
        .add_app("default", "test-client-id", "test-client-secret")
        .expect("add the default app");

    auth_for(&cfg, store)
}

// ── Step 1 tests ──────────────────────────────────────────────────────

#[tokio::test]
async fn step1_creates_pending_file_and_returns_auth_url() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    assert!(!pending_path.exists());

    let auth_url = auth.remote_oauth2_step1(&pending_path).unwrap();

    // Auth URL should contain all OAuth2 parameters
    let parsed = Url::parse(&auth_url).unwrap();
    let params: BTreeMap<String, String> = parsed
        .query_pairs()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();

    assert_eq!(params.get("response_type").unwrap(), "code");
    assert_eq!(params.get("client_id").unwrap(), "test-client-id");
    assert!(params.contains_key("state"));
    assert!(params.contains_key("code_challenge"));
    assert_eq!(params.get("code_challenge_method").unwrap(), "S256");

    // Pending file should exist
    assert!(pending_path.exists());

    // Pending state should be loadable and contain correct data
    let state = pending::load(&pending_path).unwrap();
    assert_eq!(state.client_id, "test-client-id");
    assert!(!state.code_verifier.is_empty());
    assert!(!state.state.is_empty());
}

#[tokio::test]
async fn step1_overwrites_existing_pending_file() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    // Run step 1 twice
    let url1 = auth.remote_oauth2_step1(&pending_path).unwrap();
    let state1 = pending::load(&pending_path).unwrap();

    let url2 = auth.remote_oauth2_step1(&pending_path).unwrap();
    let state2 = pending::load(&pending_path).unwrap();

    // Second run should produce different state/verifier
    assert_ne!(url1, url2);
    assert_ne!(state1.state, state2.state);
    assert_ne!(state1.code_verifier, state2.code_verifier);
}

// ── Step 2 tests ──────────────────────────────────────────────────────

#[tokio::test]
async fn step2_happy_path_exchanges_code_and_saves_token() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    // Step 1
    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    // Mock token exchange endpoint
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "remote-access-token",
                "refresh_token": "remote-refresh-token",
                "expires_in": 7200,
                "token_type": "bearer"
            }))),
    )
    .await;

    // Mock /2/users/me for username resolution
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"id": "12345", "username": "remoteuser"}
            }))),
    )
    .await;

    // Build a fake redirect URL with the correct state (properly encoded)
    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "test-auth-code")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    // Step 2
    let access_token = auth
        .remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .unwrap();

    assert_eq!(access_token, "remote-access-token");

    // Pending file should be deleted
    assert!(!pending_path.exists());

    // Token should be saved in the store
    let token = auth.token_store().get_oauth2_token("remoteuser");
    assert!(token.is_some());
    let oauth2 = token.unwrap().oauth2.as_ref().unwrap();
    assert_eq!(oauth2.access_token, "remote-access-token");
    assert_eq!(oauth2.refresh_token, "remote-refresh-token");
    assert_eq!(
        oauth2.user_id.as_deref(),
        Some("12345"),
        "the lookup that names the login also stores the account's id"
    );
}

/// A first sign-in against a named app makes that app the default when the
/// default holds no credentials, so the next command finds the login
/// without `--app`.
#[tokio::test]
async fn step2_makes_the_first_signed_in_app_the_default() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    auth.token_store
        .add_app("work", "test-client-id", "test-client-secret")
        .unwrap();
    auth.with_app_name("work");
    assert_ne!(auth.token_store.default_app, "work");
    let pending_path = tmp.path().join(".xurl.pending");
    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "work-access",
                "refresh_token": "work-refresh",
                "expires_in": 7200
            }))),
    )
    .await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"id": "12345", "username": "remoteuser"}
            }))),
    )
    .await;
    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "test-auth-code")
        .append_pair("state", &state.state);

    auth.remote_oauth2_step2(&http(), redirect.as_ref(), "", &pending_path)
        .await
        .unwrap();

    assert_eq!(auth.token_store.default_app, "work");
}

#[tokio::test]
async fn step2_with_explicit_username_skips_resolution() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "explicit-token",
                "refresh_token": "explicit-refresh",
                "expires_in": 7200
            }))),
    )
    .await;

    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "test-code")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    let access_token = auth
        .remote_oauth2_step2(&http(), &redirect_url, "explicituser", &pending_path)
        .await
        .unwrap();

    assert_eq!(access_token, "explicit-token");
    assert!(
        auth.token_store()
            .get_oauth2_token("explicituser")
            .is_some()
    );
}

#[tokio::test]
async fn step2_without_prior_step1_returns_error() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    let err = auth
        .remote_oauth2_step2(
            &http(),
            "http://localhost:8080/callback?code=abc&state=xyz",
            "",
            &pending_path,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("PendingStateNotFound"),
        "Expected PendingStateNotFound error, got: {msg}"
    );
}

#[tokio::test]
async fn step2_state_mismatch_returns_error_and_preserves_pending() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();

    let redirect_url = "http://localhost:8080/callback?code=abc&state=wrong-state";

    let err = auth
        .remote_oauth2_step2(&http(), redirect_url, "", &pending_path)
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("StateMismatch"),
        "Expected StateMismatch error, got: {msg}"
    );

    // Pending file should be preserved for retry
    assert!(pending_path.exists());
}

#[tokio::test]
async fn step2_missing_code_parameter_returns_error() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    // URL with state but no code
    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    let err = auth
        .remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("MissingCode"),
        "Expected MissingCode error, got: {msg}"
    );

    // Pending file preserved
    assert!(pending_path.exists());
}

#[tokio::test]
async fn step2_client_id_mismatch_returns_error() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let pending_path = tmp.path().join(".xurl.pending");

    // Create auth with one client_id and do step 1
    let auth1 = create_test_auth(ts.uri(), &tmp);
    auth1.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    // Create auth with a DIFFERENT client_id
    let mut cfg2 = Config::from_overrides(&EnvOverrides::default());
    cfg2.client_id = "different-client-id".to_string();
    cfg2.client_secret = "test-client-secret".to_string();
    cfg2.redirect_uri = "http://localhost:8080/callback".to_string();
    cfg2.auth_url = "https://x.com/i/oauth2/authorize".to_string();
    cfg2.token_url = format!("{}/2/oauth2/token", ts.uri());
    cfg2.api_base_url = ts.uri().to_string();
    cfg2.info_url = format!("{}/2/users/me", ts.uri());
    cfg2.app_name = String::new();
    let file_path2 = tmp.path().join(".xurl2");
    let mut store2 = TokenStore {
        apps: BTreeMap::new(),
        default_app: "default".to_string(),
        file_path: file_path2,
        load_state: xdk::store::LoadState::Loaded,
    };
    store2.apps.insert(
        "default".to_string(),
        App {
            client_id: "different-client-id".to_string(),
            client_secret: "test-client-secret".to_string(),
            default_user: String::new(),
            redirect_uri: String::new(),
            oauth2_tokens: BTreeMap::new(),
            oauth1_token: None,
            bearer_token: None,
            unnamed_oauth2_token: None,
        },
    );
    let mut auth2 = auth_for(&cfg2, store2);

    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "abc")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    let err = auth2
        .remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("AppMismatch"),
        "Expected AppMismatch error, got: {msg}"
    );

    // Pending file preserved
    assert!(pending_path.exists());
}

#[tokio::test]
async fn step2_expired_pending_returns_ttl_error() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    // Manually create a pending file with an old created_at
    let old_state = pending::PendingOAuth2State {
        code_verifier: "verifier".to_string(),
        state: "state".to_string(),
        client_id: "test-client-id".to_string(),
        app_name: String::new(),
        created_at: 0, // epoch = 1970, definitely expired
        scopes: Vec::new(),
    };
    pending::save(&old_state, &pending_path).unwrap();

    let err = auth
        .remote_oauth2_step2(
            &http(),
            "http://localhost:8080/callback?code=abc&state=state",
            "",
            &pending_path,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("PendingStateExpired"),
        "Expected PendingStateExpired error, got: {msg}"
    );

    // Expired file should be cleaned up by load()
    assert!(!pending_path.exists());
}

#[tokio::test]
async fn step2_failed_exchange_preserves_pending_for_retry() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    // Mock a 400 error (expired/revoked code)
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
                "error": "invalid_grant",
                "error_description": "Authorization code expired"
            }))),
    )
    .await;

    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "expired-code")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    let err = auth
        .remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .unwrap_err();

    // Should be a token exchange error
    let msg = err.to_string();
    assert!(
        msg.contains("TokenExchangeError"),
        "Expected TokenExchangeError, got: {msg}"
    );

    // Pending file should be preserved for retry
    assert!(pending_path.exists());
}

/// Step 2 against a store file that exists but does not parse: the store
/// refuses before the code is sent, so the code is not spent and the saved
/// flow is kept. The dry run of the step meets the same refusal.
#[tokio::test]
async fn step2_does_not_spend_the_code_when_the_store_cannot_keep_its_tokens() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");
    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "remote-access-token",
                "refresh_token": "remote-refresh-token",
                "expires_in": 7200
            }))),
    )
    .await;
    let store_path = auth.token_store().file_path.clone();
    std::fs::write(&store_path, "apps: [half an edit").unwrap();
    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "unspent-code")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    let err = auth
        .remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .unwrap_err();

    let spent = ts
        .server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.url.path() == "/2/oauth2/token")
        .count();
    assert_eq!(
        spent, 0,
        "the code was exchanged though its tokens could not be stored: {err:?}"
    );
    assert!(matches!(err, xdk::Error::TokenStore { .. }), "{err:?}");
    assert!(pending_path.exists(), "the flow is kept for the next run");
    let dry_run = Auth::new_with_store_path_and_overrides(
        &create_test_config(ts.uri()),
        &store_path,
        &EnvOverrides::default(),
    );
    let checked = dry_run.check_remote_oauth2_step2(Some(&redirect_url), &pending_path);
    assert!(
        matches!(checked, Err(xdk::Error::TokenStore { .. })),
        "{checked:?}"
    );
}

#[tokio::test]
async fn step1_auth_url_contains_redirect_uri() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    let auth_url = auth.remote_oauth2_step1(&pending_path).unwrap();
    assert!(auth_url.contains("redirect_uri="));
    assert!(auth_url.contains("localhost"));
}

#[tokio::test]
async fn full_round_trip_token_matches_interactive_format() {
    // Verify the token saved by remote flow is identical in structure
    // to what the interactive flow would produce.
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "at-123",
                "refresh_token": "rt-456",
                "expires_in": 7200
            }))),
    )
    .await;

    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"id": "1", "username": "testuser"}
            }))),
    )
    .await;

    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "c")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    auth.remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .unwrap();

    let token = auth
        .token_store()
        .get_oauth2_token("testuser")
        .expect("token should exist");
    let oauth2 = token.oauth2.as_ref().expect("oauth2 payload");

    assert_eq!(oauth2.access_token, "at-123");
    assert_eq!(oauth2.refresh_token, "rt-456");
    assert!(oauth2.expiration_time > 0);
}

// ── Adversarial / Red Team Tests ──────────────────────────────────────

#[tokio::test]
async fn step2_empty_redirect_url_returns_parse_error() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();

    let err = auth
        .remote_oauth2_step2(&http(), "", "", &pending_path)
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("MissingCode") || msg.contains("failed to parse"),
        "Expected parse error for empty URL, got: {msg}"
    );
    // Pending file preserved for retry
    assert!(pending_path.exists());
}

#[tokio::test]
async fn step2_garbage_redirect_url_returns_parse_error() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();

    let err = auth
        .remote_oauth2_step2(&http(), "not a url at all!!!", "", &pending_path)
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("InvalidRedirectURL"),
        "Expected InvalidRedirectURL parse error, got: {msg}"
    );
    assert!(pending_path.exists());
}

/// An embedder matches on the variant, so these are the contract: a request
/// X did not process is not an auth failure, whatever the sign-in was doing.
#[tokio::test]
async fn step2_x_did_not_process_returns_the_library_kind_for_what_happened() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");
    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();
    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "a-code")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(503).set_body_string("<html>unavailable</html>"))
            .up_to_n_times(1),
    )
    .await;
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(
                ResponseTemplate::new(429)
                    .insert_header("x-rate-limit-reset", "4102444800")
                    .set_body_json(serde_json::json!({"title": "Too Many Requests"})),
            ),
    )
    .await;

    let err = auth
        .remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, xdk::Error::Api { status: 503, body, .. } if body.contains("unavailable")),
        "a 5xx keeps its status and body: {err:?}"
    );

    let err = auth
        .remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .unwrap_err();
    assert!(
        matches!(
            &err,
            xdk::Error::Api {
                status: 429,
                reset_at: Some(4_102_444_800),
                ..
            }
        ),
        "a 429 carries the reset its own headers name: {err:?}"
    );
    assert!(pending_path.exists(), "the flow is still good");

    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(common::CLOSED, &tmp);
    let pending_path = tmp.path().join(".xurl.pending");
    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();
    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "a-code")
        .append_pair("state", &state.state);

    let err = auth
        .remote_oauth2_step2(&http(), redirect.as_str(), "", &pending_path)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, xdk::Error::Http { message, .. } if message.contains("TokenExchangeError")),
        "no answer is a transport failure that says what failed: {err:?}"
    );
}

#[tokio::test]
async fn step2_redirect_with_error_param_returns_missing_code() {
    // When the user denies authorization, Twitter redirects with ?error=access_denied
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();

    let err = auth
        .remote_oauth2_step2(&http(),
            "http://localhost:8080/callback?error=access_denied&error_description=The+user+denied+the+request",
            "",
            &pending_path,
        ).await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("MissingState"),
        "Expected MissingState when user denies auth (no state param), got: {msg}"
    );
    assert!(pending_path.exists());
}

#[tokio::test]
async fn step2_token_exchange_200_but_no_access_token() {
    // Twitter returns 200 but with an error body (no access_token field)
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "error": "invalid_request",
                "error_description": "Value passed for the authorization code was invalid."
            }))),
    )
    .await;

    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "bad-code")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    let err = auth
        .remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("TokenExchangeError") && msg.contains("no access_token"),
        "Expected no access_token error, got: {msg}"
    );
    // Pending preserved for retry
    assert!(pending_path.exists());
}

#[tokio::test]
async fn step2_username_resolution_failure_saves_unnamed_and_consumes_pending() {
    // Token exchange succeeds + /2/users/me fails + empty caller ->
    // token persists in the unnamed slot, run_remote_step2 reaches the
    // normal pending::delete success branch, and the access token surfaces
    // to the caller as Ok.
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "good-token",
                "refresh_token": "good-refresh",
                "expires_in": 7200
            }))),
    )
    .await;

    // /2/users/me returns an error
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
                "title": "Unauthorized",
                "status": 401
            }))),
    )
    .await;

    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "good-code")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    let access_token = auth
        .remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .expect("empty-caller + /me-failure path must return Ok with the new access token");
    assert_eq!(access_token, "good-token");

    let token = auth
        .token_store
        .get_oauth2_token_unnamed_for_app("default")
        .expect("unnamed slot populated after /me failure");
    let oauth2 = token.oauth2.as_ref().unwrap();
    assert_eq!(oauth2.access_token, "good-token");
    assert_eq!(oauth2.refresh_token, "good-refresh");

    // Pending file is consumed by run_remote_step2's normal success path
    // because exchange_code_for_token no longer propagates the /me error.
    assert!(
        !pending_path.exists(),
        "pending file should be deleted on the Ok path"
    );
}

#[tokio::test]
async fn exchange_code_for_token_nonempty_username_skips_me_and_saves_named() {
    // When the CLI threads a `USERNAME` positional through to
    // exchange_code_for_token, the function saves under that username and
    // never consults /2/users/me.
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "alice-access",
                "refresh_token": "alice-refresh",
                "expires_in": 7200
            }))),
    )
    .await;
    // Deliberately do NOT mock /2/users/me; any call to it returns 404 from
    // wiremock's default unmatched handler, which would propagate as Err
    // and fail this test if the empty-username branch were taken.

    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "good-code")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    let access_token = auth
        .remote_oauth2_step2(&http(), &redirect_url, "alice", &pending_path)
        .await
        .expect("non-empty username path must succeed without /me");
    assert_eq!(access_token, "alice-access");

    let token = auth
        .token_store
        .get_oauth2_token("alice")
        .expect("token saved under supplied username");
    let oauth2 = token.oauth2.as_ref().unwrap();
    assert_eq!(oauth2.access_token, "alice-access");
    assert_eq!(oauth2.refresh_token, "alice-refresh");

    // Unnamed slot must remain empty on the named path.
    assert!(
        auth.token_store
            .get_oauth2_token_unnamed_for_app("default")
            .is_none(),
        "non-empty username path must not write to the unnamed slot"
    );
}

#[tokio::test]
async fn an_exchanged_token_expires_expires_in_seconds_from_now() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "alice-access",
                "refresh_token": "alice-refresh",
                "expires_in": 3600
            }))),
    )
    .await;

    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "good-code")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();
    let epoch_secs = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    };

    let before = epoch_secs();
    auth.remote_oauth2_step2(&http(), &redirect_url, "alice", &pending_path)
        .await
        .expect("the exchange succeeds");
    let after = epoch_secs();

    let token = auth.token_store.get_oauth2_token("alice").unwrap();
    let expires_at = token.oauth2.as_ref().unwrap().expiration_time;
    assert!(
        (before + 3600..=after + 3600).contains(&expires_at),
        "expires at {expires_at}, answered 3600 s between {before} and {after}"
    );
}

#[tokio::test]
async fn test_exchange_code_for_token_empty_username_me_ok_saves_named() {
    // Empty caller + /me Ok -> token saved under the discovered name;
    // unnamed slot untouched.
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "discovered-access",
                "refresh_token": "discovered-refresh",
                "expires_in": 7200
            }))),
    )
    .await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"id": "42", "username": "discovered"}
            }))),
    )
    .await;

    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "good-code")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    let access_token = auth
        .remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .expect("empty caller + /me Ok must succeed");
    assert_eq!(access_token, "discovered-access");

    let token = auth
        .token_store
        .get_oauth2_token("discovered")
        .expect("token saved under /me-discovered username");
    let oauth2 = token.oauth2.as_ref().unwrap();
    assert_eq!(oauth2.access_token, "discovered-access");
    assert_eq!(oauth2.refresh_token, "discovered-refresh");

    assert!(
        auth.token_store
            .get_oauth2_token_unnamed_for_app("default")
            .is_none(),
        "/me-success path must not touch the unnamed slot"
    );
}

#[tokio::test]
async fn test_exchange_code_for_token_empty_username_me_failure_saves_unnamed() {
    // Empty caller + /me Err -> token saved in the unnamed slot,
    // named map untouched, function returns Ok with the access token.
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();
    let state = pending::load(&pending_path).unwrap();

    let named_before: Vec<String> = auth.token_store.get_oauth2_usernames();

    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "salvage-access",
                "refresh_token": "salvage-refresh",
                "expires_in": 7200
            }))),
    )
    .await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(ResponseTemplate::new(500).set_body_json(serde_json::json!({
                "title": "Server Error",
                "status": 500
            }))),
    )
    .await;

    let mut redirect = Url::parse("http://localhost:8080/callback").unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", "good-code")
        .append_pair("state", &state.state);
    let redirect_url = redirect.to_string();

    let access_token = auth
        .remote_oauth2_step2(&http(), &redirect_url, "", &pending_path)
        .await
        .expect("empty caller + /me Err must still return Ok with the access token");
    assert_eq!(access_token, "salvage-access");

    let token = auth
        .token_store
        .get_oauth2_token_unnamed_for_app("default")
        .expect("unnamed slot populated when /me fails");
    let oauth2 = token.oauth2.as_ref().unwrap();
    assert_eq!(oauth2.access_token, "salvage-access");
    assert_eq!(oauth2.refresh_token, "salvage-refresh");

    let named_after: Vec<String> = auth.token_store.get_oauth2_usernames();
    assert_eq!(
        named_before, named_after,
        "named map keys unchanged when /me fails"
    );
}

// ── CLI E2E tests ─────────────────────────────────────────────────────

/// Registers one credentialed app at `store` so a sign-in has a client id
/// to build its URL from; an empty store now refuses to start the flow.
fn register_app_at(store: &std::path::Path) {
    let mut ts = TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    ts.add_app("myapp", "MYAPP-CLIENT-ID", "MYAPP-SECRET")
        .expect("add_app");
}

#[test]
fn cli_no_browser_without_step_auto_engages_step1() {
    // `--no-browser` without `--step` promotes to step 1: it emits the
    // authorize URL and exits 0 rather than rejecting at usage time.
    // The exact envelope shape is covered by the JSON-mode tests in
    // `cli_tests.rs`; this test asserts the exit code only so it survives
    // text-mode rendering changes. `XURL_TOKEN_STORE` points the child at a
    // tempdir store so the pending state lands beside it.
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    register_app_at(&store);
    let output = common::xr_with_store(&store)
        .args(["auth", "oauth2", "--no-browser"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "expected success; stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn cli_step_without_no_browser_is_not_refused_for_the_flag() {
    let output = common::xr()
        .args(["auth", "oauth2", "--step", "1"])
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("--no-browser"),
        "a typed step needs no --no-browser beside it, got: {stderr}"
    );
}

#[test]
fn cli_step_3_rejected_by_value_parser() {
    let output = common::xr()
        .args(["auth", "oauth2", "--no-browser", "--step", "3"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("not in 1..=2"),
        "Expected range error, got: {stderr}"
    );
}

#[test]
fn cli_step2_without_auth_url_fails() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    register_app_at(&store);
    let output = common::xr_with_store(&store)
        .args(["auth", "oauth2", "--no-browser", "--step", "2"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--auth-url") || stderr.contains("auth-url"),
        "Expected --auth-url required error, got: {stderr}"
    );
}

#[tokio::test]
async fn step2_redirect_url_with_code_but_no_state() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    let pending_path = tmp.path().join(".xurl.pending");

    auth.remote_oauth2_step1(&pending_path).unwrap();

    // URL has a code parameter but no state parameter
    let redirect_url = "http://localhost:8080/callback?code=abc";

    let err = auth
        .remote_oauth2_step2(&http(), redirect_url, "", &pending_path)
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("MissingState"),
        "Expected MissingState error, got: {msg}"
    );

    // Pending file preserved for retry
    assert!(pending_path.exists());
}

#[test]
fn cli_step1_with_auth_url_rejected() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    register_app_at(&store);
    let output = common::xr_with_store(&store)
        .args([
            "auth",
            "oauth2",
            "--no-browser",
            "--step",
            "1",
            "--auth-url",
            "http://example.com",
        ])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--auth-url") && stderr.contains("step 2"),
        "Expected error about --auth-url only for step 2, got: {stderr}"
    );
}

// ── Refresh resilience + get_oauth2_header precedence ────────────

/// Seeds the test auth's token store with an `OAuth2` token under `username`
/// with `expiration_time = 0` so the next `refresh_oauth2_token` call fires
/// the actual refresh POST instead of short-circuiting on the cached token.
fn seed_expired_named_oauth2(auth: &mut Auth, username: &str) {
    auth.token_store
        .save_oauth2_token(username, "old-access", "old-refresh", 0)
        .unwrap();
}

/// An embedder matches on the variant: a refresh X did not process is not an
/// auth failure, and a failed refresh leaves the stored pair as it was.
#[tokio::test]
async fn a_failed_refresh_returns_the_library_kind_for_what_happened() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    seed_expired_named_oauth2(&mut auth, "alice");
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(503).set_body_string("<html>unavailable</html>"))
            .up_to_n_times(1),
    )
    .await;
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(
                ResponseTemplate::new(429)
                    .insert_header("x-rate-limit-reset", "4102444800")
                    .set_body_json(serde_json::json!({"title": "Too Many Requests"})),
            )
            .up_to_n_times(1),
    )
    .await;
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
                "error": "invalid_grant",
                "error_description": "Value passed for the token was invalid."
            }))),
    )
    .await;

    let err = auth
        .refresh_oauth2_token(&http(), "alice")
        .await
        .unwrap_err();
    assert!(
        matches!(&err, xdk::Error::Api { status: 503, body, .. } if body.contains("unavailable")),
        "a 5xx keeps its status and body: {err:?}"
    );
    let err = auth
        .refresh_oauth2_token(&http(), "alice")
        .await
        .unwrap_err();
    assert!(
        matches!(
            &err,
            xdk::Error::Api {
                status: 429,
                reset_at: Some(4_102_444_800),
                ..
            }
        ),
        "a 429 carries the reset its own headers name: {err:?}"
    );
    let err = auth
        .refresh_oauth2_token(&http(), "alice")
        .await
        .unwrap_err();
    assert!(
        matches!(&err, xdk::Error::Auth { message, .. } if message.contains("refused the refresh token")),
        "a refused refresh token is an auth failure that says so: {err:?}"
    );
    let kept = auth
        .token_store
        .get_oauth2_token("alice")
        .and_then(|token| token.oauth2.as_ref())
        .map(|oauth2| oauth2.refresh_token.clone());
    assert_eq!(
        kept.as_deref(),
        Some("old-refresh"),
        "the stored pair stays"
    );

    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(common::CLOSED, &tmp);
    seed_expired_named_oauth2(&mut auth, "alice");
    let err = auth
        .refresh_oauth2_token(&http(), "alice")
        .await
        .unwrap_err();
    assert!(
        matches!(&err, xdk::Error::Http { message, .. } if message.contains("RefreshTokenError")),
        "no answer is a transport failure that says what failed: {err:?}"
    );
}

#[tokio::test]
async fn refresh_with_caller_supplied_username_skips_fetch_username() {
    // Non-empty caller username -> save under that name, never call /me.
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);

    seed_expired_named_oauth2(&mut auth, "alice");

    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "alice-new-access",
                "refresh_token": "alice-new-refresh",
                "expires_in": 7200
            }))),
    )
    .await;
    // Deliberately do NOT mock /2/users/me. Any call to it returns 404 from
    // wiremock's default unmatched handler, which would propagate as Err
    // before this PR; we assert it is never called.

    let access_token = auth.refresh_oauth2_token(&http(), "alice").await.unwrap();
    assert_eq!(access_token, "alice-new-access");

    let token = auth
        .token_store
        .get_oauth2_token("alice")
        .expect("alice token present after refresh");
    let oauth2 = token.oauth2.as_ref().unwrap();
    assert_eq!(oauth2.access_token, "alice-new-access");
    assert_eq!(oauth2.refresh_token, "alice-new-refresh");

    // Unnamed slot untouched.
    assert!(
        auth.token_store
            .get_oauth2_token_unnamed_for_app("default")
            .is_none(),
        "named-caller refresh must not write to the unnamed slot"
    );
}

/// Mounts the refresh grant answering with `access` and `refresh`.
async fn mock_refresh_grant(ts: &TestServer, access: &str, refresh: &str) {
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": access,
                "refresh_token": refresh,
                "expires_in": 7200
            }))),
    )
    .await;
}

/// Mounts `/2/users/me` failing with a 500.
async fn mock_me_failing(ts: &TestServer) {
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(ResponseTemplate::new(500).set_body_json(serde_json::json!({
                "title": "Server Error",
                "status": 500
            }))),
    )
    .await;
}

/// The new pair is minted from the stored one, so it replaces it under the
/// key it is stored under, which is the caller's label and may not be the
/// username X answers with. The lookup adds the account's id.
#[tokio::test]
async fn refresh_with_empty_caller_replaces_the_login_where_it_is_stored() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    seed_expired_named_oauth2(&mut auth, "placeholder");
    mock_refresh_grant(&ts, "discovered-access", "discovered-refresh").await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"id": "999", "username": "discovered"}
            }))),
    )
    .await;

    let access_token = auth.refresh_oauth2_token(&http(), "").await.unwrap();
    assert_eq!(access_token, "discovered-access");

    let token = auth
        .token_store
        .get_oauth2_token("placeholder")
        .expect("the login is still stored under its key");
    let oauth2 = token.oauth2.as_ref().unwrap();
    assert_eq!(oauth2.access_token, "discovered-access");
    assert_eq!(oauth2.refresh_token, "discovered-refresh");
    assert_eq!(oauth2.user_id.as_deref(), Some("999"));
    assert_eq!(
        auth.token_store.get_oauth2_usernames(),
        ["placeholder"],
        "no second entry appears under the username X answered with"
    );
    assert!(
        auth.token_store
            .get_oauth2_token_unnamed_for_app("default")
            .is_none(),
        "a named login never moves to the unnamed slot"
    );
}

/// A lookup that fails costs a named login nothing: the new pair still
/// replaces the old one under its key, and no dead pair is left behind.
#[tokio::test]
async fn refresh_with_empty_caller_and_me_failure_keeps_a_named_login_in_place() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    seed_expired_named_oauth2(&mut auth, "placeholder");
    mock_refresh_grant(&ts, "salvage-access", "salvage-refresh").await;
    mock_me_failing(&ts).await;

    let access_token = auth.refresh_oauth2_token(&http(), "").await.unwrap();
    assert_eq!(access_token, "salvage-access");

    let token = auth
        .token_store
        .get_oauth2_token("placeholder")
        .expect("the login is still stored under its key");
    let oauth2 = token.oauth2.as_ref().unwrap();
    assert_eq!(oauth2.access_token, "salvage-access");
    assert_eq!(oauth2.refresh_token, "salvage-refresh");
    assert!(
        auth.token_store
            .get_oauth2_token_unnamed_for_app("default")
            .is_none(),
        "a named login never moves to the unnamed slot"
    );
}

/// A login stored without a username stays in the unnamed slot when the
/// lookup that would name it fails, holding the new pair.
#[tokio::test]
async fn refresh_of_an_unnamed_login_whose_lookup_fails_stays_unnamed() {
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);
    auth.token_store
        .save_oauth2_token_unnamed_for_app("default", "old-access", "old-refresh", 0)
        .unwrap();
    mock_refresh_grant(&ts, "salvage-access", "salvage-refresh").await;
    mock_me_failing(&ts).await;

    let access_token = auth.refresh_oauth2_token(&http(), "").await.unwrap();
    assert_eq!(access_token, "salvage-access");

    let token = auth
        .token_store
        .get_oauth2_token_unnamed_for_app("default")
        .expect("the unnamed slot holds the new pair");
    let oauth2 = token.oauth2.as_ref().unwrap();
    assert_eq!(oauth2.access_token, "salvage-access");
    assert_eq!(oauth2.refresh_token, "salvage-refresh");
    assert!(auth.token_store.get_oauth2_usernames().is_empty());
}

#[tokio::test]
async fn get_oauth2_header_named_caller_never_uses_unnamed_slot() {
    // Named caller never falls through to the unnamed slot.
    // We seed ONLY the unnamed slot and a fresh-token mock so any successful
    // return would have to come from either named-by-name (miss),
    // get_first_oauth2_token_for_app (miss; named map is empty AND default_user
    // is empty), or the unnamed slot (forbidden for named callers).
    // With all three paths empty/forbidden, the function must fall through
    // to `oauth2_flow`, which will attempt to open a browser and fail in the
    // test environment. We assert the call returns an Err whose message does
    // NOT include the unnamed token's "salvage-bearer" string.
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);

    auth.token_store
        .save_oauth2_token_unnamed_for_app(
            "default",
            "salvage-bearer",
            "salvage-refresh",
            u64::MAX, // not expired
        )
        .unwrap();

    let result = auth.get_oauth2_header(&http(), "alice").await;
    let err = result.expect_err(
        "named caller with no named token must NOT return the unnamed slot's Bearer; \
         it must trigger the OAuth2 flow (which fails in the test env)",
    );
    let msg = err.to_string();
    assert!(
        !msg.contains("salvage-bearer"),
        "named caller leaked the unnamed slot's access token: {msg}"
    );

    // Unnamed slot untouched.
    let still = auth
        .token_store
        .get_oauth2_token_unnamed_for_app("default")
        .expect("unnamed slot still populated");
    assert_eq!(
        still.oauth2.as_ref().unwrap().access_token,
        "salvage-bearer"
    );
    let _ = ts;
}

#[tokio::test]
async fn get_oauth2_header_empty_caller_with_default_user_returns_default_user_token_not_unnamed() {
    // Empty caller + default_user + unnamed populated -> default_user wins.
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);

    auth.token_store
        .save_oauth2_token("alice", "alice-bearer", "alice-refresh", u64::MAX)
        .unwrap();
    auth.token_store
        .set_default_user("default", "alice")
        .unwrap();
    auth.token_store
        .save_oauth2_token_unnamed_for_app("default", "unnamed-bearer", "unnamed-refresh", u64::MAX)
        .unwrap();

    let header = auth.get_oauth2_header(&http(), "").await.unwrap();
    assert_eq!(
        header, "Bearer alice-bearer",
        "default_user must outrank the unnamed slot"
    );
    let _ = ts;
}

#[tokio::test]
async fn get_oauth2_header_empty_caller_no_named_uses_unnamed() {
    // Empty caller + no named token + no default_user + unnamed populated
    // -> return the unnamed slot's Bearer.
    let ts = TestServer::new().await;
    let tmp = TempDir::new().unwrap();
    let mut auth = create_test_auth(ts.uri(), &tmp);

    auth.token_store
        .save_oauth2_token_unnamed_for_app(
            "default",
            "only-unnamed-bearer",
            "only-unnamed-refresh",
            u64::MAX,
        )
        .unwrap();

    let header = auth.get_oauth2_header(&http(), "").await.unwrap();
    assert_eq!(
        header, "Bearer only-unnamed-bearer",
        "empty-caller falls back to unnamed when no named tokens exist"
    );
    let _ = ts;
}
