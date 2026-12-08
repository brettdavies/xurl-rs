//! Ported from Go: api/client_test.go + api/endpoints_test.go
//!                  + api/shortcuts_test.go + api/media_test.go
//!
//! Tests the core API client, request building, response parsing,
//! streaming endpoint detection, shortcut commands, and media upload.
//!
//! Uses wiremock for mock HTTP servers on the test's own runtime.

use std::collections::BTreeMap;

use rstest::rstest;
use tempfile::TempDir;
use tracing::instrument::WithSubscriber;
use wiremock::matchers::{method, path, path_regex, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use std::collections::HashMap;

use xdk::api::auth_matrix::{Endpoint, endpoints};
use xdk::api::{
    self, Client, RequestOptions, RequestTarget, extract_media_id, extract_segment_index,
    is_media_append_request, is_streaming_endpoint,
};
use xdk::auth::Auth;
use xdk::config::Config;
use xdk::store::{App, OAuth1Token, OAuth2Token, Token, TokenStore, TokenType};

use crate::common;
use crate::common::captured::Captured;

// ── Mock server helper ─────────────────────────────────────────────────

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

    /// Returns the number of requests this mock server has received across
    /// all registered mocks. The auth-enforcement tests read it to assert
    /// that fail-fast validation rejects before any network I/O happens.
    async fn received_request_count(&self) -> usize {
        self.server
            .received_requests()
            .await
            .map(|v| v.len())
            .unwrap_or(0)
    }

    /// Returns the values of a given header from every received request, in
    /// arrival order. Each inner `Vec<String>` collects all values for that
    /// header on a single request (HTTP allows multiple headers with the same
    /// name; the Authorization-double-header bug surfaces here as a vec with
    /// two entries).
    async fn received_header_values(&self, name: &str) -> Vec<Vec<String>> {
        let lookup = name.to_string();
        self.server
            .received_requests()
            .await
            .map(|reqs| {
                reqs.into_iter()
                    .map(|r| {
                        r.headers
                            .get_all(&lookup)
                            .iter()
                            .filter_map(|v| v.to_str().ok().map(str::to_owned))
                            .collect::<Vec<_>>()
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

// ── Test helpers ───────────────────────────────────────────────────────

/// Builds an `Auth` on the temp-dir store it will carry, so construction never
/// resolves the real `~/.xurl`.
fn auth_for(cfg: &Config, token_store: TokenStore) -> Auth {
    let store_path = token_store.file_path.clone();
    Auth::new_with_store_path_and_overrides(cfg, &store_path, &crate::common::offline())
        .with_token_store(token_store)
}

fn create_test_config(base_url: &str) -> Config {
    // `Config` has `pub(crate)` resolver fields that external callers cannot
    // name in a struct literal; start from `Config::from_overrides(&offline())`, which reads
    // no environment and names only closed endpoints, and assign the public fields
    // explicitly. The resolver fields are overwritten when the `Auth` is
    // built downstream.
    let mut cfg = Config::from_overrides(&crate::common::offline());
    cfg.client_id = "test-client-id".to_string();
    cfg.client_secret = "test-client-secret".to_string();
    cfg.redirect_uri = "http://localhost:8080/callback".to_string();
    cfg.api_base_url = base_url.to_string();
    cfg.info_url = format!("{base_url}/2/users/me");
    cfg.app_name = String::new();
    cfg
}

fn create_mock_auth_with_bearer(base_url: &str) -> (Auth, TempDir) {
    let cfg = create_test_config(base_url);
    let tmp = TempDir::new().expect("temp dir");
    let file_path = tmp.path().join(".xurl");

    let mut store = TokenStore {
        apps: BTreeMap::new(),
        default_app: "default".to_string(),
        file_path,
        load_state: xdk::store::LoadState::Loaded,
    };
    store.apps.insert(
        "default".to_string(),
        App {
            client_id: "test-client-id".to_string(),
            client_secret: "test-client-secret".to_string(),
            default_user: String::new(),
            redirect_uri: String::new(),
            oauth2_tokens: BTreeMap::new(),
            oauth1_token: None,
            bearer_token: Some(Token {
                token_type: TokenType::Bearer,
                bearer: Some("test-bearer-token".to_string()),
                oauth2: None,
                oauth1: None,
            }),
            unnamed_oauth2_token: None,
        },
    );

    let auth = auth_for(&cfg, store);
    (auth, tmp)
}

fn create_mock_auth_with_oauth1(base_url: &str) -> (Auth, TempDir) {
    let cfg = create_test_config(base_url);
    let tmp = TempDir::new().expect("temp dir");
    let file_path = tmp.path().join(".xurl");

    let mut store = TokenStore {
        apps: BTreeMap::new(),
        default_app: "default".to_string(),
        file_path,
        load_state: xdk::store::LoadState::Loaded,
    };
    store.apps.insert(
        "default".to_string(),
        App {
            client_id: String::new(),
            client_secret: String::new(),
            default_user: String::new(),
            redirect_uri: String::new(),
            oauth2_tokens: BTreeMap::new(),
            oauth1_token: Some(Token {
                token_type: TokenType::Oauth1,
                bearer: None,
                oauth2: None,
                oauth1: Some(OAuth1Token {
                    access_token: "at".to_string(),
                    token_secret: "ts".to_string(),
                    consumer_key: "ck".to_string(),
                    consumer_secret: "cs".to_string(),
                    user_id: None,
                    account_username: None,
                    display_name: None,
                }),
            }),
            bearer_token: None,
            unnamed_oauth2_token: None,
        },
    );

    let auth = auth_for(&cfg, store);
    (auth, tmp)
}

fn create_mock_auth_with_oauth2(base_url: &str) -> (Auth, TempDir) {
    let cfg = create_test_config(base_url);
    let tmp = TempDir::new().expect("temp dir");
    let file_path = tmp.path().join(".xurl");

    let future_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3600;

    let mut store = TokenStore {
        apps: BTreeMap::new(),
        default_app: "default".to_string(),
        file_path,
        load_state: xdk::store::LoadState::Loaded,
    };
    let mut app = App {
        client_id: "cid".to_string(),
        client_secret: "csec".to_string(),
        default_user: "testuser".to_string(),
        redirect_uri: String::new(),
        oauth2_tokens: BTreeMap::new(),
        oauth1_token: None,
        bearer_token: None,
        unnamed_oauth2_token: None,
    };
    app.oauth2_tokens.insert(
        "testuser".to_string(),
        Token {
            token_type: TokenType::Oauth2,
            bearer: None,
            oauth2: Some(OAuth2Token {
                access_token: "valid-access-token".to_string(),
                refresh_token: "refresh".to_string(),
                expiration_time: future_epoch,
                user_id: None,
                account_username: None,
                display_name: None,
            }),
            oauth1: None,
        },
    );
    store.apps.insert("default".to_string(), app);

    let auth = auth_for(&cfg, store);
    (auth, tmp)
}

/// Fixture with all three credentials stored on the default app. Under
/// endpoint-aware auto-detect, callers exercising a non-auth-centric
/// concern (request shape, error mapping, response parsing) can opt into
/// this fixture and stay agnostic about which scheme the matrix picks for
/// any given `(method, path)` — the intersection always resolves.
fn create_mock_auth_with_all_methods(base_url: &str) -> (Auth, TempDir) {
    let cfg = create_test_config(base_url);
    let tmp = TempDir::new().expect("temp dir");
    let file_path = tmp.path().join(".xurl");

    let future_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3600;

    let mut store = TokenStore {
        apps: BTreeMap::new(),
        default_app: "default".to_string(),
        file_path,
        load_state: xdk::store::LoadState::Loaded,
    };
    let mut app = App {
        client_id: "cid".to_string(),
        client_secret: "csec".to_string(),
        default_user: "testuser".to_string(),
        redirect_uri: String::new(),
        oauth2_tokens: BTreeMap::new(),
        oauth1_token: Some(Token {
            token_type: TokenType::Oauth1,
            bearer: None,
            oauth2: None,
            oauth1: Some(OAuth1Token {
                access_token: "at".to_string(),
                token_secret: "ts".to_string(),
                consumer_key: "ck".to_string(),
                consumer_secret: "cs".to_string(),
                user_id: None,
                account_username: None,
                display_name: None,
            }),
        }),
        bearer_token: Some(Token {
            token_type: TokenType::Bearer,
            bearer: Some("test-bearer-token".to_string()),
            oauth2: None,
            oauth1: None,
        }),
        unnamed_oauth2_token: None,
    };
    app.oauth2_tokens.insert(
        "testuser".to_string(),
        Token {
            token_type: TokenType::Oauth2,
            bearer: None,
            oauth2: Some(OAuth2Token {
                access_token: "valid-access-token".to_string(),
                refresh_token: "refresh".to_string(),
                expiration_time: future_epoch,
                user_id: None,
                account_username: None,
                display_name: None,
            }),
            oauth1: None,
        },
    );
    store.apps.insert("default".to_string(), app);

    let auth = auth_for(&cfg, store);
    (auth, tmp)
}

/// Builds a `RequestTarget::Template` from a path with no params or query,
/// so a call site spells only the path.
fn target_path(path: &str) -> RequestTarget {
    RequestTarget::Template {
        path: path.to_string(),
        path_params: HashMap::new(),
        query: Vec::new(),
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// api/endpoints_test.go — TestIsStreamingEndpoint
// ═══════════════════════════════════════════════════════════════════════════

#[rstest]
#[case("https://api.x.com/2/tweets/search/stream", true)]
#[case("/2/tweets/search/recent", false)]
fn test_is_streaming_endpoint(#[case] endpoint: &str, #[case] expected: bool) {
    let result = is_streaming_endpoint(endpoint);
    assert_eq!(
        result, expected,
        "is_streaming_endpoint({endpoint:?}) should return {expected}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// api/shortcuts_test.go — resolve_post_id / resolve_username
// ═══════════════════════════════════════════════════════════════════════════

#[rstest]
#[case("1234567890", "1234567890")]
#[case("https://x.com/user/status/1234567890", "1234567890")]
#[case("https://twitter.com/user/status/9876543210", "9876543210")]
#[case("https://x.com/user/status/111?s=20", "111")]
#[case("  1234567890  ", "1234567890")]
#[case("https://x.com/user", "https://x.com/user")]
#[case("https://x.com/user/status", "https://x.com/user/status")]
#[case("https://x.com/status/123", "123")]
fn test_resolve_post_id(#[case] input: &str, #[case] expected: &str) {
    assert_eq!(api::resolve_post_id(input), expected);
}

#[test]
fn config_default_timeout_carries_through_apiclient_new() {
    // Regression guard for the runner-to-Client timeout plumbing: the value
    // on `Config::http_timeout_secs` must drive `Client::timeout_secs()`.
    let mut cfg = create_test_config("http://127.0.0.1:9");
    cfg.http_timeout_secs = 7;
    let (auth, _tmp) = create_mock_auth_with_all_methods("http://127.0.0.1:9");
    let client = Client::new(&cfg, auth).expect("client builds");
    assert_eq!(client.timeout_secs(), 7);
}

// ═══════════════════════════════════════════════════════════════════════════
// Auth header routing tests
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_get_auth_header_oauth1() {
    let (auth, _tmp) = create_mock_auth_with_oauth1(crate::common::CLOSED);
    let header = auth
        .get_oauth1_header("GET", "https://api.x.com/2/users/me", None)
        .unwrap();
    assert!(header.starts_with("OAuth "));
    assert!(header.contains("oauth_consumer_key"));
}

#[tokio::test]
async fn test_get_auth_header_oauth2() {
    let (mut auth, _tmp) = create_mock_auth_with_oauth2(crate::common::CLOSED);
    let header = auth
        .get_oauth2_header(&reqwest::Client::new(), "testuser")
        .await
        .unwrap();
    assert!(
        header.starts_with("Bearer "),
        "Expected Bearer header, got: {header}"
    );
}

#[test]
fn test_get_auth_header_bearer() {
    let (auth, _tmp) = create_mock_auth_with_bearer(crate::common::CLOSED);
    let header = auth.get_bearer_token_header().unwrap();
    assert_eq!(header, "Bearer test-bearer-token");
}

/// An env-supplied bearer counts as the `app` scheme during auto-detect, so
/// a shortcut against an empty store resolves it instead of reporting that
/// no authentication method is available.
#[tokio::test]
async fn test_env_bearer_counts_as_app_scheme_on_empty_store() {
    use wiremock::matchers::header;
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .and(header("Authorization", "Bearer env-bearer-value"))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                serde_json::json!({"data":[{"id":"1","text":"hello"}],"meta":{"result_count":1}}),
            ))
            .expect(1),
    )
    .await;
    let mut cfg = create_test_config(ts.uri());
    cfg.client_id = String::new();
    cfg.client_secret = String::new();
    let tmp = TempDir::new().expect("temp dir");
    let store_path = tmp.path().join(".xurl");
    let overrides = xdk::config::EnvOverrides {
        bearer_token: Some("env-bearer-value".to_string()),
        ..common::offline()
    };
    let auth = Auth::new_with_store_path_and_overrides(&cfg, &store_path, &overrides);
    let client = Client::new(&cfg, auth).expect("client builds");

    let resp = client
        .search_posts("hello", 10)
        .send()
        .await
        .expect("env bearer must satisfy auto-detect on an empty store");
    assert_eq!(resp.meta.as_ref().unwrap().result_count, Some(1));
}

#[tokio::test]
async fn test_reply_to_post() {
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/tweets"))
            .respond_with(
                ResponseTemplate::new(201)
                    .set_body_json(serde_json::json!({"data":{"id":"88888","text":"nice!"}})),
            ),
    )
    .await;
    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let resp = client
        .reply_to_post("123", "nice!", &[])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.data.id, "88888");
    let sent = ts.server.received_requests().await.expect("recorded");
    let body: serde_json::Value = serde_json::from_slice(&sent[0].body).expect("a JSON body");
    assert!(
        body.get("media").is_none(),
        "a reply with no media names none: {body}"
    );
}

#[tokio::test]
async fn test_read_post() {
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET")).and(path_regex(r"/2/tweets/123.*")).respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data":{"id":"123","text":"existing post","public_metrics":{"like_count":5}}})),
        ),
    ).await;
    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let resp = client.read_post("123").send().await.unwrap();
    assert_eq!(resp.data.id, "123");
    assert_eq!(resp.data.text, "existing post");
}

