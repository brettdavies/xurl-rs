//! A client built from a credential held in code, with no store file and no
//! environment variable, performs reads and hands rotated OAuth2 tokens to
//! the registered hook.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

use xdk::Error;
use xdk::api::Client;
use xdk::api::auth_matrix::WireScheme;
use xdk::auth::{BoxError, OAuth1Credential, OAuth2Credential, OnTokenRefreshed};
use xdk::store::TokenStore;

fn me_body() -> serde_json::Value {
    serde_json::json!({"data": {"id": "1", "name": "Alice", "username": "alice"}})
}

fn search_body() -> serde_json::Value {
    serde_json::json!({"data": [{"id": "7", "text": "hello"}]})
}

async fn mount_me(server: &MockServer, bearer: &str) {
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .and(header("Authorization", format!("Bearer {bearer}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(me_body()))
        .mount(server)
        .await;
}

async fn mount_refresh(server: &MockServer, expected_calls: u64) {
    Mock::given(method("POST"))
        .and(path("/2/oauth2/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": "new-at",
            "refresh_token": "new-rt",
            "expires_in": 7200
        })))
        .expect(expected_calls)
        .mount(server)
        .await;
}

async fn received(server: &MockServer) -> Vec<Request> {
    server.received_requests().await.unwrap_or_default()
}

fn header_value(request: &Request, name: &str) -> Option<String> {
    request
        .headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

fn oauth2(expires_at: Option<SystemTime>) -> OAuth2Credential {
    OAuth2Credential {
        client_id: "cid".to_string(),
        client_secret: "csec".to_string(),
        access_token: "old-at".to_string(),
        refresh_token: Some("old-rt".to_string()),
        expires_at,
    }
}

fn expired_oauth2() -> OAuth2Credential {
    oauth2(Some(SystemTime::now() - Duration::from_secs(60)))
}

fn live_oauth2() -> OAuth2Credential {
    oauth2(Some(SystemTime::now() + Duration::from_secs(3600)))
}

fn oauth1() -> OAuth1Credential {
    OAuth1Credential {
        consumer_key: "ck".to_string(),
        consumer_secret: "cs".to_string(),
        access_token: "at".to_string(),
        token_secret: "ts".to_string(),
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// Records every credential the client hands it.
#[derive(Clone, Default)]
struct Recorder {
    seen: Arc<Mutex<Vec<OAuth2Credential>>>,
}

impl OnTokenRefreshed for Recorder {
    fn on_token_refreshed<'a>(
        &'a self,
        credential: &'a OAuth2Credential,
    ) -> Pin<Box<dyn Future<Output = Result<(), BoxError>> + Send + 'a>> {
        Box::pin(async move {
            self.seen.lock().unwrap().push(credential.clone());
            Ok(())
        })
    }
}

/// Fails every persistence attempt the way a full disk would.
struct FailingSink;

impl OnTokenRefreshed for FailingSink {
    fn on_token_refreshed<'a>(
        &'a self,
        _credential: &'a OAuth2Credential,
    ) -> Pin<Box<dyn Future<Output = Result<(), BoxError>> + Send + 'a>> {
        Box::pin(async { Err("disk full".into()) })
    }
}

// ── Credentials in code ────────────────────────────────────────────────

#[tokio::test]
async fn a_bearer_token_in_code_performs_a_read() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/tweets/search/recent"))
        .and(header("Authorization", "Bearer app-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(search_body()))
        .expect(1)
        .mount(&server)
        .await;

    let client = Client::builder()
        .bearer("app-token")
        .base_url(server.uri())
        .build()
        .expect("a bearer token is a complete credential");

    let posts = client
        .search_posts("hello", 10)
        .send()
        .await
        .expect("the read completes");
    assert_eq!(posts.data[0].id, "7");
}

#[tokio::test]
async fn an_oauth2_pair_in_code_performs_a_read() {
    let server = MockServer::start().await;
    mount_me(&server, "old-at").await;

    let client = Client::builder()
        .oauth2(live_oauth2())
        .base_url(server.uri())
        .token_url(crate::common::CLOSED_TOKEN_URL)
        .build()
        .unwrap();

    let me = client.get_me().send().await.expect("the read completes");
    assert_eq!(me.data.username, "alice");
}

#[tokio::test]
async fn oauth1_credentials_in_code_sign_the_read() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(me_body()))
        .mount(&server)
        .await;

    let client = Client::builder()
        .oauth1(oauth1())
        .base_url(server.uri())
        .build()
        .unwrap();

    client.get_me().send().await.expect("the read completes");

    let requests = received(&server).await;
    let authorization = header_value(&requests[0], "Authorization").expect("signed");
    assert!(
        authorization.starts_with("OAuth ") && authorization.contains("oauth_consumer_key=\"ck\""),
        "an OAuth1 signature carries the consumer key: {authorization}"
    );
}

