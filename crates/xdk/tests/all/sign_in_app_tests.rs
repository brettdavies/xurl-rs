//! The app a sign-in stores its login under: the one whose client it signed
//! in with, whichever app the store names as the default when X answers.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use tempfile::TempDir;
use tokio_util::sync::CancellationToken;
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xdk::auth::Auth;
use xdk::auth::oauth2::run_oauth2_flow_on;
use xdk::auth::pending::{self, PendingOAuth2State, pending_path_for_store};
use xdk::config::{Config, EnvOverrides};
use xdk::store::TokenStore;

use crate::common::bounded::{PATIENCE, within};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is past the epoch")
        .as_secs()
}

/// A store holding `first`, the default, and `second`; neither is signed in.
fn two_apps(store: &Path) {
    let mut apps = TokenStore::new_with_path(&store.to_string_lossy());
    apps.add_app("first", "FIRST-CLIENT", "FIRST-SECRET")
        .expect("add first");
    apps.add_app("second", "SECOND-CLIENT", "SECOND-SECRET")
        .expect("add second");
    apps.set_default_app("first").expect("first is the default");
}

/// Another process signs bob in under `second`, which becomes the default
/// since `first` holds no credentials.
fn sign_bob_in_under_second(store: &Path) {
    let mut other = TokenStore::new_with_path(&store.to_string_lossy());
    other
        .save_oauth2_token_for_app("second", "bob", "BOB-AT", "BOB-RT", now() + 3600)
        .expect("bob signs in");
    other
        .promote_to_default_if_first_credentialed("second")
        .expect("second becomes the default");
}

/// X's token endpoint, answering alice's code.
async fn token_endpoint() -> MockServer {
    let server = MockServer::start().await;
    answer_alices_code(&server).await;
    server
}

async fn answer_alices_code(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": "ALICE-AT",
            "refresh_token": "ALICE-RT",
            "expires_in": 7200
        })))
        .mount(server)
        .await;
}

/// An `Auth` with no app named on `store`, signing in through `server` and
/// redirecting to `redirect_uri` when one is given.
fn no_app_named(store: &Path, server: &MockServer, redirect_uri: Option<String>) -> Auth {
    let overrides = EnvOverrides {
        token_url: Some(format!("{}/token", server.uri())),
        redirect_uri,
        ..crate::common::offline()
    };
    let cfg = Config::from_overrides(&overrides);
    Auth::new_with_store_path_and_overrides(&cfg, store, &overrides)
}

fn apps_holding_alice(store: &Path) -> Vec<String> {
    let after = TokenStore::new_with_path(&store.to_string_lossy());
    after
        .list_apps()
        .into_iter()
        .filter(|app| after.get_oauth2_token_for_app(app, "alice").is_some())
        .collect()
}

async fn requests_to(server: &MockServer) -> usize {
    server.received_requests().await.expect("recorded").len()
}

/// Step 1 of a headless sign-in for `alice` on `auth`: the flow it saves
/// beside `store`, whose path step 2 reads.
fn alice_starts(store: &Path, auth: &Auth) -> std::path::PathBuf {
    let flow = PendingOAuth2State {
        code_verifier: "alice-verifier".into(),
        state: "alice-flow".into(),
        client_id: auth.client_id().to_string(),
        app_name: "first".into(),
        created_at: now(),
        scopes: vec!["offline.access".into()],
    };
    let pending_path = pending_path_for_store(store);
    pending::save(&flow, &pending_path).expect("step 1 saves the flow");
    pending_path
}

async fn alice_finishes(auth: &mut Auth, pending_path: &Path) -> xdk::Result<String> {
    auth.remote_oauth2_step2(
        &reqwest::Client::new(),
        "http://localhost:8080/callback?state=alice-flow&code=ALICE-CODE",
        "alice",
        pending_path,
    )
    .await
}

/// Step 2 of a headless sign-in for `alice` with no app named, by an `Auth`
/// made while `first` was the default; `meanwhile` runs between step 1 and
/// step 2. Returns step 2's result.
async fn alice_signs_in(
    store: &Path,
    server: &MockServer,
    meanwhile: impl FnOnce(),
) -> xdk::Result<String> {
    let mut auth = no_app_named(store, server, None);
    let pending_path = alice_starts(store, &auth);
    meanwhile();
    alice_finishes(&mut auth, &pending_path).await
}