/// A read of one list, DM event, or post asks X for every field `xr` shows.
#[tokio::test]
async fn a_single_read_asks_for_the_fields_it_shows() {
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({}))),
    )
    .await;
    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    // Decoding the empty answer may fail; only the request matters.
    let _ = client.get_list("1").send().await;
    let _ = client.get_dm_event("1").send().await;
    let _ = client.read_post("1").send().await;

    let sent = ts.server.received_requests().await.expect("recorded");
    let wanted: [&[(&str, &str)]; 3] = [
        &[(
            "list.fields",
            "created_at,description,follower_count,id,member_count,name,private",
        )],
        &[
            ("dm_event.fields", "created_at,dm_conversation_id,text"),
            ("expansions", "sender_id"),
            ("user.fields", "username,name"),
        ],
        &[
            (
                "post.fields",
                "created_at,public_metrics,conversation_id,entities,attachments",
            ),
            (
                "expansions",
                "author_id,in_reply_to_user_id,referenced_posts",
            ),
            ("user.fields", "username,name,verified"),
        ],
    ];
    assert_eq!(sent.len(), wanted.len());
    for (request, fields) in sent.iter().zip(wanted) {
        for (name, value) in fields {
            assert!(
                request
                    .url
                    .query_pairs()
                    .any(|(sent_name, sent_value)| sent_name == *name && sent_value == *value),
                "{name}={value} is not in {}",
                request.url
            );
        }
    }
}