#[tokio::test]
async fn an_explicit_scheme_on_the_call_overrides_the_preference_order() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/tweets/search/recent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(search_body()))
        .mount(&server)
        .await;

    let client = Client::builder()
        .bearer("app-token")
        .oauth2(live_oauth2())
        .base_url(server.uri())
        .token_url(crate::common::CLOSED_TOKEN_URL)
        .build()
        .unwrap();

    client.search_posts("hello", 10).send().await.unwrap();
    client
        .search_posts("hello", 10)
        .auth(WireScheme::App)
        .send()
        .await
        .unwrap();

    let requests = received(&server).await;
    assert_eq!(
        header_value(&requests[0], "Authorization").as_deref(),
        Some("Bearer old-at"),
        "OAuth2 wins the auto-detect order"
    );
    assert_eq!(
        header_value(&requests[1], "Authorization").as_deref(),
        Some("Bearer app-token"),
        "an explicit scheme is honored"
    );
}

#[tokio::test]
async fn a_builder_with_no_credential_is_a_validation_error() {
    let err = Client::builder()
        .base_url(crate::common::CLOSED)
        .build()
        .expect_err("nothing to send as");
    assert!(
        matches!(
            err,
            Error::Validation {
                rule: "no-credential",
                ..
            }
        ),
        "{err:?}"
    );
}

// ── A failed refresh of a credential held in code ─────────────────

/// An embedder's credential refreshes through the same reading of the token
/// endpoint's answer, so a 5xx is the `Error::Api` any request meets.
#[tokio::test]
async fn a_refresh_x_could_not_answer_is_the_error_any_request_meets() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/2/oauth2/token"))
        .respond_with(ResponseTemplate::new(503).set_body_string("unavailable"))
        .mount(&server)
        .await;

    let client = Client::builder()
        .oauth2(expired_oauth2())
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();

    let err = client.get_me().send().await.expect_err("the refresh fails");
    assert!(
        matches!(&err, Error::Api { status: 503, .. }),
        "got {err:?}"
    );
}

/// An answer that is no OAuth refusal, such as a proxy's 404 page, did not
/// come from a token endpoint that processed the grant, so it is the
/// `Error::Api` any request meets rather than a refused refresh token.
#[tokio::test]
async fn a_refresh_answered_with_no_oauth_refusal_is_the_error_any_request_meets() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/2/oauth2/token"))
        .respond_with(ResponseTemplate::new(404).set_body_string("<html>Not Found</html>"))
        .expect(1)
        .mount(&server)
        .await;

    let client = Client::builder()
        .oauth2(expired_oauth2())
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();

    let err = client.get_me().send().await.expect_err("the refresh fails");
    assert!(
        matches!(&err, Error::Api { status: 404, body, .. } if body == "<html>Not Found</html>"),
        "the token endpoint's own 404, not the API's: {err:?}"
    );
    assert_eq!(
        received(&server).await.len(),
        1,
        "only the refresh went out"
    );
}

/// A 403 that is no OAuth refusal at the token endpoint is not the 403 of an
/// API request: the token URL or a proxy in front of it is what to look at.
#[tokio::test]
async fn a_refresh_answered_403_is_the_token_endpoints_forbidden() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/2/oauth2/token"))
        .respond_with(ResponseTemplate::new(403).set_body_string("<html>Forbidden</html>"))
        .expect(1)
        .mount(&server)
        .await;

    let client = Client::builder()
        .oauth2(expired_oauth2())
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();

    let err = client.get_me().send().await.expect_err("the refresh fails");
    assert!(
        matches!(&err, Error::TokenEndpointForbidden { body } if body == "<html>Forbidden</html>"),
        "the token endpoint's own 403, not the API's: {err:?}"
    );
    assert_eq!(
        received(&server).await.len(),
        1,
        "only the refresh went out"
    );
}