fn two_apps_in(tmp: &TempDir) -> std::path::PathBuf {
    let store = tmp.path().join("auth.yml");
    two_apps(&store);
    store
}

#[tokio::test]
async fn a_sign_in_stores_under_its_app_when_another_becomes_the_default_meanwhile() {
    let tmp = TempDir::new().expect("tempdir");
    let store = two_apps_in(&tmp);
    let server = token_endpoint().await;
    alice_signs_in(&store, &server, || sign_bob_in_under_second(&store))
        .await
        .expect("step 2 succeeds");
    assert_eq!(apps_holding_alice(&store), ["first"]);
}

#[tokio::test]
async fn a_sign_in_with_no_app_named_stores_under_the_default() {
    let tmp = TempDir::new().expect("tempdir");
    let store = two_apps_in(&tmp);
    let server = token_endpoint().await;
    alice_signs_in(&store, &server, || {})
        .await
        .expect("step 2 succeeds");
    assert_eq!(apps_holding_alice(&store), ["first"]);
}

/// An embedder's `Auth` lives across reads of the store: the step 2 X
/// answers with a server error has read it again before the person retries.
#[tokio::test]
async fn a_retried_sign_in_stores_under_its_clients_app_after_another_becomes_the_default() {
    let tmp = TempDir::new().expect("tempdir");
    let store = two_apps_in(&tmp);
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    answer_alices_code(&server).await;
    let mut auth = no_app_named(&store, &server, None);
    let pending_path = alice_starts(&store, &auth);
    sign_bob_in_under_second(&store);

    alice_finishes(&mut auth, &pending_path)
        .await
        .expect_err("X answers the first try with a server error");
    alice_finishes(&mut auth, &pending_path)
        .await
        .expect("the retry succeeds");
    assert_eq!(apps_holding_alice(&store), ["first"]);
}

#[tokio::test]
async fn a_sign_in_with_no_app_named_whose_default_is_removed_sends_no_code() {
    let tmp = TempDir::new().expect("tempdir");
    let store = two_apps_in(&tmp);
    let server = token_endpoint().await;
    let refused = alice_signs_in(&store, &server, || {
        TokenStore::new_with_path(&store.to_string_lossy())
            .remove_app("first")
            .expect("another process removes first");
    })
    .await;
    assert!(
        matches!(&refused, Err(xdk::Error::AppNotFound { name, .. }) if name == "first"),
        "{refused:?}"
    );
    assert_eq!(requests_to(&server).await, 0, "the code is not sent to X");
    assert!(apps_holding_alice(&store).is_empty());
}

/// Sends the request a browser sends for the redirect to `target` that
/// answers the authorize URL `auth_url`.
fn follow_redirect(target: &str, auth_url: &str) -> std::io::Result<()> {
    let state = Url::parse(auth_url)
        .expect("the authorize URL parses")
        .query_pairs()
        .find(|(key, _)| key == "state")
        .map(|(_, value)| value.into_owned())
        .expect("the authorize URL carries a state");
    let mut stream = TcpStream::connect(target)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    let request = format!(
        "GET /callback?code=ALICE-CODE&state={state} HTTP/1.1\r\nHost: {target}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes())?;
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    Ok(())
}

#[tokio::test]
async fn a_browser_sign_in_stores_under_its_app_when_another_becomes_the_default_during_consent() {
    let tmp = TempDir::new().expect("tempdir");
    let store = two_apps_in(&tmp);
    let server = token_endpoint().await;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let target = listener.local_addr().expect("its address").to_string();
    let mut auth = no_app_named(&store, &server, Some(format!("http://{target}/callback")));
    let other_process = store.clone();

    within(
        "the sign-in flow",
        run_oauth2_flow_on(
            &mut auth,
            &reqwest::Client::new(),
            "alice",
            listener,
            CancellationToken::new(),
            move |url| {
                sign_bob_in_under_second(&other_process);
                follow_redirect(&target, url)
            },
        ),
    )
    .await
    .expect("the sign-in succeeds");
    assert_eq!(apps_holding_alice(&store), ["first"]);
}