/// The `max_results` range the vendored spec declares for `endpoint`.
fn spec_count_range(spec: &serde_json::Value, endpoint: &Endpoint) -> (i64, i64) {
    let schema = spec["paths"][endpoint.path][endpoint.method.to_lowercase()]["parameters"]
        .as_array()
        .and_then(|params| params.iter().find(|param| param["name"] == "max_results"))
        .map(|param| &param["schema"])
        .unwrap_or_else(|| panic!("{} declares no max_results", endpoint.path));
    (
        schema["minimum"].as_i64().expect("a minimum"),
        schema["maximum"].as_i64().expect("a maximum"),
    )
}

/// X answers 400 to a `max_results` outside the range it documents, so a list
/// shortcut whose endpoint has a floor above 1 sends the nearest count inside
/// it. The ranges come from the vendored spec, so a spec refresh that moves
/// one fails here.
#[tokio::test]
async fn a_list_shortcut_sends_a_count_inside_the_range_x_documents() {
    let spec = common::load_spec();
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path_regex("^/2/"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"data": [], "meta": {"result_count": 0}})),
            ),
    )
    .await;
    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    for endpoint in [
        endpoints::SEARCH_POSTS,
        endpoints::GET_MENTIONS,
        endpoints::GET_LIKED_POSTS,
    ] {
        let (min, max) = spec_count_range(&spec, &endpoint);
        for (asked, expected) in [(1, min), (1000, max)] {
            let call = match endpoint.path {
                path if path == endpoints::SEARCH_POSTS.path => client.search_posts("q", asked),
                path if path == endpoints::GET_MENTIONS.path => client.get_mentions("42", asked),
                _ => client.get_liked_posts("42", asked),
            };
            call.send().await.expect("the mock answers every list");
            let requests = ts
                .server
                .received_requests()
                .await
                .expect("recording is on");
            let sent = requests
                .last()
                .expect("one request")
                .url
                .query_pairs()
                .find(|(key, _)| key == "max_results")
                .map(|(_, value)| value.into_owned());
            assert_eq!(
                sent,
                Some(expected.to_string()),
                "{} asked for {asked}",
                endpoint.path
            );
        }
    }
}