/// A 400 or a 401 with no RFC 6749 section 5.2 error code is no refusal of the
/// credential: X's handler names its error, so the answer came from something
/// in front of it. A JSON `error` outside the six codes counts the same way,
/// on any status.
#[tokio::test]
async fn a_refresh_answered_with_no_oauth_error_code_is_the_token_endpoints_unexpected_status() {
    for (status, body) in [
        (400, ""),
        (400, "<html>Bad Request</html>"),
        (400, r#"{"error":"Something went wrong at the proxy"}"#),
        (401, ""),
        (401, "<html>Unauthorized</html>"),
        (401, r#"{"error":"invalid_token"}"#),
        (418, r#"{"error":"teapot"}"#),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .expect(1)
            .mount(&server)
            .await;

        let client = Client::builder()
            .oauth2(expired_oauth2())
            .base_url(server.uri())
            .token_url(format!("{}/2/oauth2/token", server.uri()))
            .build()
            .unwrap();

        let err = client.get_me().send().await.expect_err("the refresh fails");
        assert!(
            matches!(&err, Error::TokenEndpointUnexpected { status: got, .. } if *got == status),
            "{status} {body}: {err:?}"
        );
    }
}

/// A body whose `error` is one of the six codes refuses on a 400, a 401, and
/// any status but a 5xx or a 429.
#[tokio::test]
async fn a_refresh_answered_with_an_oauth_error_code_is_a_refusal() {
    for (status, code) in [
        (400, "invalid_request"),
        (400, "invalid_client"),
        (400, "invalid_grant"),
        (400, "unauthorized_client"),
        (400, "unsupported_grant_type"),
        (400, "invalid_scope"),
        (401, "invalid_client"),
        (418, "invalid_grant"),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/2/oauth2/token"))
            .respond_with(
                ResponseTemplate::new(status).set_body_json(serde_json::json!({
                    "error": code,
                    "error_description": "as the token endpoint put it",
                })),
            )
            .expect(1)
            .mount(&server)
            .await;

        let client = Client::builder()
            .oauth2(expired_oauth2())
            .base_url(server.uri())
            .token_url(format!("{}/2/oauth2/token", server.uri()))
            .build()
            .unwrap();

        let err = client.get_me().send().await.expect_err("the refresh fails");
        assert!(
            matches!(&err, Error::Auth { message, .. } if message.contains(code)),
            "{status} {code}: {err:?}"
        );
    }
}

/// The builder supplies the token URL here, so the error states the fact and
/// names no environment variable an embedder never set.
#[tokio::test]
async fn a_token_url_no_request_can_go_to_is_named_without_an_env_var() {
    let client = Client::builder()
        .oauth2(expired_oauth2())
        .base_url("http://127.0.0.1:1")
        .token_url("not-a-url")
        .build()
        .unwrap();

    let err = client.get_me().send().await.expect_err("the refresh fails");
    let Error::InvalidUrl { message, .. } = &err else {
        panic!("got {err:?}");
    };
    assert!(message.contains("'not-a-url'"), "{message}");
    assert!(!message.contains("TOKEN_URL"), "{message}");
}

// ── Refresh and the hook ───────────────────────────────────────────────

#[tokio::test]
async fn a_refresh_delivers_the_rotated_pair_and_expiry_to_the_hook() {
    let server = MockServer::start().await;
    mount_refresh(&server, 1).await;
    mount_me(&server, "new-at").await;
    let recorder = Recorder::default();

    let client = Client::builder()
        .oauth2(expired_oauth2())
        .on_token_refreshed(recorder.clone())
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();

    let before = SystemTime::now();
    client
        .get_me()
        .send()
        .await
        .expect("the refreshed read completes");

    let seen = recorder.seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "one rotation, one delivery");
    let rotated = &seen[0];
    assert_eq!(rotated.access_token, "new-at");
    assert_eq!(rotated.refresh_token.as_deref(), Some("new-rt"));
    assert_eq!(rotated.client_id, "cid");
    assert_eq!(rotated.client_secret, "csec");
    let expires_at = rotated.expires_at.expect("the response carried expires_in");
    let lower = before + Duration::from_secs(7200);
    let upper = SystemTime::now() + Duration::from_secs(7200);
    assert!(
        expires_at >= lower && expires_at <= upper,
        "expiry is now plus expires_in"
    );
}

#[tokio::test]
async fn the_store_backed_hook_persists_the_rotated_pair() {
    let server = MockServer::start().await;
    mount_refresh(&server, 1).await;
    mount_me(&server, "new-at").await;

    let tmp = TempDir::new().unwrap();
    let store_path = tmp.path().join(".xurl");
    let mut store = TokenStore::new_with_path(store_path.to_str().unwrap());
    store.add_app("main", "cid", "csec").unwrap();
    store
        .save_oauth2_token_for_app("main", "alice", "old-at", "old-rt", 0)
        .unwrap();

    let client = Client::builder()
        .oauth2(expired_oauth2())
        .on_token_refreshed(store)
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();

    client
        .get_me()
        .send()
        .await
        .expect("the refreshed read completes");

    let reloaded = TokenStore::new_with_path(store_path.to_str().unwrap());
    let token = reloaded
        .get_oauth2_token_for_app("main", "alice")
        .and_then(|t| t.oauth2.clone())
        .expect("alice's token survives the rotation");
    assert_eq!(token.access_token, "new-at");
    assert_eq!(token.refresh_token, "new-rt");
    assert!(
        token.expiration_time > now_secs() + 7000,
        "the stored expiry is the rotated one: {}",
        token.expiration_time
    );
}

#[tokio::test]
async fn a_failing_hook_fails_the_request_and_keeps_the_new_token() {
    let server = MockServer::start().await;
    mount_refresh(&server, 1).await;
    mount_me(&server, "new-at").await;

    let client = Client::builder()
        .oauth2(expired_oauth2())
        .on_token_refreshed(FailingSink)
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();

    let err = client
        .get_me()
        .send()
        .await
        .expect_err("the triggering request fails");
    match &err {
        Error::TokenStore { message, .. } => {
            assert!(message.contains("disk full"), "{message}");
        }
        other => panic!("expected Error::TokenStore, got {other:?}"),
    }

    client
        .get_me()
        .send()
        .await
        .expect("a retry uses the installed token without a second refresh");
}

#[tokio::test]
async fn an_expired_token_without_a_refresh_token_is_an_auth_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(me_body()))
        .expect(0)
        .mount(&server)
        .await;

    let mut credential = expired_oauth2();
    credential.refresh_token = None;
    let client = Client::builder()
        .oauth2(credential)
        .base_url(server.uri())
        .token_url(crate::common::CLOSED_TOKEN_URL)
        .build()
        .unwrap();

    let err = client.get_me().send().await.expect_err("nothing to send");
    assert!(matches!(err, Error::Auth { .. }), "{err:?}");
}

