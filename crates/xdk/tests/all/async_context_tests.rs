//! The library is callable from inside a caller's async runtime: a shortcut
//! and a token refresh both complete under `#[tokio::test]` with no
//! `spawn_blocking` and no nested runtime.

use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xdk::api::Client;
use xdk::auth::Auth;
use xdk::config::Config;
use xdk::store::TokenStore;

/// An `Auth` over a store in `tmp`, built with no environment, so a variable
/// the shell exports never reaches the test.
fn auth_in(cfg: &Config, tmp: &TempDir) -> Auth {
    Auth::new_with_store_path_and_overrides(
        cfg,
        &tmp.path().join(".xurl"),
        &crate::common::offline(),
    )
}

fn config_for(server: &MockServer) -> Config {
    let mut cfg = Config::from_overrides(&crate::common::offline());
    cfg.client_id = "cid".to_string();
    cfg.client_secret = "csec".to_string();
    cfg.redirect_uri = "http://localhost:8080/callback".to_string();
    cfg.token_url = format!("{}/2/oauth2/token", server.uri());
    cfg.api_base_url = server.uri();
    cfg.info_url = format!("{}/2/users/me", server.uri());
    cfg
}

fn store_with_oauth2(tmp: &TempDir, expiration_time: u64) -> TokenStore {
    let mut store = TokenStore::new_with_path(&tmp.path().join(".xurl").to_string_lossy());
    store
        .add_app("default", "cid", "csec")
        .expect("add the app");
    store
        .save_oauth2_token_for_app(
            "default",
            "alice",
            "stale-access-token",
            "refresh-1",
            expiration_time,
        )
        .expect("save alice's login");
    store
        .set_default_user("default", "alice")
        .expect("alice is the default user");
    store
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn me_body() -> serde_json::Value {
    serde_json::json!({"data": {"id": "1", "name": "Alice", "username": "alice"}})
}

async fn mount_me(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(me_body()))
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_refresh_completes_inside_a_caller_runtime() {
    let server = MockServer::start().await;
    mount_me(&server).await;
    Mock::given(method("POST"))
        .and(path("/2/oauth2/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": "fresh-access-token",
            "refresh_token": "refresh-2",
            "expires_in": 7200,
        })))
        .mount(&server)
        .await;
    let cfg = config_for(&server);
    let tmp = TempDir::new().unwrap();
    let auth = auth_in(&cfg, &tmp).with_token_store(store_with_oauth2(&tmp, now_secs() - 10));
    let client = Client::new(&cfg, auth).expect("client builds");

    let me = client
        .get_me()
        .send()
        .await
        .expect("the refresh and the read complete");
    assert_eq!(me.data.username, "alice");

    let token_requests = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.url.path() == "/2/oauth2/token")
        .count();
    assert_eq!(
        token_requests, 1,
        "exactly one refresh went to the token endpoint"
    );
}

#[tokio::test]
async fn a_refresh_the_server_rejects_is_an_auth_error_with_exit_77() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/2/oauth2/token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": "invalid_grant",
            "error_description": "refresh token revoked",
        })))
        .mount(&server)
        .await;
    let cfg = config_for(&server);
    let tmp = TempDir::new().unwrap();
    let auth = auth_in(&cfg, &tmp).with_token_store(store_with_oauth2(&tmp, now_secs() - 10));
    let client = Client::new(&cfg, auth).expect("client builds");

    let err = client
        .get_me()
        .send()
        .await
        .expect_err("a rejected refresh fails the request");
    assert!(matches!(err, xdk::Error::Auth { .. }), "got {err:?}");
    assert!(
        err.to_string().starts_with("RefreshTokenError"),
        "got {err}"
    );
    assert_eq!(err.exit_code(), xdk::error::EXIT_AUTH_REQUIRED);
}

#[tokio::test]
async fn a_refresh_against_a_silent_server_gives_up_at_the_configured_timeout() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/2/oauth2/token"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(std::time::Duration::from_secs(10))
                .set_body_json(serde_json::json!({"access_token": "late"})),
        )
        .mount(&server)
        .await;
    let mut cfg = config_for(&server);
    cfg.http_timeout_secs = 1;
    let tmp = TempDir::new().unwrap();
    let auth = auth_in(&cfg, &tmp).with_token_store(store_with_oauth2(&tmp, now_secs() - 10));
    let client = Client::new(&cfg, auth).expect("client builds");

    let started = std::time::Instant::now();
    let err = client
        .get_me()
        .send()
        .await
        .expect_err("the refresh gives up");
    let elapsed = started.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(5),
        "the refresh must stop at http_timeout_secs, not hang; elapsed {elapsed:?}"
    );
    assert!(
        matches!(&err, xdk::Error::Http { message, .. } if message.contains("timed out")),
        "a refresh that times out is a transport failure that names its cause: {err:?}"
    );
}

/// A chunked HTTP/1.1 server that sends one whole line and the start of a
/// second, then closes the connection inside the chunk that carries it.
async fn mid_line_breaking_server() -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = [0u8; 4096];
        let _ = socket.read(&mut request).await;
        let whole = "{\"data\":{\"id\":\"1\"}}\n";
        let half = "{\"data\":{\"id\":\"2\",\"te";
        let response = format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{whole}\r\n{:x}\r\n{half}",
            whole.len(),
            half.len() + 40,
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.flush().await.unwrap();
    });
    format!("http://{addr}")
}

/// A stream whose connection breaks inside a line reports the failure and
/// ends there; the part of the line it had received is never a line.
#[tokio::test]
async fn a_stream_that_breaks_inside_a_line_yields_nothing_after_its_error() {
    let mut cfg = Config::from_overrides(&crate::common::offline());
    cfg.api_base_url = mid_line_breaking_server().await;
    let tmp = TempDir::new().unwrap();
    let client = Client::new(&cfg, auth_in(&cfg, &tmp)).expect("client builds");
    let options = xdk::api::RequestOptions {
        method: "GET".to_string(),
        target: xdk::api::RequestTarget::Template {
            path: "/2/tweets/sample/stream".to_string(),
            path_params: std::collections::HashMap::new(),
            query: Vec::new(),
        },
        no_auth: true,
        ..Default::default()
    };
    let mut lines = client.stream_request(&options).await.expect("stream opens");

    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(lines.next_line().await.map_err(|_| ()));
    }

    assert_eq!(seen[0], Ok(Some("{\"data\":{\"id\":\"1\"}}".to_string())));
    assert_eq!(seen[1], Err(()), "the broken connection is reported");
    assert_eq!(
        &seen[2..],
        &[Ok(None), Ok(None)],
        "the stream went on after its error: {seen:?}"
    );
}