/// Threads `Call::pagination_token` through to the
/// `pagination_token` query parameter on the search URL — wiremock asserts
/// the parameter is present and carries the URL-decoded token.
#[tokio::test]
async fn test_search_posts_threads_pagination_token() {
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .and(query_param("pagination_token", "next_abc_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                serde_json::json!({"data":[{"id":"2","text":"page2"}],"meta":{"result_count":1}}),
            )),
    )
    .await;
    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let resp = client
        .search_posts("golang", 10)
        .pagination_token("next_abc_token")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.data.first().unwrap().id, "2");
}

/// X's 200 for a lookup it answers with one `errors` entry of `problem` per
/// value and no `data`.
fn errors_only(problem: &str, values: &[&str]) -> ResponseTemplate {
    let errors: Vec<serde_json::Value> = values
        .iter()
        .map(|value| {
            serde_json::json!({
                "value": value,
                "detail": format!("Could not find user with usernames: [{value}]."),
                "title": "Not Found Error",
                "resource_type": "user",
                "type": format!("https://api.x.com/2/problems/{problem}")
            })
        })
        .collect();
    ResponseTemplate::new(200).set_body_json(serde_json::json!({"errors": errors}))
}

#[tokio::test]
async fn a_lookup_by_handle_that_finds_no_account_names_the_first_handle() {
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/by/username/ghost"))
            .respond_with(errors_only("resource-not-found", &["ghost"])),
    )
    .await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/by"))
            .and(query_param("usernames", "ghost,phantom"))
            .respond_with(errors_only("resource-not-found", &["ghost", "phantom"])),
    )
    .await;
    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let one = client.lookup_user("@ghost").send().await.unwrap_err();
    let several = client
        .lookup_users_by_username(&["@ghost", "phantom"])
        .send()
        .await
        .unwrap_err();

    for err in [one, several] {
        assert!(
            matches!(&err, xdk::Error::AccountNotFound { account, .. } if account == "ghost"),
            "{err:?}"
        );
        assert_eq!(err.kind(), "not-found");
        assert_eq!(err.exit_code(), 4);
    }
}