#[tokio::test]
async fn concurrent_calls_on_an_expired_token_refresh_once() {
    let server = MockServer::start().await;
    mount_refresh(&server, 1).await;
    mount_me(&server, "new-at").await;

    let client = Client::builder()
        .oauth2(expired_oauth2())
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();

    let (a, b, c) = tokio::join!(
        client.get_me().send(),
        client.get_me().send(),
        client.get_me().send()
    );
    assert!(a.is_ok() && b.is_ok() && c.is_ok(), "{a:?} {b:?} {c:?}");
}

// ── Per-call options ───────────────────────────────────────────────────

#[tokio::test]
async fn a_user_supplied_x_b3_flags_header_wins_over_trace_on_the_call() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(me_body()))
        .mount(&server)
        .await;

    let client = Client::builder()
        .oauth2(live_oauth2())
        .base_url(server.uri())
        .token_url(crate::common::CLOSED_TOKEN_URL)
        .build()
        .unwrap();

    client
        .get_me()
        .trace(true)
        .header("X-B3-Flags", "0")
        .send()
        .await
        .expect("request must succeed with user-supplied X-B3-Flags + trace");

    let requests = received(&server).await;
    let flags: Vec<String> = requests[0]
        .headers
        .get_all("X-B3-Flags")
        .iter()
        .filter_map(|v| v.to_str().ok().map(str::to_owned))
        .collect();
    assert_eq!(
        flags,
        vec!["0".to_string()],
        "user-supplied X-B3-Flags must win over trace=true append"
    );
}

