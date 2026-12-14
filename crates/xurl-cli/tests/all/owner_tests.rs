//! `--owner`, the recorded owner of an app's developer app, and what an
//! own-data read says when no owner is recorded.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use assert_cmd::Command;
use serde_json::{Value, json};
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xdk::store::{AppKeys, AppOwners, TokenStore};

use crate::common;

const CARD: &str = include_str!("../../../xdk/tests/fixtures/x-api-rates.json");
const APP: &str = "work";
const ERROR_DOCS: &str = "https://docs.x.com/x-api/fundamentals/response-codes-and-errors";

const OWNER_DOCS: &str = "https://github.com/brettdavies/xurl-rs/blob/main/crates/xurl-cli/README.md#owned-reads-and-the-app-owner";

const PAIR: [&str; 8] = [
    "--consumer-key",
    "CK",
    "--consumer-secret",
    "CS",
    "--access-token",
    "AT",
    "--token-secret",
    "TS",
];

/// A mock X API with the rate card on it, and a store whose app `work` holds
/// one live `OAuth2` login, `alice`, identified as account 42.
struct World {
    api: MockServer,
    dir: TempDir,
}

struct Ran {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Ran {
    fn document(&self) -> Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|e| panic!("stdout is one document: {e}: {self:?}"))
    }

    fn closing(&self) -> Value {
        serde_json::from_str(&self.stderr)
            .unwrap_or_else(|e| panic!("stderr is one document: {e}: {self:?}"))
    }
}

impl std::fmt::Debug for Ran {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "exit {:?}\nstdout: {}\nstderr: {}",
            self.code, self.stdout, self.stderr
        )
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("after the epoch")
        .as_secs()
}

impl World {
    async fn new() -> Self {
        let world = Self {
            api: MockServer::start().await,
            dir: TempDir::new().expect("tempdir"),
        };
        world.answer("GET", "/card.json", 200, card()).await;
        let mut store = world.open_store();
        store
            .add_app(APP, "CLIENT-ID", "CLIENT-SECRET")
            .expect("add app");
        store
            .save_oauth2_token_for_app(APP, "alice", "ACCESS", "REFRESH", now() + 3600)
            .expect("save the login");
        store
            .set_oauth2_account_for_app(APP, "alice", "42", Some("alice"), Some("Alice"))
            .expect("identify the login");
        world
    }

    fn store(&self) -> PathBuf {
        self.dir.path().join(".xurl")
    }

    fn owners_file(&self) -> PathBuf {
        self.dir.path().join("app-owners.yml")
    }

    fn open_store(&self) -> TokenStore {
        TokenStore::new_with_path(&self.store().to_string_lossy())
    }

    fn owner_of(&self, app: &str) -> Option<String> {
        let store = self.open_store();
        let keys = AppKeys::of(store.get_app(app).expect("the app"));
        AppOwners::beside(&self.store())
            .owner(app, &keys)
            .map(str::to_string)
    }

    fn record_owner(&self, app: &str, user_id: &str) {
        let store = self.open_store();
        let keys = AppKeys::of(store.get_app(app).expect("the app"));
        AppOwners::beside(&self.store())
            .set_owner(app, &keys, user_id)
            .expect("record the owner");
    }

    async fn answer(&self, verb: &str, route: &str, status: u16, body: Value) {
        Mock::given(method(verb))
            .and(path(route))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(&self.api)
            .await;
    }

    /// Answers the first such request only, ahead of any mock mounted later.
    async fn answer_once(&self, verb: &str, route: &str, status: u16, body: Value) {
        Mock::given(method(verb))
            .and(path(route))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .up_to_n_times(1)
            .mount(&self.api)
            .await;
    }

    async fn answer_me(&self, id: &str, username: &str) {
        let body = json!({"data": {"id": id, "name": username, "username": username}});
        self.answer("GET", "/2/users/me", 200, body).await;
    }

    async fn answer_handle(&self, id: &str, username: &str) {
        let body = json!({"data": [{"id": id, "name": username, "username": username}]});
        self.answer("GET", "/2/users/by", 200, body).await;
    }

    async fn answer_bookmarks(&self, id: &str) {
        let body = json!({"data": [{"id": "1", "text": "kept"}], "meta": {"result_count": 1}});
        let route = format!("/2/users/{id}/bookmarks");
        self.answer("GET", &route, 200, body).await;
    }

    async fn answer_token(&self) {
        let body = json!({
            "access_token": "NEW-ACCESS",
            "refresh_token": "NEW-REFRESH",
            "expires_in": 7200,
            "token_type": "bearer",
        });
        self.answer("POST", "/2/oauth2/token", 200, body).await;
    }

    /// Every request the API got, as `METHOD /path`, the card fetch aside.
    async fn sent(&self) -> Vec<String> {
        self.api
            .received_requests()
            .await
            .expect("requests recorded")
            .iter()
            .filter(|request| request.url.path() != "/card.json")
            .map(|request| format!("{} {}", request.method, request.url.path()))
            .collect()
    }

    fn xr(&self) -> Command {
        let mut cmd = common::xr_with_store(&self.store());
        cmd.env("API_BASE_URL", self.api.uri())
            .env("TOKEN_URL", format!("{}/2/oauth2/token", self.api.uri()))
            .env("XURL_RATES_URL", format!("{}/card.json", self.api.uri()));
        cmd
    }

