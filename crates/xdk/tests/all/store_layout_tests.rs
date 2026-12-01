//! A token store a handle located before the move into `~/.xurl/auth.yml`,
//! written while or after that move runs.
//!
//! Each test lays the files out as a run of `adopt_directory_layout` leaves
//! them, a crash between its two renames included, and drives the handle
//! and the move in the order the model of the move found. A handle whose
//! file the move took away has its saves refused, with the refusal naming
//! where the store is now; no test passes on a write that went into a file
//! no later call reads.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};
use xdk::api::Client;
use xdk::auth::Auth;
use xdk::config::{Config, EnvOverrides};
use xdk::store::{TokenStore, adopt_directory_layout, locate_store};

/// `~/.xurl`, `~/.xurl/auth.yml`, and `~/.xurl.migrating` under a scratch
/// home.
struct Layout {
    _home: TempDir,
    single: PathBuf,
    store: PathBuf,
    aside: PathBuf,
}

impl Layout {
    /// A single-file store at `~/.xurl` holding the app `work` with the
    /// login `alice`.
    fn single_file(alice_expired: bool) -> Self {
        let home = TempDir::new().expect("tempdir");
        let single = home.path().join(".xurl");
        let layout = Layout {
            store: single.join("auth.yml"),
            aside: home.path().join(".xurl.migrating"),
            single,
            _home: home,
        };
        let mut store = TokenStore::new_with_path(&layout.single.to_string_lossy());
        store
            .add_app("work", "CLIENT-ID", "CLIENT-SECRET")
            .expect("add work");
        store
            .save_oauth2_token_for_app(
                "work",
                "alice",
                "ALICE-AT",
                "ALICE-RT",
                expiry(alice_expired),
            )
            .expect("save alice");
        layout
    }

    /// The files a move leaves when its process dies between renaming
    /// `~/.xurl` aside and renaming it into the directory.
    fn crash_between_the_renames(&self) {
        fs::rename(&self.single, &self.aside).expect("rename aside");
    }

    /// A handle located as `TokenStore::new` locates the store.
    fn handle(&self) -> TokenStore {
        TokenStore::new_with_path(&locate_store(&self.store).to_string_lossy())
    }

    /// An `xr` call: the move, then the store it opens.
    fn xr_call(&self) -> TokenStore {
        let opened = adopt_directory_layout(&self.store);
        TokenStore::new_with_path(&opened.to_string_lossy())
    }

    fn backup(&self) -> PathBuf {
        let mut name = self.aside.clone().into_os_string();
        name.push(".bak");
        PathBuf::from(name)
    }
}