#[tokio::test]
async fn trace_on_the_call_sends_the_x_b3_flags_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .and(header("X-B3-Flags", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(me_body()))
        .expect(1)
        .mount(&server)
        .await;

    let client = Client::builder()
        .oauth2(live_oauth2())
        .base_url(server.uri())
        .token_url(crate::common::CLOSED_TOKEN_URL)
        .build()
        .unwrap();

    client.get_me().trace(true).send().await.unwrap();
}

#[tokio::test]
async fn a_pagination_token_reaches_list_calls_only() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/tweets/search/recent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(search_body()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(me_body()))
        .mount(&server)
        .await;

    let client = Client::builder()
        .oauth2(live_oauth2())
        .base_url(server.uri())
        .token_url(crate::common::CLOSED_TOKEN_URL)
        .build()
        .unwrap();

    client
        .search_posts("hello", 10)
        .pagination_token("page-2")
        .send()
        .await
        .unwrap();
    client
        .get_me()
        .pagination_token("page-2")
        .send()
        .await
        .unwrap();

    let requests = received(&server).await;
    assert!(
        requests[0]
            .url
            .query()
            .unwrap_or("")
            .ends_with("pagination_token=page-2"),
        "a list call carries the cursor last: {}",
        requests[0].url
    );
    assert!(
        requests[1]
            .url
            .query()
            .is_none_or(|q| !q.contains("pagination_token")),
        "a single-item call ignores the cursor: {}",
        requests[1].url
    );
}

#[tokio::test]
async fn a_call_timeout_overrides_the_client_bound() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(me_body())
                .set_delay(Duration::from_millis(400)),
        )
        .mount(&server)
        .await;

    let client = Client::builder()
        .oauth2(live_oauth2())
        .base_url(server.uri())
        .token_url(crate::common::CLOSED_TOKEN_URL)
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap();

    let err = client
        .get_me()
        .timeout(Duration::from_millis(50))
        .send()
        .await
        .expect_err("the per-call bound fires first");
    assert!(matches!(err, Error::Http { .. }), "{err:?}");
}

// ── Review follow-ups: hook scoping, unauthenticated calls, cursor breadth ──

#[tokio::test]
async fn the_scoped_store_hook_persists_into_the_named_app_not_the_default() {
    let server = MockServer::start().await;
    mount_refresh(&server, 1).await;
    mount_me(&server, "new-at").await;

    let tmp = TempDir::new().unwrap();
    let store_path = tmp.path().join(".xurl");
    let mut store = TokenStore::new_with_path(store_path.to_str().unwrap());
    store.add_app("main", "cid", "csec").unwrap();
    store
        .save_oauth2_token_for_app("main", "alice", "main-at", "main-rt", 0)
        .unwrap();
    store.add_app("other", "cid", "csec").unwrap();
    store
        .save_oauth2_token_for_app("other", "bob", "old-at", "old-rt", 0)
        .unwrap();
    store.set_default_app("main").unwrap();

    let client = Client::builder()
        .oauth2(expired_oauth2())
        .on_token_refreshed(store.refresh_hook_for("other"))
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();

    client
        .get_me()
        .send()
        .await
        .expect("the refreshed read completes");

    let reloaded = TokenStore::new_with_path(store_path.to_str().unwrap());
    let bob = reloaded
        .get_oauth2_token_for_app("other", "bob")
        .and_then(|t| t.oauth2.clone())
        .expect("bob's token survives");
    assert_eq!(
        bob.access_token, "new-at",
        "the named app received the rotation"
    );
    let alice = reloaded
        .get_oauth2_token_for_app("main", "alice")
        .and_then(|t| t.oauth2.clone())
        .expect("alice's token survives");
    assert_eq!(
        alice.access_token, "main-at",
        "the default app is untouched"
    );
}