/// An errors-only answer that is not a handle lookup finding nothing reads
/// as its problem type: an id lookup that finds nothing, and a handle
/// lookup X refuses for another reason.
#[tokio::test]
async fn any_other_errors_only_answer_reads_as_its_problem_type() {
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users"))
            .and(query_param("ids", "12"))
            .respond_with(errors_only("resource-not-found", &["12"])),
    )
    .await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/by/username/locked"))
            .respond_with(errors_only("not-authorized-for-resource", &["locked"])),
    )
    .await;
    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let by_id = client.lookup_users_by_id(&["12"]).send().await.unwrap_err();
    let refused = client.lookup_user("locked").send().await.unwrap_err();

    assert!(by_id.is_api(), "{by_id:?}");
    assert_eq!(by_id.kind(), "not-found");
    assert!(refused.is_api(), "{refused:?}");
    assert_eq!(refused.kind(), "forbidden");
}

// ═══════════════════════════════════════════════════════════════════════════
// api/media_test.go — Media tests
// ═══════════════════════════════════════════════════════════════════════════

#[rstest]
#[case("/2/media/upload/123456/append", "123456")]
#[case("/2/media/upload/123456/finalize", "123456")]
#[case("/2/media/upload?command=STATUS&media_id=123456", "123456")]
#[case("/2/media/upload/initialize", "")]
#[case("/2/media/upload", "")]
#[case("api.x.com/2/media/upload/123456/append", "123456")]
#[case("api.x.com/2/media/upload/123456/finalize", "123456")]
#[case("api.x.com/2/media/upload?command=STATUS&media_id=123456", "123456")]
#[case("https://api.x.com/2/tweets?media_id=5", "")]
#[case("", "")]
fn test_extract_media_id(#[case] url: &str, #[case] expected: &str) {
    assert_eq!(extract_media_id(url), expected);
}

#[rstest]
#[case(r#"{"segment_index": "1"}"#, Some("1"))]
fn test_extract_segment_index(#[case] data: &str, #[case] expected: Option<&str>) {
    assert_eq!(extract_segment_index(data).as_deref(), expected);
}

#[rstest]
#[case("/2/media/upload/123/append", "file.jpg", true)]
#[case("/2/media/upload/initialize", "file.jpg", false)]
fn test_is_media_append_request(
    #[case] url: &str,
    #[case] media_file: &str,
    #[case] expected: bool,
) {
    assert_eq!(is_media_append_request(url, media_file), expected);
}

#[test]
fn test_extract_media_id_with_extra_path() {
    let result = extract_media_id("/2/media/upload/999/append/extra");
    assert_eq!(result, "999");
}

#[tokio::test]
async fn test_get_usage_rejects_oauth_only_app() {
    // /2/usage/tweets accepts only Bearer per the spec. An app that only
    // holds OAuth1 credentials hits the empty-intersection path and
    // surfaces AuthMethodMismatch rather than attempting OAuth1.
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/usage/tweets"))
            .respond_with(ResponseTemplate::new(200)),
    )
    .await;
    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_oauth1(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let err = client.get_usage().send().await.unwrap_err();
    match err {
        xdk::Error::AuthMethodMismatch(mismatch) => {
            let xdk::error::AuthMismatch {
                endpoint,
                supported,
                available_in_app,
                ..
            } = *mismatch;
            assert_eq!(endpoint, "/2/usage/tweets");
            assert_eq!(supported, vec!["app"]);
            assert_eq!(available_in_app, Some(vec!["oauth1".to_string()]));
        }
        other => panic!("expected AuthMethodMismatch, got {other:?}"),
    }
}

#[tokio::test]
async fn redteam_get_me_no_data_field() {
    // API returns errors-only 200 with no data field
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"errors": [{"message": "forbidden"}]})),
            ),
    )
    .await;
    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let result = client.get_me().send().await;
    let err = result.unwrap_err();
    assert!(err.is_api(), "an errors-only 200 is X's refusal: {err:?}");
    assert_eq!(
        err.kind(),
        "invalid-request",
        "an errors-only 200 with no problem type reads as a refused request: {err}"
    );
}

