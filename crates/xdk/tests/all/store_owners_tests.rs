//! The owner recorded for each app's developer app, and what the credential a
//! request goes out under reports of it.

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use tracing::instrument::WithSubscriber;
use xdk::api::auth_matrix::WireScheme;
use xdk::api::{Client, RequestOptions, RequestTarget};
use xdk::auth::Auth;
use xdk::config::Config;
use xdk::store::{AppKeys, AppOwner, AppOwners, TokenStore};

use crate::common::captured::Captured;
use crate::common::offline;

const APP: &str = "work";
const YEAR_2100: u64 = 4_102_444_800;

/// Writes a store at `file` whose app `work` holds `client_id` and the login
/// `alice`, and with `consumer_key` an `OAuth1` pair under it, both
/// credentials belonging to account 42.
fn seed(file: &Path, client_id: &str, consumer_key: Option<&str>) {
    let _ = fs::remove_file(file);
    let mut store = TokenStore::new_with_path(&file.to_string_lossy());
    store
        .add_app(APP, client_id, "CLIENT-SECRET")
        .expect("add app");
    store
        .save_oauth2_token_for_app(APP, "alice", "ALICE-ACCESS", "REFRESH", YEAR_2100)
        .expect("save the login");
    store
        .set_oauth2_user_id_for_app(APP, "alice", "42")
        .expect("name the login's account");
    if let Some(consumer_key) = consumer_key {
        store
            .save_oauth1_tokens_for_app(APP, "AT", "TS", consumer_key, "CS")
            .expect("save the pair");
        store
            .set_oauth1_user_id_for_app(APP, "42")
            .expect("name the pair's account");
    }
}

/// Records `owner` for the developer app keys the store at `file` holds now.
fn record(file: &Path, owner: &str) {
    AppOwners::beside(file)
        .set_owner(APP, &keys(file), owner)
        .expect("record the owner");
}

fn keys(file: &Path) -> AppKeys {
    let store = TokenStore::new_with_path(&file.to_string_lossy());
    AppKeys::of(store.get_app(APP).expect("the app"))
}

fn auth_over(file: &Path) -> Auth {
    let overrides = offline();
    let cfg = Config::from_overrides(&overrides);
    let mut auth = Auth::new_with_store_path_and_overrides(&cfg, file, &overrides);
    auth.with_app_name(APP);
    auth
}

fn me(scheme: WireScheme) -> RequestOptions {
    RequestOptions {
        target: RequestTarget::Template {
            path: "/2/users/me".to_string(),
            path_params: std::collections::HashMap::new(),
            query: Vec::new(),
        },
        auth_type: scheme.as_wire().to_string(),
        ..RequestOptions::default()
    }
}

/// What the credential `scheme` selects from the store at `file` reports.
async fn owner_under(file: &Path, scheme: WireScheme) -> AppOwner {
    let cfg = Config::from_overrides(&offline());
    let client = Client::new(&cfg, auth_over(file)).expect("client builds");
    client
        .auth_preflight(&me(scheme))
        .await
        .expect("a credential serves the request")
        .expect("the request takes one")
        .app_owner
}

fn store_file(tmp: &TempDir) -> PathBuf {
    tmp.path().join(".xurl")
}

#[tokio::test]
async fn a_credential_reports_whether_its_account_is_the_recorded_owner() {
    let tmp = TempDir::new().expect("tempdir");
    let file = store_file(&tmp);
    seed(&file, "CLIENT-ID", Some("CONSUMER-KEY"));

    let unrecorded = owner_under(&file, WireScheme::OAuth2).await;
    record(&file, "42");
    let own = (
        owner_under(&file, WireScheme::OAuth2).await,
        owner_under(&file, WireScheme::OAuth1).await,
    );
    record(&file, "7");
    let another = owner_under(&file, WireScheme::OAuth2).await;

    assert_eq!(unrecorded, AppOwner::Unknown);
    assert_eq!(own, (AppOwner::Confirmed, AppOwner::Confirmed));
    assert_eq!(another, AppOwner::Another);
}

#[tokio::test]
async fn a_record_made_for_another_developer_app_reads_as_no_record() {
    let tmp = TempDir::new().expect("tempdir");
    let file = store_file(&tmp);
    seed(&file, "CLIENT-ID", None);
    record(&file, "42");

    seed(&file, "OTHER-CLIENT-ID", None);

    assert_eq!(
        owner_under(&file, WireScheme::OAuth2).await,
        AppOwner::Unknown
    );
}

#[tokio::test]
async fn an_app_with_only_an_oauth1_pair_is_recorded_under_its_consumer_key() {
    let tmp = TempDir::new().expect("tempdir");
    let file = store_file(&tmp);
    seed(&file, "", Some("CONSUMER-KEY"));
    record(&file, "42");

    let same = owner_under(&file, WireScheme::OAuth1).await;
    seed(&file, "", Some("OTHER-CONSUMER-KEY"));
    let other = owner_under(&file, WireScheme::OAuth1).await;

    assert_eq!(same, AppOwner::Confirmed);
    assert_eq!(other, AppOwner::Unknown);
}

#[tokio::test]
async fn each_scheme_compares_only_the_key_it_signs_with() {
    let tmp = TempDir::new().expect("tempdir");
    let file = store_file(&tmp);
    seed(&file, "CLIENT-ID", Some("CONSUMER-KEY"));
    record(&file, "42");
    seed(&file, "CLIENT-ID", Some("OTHER-CONSUMER-KEY"));
    let replaced = (
        owner_under(&file, WireScheme::OAuth2).await,
        owner_under(&file, WireScheme::OAuth1).await,
    );

    let tmp = TempDir::new().expect("tempdir");
    let file = store_file(&tmp);
    seed(&file, "CLIENT-ID", None);
    record(&file, "42");
    seed(&file, "CLIENT-ID", Some("CONSUMER-KEY"));
    let added = owner_under(&file, WireScheme::OAuth1).await;

    assert_eq!(replaced, (AppOwner::Confirmed, AppOwner::Unknown));
    assert_eq!(added, AppOwner::Unknown);
}