/// A pair with no spent refresh token to match lands where the next lookup
/// reads: on the app's default user, else on its first stored login.
#[tokio::test]
async fn a_pair_with_no_spent_token_lands_on_the_default_user_else_the_first_login() {
    let tmp = TempDir::new().unwrap();
    let store_path = tmp.path().join(".xurl");
    let mut store = TokenStore::new_with_path(store_path.to_str().unwrap());
    for app in ["with-default", "without-default"] {
        store.add_app(app, "cid", "csec").unwrap();
        for user in ["alice", "bob"] {
            store
                .save_oauth2_token_for_app(app, user, "old-at", "old-rt", 0)
                .unwrap();
        }
    }
    store.set_default_user("with-default", "bob").unwrap();
    let credential = OAuth2Credential {
        access_token: "new-at".to_string(),
        refresh_token: Some("new-rt".to_string()),
        ..live_oauth2()
    };

    for app in ["with-default", "without-default"] {
        store
            .refresh_hook_for(app)
            .on_token_refreshed(&credential)
            .await
            .expect("the pair is stored");
    }

    let reloaded = TokenStore::new_with_path(store_path.to_str().unwrap());
    let access = |app: &str, user: &str| {
        reloaded
            .get_oauth2_token_for_app(app, user)
            .and_then(|t| t.oauth2.clone())
            .expect("the login is stored")
            .access_token
    };
    assert_eq!(access("with-default", "bob"), "new-at");
    assert_eq!(access("with-default", "alice"), "old-at");
    assert_eq!(access("without-default", "alice"), "new-at");
    assert_eq!(access("without-default", "bob"), "old-at");
}

#[tokio::test]
async fn no_auth_on_a_call_sends_no_authorization_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(me_body()))
        .mount(&server)
        .await;

    let client = Client::builder()
        .oauth2(live_oauth2())
        .base_url(server.uri())
        .token_url(crate::common::CLOSED_TOKEN_URL)
        .build()
        .unwrap();

    client.get_me().no_auth(true).send().await.unwrap();

    let requests = received(&server).await;
    assert!(
        header_value(&requests[0], "Authorization").is_none(),
        "an unauthenticated call carries no Authorization header"
    );
}

/// Every list shortcut sends the cursor; every single-item shortcut drops
/// it. A new list endpoint that forgets `.paginated()` fails here.
#[tokio::test]
async fn the_pagination_token_reaches_every_list_call_and_no_other() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": []})))
        .mount(&server)
        .await;
    let client = Client::builder()
        .oauth2(live_oauth2())
        .base_url(server.uri())
        .token_url(crate::common::CLOSED_TOKEN_URL)
        .build()
        .unwrap();

    macro_rules! probe {
        ($name:literal, $call:expr) => {{
            // Decoding may fail against the catch-all body; only the wire matters.
            let _ = $call.pagination_token("PROBE").send().await;
            let last = received(&server).await.pop().expect("a request was sent");
            (
                $name,
                last.url
                    .query()
                    .is_some_and(|q| q.ends_with("pagination_token=PROBE")),
            )
        }};
    }

    let lists = [
        probe!("search_posts", client.search_posts("q", 10)),
        probe!("get_timeline", client.get_timeline("1", 10)),
        probe!("get_mentions", client.get_mentions("1", 10)),
        probe!("get_bookmarks", client.get_bookmarks("1", 10)),
        probe!("get_liked_posts", client.get_liked_posts("1", 10)),
        probe!("get_dm_events", client.get_dm_events(10)),
        probe!("get_following", client.get_following("1", 10)),
        probe!("get_followers", client.get_followers("1", 10)),
        probe!("get_muted", client.get_muted("1", 10)),
        probe!("get_blocked", client.get_blocked("1", 10)),
    ];
    let singles = [
        probe!("get_me", client.get_me()),
        probe!("lookup_user", client.lookup_user("alice")),
        probe!("read_post", client.read_post("1")),
        probe!("get_usage", client.get_usage()),
        probe!("get_usage_credits", client.get_usage_credits()),
    ];

    let missing: Vec<_> = lists
        .iter()
        .filter(|(_, sent)| !sent)
        .map(|(n, _)| n)
        .collect();
    let leaked: Vec<_> = singles
        .iter()
        .filter(|(_, sent)| *sent)
        .map(|(n, _)| n)
        .collect();
    assert!(
        missing.is_empty(),
        "list calls that dropped the cursor: {missing:?}"
    );
    assert!(
        leaked.is_empty(),
        "single-item calls that sent a cursor: {leaked:?}"
    );
}

#[tokio::test]
async fn builder_user_agent_replaces_the_library_default() {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/2/tweets/search/recent"))
        .and(wiremock::matchers::header("User-Agent", "embedder/1.2.3"))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": []})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let client = xdk::api::Client::builder()
        .bearer("app-only-token")
        .base_url(server.uri())
        .user_agent("embedder/1.2.3")
        .build()
        .expect("client builds");
    client
        .search_posts("rust", 10)
        .send()
        .await
        .expect("the mock matched the embedder's User-Agent");
}