#[tokio::test]
async fn redteam_like_post_extra_fields_on_action() {
    // Action confirmation with extra unknown fields
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/users/42/likes"))
            .and(wiremock::matchers::body_json(
                serde_json::json!({"tweet_id": "123"}),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"liked": true, "pending_follow": false},
                "rate_limit_remaining": 99
            }))),
    )
    .await;
    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let resp = client.like_post("42", "123").send().await.unwrap();
    assert!(resp.data.liked);
    // Unknown fields captured, not lost
    assert_eq!(resp.data.extra["pending_follow"], false);
    assert_eq!(resp.extra["rate_limit_remaining"], 99);
}

#[tokio::test]
async fn user_supplied_authorization_replaces_xurl_auth_on_multipart_request() {
    use xdk::api::MultipartOptions;

    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("POST"))
            .and(path("/2/media/upload"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"data": {"id": "media-1"}})),
            ),
    )
    .await;

    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let mp_opts = MultipartOptions {
        request: RequestOptions {
            method: "POST".to_string(),
            target: target_path("/2/media/upload"),
            headers: vec!["Authorization: Bearer multipart-user-token".to_string()],
            ..Default::default()
        },
        form_fields: HashMap::new(),
        file_field: "media".to_string(),
        file_path: String::new(),
        file_name: "x.jpg".to_string(),
        file_data: b"fake-jpeg".to_vec(),
    };

    let log = Captured::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(move || writer.clone())
        .finish();
    client
        .send_multipart_request(&mp_opts)
        .with_subscriber(subscriber)
        .await
        .expect("multipart request must succeed with user-supplied Authorization");

    let log = log.text();
    assert!(
        log.contains(r#"header="Authorization""#),
        "the replaced default is reported:\n{log}"
    );
    let auths = ts.received_header_values("Authorization").await;
    assert_eq!(auths.len(), 1, "expected exactly one received request");
    assert_eq!(
        auths[0],
        vec!["Bearer multipart-user-token".to_string()],
        "multipart path must honor user-supplied Authorization — got {:?}",
        auths[0]
    );
}

#[tokio::test]
async fn user_supplied_user_agent_replaces_xurl_value_on_stream_request() {
    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/stream"))
            .respond_with(ResponseTemplate::new(200).set_body_string("data: hello\n\n")),
    )
    .await;

    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");
    assert_eq!(
        client
            .build_url_public(&target_path("/2/tweets/search/stream"))
            .expect("the target renders"),
        format!("{}/2/tweets/search/stream", ts.uri())
    );

    let opts = RequestOptions {
        method: "GET".to_string(),
        target: target_path("/2/tweets/search/stream"),
        headers: vec!["User-Agent: streamer/1.0".to_string()],
        ..Default::default()
    };
    client
        .stream_request(&opts)
        .await
        .expect("stream request must succeed with user-supplied User-Agent");

    let uas = ts.received_header_values("User-Agent").await;
    assert_eq!(
        uas[0],
        vec!["streamer/1.0".to_string()],
        "stream path must honor user-supplied User-Agent — got {:?}",
        uas[0]
    );
}

#[tokio::test]
async fn redteam_api_error_401_gives_auth_exit_code() {
    // Verify the full pipeline: HTTP 401 → Api { status: 401 } → EXIT_AUTH_REQUIRED
    use xdk::error::exit_code_for_error;

    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_json(serde_json::json!({"detail": "Unauthorized"})),
            ),
    )
    .await;

    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let err = client.get_me().send().await.unwrap_err();
    assert_eq!(
        exit_code_for_error(&err),
        xdk::error::EXIT_AUTH_REQUIRED,
        "401 should map to EXIT_AUTH_REQUIRED"
    );
}