    fn run(&self, args: &[&str]) -> Ran {
        let output = self.xr().args(args).output().expect("xr runs");
        Ran {
            code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    /// The saved flow `--step 1` would have left, and the redirect URL that
    /// completes it.
    fn saved_flow(&self) -> &'static str {
        let flow = xdk::auth::pending::PendingOAuth2State {
            code_verifier: "test-code-verifier-01234567890123456789012345678901234567".to_string(),
            state: "STATE".to_string(),
            client_id: "CLIENT-ID".to_string(),
            app_name: APP.to_string(),
            created_at: now(),
            scopes: Vec::new(),
        };
        let pending = xdk::auth::pending::pending_path_for_store(&self.store());
        xdk::auth::pending::save(&flow, &pending).expect("seed the saved flow");
        "http://localhost:8080/callback?code=abc&state=STATE"
    }

    /// `xr auth oauth2` step 2 with `args` after the flags of the flow.
    fn complete_sign_in(&self, args: &[&str]) -> Ran {
        let redirect = self.saved_flow();
        let step2 = [
            "--output",
            "json",
            "auth",
            "oauth2",
            "--step",
            "2",
            "--auth-url",
            redirect,
        ];
        self.run(&[&step2[..], args].concat())
    }
}

fn card() -> Value {
    serde_json::from_str(CARD).expect("the fixture card")
}

fn status_entry(world: &World, app: &str) -> Value {
    let status = world.run(&["--output", "json", "auth", "status"]);
    status.document()["apps"]
        .as_array()
        .expect("apps")
        .iter()
        .find(|entry| entry["name"] == app)
        .cloned()
        .unwrap_or_else(|| panic!("no entry for {app}: {status:?}"))
}

#[tokio::test]
async fn an_owner_given_by_id_is_recorded_without_a_request_and_status_shows_it() {
    let world = World::new().await;
    let before = world.run(&["auth", "status"]);

    let ran = world.run(&[
        "--output", "json", "auth", "apps", "update", APP, "--owner", "42",
    ]);
    let after = world.run(&["auth", "status"]);

    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert_eq!(
        ran.document()["owner"],
        json!({"user_id": "42", "username": "alice", "display_name": "Alice"}),
        "{ran:?}"
    );
    assert!(before.stdout.contains("owner: not recorded"), "{before:?}");
    assert!(after.stdout.contains("owner: @alice (42)"), "{after:?}");
    assert_eq!(status_entry(&world, APP)["owner"]["user_id"], "42");
    assert_eq!(world.sent().await, Vec::<String>::new());
}

#[tokio::test]
async fn me_takes_the_stored_id_and_looks_it_up_only_when_the_store_holds_none() {
    let world = World::new().await;
    world.answer_me("42", "alice").await;

    let stored = world.run(&["auth", "apps", "update", APP, "--owner", "me"]);
    let sent_with_an_id = world.sent().await;
    let mut store = world.open_store();
    store
        .save_oauth2_token_for_app(APP, "alice", "ACCESS-2", "REFRESH", now() + 3600)
        .expect("a login with no id yet");
    let looked_up = world.run(&[
        "--output", "json", "auth", "apps", "update", APP, "--owner", "me",
    ]);

    assert_eq!(stored.code, Some(0), "{stored:?}");
    assert!(
        stored
            .stderr
            .contains("Recorded @alice as the owner of \"work\"."),
        "{stored:?}"
    );
    assert_eq!(sent_with_an_id, Vec::<String>::new());
    assert_eq!(looked_up.code, Some(0), "{looked_up:?}");
    assert_eq!(world.sent().await, ["GET /2/users/me"]);
    assert_eq!(
        looked_up.closing()["cost"]["requests"][0]["endpoint"],
        "/2/users/me",
        "{looked_up:?}"
    );
    assert_eq!(world.owner_of(APP).as_deref(), Some("42"));
}

#[tokio::test]
async fn an_owner_given_by_handle_is_looked_up_once_and_an_empty_one_forgets() {
    let world = World::new().await;
    world.answer_handle("12", "jack").await;

    let by_handle = world.run(&["auth", "apps", "update", APP, "--owner", "@jack"]);
    let recorded = world.owner_of(APP);
    let cleared = world.run(&[
        "--output", "json", "auth", "apps", "update", APP, "--owner", "",
    ]);

    assert_eq!(by_handle.code, Some(0), "{by_handle:?}");
    assert_eq!(recorded.as_deref(), Some("12"));
    assert_eq!(world.sent().await, ["GET /2/users/by"]);
    assert_eq!(cleared.document()["owner_cleared"], true, "{cleared:?}");
    assert!(cleared.document().get("owner").is_none(), "{cleared:?}");
    assert_eq!(world.owner_of(APP), None);
}

#[tokio::test]
async fn an_owner_that_cannot_be_recorded_is_refused_by_name() {
    let world = World::new().await;
    world
        .open_store()
        .add_app("bare", "", "")
        .expect("an app with no credential");

    let no_credential = world.run(&[
        "--output", "json", "auth", "apps", "update", "bare", "--owner", "42",
    ]);
    let not_a_handle = world.run(&[
        "--output",
        "json",
        "auth",
        "apps",
        "update",
        APP,
        "--owner",
        "not a handle!",
    ]);
    let nothing = world.run(&["--output", "json", "auth", "apps", "update", APP]);

    let refused = no_credential.closing();
    assert_eq!(refused["rule"], "no-user-credential", "{no_credential:?}");
    assert_eq!(refused["value"], "bare", "{no_credential:?}");
    assert_eq!(
        refused["next_step"],
        json!({"action": "fix-input", "docs": OWNER_DOCS}),
        "{no_credential:?}"
    );
    assert_eq!(
        not_a_handle.closing()["rule"],
        "invalid-username",
        "{not_a_handle:?}"
    );
    assert_eq!(not_a_handle.closing()["value"], "not a handle!");
    assert!(
        nothing.closing()["message"]
            .as_str()
            .is_some_and(|message| message.contains("--owner")),
        "{nothing:?}"
    );
    assert_eq!(world.sent().await, Vec::<String>::new());
}

#[tokio::test]
async fn apps_update_with_an_owner_names_a_missing_app_before_a_store_it_cannot_write() {
    let world = World::new().await;
    let answered = |store: &Path, change: &[&str]| -> Value {
        let output = world
            .xr()
            .env("XURL_TOKEN_STORE", store)
            .args(["--output", "json", "auth", "apps", "update", "ghost"])
            .args(change)
            .output()
            .expect("xr runs");
        let document = if output.status.success() {
            &output.stdout
        } else {
            &output.stderr
        };
        serde_json::from_slice(document).expect("one document")
    };
    // No write creates a directory for a store that is not named `auth.yml`.
    let unwritable = world.dir.path().join("missing").join("store.yml");
    let unloadable = world.dir.path().join("broken.yml");
    std::fs::write(&unloadable, ":::: not yaml [\n").expect("a store that does not parse");

    let refused = answered(&unwritable, &["--owner", "42"]);
    assert_eq!(refused["reason"], "token-store", "{refused}");
    assert_eq!(refused, answered(&unwritable, &["--client-id", "NEW"]));
    let rehearsed = answered(&unwritable, &["--owner", "42", "--dry-run"]);
    assert_eq!(rehearsed["message"], refused["message"], "{rehearsed}");

    let refused = answered(&unloadable, &["--owner", "42"]);
    assert_eq!(refused["next_step"]["action"], "inspect-store", "{refused}");
    assert_eq!(refused, answered(&unloadable, &["--client-id", "NEW"]));
}

#[tokio::test]
async fn an_owner_given_with_a_new_client_id_binds_to_the_new_one() {
    let world = World::new().await;

    let ran = world.run(&[
        "auth",
        "apps",
        "update",
        APP,
        "--client-id",
        "NEW-CLIENT",
        "--owner",
        "42",
    ]);

    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert_eq!(status_entry(&world, APP)["owner"]["user_id"], "42");
}

#[cfg(unix)]
#[tokio::test]
async fn an_owners_file_no_write_can_reach_stops_the_run_before_it_sends() {
    use std::os::unix::fs::PermissionsExt as _;

    let world = World::new().await;
    world.answer_token().await;
    let sealed = world.dir.path().join("sealed");
    std::fs::create_dir(&sealed).expect("a directory");
    // A write replaces a link whose target is missing, so the target exists.
    std::fs::write(sealed.join("owners.yml"), "apps: {}\n").expect("the linked file");
    std::os::unix::fs::symlink(sealed.join("owners.yml"), world.owners_file())
        .expect("link the owners file into it");
    std::fs::set_permissions(&sealed, std::fs::Permissions::from_mode(0o500))
        .expect("make it read-only");
    let before = std::fs::read(world.store()).expect("the store");

    let by_handle = world.run(&[
        "--output", "json", "auth", "apps", "update", APP, "--owner", "@jack",
    ]);
    let with_a_change = world.run(&[
        "--output",
        "json",
        "auth",
        "apps",
        "update",
        APP,
        "--client-id",
        "NEW-CLIENT",
        "--owner",
        "42",
    ]);
    let dry = world.run(&[
        "--output",
        "json",
        "--dry-run",
        "auth",
        "apps",
        "update",
        APP,
        "--owner",
        "@jack",
    ]);
    let sign_in = world.complete_sign_in(&["--owner", "me"]);
    let dry_with_a_change = world.run(&[
        "--output",
        "json",
        "--dry-run",
        "auth",
        "apps",
        "update",
        APP,
        "--client-id",
        "NEW-CLIENT",
        "--owner",
        "42",
    ]);
    std::fs::set_permissions(&sealed, std::fs::Permissions::from_mode(0o700))
        .expect("restore the directory");

    for refused in [&by_handle, &with_a_change, &sign_in] {
        assert_eq!(refused.closing()["reason"], "io", "{refused:?}");
    }
    for dry in [&dry, &dry_with_a_change] {
        assert_eq!(dry.document()["would_succeed"], false, "{dry:?}");
        assert_eq!(dry.document()["reason"], "io", "{dry:?}");
    }
    assert_eq!(world.sent().await, Vec::<String>::new());
    assert_eq!(std::fs::read(world.store()).expect("the store"), before);
}

#[tokio::test]
async fn a_sign_in_whose_owner_lookup_fails_keeps_the_login_and_says_so() {
    let world = World::new().await;
    world.answer_token().await;
    let down = json!({"title": "Service Unavailable", "detail": "no"});
    world.answer("GET", "/2/users/me", 503, down).await;

    let ran = world.complete_sign_in(&["work-login", "--owner", "me"]);

    let failed = ran.closing();
    assert_eq!(failed["reason"], "server-error", "{ran:?}");
    assert!(
        failed["message"].as_str().is_some_and(
            |message| message.ends_with("The login is saved; the owner is not recorded.")
        ),
        "{ran:?}"
    );
    assert_eq!(
        failed["next_step"],
        json!({
            "action": "retry",
            "template": "xr --output json auth apps update work --owner <user-id>",
            "docs": ERROR_DOCS,
        }),
        "{ran:?}"
    );
    assert!(
        world
            .open_store()
            .get_oauth2_token_for_app(APP, "work-login")
            .is_some()
    );
    assert_eq!(world.owner_of(APP), None);
}

#[tokio::test]
async fn me_on_a_named_sign_in_is_asked_under_that_login_and_never_as_a_handle() {
    let world = World::new().await;
    world.answer_token().await;
    world.answer_me("77", "newcomer").await;

    let ran = world.complete_sign_in(&["work-login", "--owner", "me"]);

    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert_eq!(ran.document()["owner"]["user_id"], "77", "{ran:?}");
    assert_eq!(
        world.sent().await,
        ["POST /2/oauth2/token", "GET /2/users/me"]
    );
    assert_eq!(world.owner_of(APP).as_deref(), Some("77"));
    assert!(!ran.stderr.contains("Own this app?"), "{ran:?}");
}

#[tokio::test]
async fn an_unnamed_sign_in_whose_first_lookup_fails_asks_again_under_the_new_token() {
    let world = World::new().await;
    world.answer_token().await;
    let down = json!({"title": "Service Unavailable", "detail": "no"});
    world.answer_once("GET", "/2/users/me", 503, down).await;
    world.answer_me("77", "newcomer").await;

    let ran = world.complete_sign_in(&["--owner", "me"]);

    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert_eq!(ran.document()["owner"]["user_id"], "77", "{ran:?}");
    assert_eq!(world.owner_of(APP).as_deref(), Some("77"));
    assert_eq!(
        world.sent().await,
        ["POST /2/oauth2/token", "GET /2/users/me", "GET /2/users/me"]
    );
    let requests = world.api.received_requests().await.expect("recorded");
    let lookup = requests
        .iter()
        .rfind(|request| request.url.path() == "/2/users/me");
    assert_eq!(
        lookup.expect("the second lookup").headers["authorization"]
            .to_str()
            .expect("ascii"),
        "Bearer NEW-ACCESS"
    );
    let cost = ran.closing()["cost"].clone();
    assert!(
        cost["requests"]
            .as_array()
            .expect("requests")
            .iter()
            .any(|request| request["endpoint"] == "/2/users/me"
                && request["lines"]
                    .as_array()
                    .is_some_and(|lines| !lines.is_empty())),
        "{ran:?}"
    );
}

#[tokio::test]
async fn an_unnamed_sign_in_whose_lookups_both_fail_ends_at_that_failure() {
    let world = World::new().await;
    world.answer_token().await;
    let down = json!({"title": "Service Unavailable", "detail": "no"});
    world.answer("GET", "/2/users/me", 503, down).await;

    let ran = world.complete_sign_in(&["--owner", "me"]);

    let failed = ran.closing();
    assert_eq!(failed["reason"], "server-error", "{ran:?}");
    assert!(
        failed["message"].as_str().is_some_and(
            |message| message.ends_with("The login is saved; the owner is not recorded.")
        ),
        "{ran:?}"
    );
    assert_eq!(
        failed["next_step"],
        json!({
            "action": "retry",
            "template": "xr --output json auth apps update work --owner <user-id>",
            "docs": ERROR_DOCS,
        }),
        "{ran:?}"
    );
    assert_eq!(world.owner_of(APP), None);
}

#[tokio::test]
async fn a_piped_sign_in_asks_nothing() {
    let world = World::new().await;
    world.answer_token().await;
    world.answer_me("77", "newcomer").await;

    let ran = world.complete_sign_in(&[]);

    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert!(!ran.stderr.contains("Own this app?"), "{ran:?}");
    assert!(ran.document().get("owner").is_none(), "{ran:?}");
    assert!(!world.owners_file().exists());
}

#[tokio::test]
async fn an_oauth1_owner_is_the_pair_s_account_whatever_the_default_login_is() {
    let world = World::new().await;
    world.answer_me("7", "pair").await;

    let ran = world.run(&[
        "--output",
        "json",
        "--app",
        APP,
        "auth",
        "oauth1",
        "--consumer-key",
        "CK",
        "--consumer-secret",
        "CS",
        "--access-token",
        "AT",
        "--token-secret",
        "TS",
        "--owner",
        "me",
    ]);

    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert_eq!(ran.document()["owner"]["user_id"], "7", "{ran:?}");
    assert_eq!(world.owner_of(APP).as_deref(), Some("7"));
    let requests = world.api.received_requests().await.expect("recorded");
    let lookups: Vec<_> = requests
        .iter()
        .filter(|request| request.url.path() == "/2/users/me")
        .collect();
    assert_eq!(lookups.len(), 1);
    let authorization = lookups[0].headers["authorization"].to_str().expect("ascii");
    assert!(authorization.starts_with("OAuth "), "{authorization}");
}

#[tokio::test]
async fn a_dry_run_reports_the_owner_it_would_record_and_writes_nothing() {
    let world = World::new().await;
    let before = std::fs::read(world.store()).expect("the store");

    let by_handle = world.run(&[
        "--output",
        "json",
        "--dry-run",
        "auth",
        "apps",
        "update",
        APP,
        "--owner",
        "@jack",
    ]);
    let by_me = world.run(&[
        "--output",
        "json",
        "--dry-run",
        "auth",
        "apps",
        "update",
        APP,
        "--owner",
        "me",
    ]);

    let quoted = by_handle.document();
    assert_eq!(quoted["owner"], json!({"given": "@jack"}), "{by_handle:?}");
    assert_eq!(
        quoted["cost"]["requests"][0]["endpoint"], "/2/users/by",
        "{by_handle:?}"
    );
    assert_eq!(by_me.document()["owner"]["user_id"], "42", "{by_me:?}");
    assert!(by_me.document().get("cost").is_none(), "{by_me:?}");
    assert_eq!(world.sent().await, Vec::<String>::new());
    assert_eq!(std::fs::read(world.store()).expect("the store"), before);
    assert!(!world.owners_file().exists());
}

#[tokio::test]
async fn a_sign_in_dry_run_reports_the_owner_and_writes_nothing() {
    let world = World::new().await;
    let redirect = world.saved_flow();
    let before = std::fs::read(world.store()).expect("the store");

    let oauth2 = world.run(&[
        "--output",
        "json",
        "--dry-run",
        "auth",
        "oauth2",
        "--step",
        "2",
        "--auth-url",
        redirect,
        "--owner",
        "@jack",
    ]);
    let oauth1 = world.run(&[
        "--output",
        "json",
        "--dry-run",
        "--app",
        APP,
        "auth",
        "oauth1",
        "--consumer-key",
        "CK",
        "--consumer-secret",
        "CS",
        "--access-token",
        "AT",
        "--token-secret",
        "TS",
        "--owner",
        "@jack",
    ]);

    let me = world.run(&[
        "--output",
        "json",
        "--dry-run",
        "auth",
        "oauth2",
        "--step",
        "2",
        "--auth-url",
        redirect,
        "--owner",
        "me",
    ]);
    let lookups = me.document()["cost"]["requests"]
        .as_array()
        .expect("quoted requests")
        .iter()
        .filter(|request| request["endpoint"] == "/2/users/me")
        .count();
    assert_eq!(lookups, 2, "{me:?}");

    for ran in [&oauth2, &oauth1] {
        let answered = ran.document();
        assert_eq!(answered["owner"], json!({"given": "@jack"}), "{ran:?}");
        assert!(
            answered["cost"]["requests"]
                .as_array()
                .expect("quoted requests")
                .iter()
                .any(|request| request["endpoint"] == "/2/users/by"),
            "{ran:?}"
        );
    }
    assert_eq!(world.sent().await, Vec::<String>::new());
    assert_eq!(std::fs::read(world.store()).expect("the store"), before);
    assert!(!world.owners_file().exists());
}

#[tokio::test]
async fn an_owner_at_step_one_is_refused_and_without_a_step_is_carried_to_step_two() {
    let world = World::new().await;

    let typed = world.run(&[
        "--output", "json", "auth", "oauth2", "--step", "1", "--owner", "me",
    ]);
    let carried = world.run(&[
        "--output",
        "json",
        "auth",
        "oauth2",
        "--no-browser",
        "--owner",
        "me",
    ]);

    assert_eq!(typed.code, Some(2), "{typed:?}");
    let refused = typed.closing();
    assert_eq!(refused["reason"], "invalid-args", "{typed:?}");
    let step = "xr --output json auth oauth2 --no-browser --owner me";
    assert_eq!(
        refused["next_step"],
        json!({"action": "fix-input", "command": step}),
        "{typed:?}"
    );
    let followed = world.run(&step.split(' ').skip(1).collect::<Vec<_>>());
    assert_eq!(followed.code, Some(0), "{followed:?}");
    assert!(
        followed.document()["instructions"]
            .as_str()
            .is_some_and(|instructions| instructions.contains("--owner me")),
        "{followed:?}"
    );
    for spelled in [
        &["--step=1", "--owner", "me"][..],
        &["--no-browser", "--step", "1", "--owner", "me"],
    ] {
        let args = [&["--output", "json", "auth", "oauth2"][..], spelled].concat();
        assert_eq!(
            world.run(&args).closing()["next_step"]["command"],
            step,
            "{spelled:?}"
        );
    }
    let rehearsed = world.run(&[
        "--output",
        "json",
        "--dry-run",
        "auth",
        "oauth2",
        "--step",
        "1",
        "--owner",
        "me",
    ]);
    assert_eq!(
        rehearsed.document()["next_step"]["command"],
        "xr --output json --dry-run auth oauth2 --no-browser --owner me",
        "{rehearsed:?}"
    );
    let instructions = carried.document()["instructions"]
        .as_str()
        .expect("instructions")
        .to_string();
    assert!(instructions.contains("--owner me"), "{instructions}");
    assert_eq!(world.owner_of(APP), None);
}

#[tokio::test]
async fn an_own_data_read_with_no_recorded_owner_says_what_it_lost_and_how_to_keep_it() {
    let world = World::new().await;
    world.answer_bookmarks("42").await;

    let structured = world.run(&["--output", "json", "bookmarks"]);
    let flagged = world.run(&["--json", "bookmarks"]);
    let text = world.run(&["bookmarks"]);
    let quiet = world.run(&["--quiet", "bookmarks"]);
    let dry = world.run(&["--dry-run", "bookmarks"]);
    let dry_structured = world.run(&["--output", "json", "--dry-run", "bookmarks"]);

    let withheld = structured.closing()["cost"]["owned_rate_withheld"].clone();
    assert_eq!(withheld["reason"], "owner-unknown", "{structured:?}");
    assert_eq!(withheld["app"], APP);
    assert_eq!(withheld["account"], "alice");
    assert_eq!(
        withheld["next_step"],
        json!({
            "action": "fix-input",
            "template": "xr --output json auth apps update work --owner me",
        })
    );
    assert_eq!(
        flagged.closing()["cost"]["owned_rate_withheld"]["next_step"]["template"],
        "xr --json auth apps update work --owner me"
    );
    let tip = "tip: own-data reads priced at the normal rate: xr does not know who owns app \
               \"work\". If @alice owns it: xr auth apps update work --owner me";
    assert!(text.stderr.contains(tip), "{text:?}");
    assert!(!quiet.stderr.contains("tip:"), "{quiet:?}");
    assert!(dry.stdout.contains(tip), "{dry:?}");
    assert_eq!(
        dry_structured.document()["cost"]["owned_rate_withheld"],
        withheld,
        "{dry_structured:?}"
    );
}

#[tokio::test]
async fn the_step_names_the_account_by_id_when_me_would_be_another_login() {
    let world = World::new().await;
    world.answer_bookmarks("42").await;
    let mut store = world.open_store();
    store
        .save_oauth2_token_for_app(APP, "bob", "BOB-ACCESS", "REFRESH", now() + 3600)
        .expect("a second login");
    store
        .set_oauth2_account_for_app(APP, "bob", "43", Some("bob"), None)
        .expect("identify it");
    store
        .set_default_app_and_user(APP, "bob")
        .expect("make bob the default");

    let ran = world.run(&["--output", "json", "bookmarks", "-u", "alice"]);

    assert_eq!(
        ran.closing()["cost"]["owned_rate_withheld"]["next_step"]["template"],
        "xr --output json auth apps update work --owner 42",
        "{ran:?}"
    );
}

#[tokio::test]
async fn the_step_names_the_account_by_id_when_the_default_login_stores_none() {
    let world = World::new().await;
    world.answer_bookmarks("42").await;
    let mut store = world.open_store();
    store
        .save_oauth2_token_for_app(APP, "bob", "BOB-ACCESS", "REFRESH", now() + 3600)
        .expect("a login with no id");
    store
        .set_default_app_and_user(APP, "bob")
        .expect("make it the default");

    let ran = world.run(&["--output", "json", "bookmarks", "-u", "alice"]);

    assert_eq!(
        ran.closing()["cost"]["owned_rate_withheld"]["next_step"]["template"],
        "xr --output json auth apps update work --owner 42",
        "{ran:?}"
    );
}

#[tokio::test]
async fn another_recorded_owner_points_at_the_docs_and_names_no_command() {
    let world = World::new().await;
    world.answer_bookmarks("42").await;
    world.record_owner(APP, "99");

    let structured = world.run(&["--output", "json", "bookmarks"]);
    let text = world.run(&["bookmarks"]);

    let withheld = structured.closing()["cost"]["owned_rate_withheld"].clone();
    assert_eq!(withheld["reason"], "not-owner", "{structured:?}");
    let step = withheld["next_step"].as_object().expect("a step");
    assert!(step.contains_key("docs"), "{structured:?}");
    assert!(!step.contains_key("template") && !step.contains_key("command"));
    assert!(
        text.stderr
            .contains("app \"work\" is recorded as not owned by @alice. See https://"),
        "{text:?}"
    );
}

#[tokio::test]
async fn an_account_that_said_no_is_told_the_app_is_not_its_own() {
    let world = World::new().await;
    world.answer_bookmarks("42").await;
    let store = world.open_store();
    let keys = AppKeys::of(store.get_app(APP).expect("the app"));
    AppOwners::beside(&world.store())
        .decline(APP, &keys, "42")
        .expect("answer no");

    let structured = world.run(&["--output", "json", "bookmarks"]);
    let text = world.run(&["bookmarks"]);

    let withheld = structured.closing()["cost"]["owned_rate_withheld"].clone();
    assert_eq!(withheld["reason"], "not-owner", "{structured:?}");
    assert_eq!(
        withheld["next_step"],
        json!({"action": "fix-input", "docs": OWNER_DOCS}),
        "{structured:?}"
    );
    assert!(
        withheld["message"].as_str().is_some_and(
            |message| message.ends_with("\"work\" is recorded as not owned by @alice.")
        ),
        "{structured:?}"
    );
    assert!(
        text.stderr
            .contains("app \"work\" is recorded as not owned by @alice. See https://"),
        "{text:?}"
    );
}

#[tokio::test]
async fn a_confirmed_owner_takes_the_owned_rate_and_hears_nothing() {
    let world = World::new().await;
    world.answer_bookmarks("42").await;
    world.record_owner(APP, "42");

    let ran = world.run(&["--output", "json", "bookmarks"]);

    let cost = ran.closing()["cost"].clone();
    assert!(cost.get("owned_rate_withheld").is_none(), "{ran:?}");
    assert_eq!(cost["total"], "0.001", "{ran:?}");
}

#[tokio::test]
async fn an_owners_file_that_does_not_parse_holds_no_owner_and_warns_once() {
    let world = World::new().await;
    world.answer_bookmarks("42").await;
    std::fs::write(world.owners_file(), "apps: [not, a, map").expect("a broken file");

    let ran = world.run(&["--output", "json", "bookmarks"]);

    let closing = ran.closing();
    let warnings = closing["warnings"].as_array().expect("warnings");
    assert_eq!(warnings.len(), 1, "{ran:?}");
    assert!(
        warnings[0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("app-owners.yml")),
        "{ran:?}"
    );
    assert_eq!(
        closing["cost"]["owned_rate_withheld"]["reason"], "owner-unknown",
        "{ran:?}"
    );
}

#[tokio::test]
async fn status_names_an_owner_with_no_handle_by_its_account_id() {
    let world = World::new().await;
    world.record_owner(APP, "77");

    let ran = world.run(&["auth", "status"]);

    assert!(ran.stdout.contains("owner: account 77"), "{ran:?}");
}

#[tokio::test]
async fn an_owner_line_reaches_the_terminal_without_control_characters() {
    let world = World::new().await;
    world
        .open_store()
        .set_oauth2_account_for_app(APP, "alice", "42", Some("al\u{1b}[2Jice"), None)
        .expect("a hostile username");

    let recorded = world.run(&["auth", "apps", "update", APP, "--owner", "me"]);
    let status = world.run(&["auth", "status"]);

    assert_eq!(recorded.code, Some(0), "{recorded:?}");
    for (stream, mark) in [(&recorded.stderr, "Recorded "), (&status.stdout, "owner: ")] {
        let line = stream
            .lines()
            .find(|line| line.contains(mark))
            .unwrap_or_else(|| panic!("no {mark} line in {stream:?}"));
        assert!(!line.contains('\u{1b}'), "{line:?}");
    }
}

/// `xr auth oauth1` into `app` work with `args` after the pair.
fn sign_in_with_a_pair(world: &World, args: &[&str]) -> Ran {
    let command = ["--output", "json", "--app", APP, "auth", "oauth1"];
    world.run(&[&command[..], &PAIR, args].concat())
}

#[tokio::test]
async fn an_empty_owner_on_a_sign_in_forgets_the_record_and_asks_nothing() {
    let world = World::new().await;
    world.answer_token().await;

    world.record_owner(APP, "99");
    let oauth2 = world.complete_sign_in(&["work-login", "--owner", ""]);
    let after_oauth2 = world.owner_of(APP);
    world.record_owner(APP, "99");
    let oauth1 = sign_in_with_a_pair(&world, &["--owner", ""]);
    let after_oauth1 = world.owner_of(APP);
    let carried = world.run(&[
        "--output",
        "json",
        "auth",
        "oauth2",
        "--no-browser",
        "--owner",
        "",
    ]);

    for ran in [&oauth2, &oauth1] {
        assert_eq!(ran.code, Some(0), "{ran:?}");
        assert_eq!(ran.document()["owner_cleared"], true, "{ran:?}");
        assert!(ran.document().get("owner").is_none(), "{ran:?}");
        assert!(!ran.stderr.contains("Own this app?"), "{ran:?}");
    }
    assert_eq!((after_oauth2, after_oauth1), (None, None));
    assert!(
        carried.document()["instructions"]
            .as_str()
            .is_some_and(|instructions| instructions.contains("--owner ''")),
        "{carried:?}"
    );
}

#[tokio::test]
async fn a_dry_run_of_an_empty_owner_says_it_would_forget_the_record() {
    let world = World::new().await;
    let redirect = world.saved_flow();
    world.record_owner(APP, "99");
    let before = std::fs::read(world.owners_file()).expect("the record");

    let oauth2 = world.run(&[
        "--output",
        "json",
        "--dry-run",
        "auth",
        "oauth2",
        "--step",
        "2",
        "--auth-url",
        redirect,
        "--owner",
        "",
    ]);
    let oauth1 = world.run(
        &[
            &[
                "--output",
                "json",
                "--dry-run",
                "--app",
                APP,
                "auth",
                "oauth1",
            ][..],
            &PAIR,
            &["--owner", ""],
        ]
        .concat(),
    );

    for ran in [&oauth2, &oauth1] {
        assert_eq!(ran.code, Some(0), "{ran:?}");
        assert_eq!(ran.document()["owner_cleared"], true, "{ran:?}");
        assert!(ran.document().get("owner").is_none(), "{ran:?}");
    }
    assert_eq!(
        std::fs::read(world.owners_file()).expect("the record"),
        before
    );
}

#[tokio::test]
async fn a_sign_in_repeats_its_owner_handle_unless_the_lookup_finds_no_account() {
    let world = World::new().await;
    world.answer_token().await;
    world.answer_me("42", "alice").await;
    let unknown = json!({"errors": [{
        "type": "https://api.twitter.com/2/problems/resource-not-found",
        "value": "ghost",
    }]});
    world.answer("GET", "/2/users/by", 200, unknown).await;

    let by_login = world.complete_sign_in(&["--owner", "@ghost"]);
    let by_pair = sign_in_with_a_pair(&world, &["--owner", "@ghost"]);

    for ran in [by_login, by_pair] {
        let failed = ran.closing();
        assert_eq!(failed["reason"], "not-found", "{ran:?}");
        assert_eq!(
            failed["next_step"],
            json!({
                "action": "fix-input",
                "template": "xr --output json auth apps update work --owner <handle-or-user-id>",
                "docs": OWNER_DOCS,
            }),
            "{ran:?}"
        );
    }

    // An HTTP 404 has the same `reason` and says nothing about the handle.
    for (status, action) in [(404, "fix-input"), (503, "retry")] {
        let world = World::new().await;
        world.answer_token().await;
        world.answer_me("42", "alice").await;
        let failure = json!({"title": "Failed", "status": status});
        world.answer("GET", "/2/users/by", status, failure).await;

        let failed = world.complete_sign_in(&["--owner", "@alice"]).closing();

        assert_eq!(failed["next_step"]["action"], action, "{failed}");
        assert_eq!(
            failed["next_step"]["command"], "xr --output json auth apps update work --owner @alice",
            "{failed}"
        );
    }
}

#[tokio::test]
async fn a_rate_limited_owner_lookup_waits_and_retries_in_the_shape_of_a_resumed_upload() {
    let limited = json!({"title": "Too Many Requests", "status": 429});

    let world = World::new().await;
    world.answer_token().await;
    world.answer_me("42", "alice").await;
    Mock::given(method("GET"))
        .and(path("/2/users/by"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("x-rate-limit-reset", (now() + 600).to_string().as_str())
                .set_body_json(limited.clone()),
        )
        .mount(&world.api)
        .await;
    let failed = world.complete_sign_in(&["--owner", "@alice"]).closing();
    let step = &failed["next_step"];
    assert_eq!(step["action"], "wait-and-retry", "{failed}");
    assert!(step["docs"].is_string(), "{failed}");
    let left: u64 = step["command"]
        .as_str()
        .and_then(|command| {
            command.strip_prefix("xr --output json --wait-on-rate-limit --rate-limit-max-wait=")
        })
        .and_then(|rest| rest.strip_suffix(" auth apps update work --owner @alice"))
        .and_then(|secs| secs.parse().ok())
        .unwrap_or_else(|| panic!("the command waits out the reset: {failed}"));
    assert!((590..=600).contains(&left), "{failed}");

    let flags = ["--wait-on-rate-limit", "--rate-limit-max-wait=5"];
    let world = World::new().await;
    world.answer("GET", "/2/users/by", 429, limited).await;
    let pair = sign_in_with_a_pair(&world, &["--owner", "@alice"]);
    let waiting = sign_in_with_a_pair(&world, &[&["--owner", "@alice"], &flags[..]].concat());
    for (ran, template) in [
        (
            pair,
            "xr --output json auth apps update work --owner @alice",
        ),
        (
            waiting,
            "xr --output json --wait-on-rate-limit --rate-limit-max-wait=5 auth apps update work --owner @alice",
        ),
    ] {
        let failed = ran.closing();
        assert_eq!(failed["next_step"]["action"], "wait-and-retry", "{ran:?}");
        assert_eq!(failed["next_step"]["template"], template, "{ran:?}");
        assert!(failed["next_step"]["command"].is_null(), "{ran:?}");
    }
}

fn unauthorized() -> Value {
    json!({"title": "Unauthorized", "status": 401, "detail": "Unauthorized"})
}

#[tokio::test]
async fn a_pair_x_refuses_at_the_owner_lookup_is_named_and_stored_again() {
    let world = World::new().await;
    world
        .answer("GET", "/2/users/me", 401, unauthorized())
        .await;

    let ran = sign_in_with_a_pair(&world, &["--owner", "me"]);

    let failed = ran.closing();
    assert_eq!(failed["reason"], "auth-required", "{ran:?}");
    assert_eq!(
        failed["auth"],
        json!({"app": APP, "scheme": "oauth1"}),
        "{ran:?}"
    );
    assert_eq!(
        failed["next_step"],
        json!({
            "action": "fix-input",
            "template": "xr --output json auth oauth1 --app work --consumer-key <consumer-key> \
                         --consumer-secret-file <path> --access-token-file <path> \
                         --token-secret-file <path>",
        }),
        "{ran:?}"
    );
    assert!(
        failed["message"].as_str().is_some_and(|message| {
            message.ends_with("The OAuth1 pair is saved; the owner is not recorded.")
        }),
        "{ran:?}"
    );
}

#[tokio::test]
async fn a_login_x_refuses_at_the_owner_lookup_is_named_and_signed_in_again() {
    let world = World::new().await;
    world.answer_token().await;
    world
        .answer("GET", "/2/users/me", 401, unauthorized())
        .await;
    world
        .answer("GET", "/2/users/by", 401, unauthorized())
        .await;

    let by_me = world.complete_sign_in(&["work-login", "--owner", "me"]);
    let by_handle = world.complete_sign_in(&["work-login", "--owner", "@jack"]);

    for (ran, refused) in [(&by_me, "work-login"), (&by_handle, "alice")] {
        let failed = ran.closing();
        assert_eq!(failed["reason"], "auth-required", "{ran:?}");
        assert_eq!(
            failed["auth"],
            json!({"app": APP, "scheme": "oauth2", "username": refused}),
            "{ran:?}"
        );
        assert_eq!(failed["next_step"]["action"], "sign-in", "{ran:?}");
        assert!(
            failed["next_step"]["command"]
                .as_str()
                .is_some_and(|command| command.contains(&format!("oauth2 {refused} "))
                    && command.contains("--app work")),
            "{ran:?}"
        );
        assert!(
            failed["message"].as_str().is_some_and(
                |message| message.ends_with("The login is saved; the owner is not recorded.")
            ),
            "{ran:?}"
        );
    }
}

/// The lookup an unnamed sign-in repeats goes out under the token itself, not
/// a stored credential, so there is none to name.
#[tokio::test]
async fn an_unnamed_sign_in_x_refuses_twice_keeps_the_step_that_records_the_owner() {
    let world = World::new().await;
    world.answer_token().await;
    world
        .answer("GET", "/2/users/me", 401, unauthorized())
        .await;

    let ran = world.complete_sign_in(&["--owner", "me"]);

    let failed = ran.closing();
    assert!(failed.get("auth").is_none(), "{ran:?}");
    assert_eq!(
        failed["next_step"],
        json!({
            "action": "fix-input",
            "template": "xr --output json auth apps update work --owner <user-id>",
        }),
        "{ran:?}"
    );
}

#[tokio::test]
async fn apps_update_names_the_login_x_refuses_at_the_owner_lookup() {
    let world = World::new().await;
    let mut store = world.open_store();
    store
        .clear_oauth2_token_for_app(APP, "alice")
        .expect("drop the identified login");
    store
        .save_oauth2_token_for_app(APP, "bob", "BOB-ACCESS", "REFRESH", now() + 3600)
        .expect("a login with no id");
    world
        .answer("GET", "/2/users/me", 401, unauthorized())
        .await;

    let ran = world.run(&[
        "--output", "json", "auth", "apps", "update", APP, "--owner", "me",
    ]);

    let failed = ran.closing();
    assert_eq!(failed["auth"]["scheme"], "oauth2", "{ran:?}");
    assert_eq!(failed["auth"]["app"], APP, "{ran:?}");
    assert_eq!(failed["next_step"]["action"], "sign-in", "{ran:?}");
}

/// What a sign-in whose owner lookup X failed hands back, then what running
/// that step records.
async fn recorded_by_the_step(world: &World, ran: &Ran, id: &str) -> Value {
    let step = ran.closing()["next_step"].clone();
    if let Some(command) = step["command"].as_str() {
        world.api.reset().await;
        world.answer("GET", "/card.json", 200, card()).await;
        world.answer_me(id, "newcomer").await;
        let followed = world.run(&command.split(' ').skip(1).collect::<Vec<_>>());
        assert_eq!(followed.code, Some(0), "{followed:?}");
        assert_eq!(world.owner_of(APP).as_deref(), Some(id), "{followed:?}");
    }
    step
}

#[tokio::test]
async fn the_step_records_me_when_apps_update_would_resolve_the_saved_login() {
    let down = json!({"title": "Service Unavailable", "detail": "no"});
    let update_me = json!({
        "action": "retry",
        "docs": ERROR_DOCS,
        "command": "xr --output json auth apps update work --owner me",
    });
    let update_by_id = json!({
        "action": "retry",
        "docs": ERROR_DOCS,
        "template": "xr --output json auth apps update work --owner <user-id>",
    });

    let named = World::new().await;
    named
        .open_store()
        .clear_oauth2_token_for_app(APP, "alice")
        .expect("leave no other login");
    named.answer_token().await;
    named.answer("GET", "/2/users/me", 503, down.clone()).await;
    let ran = named.complete_sign_in(&["work-login", "--owner", "me"]);
    assert_eq!(recorded_by_the_step(&named, &ran, "77").await, update_me);

    let pair = World::new().await;
    pair.open_store()
        .clear_oauth2_token_for_app(APP, "alice")
        .expect("leave no login");
    pair.answer("GET", "/2/users/me", 503, down.clone()).await;
    let ran = sign_in_with_a_pair(&pair, &["--owner", "me"]);
    assert_eq!(recorded_by_the_step(&pair, &ran, "7").await, update_me);

    let beside_a_login = World::new().await;
    beside_a_login.answer("GET", "/2/users/me", 503, down).await;
    let ran = sign_in_with_a_pair(&beside_a_login, &["--owner", "me"]);
    assert_eq!(ran.closing()["next_step"], update_by_id, "{ran:?}");
    assert!(
        ran.closing()["message"].as_str().is_some_and(|message| {
            message.ends_with("The OAuth1 pair is saved; the owner is not recorded.")
        }),
        "{ran:?}"
    );
}

/// `work` with an `OAuth1` pair beside its login, and account 42 recorded as
/// the owner of both keys.
async fn owned_under_both_keys() -> World {
    let world = World::new().await;
    world
        .open_store()
        .save_oauth1_tokens_for_app(APP, "AT", "TS", "CK", "CS")
        .expect("save the pair");
    world.record_owner(APP, "42");
    world
}

/// The warnings a run's closing document carries.
fn warnings(ran: &Ran) -> Vec<Value> {
    serde_json::from_str::<Value>(&ran.stderr)
        .ok()
        .and_then(|closing| closing["warnings"].as_array().cloned())
        .unwrap_or_default()
}

#[tokio::test]
async fn a_change_of_key_that_leaves_the_owner_behind_warns_once() {
    let update = ["--output", "json", "auth", "apps", "update", APP];
    let new_client = ["--client-id", "NEW-CLIENT"];

    let world = owned_under_both_keys().await;
    let changed = world.run(&[&update[..], &new_client].concat());

    assert_eq!(changed.code, Some(0), "{changed:?}");
    assert_eq!(
        warnings(&changed),
        [json!({
            "message": "the recorded owner of \"work\" no longer applies to its new client id. \
                        Record it again: xr auth apps update work --owner <me|id>",
            "target": "xr",
        })],
        "{changed:?}"
    );

    let world = owned_under_both_keys().await;
    let text = world.run(&["auth", "apps", "update", APP, "--client-id", "NEW-CLIENT"]);
    assert!(
        text.stderr
            .contains("the recorded owner of \"work\" no longer applies"),
        "{text:?}"
    );

    let world = owned_under_both_keys().await;
    let pair = sign_in_with_a_pair(&world, &[]);
    assert_eq!(warnings(&pair).len(), 0, "the same consumer key: {pair:?}");
    let other_pair = world.run(&[
        "--output",
        "json",
        "--app",
        APP,
        "auth",
        "oauth1",
        "--consumer-key",
        "OTHER-CK",
        "--consumer-secret",
        "CS",
        "--access-token",
        "AT",
        "--token-secret",
        "TS",
    ]);
    assert_eq!(warnings(&other_pair).len(), 1, "{other_pair:?}");
    assert!(
        warnings(&other_pair)[0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("its new consumer key")),
        "{other_pair:?}"
    );
}

#[tokio::test]
async fn a_change_that_keeps_or_records_the_owner_warns_of_nothing() {
    let update = ["--output", "json", "auth", "apps", "update", APP];
    for args in [
        &["--client-id", "CLIENT-ID"][..],
        &["--client-secret", "OTHER-SECRET"],
        &["--client-id", "NEW-CLIENT", "--owner", "42"],
        &["--client-id", "NEW-CLIENT", "--owner", ""],
    ] {
        let world = owned_under_both_keys().await;

        let ran = world.run(&[&update[..], args].concat());

        assert_eq!(ran.code, Some(0), "{ran:?}");
        assert_eq!(warnings(&ran).len(), 0, "{args:?}: {ran:?}");
    }

    let world = owned_under_both_keys().await;
    let rehearsed = world.run(&[
        "--output",
        "json",
        "--dry-run",
        "auth",
        "apps",
        "update",
        APP,
        "--client-id",
        "NEW-CLIENT",
    ]);
    assert!(
        !rehearsed.stdout.contains("no longer applies"),
        "{rehearsed:?}"
    );
    assert!(
        !rehearsed.stderr.contains("no longer applies"),
        "{rehearsed:?}"
    );
}