/// A server that answers every request on a connection with an empty page,
/// counting the connections it accepts.
async fn connection_counting_server() -> (String, Arc<AtomicUsize>) {
    const ANSWER: &[u8] =
        b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 11\r\n\r\n{\"data\":[]}";
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("local addr"));
    let accepted = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&accepted);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            count.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut chunk = [0u8; 4096];
                while let Ok(read @ 1..) = socket.read(&mut chunk).await {
                    request.extend_from_slice(&chunk[..read]);
                    if request.ends_with(b"\r\n\r\n") {
                        request.clear();
                        if socket.write_all(ANSWER).await.is_err() {
                            return;
                        }
                    }
                }
            });
        }
    });
    (url, accepted)
}

/// A client sends all its requests through one connection pool, so a second
/// request goes out on the connection the first opened.
#[tokio::test]
async fn a_second_request_reuses_the_clients_connection() {
    let (url, connections) = connection_counting_server().await;
    let client = xdk::api::Client::builder()
        .bearer("app-only-token")
        .base_url(url)
        .build()
        .expect("client builds");

    for _ in 0..2 {
        client
            .search_posts("rust", 10)
            .send()
            .await
            .expect("the server answers");
    }

    assert_eq!(connections.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn the_client_remembers_the_last_rate_limit_window() {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/2/tweets/search/recent"))
        .respond_with(
            wiremock::ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"data": []}))
                .insert_header("x-rate-limit-limit", "450")
                .insert_header("x-rate-limit-remaining", "449")
                .insert_header("x-rate-limit-reset", "1758067200"),
        )
        .mount(&server)
        .await;

    let client = xdk::api::Client::builder()
        .bearer("app-only-token")
        .base_url(server.uri())
        .build()
        .expect("client builds");
    assert!(
        client.last_rate_limit().is_none(),
        "no window before the first response"
    );
    client
        .search_posts("rust", 10)
        .send()
        .await
        .expect("mock read");
    let window = client
        .last_rate_limit()
        .expect("the response headers were recorded");
    assert_eq!(window.limit, Some(450));
    assert_eq!(window.remaining, Some(449));
    assert_eq!(window.reset_at, Some(1_758_067_200));
}

#[tokio::test]
async fn a_refresh_response_without_a_refresh_token_keeps_the_one_in_hand() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/2/oauth2/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": "new-at",
            "expires_in": 7200
        })))
        .expect(1)
        .mount(&server)
        .await;
    mount_me(&server, "new-at").await;
    let recorder = Recorder::default();

    let client = Client::builder()
        .oauth2(expired_oauth2())
        .on_token_refreshed(recorder.clone())
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();
    client
        .get_me()
        .send()
        .await
        .expect("the refreshed read completes");

    let seen = recorder.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].access_token, "new-at");
    assert_eq!(
        seen[0].refresh_token,
        expired_oauth2().refresh_token,
        "a response that omits refresh_token means keep the one in hand"
    );
}

// ── The store hook writes the rotated pair over the login that minted it ──

/// A store with `main` (client `cid`, alice signed in) and `other` (client
/// `cid2`, bob signed in), `main` the default.
fn two_apps_with_their_own_clients(store_path: &std::path::Path) -> TokenStore {
    let mut store = TokenStore::new_with_path(store_path.to_str().unwrap());
    store.add_app("main", "cid", "csec").unwrap();
    store
        .save_oauth2_token_for_app("main", "alice", "old-at", "old-rt", 0)
        .unwrap();
    store.add_app("other", "cid2", "csec2").unwrap();
    store
        .save_oauth2_token_for_app("other", "bob", "bob-at", "bob-rt", 0)
        .unwrap();
    store.set_default_app("main").unwrap();
    store
}