#[test]
fn the_owners_file_holds_no_key_in_clear() {
    let tmp = TempDir::new().expect("tempdir");
    let file = store_file(&tmp);
    seed(&file, "CLIENT-ID", Some("CONSUMER-KEY"));

    record(&file, "42");

    let written = fs::read_to_string(tmp.path().join("app-owners.yml")).expect("the owners file");
    assert!(written.contains("owner:"), "{written}");
    assert!(!written.contains("CLIENT-ID"), "{written}");
    assert!(!written.contains("CONSUMER-KEY"), "{written}");
}

#[test]
fn the_owners_file_sits_beside_a_store_of_any_name() {
    let tmp = TempDir::new().expect("tempdir");
    let file = tmp.path().join("tokens.yaml");
    seed(&file, "CLIENT-ID", None);

    record(&file, "42");

    assert!(tmp.path().join("app-owners.yml").is_file());
    assert_eq!(
        AppOwners::beside(&file).owner(APP, &keys(&file)),
        Some("42")
    );
}

#[tokio::test]
async fn a_single_file_store_kept_where_its_directory_belongs_has_no_owners_file() {
    let tmp = TempDir::new().expect("tempdir");
    let file = store_file(&tmp);
    seed(&file, "CLIENT-ID", None);
    let configured = file.join("auth.yml");
    let mut auth = auth_over(&file).with_configured_store_path(&configured);

    let writable = auth.app_owners().refuse_unless_writable();
    let written = auth.update_app_owners(|owners| owners.set_owner(APP, &keys(&file), "42"));

    for refused in [writable, written] {
        let message = refused.expect_err("nothing can land there").to_string();
        assert!(
            message.contains(&file.display().to_string()),
            "the refusal names the path: {message}"
        );
    }
    assert_eq!(auth.app_owners().owner(APP, &keys(&file)), None);
    assert!(!tmp.path().join("app-owners.yml").exists());
}

#[test]
fn a_write_check_writes_nothing_and_passes_for_a_directory_not_yet_made() {
    let tmp = TempDir::new().expect("tempdir");
    let dir = tmp.path().join("fresh");
    let owners = AppOwners::beside(&dir.join("auth.yml"));

    owners.refuse_unless_writable().expect("a write could land");

    assert!(!dir.exists());
}

#[test]
fn a_decline_is_kept_for_its_account_until_that_account_is_recorded() {
    let tmp = TempDir::new().expect("tempdir");
    let file = store_file(&tmp);
    seed(&file, "CLIENT-ID", None);
    let keys = keys(&file);
    let mut owners = AppOwners::beside(&file);

    owners.decline(APP, &keys, "42").expect("decline");
    let declined = AppOwners::beside(&file);
    let answers = (
        declined.declined(APP, &keys, "42"),
        declined.declined(APP, &keys, "7"),
        declined.owner(APP, &keys).map(str::to_string),
    );
    owners.set_owner(APP, &keys, "7").expect("record");
    owners.clear_owner(APP).expect("clear");
    let cleared = AppOwners::beside(&file);
    let after_clear = (
        cleared.owner(APP, &keys).map(str::to_string),
        cleared.declined(APP, &keys, "42"),
    );
    owners.set_owner(APP, &keys, "42").expect("record");
    let recorded = AppOwners::beside(&file).declined(APP, &keys, "42");

    assert_eq!(answers, (true, false, None));
    assert_eq!(after_clear, (None, true));
    assert!(!recorded);
}

#[tokio::test]
async fn an_auth_answers_from_the_owner_it_wrote() {
    let tmp = TempDir::new().expect("tempdir");
    let file = store_file(&tmp);
    seed(&file, "CLIENT-ID", None);
    let mut auth = auth_over(&file);
    let before = auth.app_owners().owner(APP, &keys(&file)).is_none();

    auth.update_app_owners(|owners| owners.set_owner(APP, &keys(&file), "42"))
        .expect("record");

    assert!(before);
    let cfg = Config::from_overrides(&offline());
    let client = Client::new(&cfg, auth).expect("client builds");
    let found = client
        .auth_preflight(&me(WireScheme::OAuth2))
        .await
        .expect("a credential")
        .expect("one attached");
    assert_eq!(found.app_owner, AppOwner::Confirmed);
}

#[tokio::test]
async fn an_owners_file_that_does_not_parse_warns_once_and_holds_no_record() {
    let tmp = TempDir::new().expect("tempdir");
    let file = store_file(&tmp);
    seed(&file, "CLIENT-ID", None);
    let owners = tmp.path().join("app-owners.yml");
    fs::write(&owners, "apps: [not, a, map]\n").expect("write a broken file");
    let warnings = Captured::default();
    let writer = warnings.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();

    let cfg = Config::from_overrides(&offline());
    let client = Client::new(&cfg, auth_over(&file)).expect("client builds");
    let answered = async {
        let first = client.auth_preflight(&me(WireScheme::OAuth2)).await;
        let second = client.auth_preflight(&me(WireScheme::OAuth2)).await;
        [first, second].map(|found| {
            found
                .expect("a credential")
                .expect("one attached")
                .app_owner
        })
    }
    .with_subscriber(subscriber)
    .await;

    assert_eq!(answered, [AppOwner::Unknown, AppOwner::Unknown]);
    let text = warnings.text();
    assert_eq!(
        text.matches(&owners.display().to_string()).count(),
        1,
        "{text}"
    );
}