#[tokio::test]
async fn redteam_api_error_429_gives_rate_limit_exit_code() {
    use xdk::error::exit_code_for_error;

    let ts = TestServer::new().await;
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(
                ResponseTemplate::new(429)
                    .set_body_json(serde_json::json!({"detail": "Too Many Requests"})),
            ),
    )
    .await;

    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_all_methods(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let err = client.get_me().send().await.unwrap_err();
    assert_eq!(
        exit_code_for_error(&err),
        xdk::error::EXIT_RATE_LIMITED,
        "429 should map to EXIT_RATE_LIMITED"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Auth-enforcement integration tests
// ═══════════════════════════════════════════════════════════════════════════
//
// These exercise the fail-fast validator wired into `send_request` /
// `send_multipart_request` / `stream_request`. The matrix says
// `POST /2/media/upload` accepts OAuth2 (`media.write`) + OAuth1 but not
// Bearer — so `--auth app` against that endpoint must reject before any
// network I/O. The wiremock server is set up to log all traffic so we can
// assert "zero requests received" for the reject case.

/// Explicit mismatch.
///
/// Bearer-only app, `--auth app`, `POST /2/media/upload`. The validator
/// must short-circuit with `Error::AuthMethodMismatch` carrying the
/// explicit-mismatch shape (`requested = Some("app")`,
/// `available_in_app = None`), and wiremock must observe zero requests.
#[tokio::test]
async fn u6_ae1_explicit_mismatch_app_against_media_upload() {
    let ts = TestServer::new().await;
    // No mocks mounted intentionally — if the validator failed to reject
    // and the request leaked through, wiremock would return 404 and the
    // request count would tick to 1, breaking the assertion.
    let cfg = create_test_config(ts.uri());
    let (auth, _tmp) = create_mock_auth_with_bearer(ts.uri());
    let client = Client::new(&cfg, auth).expect("client builds");

    let err = client
        .send_request(&RequestOptions {
            method: "POST".to_string(),
            target: target_path("/2/media/upload"),
            auth_type: "app".to_string(),
            ..Default::default()
        })
        .await
        .unwrap_err();

    match &err {
        xdk::Error::AuthMethodMismatch(mismatch) => {
            let xdk::error::AuthMismatch {
                endpoint,
                method,
                requested,
                supported,
                available_in_app,
                ..
            } = &**mismatch;
            assert_eq!(endpoint, "/2/media/upload");
            assert_eq!(method, "POST");
            assert_eq!(requested.as_deref(), Some("app"));
            assert_eq!(supported, &vec!["oauth2".to_string(), "oauth1".to_string()]);
            assert!(
                available_in_app.is_none(),
                "explicit-mismatch shape must leave `available_in_app` at None"
            );
        }
        other => panic!("expected AuthMethodMismatch, got {other:?}"),
    }

    // Exit-code surface: 2 (`EX_USAGE`-aligned `EXIT_AUTH_MISMATCH`).
    assert_eq!(err.exit_code(), 2, "exit code must be EXIT_AUTH_MISMATCH");
    assert_eq!(err.kind(), "auth-method-mismatch");

    // Fail-fast invariant: zero traffic reached the mock server.
    assert_eq!(
        ts.received_request_count().await,
        0,
        "validator must reject BEFORE any HTTP I/O"
    );
}

/// An app with zero stored credentials surfaces
/// `AuthRequired` (exit 77, "log in first"), not `AuthMethodMismatch`
/// (exit 2, "wrong credential"). The empty-intersection branch fires only
/// when the user has SOMETHING stored that happens not to overlap.
#[tokio::test]
async fn u7_no_stored_credentials_returns_auth_required() {
    let ts = TestServer::new().await;
    let cfg = create_test_config(ts.uri());
    let tmp = TempDir::new().expect("temp dir");
    let auth = auth_for(
        &cfg,
        TokenStore {
            apps: BTreeMap::new(),
            default_app: "default".to_string(),
            file_path: tmp.path().join(".xurl"),
            load_state: xdk::store::LoadState::Loaded,
        },
    );
    let client = Client::new(&cfg, auth).expect("client builds");

    let err = client
        .send_request(&RequestOptions {
            method: "POST".to_string(),
            target: RequestTarget::Template {
                path: "/2/media/upload/initialize".to_string(),
                path_params: HashMap::new(),
                query: Vec::new(),
            },
            ..Default::default()
        })
        .await
        .unwrap_err();

    // Surfaces as Auth (kind "auth-required", exit 77) per the semantic
    // distinction: no creds at all ≠ wrong creds.
    assert_eq!(err.kind(), "auth-required");
    assert_eq!(err.exit_code(), 77);
}

// ═══════════════════════════════════════════════════════════════════════════
// The transport keeps what it received
// ═══════════════════════════════════════════════════════════════════════════

mod transport_keeps_what_it_received {
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use wiremock::matchers::{method, path};
    use wiremock::{Mock, ResponseTemplate};
    use xdk::Error;
    use xdk::api::{Client, RequestOptions};
    use xdk::error::NextAction;

    use super::{TestServer, create_mock_auth_with_all_methods, create_test_config, target_path};
    use crate::common::bounded::within;

    const PATH: &str = "/2/tweets/search/recent";

    fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_secs()
    }

    fn request() -> RequestOptions {
        RequestOptions {
            method: "GET".to_string(),
            target: target_path(PATH),
            auth_type: "app".to_string(),
            ..RequestOptions::default()
        }
    }

    /// A client over `ts`, waiting on a rate limit up to `max_wait` when set.
    fn client(ts: &TestServer, max_wait: Option<Duration>) -> (Client, tempfile::TempDir) {
        let mut cfg = create_test_config(ts.uri());
        cfg.rate_limit_max_wait = max_wait;
        let (auth, tmp) = create_mock_auth_with_all_methods(ts.uri());
        (Client::new(&cfg, auth).expect("client builds"), tmp)
    }

    fn too_many_requests() -> ResponseTemplate {
        ResponseTemplate::new(429).set_body_json(serde_json::json!({
            "title": "Too Many Requests", "status": 429
        }))
    }

    async fn requests(ts: &TestServer) -> usize {
        ts.received_request_count().await
    }

    #[tokio::test]
    async fn an_error_body_that_is_not_json_is_the_api_errors_body() {
        let page = "<html><body><h1>502 Bad Gateway</h1></body></html>";
        for (answered, sent, reported) in [(502, page, page), (503, "", "{}")] {
            let ts = TestServer::new().await;
            ts.mount(
                Mock::given(method("GET"))
                    .and(path(PATH))
                    .respond_with(ResponseTemplate::new(answered).set_body_string(sent)),
            )
            .await;
            let (client, _tmp) = client(&ts, None);

            let error = client
                .send_request(&request())
                .await
                .expect_err("an error status is an error");

            let Error::Api { status, body, .. } = &error else {
                panic!("expected an API error, got {error:?}");
            };
            assert_eq!(*status, answered);
            assert_eq!(body, reported);
            assert_eq!(error.to_string(), reported);
        }
    }

    #[tokio::test]
    async fn a_429_carries_the_reset_its_own_response_named() {
        let ts = TestServer::new().await;
        let reset = now_secs() + 30;
        ts.mount(Mock::given(method("GET")).and(path(PATH)).respond_with(
            too_many_requests().insert_header("x-rate-limit-reset", reset.to_string()),
        ))
        .await;
        let (client, _tmp) = client(&ts, None);

        let error = client
            .send_request(&request())
            .await
            .expect_err("rate limited");

        assert!(
            matches!(&error, Error::Api { status: 429, reset_at: Some(at), .. } if *at == reset),
            "got {error:?}"
        );
        assert_eq!(error.kind(), "rate-limited");
        assert_eq!(error.next_action(), Some(NextAction::WaitAndRetry));
        assert_eq!(
            error.docs_url(),
            Some("https://docs.x.com/resources/fundamentals/rate-limits")
        );
        assert_eq!(requests(&ts).await, 1, "the default never retries");
    }

    /// The reset is the 429's own. A window the client remembers from an
    /// earlier response belongs to that response, so a 429 that names none
    /// carries none, and nothing tells the caller to wait.
    #[tokio::test]
    async fn a_429_without_a_reset_carries_none_after_a_response_that_had_one() {
        let ts = TestServer::new().await;
        ts.mount(
            Mock::given(method("GET"))
                .and(path(PATH))
                .respond_with(
                    ResponseTemplate::new(200)
                        .insert_header("x-rate-limit-reset", (now_secs() + 1).to_string())
                        .set_body_json(serde_json::json!({"data": []})),
                )
                .up_to_n_times(1),
        )
        .await;
        ts.mount(
            Mock::given(method("GET"))
                .and(path(PATH))
                .respond_with(too_many_requests()),
        )
        .await;
        let (client, _tmp) = client(&ts, Some(Duration::from_secs(60)));
        client
            .send_request(&request())
            .await
            .expect("the first call");
        assert!(client.last_rate_limit().is_some());

        let error = client
            .send_request(&request())
            .await
            .expect_err("rate limited");

        assert!(
            matches!(
                &error,
                Error::Api {
                    status: 429,
                    reset_at: None,
                    ..
                }
            ),
            "got {error:?}"
        );
        assert_eq!(error.next_action(), None);
        assert_eq!(
            requests(&ts).await,
            2,
            "one call each; the 429 is not retried"
        );
    }

    #[tokio::test]
    async fn a_client_told_to_wait_retries_once_after_the_reset() {
        let ts = TestServer::new().await;
        ts.mount(
            Mock::given(method("GET"))
                .and(path(PATH))
                .respond_with(
                    too_many_requests()
                        .insert_header("x-rate-limit-reset", (now_secs() + 1).to_string()),
                )
                .up_to_n_times(1),
        )
        .await;
        ts.mount(Mock::given(method("GET")).and(path(PATH)).respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": []})),
        ))
        .await;
        let (client, _tmp) = client(&ts, Some(Duration::from_secs(60)));

        let body = client
            .send_request(&request())
            .await
            .expect("the retry succeeds");

        assert_eq!(body, serde_json::json!({"data": []}));
        assert_eq!(requests(&ts).await, 2);
    }

    #[tokio::test]
    async fn a_reset_past_the_ceiling_fails_at_once() {
        let ts = TestServer::new().await;
        ts.mount(Mock::given(method("GET")).and(path(PATH)).respond_with(
            too_many_requests().insert_header("x-rate-limit-reset", (now_secs() + 600).to_string()),
        ))
        .await;
        let (client, _tmp) = client(&ts, Some(Duration::from_secs(5)));

        let started = std::time::Instant::now();
        let error = within(
            "a request whose reset is past the ceiling",
            client.send_request(&request()),
        )
        .await
        .expect_err("rate limited");

        assert_eq!(error.kind(), "rate-limited");
        assert_eq!(requests(&ts).await, 1);
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "no wait happened"
        );
    }
}