/// The hook built from the store follows the default app, and another
/// process makes `other` the default before the refresh. The pair `cid`
/// minted from alice's token is not `other`'s: written there, it would
/// replace bob's login with a token `other`'s client cannot refresh.
#[tokio::test]
async fn the_store_hook_leaves_an_app_whose_client_did_not_mint_the_pair() {
    let server = MockServer::start().await;
    mount_refresh(&server, 1).await;
    mount_me(&server, "new-at").await;
    let tmp = TempDir::new().unwrap();
    let store_path = tmp.path().join(".xurl");
    let store = two_apps_with_their_own_clients(&store_path);
    let client = Client::builder()
        .oauth2(expired_oauth2())
        .on_token_refreshed(store)
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();
    TokenStore::new_with_path(store_path.to_str().unwrap())
        .set_default_app("other")
        .unwrap();

    let result = client.get_me().send().await;

    let reloaded = TokenStore::new_with_path(store_path.to_str().unwrap());
    let bob = reloaded
        .get_oauth2_token_for_app("other", "bob")
        .and_then(|t| t.oauth2.clone())
        .expect("bob's login is still stored");
    assert_eq!(
        (bob.access_token.as_str(), bob.refresh_token.as_str()),
        ("bob-at", "bob-rt"),
        "bob's login keeps its own pair"
    );
    assert!(
        matches!(result, Err(Error::TokenStore { .. })),
        "the unwritten pair fails the request: {result:?}"
    );
}

/// The default user's login was cleared, which leaves the app's default
/// user naming no login. A request with no user name is then sent as the
/// app's first login, bob, so the pair it rotates is bob's, and the next
/// load reads it there.
#[tokio::test]
async fn the_store_hook_writes_where_a_request_with_no_user_reads() {
    let server = MockServer::start().await;
    mount_refresh(&server, 1).await;
    mount_me(&server, "new-at").await;
    let tmp = TempDir::new().unwrap();
    let store_path = tmp.path().join(".xurl");
    let mut store = TokenStore::new_with_path(store_path.to_str().unwrap());
    store.add_app("main", "cid", "csec").unwrap();
    store
        .save_oauth2_token_for_app("main", "alice", "alice-at", "alice-rt", 0)
        .unwrap();
    store.set_default_user("main", "alice").unwrap();
    store
        .save_oauth2_token_for_app("main", "bob", "old-at", "old-rt", 0)
        .unwrap();
    store.clear_oauth2_token_for_app("main", "alice").unwrap();
    let client = Client::builder()
        .oauth2(expired_oauth2())
        .on_token_refreshed(store)
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();

    client
        .get_me()
        .send()
        .await
        .expect("the refreshed read completes");

    let reloaded = TokenStore::new_with_path(store_path.to_str().unwrap());
    let bob = reloaded
        .get_oauth2_token_for_app("main", "bob")
        .and_then(|t| t.oauth2.clone())
        .expect("bob's login is stored");
    assert_eq!(bob.refresh_token, "new-rt", "the rotated pair is bob's");
    assert!(
        reloaded.get_oauth2_token_for_app("main", "alice").is_none(),
        "the cleared login stays cleared"
    );
}

/// Another process clears the app's only login while a client built from it
/// runs. The pair rotated from the cleared login's token does not bring it
/// back, under its name or unnamed.
#[tokio::test]
async fn the_store_hook_leaves_a_cleared_login_cleared() {
    let server = MockServer::start().await;
    mount_refresh(&server, 1).await;
    mount_me(&server, "new-at").await;
    let tmp = TempDir::new().unwrap();
    let store_path = tmp.path().join(".xurl");
    let mut store = TokenStore::new_with_path(store_path.to_str().unwrap());
    store.add_app("main", "cid", "csec").unwrap();
    store
        .save_oauth2_token_for_app("main", "alice", "old-at", "old-rt", 0)
        .unwrap();
    let client = Client::builder()
        .oauth2(expired_oauth2())
        .on_token_refreshed(store.refresh_hook_for("main"))
        .base_url(server.uri())
        .token_url(format!("{}/2/oauth2/token", server.uri()))
        .build()
        .unwrap();
    TokenStore::new_with_path(store_path.to_str().unwrap())
        .clear_oauth2_token_for_app("main", "alice")
        .unwrap();

    let result = client.get_me().send().await;

    let reloaded = TokenStore::new_with_path(store_path.to_str().unwrap());
    let main = reloaded.resolve_app("main");
    assert!(
        main.oauth2_tokens.is_empty() && main.unnamed_oauth2_token.is_none(),
        "the cleared login stays cleared"
    );
    assert!(
        matches!(result, Err(Error::TokenStore { .. })),
        "the unwritten pair fails the request: {result:?}"
    );
}
