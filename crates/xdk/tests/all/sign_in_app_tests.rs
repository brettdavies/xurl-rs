//! The app a sign-in stores its login under: the one whose client it signed
//! in with, whichever app the store names as the default when X answers.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xdk::auth::Auth;
use xdk::auth::pending::{self, PendingOAuth2State, pending_path_for_store};
use xdk::config::{Config, EnvOverrides};
use xdk::store::TokenStore;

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

/// Step 2 of a headless sign-in for `alice` with no app named, by an `Auth`
/// made while `first` was the default; with `bob_meanwhile`, bob signs in
/// under `second` before step 2 runs. Returns the apps holding alice.
async fn alice_signs_in(bob_meanwhile: bool) -> Vec<String> {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join("auth.yml");
    two_apps(&store);
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": "ALICE-AT",
            "refresh_token": "ALICE-RT",
            "expires_in": 7200
        })))
        .mount(&server)
        .await;
    let overrides = EnvOverrides {
        token_url: Some(format!("{}/token", server.uri())),
        ..EnvOverrides::default()
    };
    let cfg = Config::from_overrides(&overrides);
    let mut auth = Auth::new_with_store_path_and_overrides(&cfg, &store, &overrides);
    let flow = PendingOAuth2State {
        code_verifier: "alice-verifier".into(),
        state: "alice-flow".into(),
        client_id: auth.client_id().to_string(),
        app_name: "first".into(),
        created_at: now(),
        scopes: vec!["offline.access".into()],
    };
    let pending_path = pending_path_for_store(&store);
    pending::save(&flow, &pending_path).expect("step 1 saves the flow");
    if bob_meanwhile {
        sign_bob_in_under_second(&store);
    }

    auth.remote_oauth2_step2(
        &reqwest::Client::new(),
        "http://localhost:8080/callback?state=alice-flow&code=ALICE-CODE",
        "alice",
        &pending_path,
    )
    .await
    .expect("step 2 succeeds");

    let after = TokenStore::new_with_path(&store.to_string_lossy());
    after
        .list_apps()
        .into_iter()
        .filter(|app| after.get_oauth2_token_for_app(app, "alice").is_some())
        .collect()
}

#[tokio::test]
async fn a_sign_in_stores_under_its_app_when_another_becomes_the_default_meanwhile() {
    assert_eq!(alice_signs_in(true).await, ["first"]);
}

#[tokio::test]
async fn a_sign_in_with_no_app_named_stores_under_the_default() {
    assert_eq!(alice_signs_in(false).await, ["first"]);
}
