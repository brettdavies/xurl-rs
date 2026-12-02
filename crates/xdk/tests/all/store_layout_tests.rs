//! A token store a handle located before the move into `~/.xurl/auth.yml`,
//! written while or after that move runs.
//!
//! Each test lays the files out as a run of `adopt_directory_layout` leaves
//! them, a crash between or after its two renames included, and drives the handle
//! and the move in the order the model of the move found. A handle whose
//! file the move took away has its saves refused, with the refusal naming
//! where the store is now; no test passes on a write that went into a file
//! no later call reads.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};
use xdk::api::Client;
use xdk::auth::Auth;
use xdk::auth::pending::{self, PendingOAuth2State, pending_path_for_store};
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

    /// The files a move leaves when its process dies after renaming the file
    /// into the directory and before carrying its pending sign-in state.
    fn crash_after_the_renames(&self) {
        fs::rename(&self.single, &self.aside).expect("rename aside");
        fs::create_dir(&self.single).expect("create the directory");
        fs::rename(&self.aside, &self.store).expect("rename into the directory");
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
        ..crate::common::offline()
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

// ── A refresh through a path the move takes, with an `xr` call during its grant ──

/// What sits on disk when the handle locates the store: the single file, a
/// store a move left between its renames, or that stranded store with
/// `~/.xurl` written again as a single file, as `xr` 4.3.0 and earlier
/// write it, or with `~/.xurl/auth.yml` written after the handle located
/// it, by a client that never runs the move, such as Go xurl 1.3.0 and
/// later.
#[derive(Clone, Copy)]
enum Disk {
    SingleFile,
    Stranded,
    StrandedAndSingleFileAgain,
    StrandedBesideADirectoryStore,
}

impl Layout {
    fn on_disk(disk: Disk) -> (Self, PathBuf) {
        let layout = Layout::single_file(true);
        if !matches!(disk, Disk::SingleFile) {
            layout.crash_between_the_renames();
        }
        let located = locate_store(&layout.store);
        if matches!(disk, Disk::StrandedBesideADirectoryStore) {
            TokenStore::new_with_path(&layout.store.to_string_lossy())
                .add_app("work", "CLIENT-ID", "CLIENT-SECRET")
                .expect("write ~/.xurl/auth.yml");
        }
        if matches!(disk, Disk::StrandedAndSingleFileAgain) {
            let elsewhere = layout.single.with_file_name("old-xr.yml");
            TokenStore::new_with_path(&elsewhere.to_string_lossy())
                .add_app("work", "CLIENT-ID", "CLIENT-SECRET")
                .expect("add work");
            fs::copy(&elsewhere, &layout.single).expect("write ~/.xurl again");
        }
        (layout, located)
    }

    /// Whether a file the store has been in holds alice's rotated pair.
    fn keeps_the_rotated_pair(&self) -> bool {
        [&self.single, &self.store, &self.aside, &self.backup()]
            .iter()
            .filter(|path| path.is_file())
            .any(|path| {
                TokenStore::new_with_path(&path.to_string_lossy())
                    .get_oauth2_token_for_app("work", "alice")
                    .and_then(|token| token.oauth2.as_ref())
                    .is_some_and(|token| token.refresh_token == "ROTATED-RT")
            })
    }
}

/// An `xr` call that moves the store and refreshes alice through the path
/// it opens, against its own X.
fn xr_refresh(store: &Path, server_uri: &str) {
    let opened = adopt_directory_layout(store);
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(request_as_alice(&opened, server_uri));
}

/// The refresh tokens X saw, and whether a file keeps the pair X rotated.
struct Across {
    spent: Vec<String>,
    kept: bool,
}

/// Refreshes alice through the handle `disk` locates; while X holds that
/// grant, an `xr` call moves the store and refreshes alice too, when
/// `with_xr`.
async fn refresh_across_the_move(disk: Disk, with_xr: bool) -> Across {
    let (layout, located) = Layout::on_disk(disk);
    let spent = Arc::new(Mutex::new(Vec::new()));
    let xr_side = x(&spent, None).await;
    let xr_call = Arc::new(Mutex::new(None));
    let during = with_xr.then(|| {
        let store = layout.store.clone();
        let uri = xr_side.uri();
        let xr_call = Arc::clone(&xr_call);
        Box::new(move || {
            let (done, finished) = mpsc::channel();
            let call = std::thread::spawn(move || {
                xr_refresh(&store, &uri);
                let _ = done.send(());
            });
            // X answers the handle's grant once the call ends, or after the
            // bound when the call waits for the handle's refresh to finish.
            let _ = finished.recv_timeout(Duration::from_secs(2));
            *xr_call.lock().expect("xr call") = Some(call);
        }) as Box<dyn FnOnce() + Send>
    });
    let handle_side = x(&spent, during).await;

    request_as_alice(&located, &handle_side.uri()).await;
    let call = xr_call.lock().expect("xr call").take();
    if let Some(call) = call {
        call.join().expect("the xr call ends");
    }
    let spent = spent.lock().expect("spent").clone();
    Across {
        spent,
        kept: layout.keeps_the_rotated_pair(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_through_the_old_path_across_the_move_sends_its_token_once() {
    let across = refresh_across_the_move(Disk::SingleFile, true).await;
    assert_eq!(across.spent, ["ALICE-RT"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_through_the_old_path_alone_sends_its_token_once() {
    let across = refresh_across_the_move(Disk::SingleFile, false).await;
    assert_eq!(across.spent, ["ALICE-RT"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_through_the_stranded_file_across_the_finished_move_sends_its_token_once() {
    let across = refresh_across_the_move(Disk::Stranded, true).await;
    assert_eq!(across.spent, ["ALICE-RT"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_through_the_stranded_file_alone_sends_its_token_once() {
    let across = refresh_across_the_move(Disk::Stranded, false).await;
    assert_eq!(across.spent, ["ALICE-RT"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_through_the_stranded_file_across_its_backup_keeps_the_rotated_pair() {
    let across = refresh_across_the_move(Disk::StrandedAndSingleFileAgain, true).await;
    assert!(across.kept, "a file keeps the pair X rotated");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_through_the_stranded_file_with_no_move_keeps_the_rotated_pair() {
    let across = refresh_across_the_move(Disk::StrandedAndSingleFileAgain, false).await;
    assert!(across.kept, "a file keeps the pair X rotated");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_of_a_file_stranded_beside_auth_yml_across_its_backup_keeps_the_rotated_pair() {
    let across = refresh_across_the_move(Disk::StrandedBesideADirectoryStore, true).await;
    assert!(across.kept, "a file keeps the pair X rotated");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_of_a_file_stranded_beside_auth_yml_with_no_move_keeps_the_rotated_pair() {
    let across = refresh_across_the_move(Disk::StrandedBesideADirectoryStore, false).await;
    assert!(across.kept, "a file keeps the pair X rotated");
}

// ── A write through the stranded file while the move runs ──

/// Opens an update through a handle on the stranded file with `~/.xurl`
/// written again, starts an `xr` call's move, and reports whether the move
/// finished while the update was open, then whether it finished once the
/// update closed.
fn move_during_a_write_through_the_stranded_file() -> (bool, bool) {
    let (layout, located) = Layout::on_disk(Disk::StrandedAndSingleFileAgain);
    let (inside, entered) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let writer = std::thread::spawn(move || {
        let mut handle = TokenStore::new_with_path(&located.to_string_lossy());
        handle.update(|_| {
            let _ = inside.send(());
            let _ = released.recv();
            Err::<(), _>(xdk::Error::token_store("the write is abandoned"))
        })
    });
    entered.recv().expect("the update is open");

    let store = layout.store.clone();
    let (done, finished) = mpsc::channel();
    let call = std::thread::spawn(move || {
        let _ = adopt_directory_layout(&store);
        let _ = done.send(());
    });
    let during = finished.recv_timeout(Duration::from_millis(500)).is_ok();
    release.send(()).expect("release the update");
    let _ = writer.join().expect("the writer ends");
    call.join().expect("the xr call ends");
    (during, layout.single.is_dir() && layout.store.is_file())
}

#[test]
fn the_move_waits_for_a_write_through_the_stranded_file() {
    let (during, after) = move_during_a_write_through_the_stranded_file();
    assert!(!during, "the move waits while the update is open");
    assert!(after, "the move finishes once the update closes");
}

/// A flow step 1 saved beside `path`, its state named `state`.
fn save_flow(path: &Path, state: &str) {
    let flow = PendingOAuth2State {
        code_verifier: format!("{state}-verifier"),
        state: state.into(),
        client_id: "CLIENT-ID".into(),
        app_name: "work".into(),
        created_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock is past the epoch")
            .as_secs(),
        scopes: vec!["offline.access".into()],
    };
    pending::save(&flow, &pending_path_for_store(path)).expect("save the flow");
}

/// The state of the flow a step 2 reads beside `path`, if any.
fn flow_beside(path: &Path) -> Option<String> {
    pending::load(&pending_path_for_store(path))
        .ok()
        .map(|flow| flow.state)
}

#[test]
fn a_pending_sign_in_a_crash_left_beside_the_old_path_reaches_step_2() {
    let layout = Layout::single_file(false);
    save_flow(&layout.single, "before-the-move");
    layout.crash_after_the_renames();

    let _ = layout.xr_call();
    assert_eq!(
        flow_beside(&layout.store).as_deref(),
        Some("before-the-move"),
        "step 2 reads the flow step 1 saved"
    );
    assert!(!pending_path_for_store(&layout.single).exists());
}

#[test]
fn a_pending_sign_in_reaches_step_2_across_a_finished_move() {
    let layout = Layout::single_file(false);
    save_flow(&layout.single, "before-the-move");

    let _ = layout.xr_call();
    assert_eq!(
        flow_beside(&layout.store).as_deref(),
        Some("before-the-move")
    );
}

#[test]
fn a_pending_sign_in_a_crash_left_gives_way_to_one_saved_since() {
    let layout = Layout::single_file(false);
    save_flow(&layout.single, "before-the-move");
    layout.crash_after_the_renames();
    save_flow(&layout.store, "after-the-move");

    let _ = layout.xr_call();
    assert_eq!(
        flow_beside(&layout.store).as_deref(),
        Some("after-the-move")
    );
    assert!(
        !pending_path_for_store(&layout.single).exists(),
        "the older flow's verifier is not left on disk"
    );
}

#[test]
fn a_pending_sign_in_a_crashed_finish_left_beside_the_stranded_path_reaches_step_2() {
    let layout = Layout::single_file(false);
    layout.crash_after_the_renames();
    save_flow(&layout.aside, "while-stranded");

    let _ = layout.xr_call();
    assert_eq!(
        flow_beside(&layout.store).as_deref(),
        Some("while-stranded")
    );
    assert!(!pending_path_for_store(&layout.aside).exists());
}

#[test]
fn a_directory_at_the_old_pending_path_is_not_carried() {
    let layout = Layout::single_file(false);
    layout.crash_after_the_renames();
    fs::create_dir(pending_path_for_store(&layout.single)).expect("a directory");

    let _ = layout.xr_call();
    assert!(!pending_path_for_store(&layout.store).exists());
}

#[cfg(unix)]
#[test]
fn a_link_at_the_old_pending_path_is_not_carried() {
    let layout = Layout::single_file(false);
    layout.crash_after_the_renames();
    std::os::unix::fs::symlink(
        layout.single.join("nowhere"),
        pending_path_for_store(&layout.single),
    )
    .expect("a dangling link");

    let _ = layout.xr_call();
    assert!(
        fs::symlink_metadata(pending_path_for_store(&layout.store)).is_err(),
        "no link reaches auth.yml.pending"
    );
}

#[cfg(unix)]
#[test]
fn a_link_that_points_nowhere_at_the_new_pending_path_keeps_its_name() {
    let layout = Layout::single_file(false);
    save_flow(&layout.single, "before-the-move");
    layout.crash_after_the_renames();
    let new_pending = pending_path_for_store(&layout.store);
    std::os::unix::fs::symlink(layout.single.join("nowhere"), &new_pending)
        .expect("a dangling link");

    let _ = layout.xr_call();
    assert!(
        fs::symlink_metadata(&new_pending)
            .expect("the link is still there")
            .file_type()
            .is_symlink(),
        "the old flow replaced a name something already held"
    );
    assert!(!pending_path_for_store(&layout.single).exists());
}

/// With no store directory yet, the link to the new pending path fails because
/// the directory is missing, and so does the rename that follows: the flow stays
/// where step 1 saved it.
#[test]
fn a_flow_beside_a_missing_store_directory_stays_where_it_is() {
    let home = TempDir::new().expect("tempdir");
    let single = home.path().join(".xurl");
    save_flow(&single, "waiting");
    let pending = pending_path_for_store(&single);
    assert!(pending.exists(), "the flow was saved");

    let _ = adopt_directory_layout(&single.join("auth.yml"));

    assert!(
        pending.exists(),
        "the flow beside a missing store directory was deleted"
    );
}

#[test]
fn the_flow_beside_the_stranded_store_wins_the_finished_move() {
    let layout = Layout::single_file(false);
    save_flow(&layout.single, "before-the-move");
    layout.crash_between_the_renames();
    save_flow(&layout.aside, "while-stranded");

    let _ = layout.xr_call();
    assert_eq!(
        flow_beside(&layout.store).as_deref(),
        Some("while-stranded")
    );
    assert!(!pending_path_for_store(&layout.single).exists());
    assert!(!pending_path_for_store(&layout.aside).exists());
}

// ── A headless sign-in's step 2 through ~/.xurl across a move ──

/// X's token endpoint for a code grant; `during` runs before X answers.
struct CodeGrant {
    during: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl wiremock::Respond for CodeGrant {
    fn respond(&self, _request: &Request) -> ResponseTemplate {
        if let Some(during) = self.during.lock().expect("during").take() {
            during();
        }
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": "CAROL-AT",
            "refresh_token": "CAROL-RT",
            "expires_in": 7200
        }))
    }
}

type During = Box<dyn FnOnce() + Send>;

/// X's token endpoint, answering carol's code after `during` runs.
async fn token_endpoint(during: Option<During>) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(CodeGrant {
            during: Mutex::new(during),
        })
        .mount(&server)
        .await;
    server
}

/// An embedder's `Auth` on the single-file path, signing in with
/// `CLIENT-ID` through `server`.
fn embedder(layout: &Layout, server: &MockServer) -> Auth {
    let overrides = EnvOverrides {
        token_url: Some(format!("{}/token", server.uri())),
        client_id: Some("CLIENT-ID".into()),
        ..crate::common::offline()
    };
    let cfg = Config::from_overrides(&overrides);
    Auth::new_with_store_path_and_overrides(&cfg, &layout.single, &overrides)
}

/// Step 2 for `carol`, answering the flow saved beside `single`.
async fn carol_step_2(auth: &mut Auth, single: &Path) -> xdk::Result<String> {
    auth.remote_oauth2_step2(
        &reqwest::Client::new(),
        "http://localhost:8080/callback?state=carol-flow&code=CAROL-CODE",
        "carol",
        &pending_path_for_store(single),
    )
    .await
}

/// An `xr` call's move, started while X holds the code; X answers once the
/// move ends, or after the bound when the move waits for the exchange. The
/// move's thread lands in `mover`.
fn move_during(layout: &Layout, mover: &Arc<Mutex<Option<std::thread::JoinHandle<()>>>>) -> During {
    let store = layout.store.clone();
    let mover = Arc::clone(mover);
    Box::new(move || {
        let (done, finished) = mpsc::channel();
        let call = std::thread::spawn(move || {
            let _ = adopt_directory_layout(&store);
            let _ = done.send(());
        });
        let _ = finished.recv_timeout(Duration::from_secs(2));
        *mover.lock().expect("mover") = Some(call);
    })
}

fn join_the_move(mover: &Mutex<Option<std::thread::JoinHandle<()>>>) {
    let call = mover.lock().expect("mover").take();
    if let Some(call) = call {
        call.join().expect("the move ends");
    }
}

/// Step 2 of a headless sign-in for `carol` by an embedder whose store is
/// the single file at `~/.xurl`; with `move_during`, an `xr` call moves the
/// store while X holds the code. Returns step 2's result and whether the
/// store an `xr` call opens afterwards holds carol's login, after asserting
/// that no flow is left beside either path.
async fn step_2_through_the_old_path(move_during_it: bool) -> (xdk::Result<String>, bool) {
    let layout = Layout::single_file(false);
    save_flow(&layout.single, "carol-flow");
    let mover = Arc::new(Mutex::new(None));
    let server = token_endpoint(move_during_it.then(|| move_during(&layout, &mover))).await;
    let mut auth = embedder(&layout, &server);
    auth.with_app_name("work");
    let signed_in = carol_step_2(&mut auth, &layout.single).await;
    join_the_move(&mover);
    if signed_in.is_ok() {
        assert_eq!(flow_beside(&layout.single), None, "the spent flow is gone");
        assert_eq!(flow_beside(&layout.store), None, "and was not carried");
    }
    let kept = layout
        .xr_call()
        .get_oauth2_token_for_app("work", "carol")
        .is_some();
    (signed_in, kept)
}

#[tokio::test]
async fn a_step_2_exchange_through_the_old_path_across_a_move_keeps_the_login() {
    let (signed_in, kept) = step_2_through_the_old_path(true).await;
    assert!(signed_in.is_ok(), "step 2 succeeds: {signed_in:?}");
    assert!(kept, "the store xr opens holds the login X answered");
}

#[tokio::test]
async fn a_step_2_exchange_through_the_old_path_with_no_move_keeps_the_login() {
    let (signed_in, kept) = step_2_through_the_old_path(false).await;
    assert!(signed_in.is_ok(), "step 2 succeeds: {signed_in:?}");
    assert!(kept);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_step_2_that_waits_out_a_move_is_refused_before_its_code_goes_out() {
    let layout = Layout::single_file(false);
    save_flow(&layout.single, "carol-flow");
    let server = token_endpoint(None).await;
    let mut lock_name = layout.single.clone().into_os_string();
    lock_name.push(".refresh.lock");
    let the_moves_lock = fs::File::create(PathBuf::from(lock_name)).expect("the lock file");
    the_moves_lock
        .lock()
        .expect("the move holds the refresh lock");
    let mut auth = embedder(&layout, &server);
    auth.with_app_name("work");
    let single = layout.single.clone();
    let step_2 = tokio::spawn(async move { carol_step_2(&mut auth, &single).await });
    // Step 2 reaches the lock well within this; one that has not yet is
    // refused by its first check, which sends nothing either.
    tokio::time::sleep(Duration::from_millis(500)).await;
    layout.crash_after_the_renames();
    the_moves_lock.unlock().expect("the move ends");

    let refused = step_2.await.expect("step 2 joins");
    assert!(refused.is_err(), "step 2 is refused: {refused:?}");
    let sent = server.received_requests().await.expect("recorded").len();
    assert_eq!(sent, 0, "the code is not sent to X");
}

#[tokio::test]
async fn a_step_2_exchange_keeps_the_login_when_the_store_is_written_and_moved_meanwhile() {
    let home = TempDir::new().expect("tempdir");
    let single = home.path().join(".xurl");
    let layout = Layout {
        store: single.join("auth.yml"),
        aside: home.path().join(".xurl.migrating"),
        single,
        _home: home,
    };
    save_flow(&layout.single, "carol-flow");
    let mover = Arc::new(Mutex::new(None));
    let then_moved = move_during(&layout, &mover);
    let single = layout.single.clone();
    let written_then_moved: During = Box::new(move || {
        TokenStore::new_with_path(&single.to_string_lossy())
            .add_app("work", "CLIENT-ID", "CLIENT-SECRET")
            .expect("another writer creates the store");
        then_moved();
    });
    let server = token_endpoint(Some(written_then_moved)).await;
    let mut auth = embedder(&layout, &server);

    let signed_in = carol_step_2(&mut auth, &layout.single).await;
    join_the_move(&mover);
    assert!(signed_in.is_ok(), "step 2 succeeds: {signed_in:?}");
    let opened = layout.xr_call();
    assert!(
        opened.get_oauth2_token_for_app("work", "carol").is_some(),
        "the store xr opens holds the login X answered"
    );
}