fn expiry(expired: bool) -> u64 {
    if expired {
        return 1;
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is past the epoch")
        .as_secs()
        + 3600
}

fn holds(store: &TokenStore, login: &str) -> bool {
    store.get_oauth2_token(login).is_some()
        || store.get_oauth2_token_for_app("work", login).is_some()
}

fn holds_at(path: &Path, login: &str) -> bool {
    path.is_file() && holds(&TokenStore::new_with_path(&path.to_string_lossy()), login)
}

fn write(handle: &mut TokenStore, login: &str) -> xdk::Result<()> {
    handle.save_oauth2_token(login, "AT", "RT", expiry(false))
}

/// A refused write names `now`, where the store sits.
fn refused_naming(result: &xdk::Result<()>, now: &Path) -> bool {
    result
        .as_ref()
        .is_err_and(|e| e.to_string().contains(&now.display().to_string()))
}

// ── A handle on the stranded file, after the next call finished the move ──

#[test]
fn a_handle_on_the_stranded_path_after_the_move_loses_no_write() {
    let layout = Layout::single_file(false);
    layout.crash_between_the_renames();
    let mut handle = layout.handle();
    layout.xr_call();

    let wrote = write(&mut handle, "bob");

    assert!(
        wrote.is_ok() && holds(&layout.xr_call(), "bob") || refused_naming(&wrote, &layout.store),
        "the write is in the store xr opens, or refused naming it: {wrote:?}"
    );
}

#[test]
fn a_handle_located_after_the_move_writes_into_the_store() {
    let layout = Layout::single_file(false);
    layout.crash_between_the_renames();
    layout.xr_call();
    let mut handle = layout.handle();

    write(&mut handle, "bob").expect("the write succeeds");

    assert!(holds(&layout.xr_call(), "bob"));
}

/// A move that could not make the directory puts the file back at `~/.xurl`.
#[test]
fn a_handle_on_the_stranded_path_after_the_file_went_back_loses_no_write() {
    let layout = Layout::single_file(false);
    layout.crash_between_the_renames();
    let mut handle = layout.handle();
    fs::rename(&layout.aside, &layout.single).expect("put the file back");

    let wrote = write(&mut handle, "bob");

    assert!(
        wrote.is_ok() && holds(&layout.xr_call(), "bob") || refused_naming(&wrote, &layout.single),
        "the write is in the store xr opens, or refused naming it: {wrote:?}"
    );
}

// ── Strandings, each kept as a backup by the next call ──

/// The handle on the stranded path writes each login in turn, with an `xr`
/// call after each write. Returns the logins whose write succeeded and the
/// logins some file holds afterward.
fn write_each_then_call(logins: &[&str]) -> Vec<(String, bool)> {
    let layout = Layout::single_file(false);
    layout.crash_between_the_renames();
    let mut handle = layout.handle();
    layout.xr_call();
    let written: Vec<&str> = logins
        .iter()
        .copied()
        .filter(|login| {
            let wrote = write(&mut handle, login).is_ok();
            layout.xr_call();
            wrote
        })
        .collect();
    let files = [layout.store.clone(), layout.aside.clone(), layout.backup()];
    written
        .into_iter()
        .map(|login| {
            let kept = files.iter().any(|file| holds_at(file, login));
            (login.to_string(), kept)
        })
        .collect()
}

#[test]
fn a_second_stranding_keeps_every_write_the_handle_saw_succeed() {
    for (login, kept) in write_each_then_call(&["bob", "carol"]) {
        assert!(kept, "{login}'s write succeeded and is in no file");
    }
}

#[test]
fn a_single_stranding_keeps_every_write_the_handle_saw_succeed() {
    for (login, kept) in write_each_then_call(&["bob"]) {
        assert!(kept, "{login}'s write succeeded and is in no file");
    }
}

// ── A handle on ~/.xurl, after a move died between its renames ──

#[test]
fn a_write_through_the_old_path_after_an_interrupted_move_keeps_the_store() {
    let layout = Layout::single_file(false);
    let mut handle = layout.handle();
    layout.crash_between_the_renames();

    let wrote = write(&mut handle, "bob");

    let opened = layout.xr_call();
    assert!(
        holds(&opened, "alice"),
        "the store xr opens holds the logins it held before the move"
    );
    assert!(
        wrote.is_ok() && holds(&opened, "bob") || refused_naming(&wrote, &layout.aside),
        "the write is in the store xr opens, or refused naming the stranded file: {wrote:?}"
    );
}

#[test]
fn a_write_through_the_old_path_before_the_move_is_moved_with_the_store() {
    let layout = Layout::single_file(false);
    let mut handle = layout.handle();

    write(&mut handle, "bob").expect("the write succeeds");

    let opened = layout.xr_call();
    assert!(holds(&opened, "alice") && holds(&opened, "bob"));
}

// ── A refresh through ~/.xurl across a move ──

/// X as A1 states it: a refresh token is good for one grant, and a second
/// grant with it is refused. Each grant's token is recorded; the first
/// grant runs `during` before X answers it.
struct SingleUseTokens {
    spent: Arc<Mutex<Vec<String>>>,
    during: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl wiremock::Respond for SingleUseTokens {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let body = String::from_utf8_lossy(&request.body).to_string();
        let sent = body
            .split('&')
            .find_map(|pair| pair.strip_prefix("refresh_token="))
            .unwrap_or_default()
            .to_string();
        let again = {
            let mut spent = self.spent.lock().expect("spent");
            let again = spent.contains(&sent);
            spent.push(sent);
            again
        };
        if let Some(during) = self.during.lock().expect("during").take() {
            during();
        }
        if again {
            return ResponseTemplate::new(400)
                .set_body_json(serde_json::json!({"error": "invalid_grant"}));
        }
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": "ROTATED-AT",
            "refresh_token": "ROTATED-RT",
            "expires_in": 7200
        }))
    }
}

async fn x(
    spent: &Arc<Mutex<Vec<String>>>,
    during: Option<Box<dyn FnOnce() + Send>>,
) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(SingleUseTokens {
            spent: Arc::clone(spent),
            during: Mutex::new(during),
        })
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"data": {"id": "42", "name": "Alice", "username": "alice"}}),
        ))
        .mount(&server)
        .await;
    server
}

/// A request for `alice` through the store at `store`, answered by `server`.
async fn request_as_alice(store: &Path, server_uri: &str) {
    let overrides = EnvOverrides {
        api_base_url: Some(server_uri.to_string()),
        token_url: Some(format!("{server_uri}/token")),
        info_url: Some(format!("{server_uri}/2/users/me")),
        ..EnvOverrides::default()
    };
    let cfg = Config::from_overrides(&overrides);
    let mut auth = Auth::new_with_store_path_and_overrides(&cfg, store, &overrides);
    auth.with_app_name("work");
    let _ = Client::new(&cfg, auth)
        .expect("client builds")
        .get_me()
        .send()
        .await;
}

/// Alice's refresh token in the store an `xr` call opens after a refresh
/// through a handle on `~/.xurl`; with `crash`, a move dies between its
/// renames while X holds the grant.
async fn refreshed_through_the_old_path(crash: bool) -> Option<String> {
    let layout = Layout::single_file(true);
    let spent = Arc::new(Mutex::new(Vec::new()));
    let during = crash.then(|| {
        let (single, aside) = (layout.single.clone(), layout.aside.clone());
        Box::new(move || fs::rename(single, aside).expect("rename aside"))
            as Box<dyn FnOnce() + Send>
    });
    let server = x(&spent, during).await;

    request_as_alice(&locate_store(&layout.store), &server.uri()).await;

    layout
        .xr_call()
        .get_oauth2_token_for_app("work", "alice")
        .and_then(|token| token.oauth2.as_ref())
        .map(|token| token.refresh_token.clone())
}

#[tokio::test]
async fn a_refresh_through_the_old_path_across_an_interrupted_move_keeps_the_login() {
    assert_eq!(
        refreshed_through_the_old_path(true).await.as_deref(),
        Some("ALICE-RT"),
        "the store xr opens holds alice's login as the refresh read it"
    );
}

#[tokio::test]
async fn a_refresh_through_the_old_path_with_no_move_stores_the_rotated_pair() {
    assert_eq!(
        refreshed_through_the_old_path(false).await.as_deref(),
        Some("ROTATED-RT")
    );
}
