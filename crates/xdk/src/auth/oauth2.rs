//! `OAuth2` PKCE flow and token refresh.
//!
//! Implements the browser-based `OAuth2` authorization code flow with PKCE
//! (Proof Key for Code Exchange) as used by the X API.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use url::Url;

use super::Auth;
use super::answer_text::Sent;
use super::callback;
use super::pending;
use super::token_endpoint::{self, Grant};
use crate::error::{
    AUTH_URL_UNUSABLE, BROWSER_OPEN_FAILED, Error, PENDING_APP_MISMATCH, PENDING_SCOPE_MISMATCH,
    REDIRECT_INVALID_URL, REDIRECT_MISSING_CODE, REDIRECT_MISSING_STATE, REDIRECT_STATE_MISMATCH,
    Result,
};
use crate::store::{MintedFrom, OAuth2Token, RefreshLock};
use tokio_util::sync::CancellationToken;

/// The scope that makes X issue a refresh token. Every sign-in requests it:
/// without one the login ends when the access token does, within hours.
pub const OFFLINE_ACCESS: &str = "offline.access";

/// Every `OAuth2` scope a sign-in can request, and the set it requests when
/// the caller names none.
#[must_use]
pub fn get_oauth2_scopes() -> Vec<&'static str> {
    vec![
        // Read scopes
        "tweet.read",
        "users.read",
        "bookmark.read",
        "follows.read",
        "list.read",
        "block.read",
        "mute.read",
        "like.read",
        "users.email",
        "dm.read",
        "broadcast.read",
        "calls.read",
        // Write scopes
        "tweet.write",
        "tweet.moderate.write",
        "follows.write",
        "bookmark.write",
        "block.write",
        "mute.write",
        "like.write",
        "list.write",
        "media.write",
        "dm.write",
        "broadcast.write",
        "calls.write",
        // Other scopes
        "offline.access",
        "space.read",
    ]
}

/// Narrows a sign-in to `requested`, in the order [`get_oauth2_scopes`] lists
/// them, with [`OFFLINE_ACCESS`] added.
///
/// # Errors
///
/// Returns [`Error::Validation`] with rule `unknown-scope` when `requested`
/// carries a name outside [`get_oauth2_scopes`], the unknown names, joined
/// by `, `, in `value`.
pub fn narrow_oauth2_scopes<S: AsRef<str>>(requested: &[S]) -> Result<Vec<&'static str>> {
    let known = get_oauth2_scopes();
    let unknown: Vec<&str> = requested
        .iter()
        .map(AsRef::as_ref)
        .filter(|name| !known.contains(name))
        .collect();
    if !unknown.is_empty() {
        return Err(Error::validation_of("unknown-scope", unknown.join(", ")));
    }
    Ok(known
        .into_iter()
        .filter(|scope| {
            *scope == OFFLINE_ACCESS || requested.iter().any(|name| name.as_ref() == *scope)
        })
        .collect())
}

/// Generates a PKCE code verifier and its S256 challenge.
#[must_use]
pub fn generate_code_verifier_and_challenge() -> (String, String) {
    let b: [u8; 32] = rand::random();
    let verifier = URL_SAFE_NO_PAD.encode(b);
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(hasher.finalize());
    (verifier, challenge)
}

/// A fresh CSRF state nonce: 32 random bytes in the URL-safe base64 alphabet
/// without padding. No character of it is encoded in the authorize URL or in
/// the redirect, so the listener and the headless step read it back the same
/// whatever encoding the provider's redirect uses.
fn new_state() -> String {
    let bytes: [u8; 32] = rand::random();
    URL_SAFE_NO_PAD.encode(bytes)
}

/// The base of the authorization URL, as `auth` names it.
///
/// # Errors
///
/// Returns [`Error::InvalidUrl`] if it cannot be parsed.
fn authorize_url(auth: &Auth) -> Result<Url> {
    Url::parse(auth.auth_url()).map_err(|e| {
        Error::invalid_url(format!(
            "{AUTH_URL_UNUSABLE} '{}' is not one a URL can be built from (cause: {e})",
            auth.auth_url()
        ))
        .with_source(e)
    })
}

/// Builds the `OAuth2` authorization URL with all required query parameters.
///
/// # Errors
///
/// Returns an error if the base authorization URL cannot be parsed.
pub(crate) fn build_auth_url(auth: &Auth, state: &str, challenge: &str) -> Result<String> {
    let scopes = auth.oauth2_scopes().join(" ");
    let mut auth_url = authorize_url(auth)?;
    auth_url
        .query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", auth.client_id())
        .append_pair("redirect_uri", auth.redirect_uri())
        .append_pair("scope", &scopes)
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256");

    Ok(auth_url.to_string())
}

/// Exchanges an authorization code for an access token and saves it.
///
/// Performs the full post-authorization pipeline: POST to token endpoint,
/// parse response, resolve the storage key, compute expiration, and save to
/// the token store under `app_name`, the app [`sign_in_app`] read before the
/// consent. The storage key is resolved in three branches:
///
/// - caller supplied non-empty `username` -> save under that name, with no
///   `/2/users/me` lookup;
/// - caller supplied empty `username` and the lookup succeeds -> save under
///   the username X answered with, with the account's id beside the token;
/// - caller supplied empty `username` and the lookup fails -> save into
///   `app_name`'s unnamed (`/me`-failed salvage) slot and warn with a
///   `tracing` warning, so the access token isn't discarded along with the
///   lookup failure.
///
/// The flow saved at `pending_path`, when there is one, is deleted after the
/// save and before the store's refresh lock is released.
///
/// # Errors
///
/// Returns the store's refusal, before the code is sent, when the store file
/// exists but cannot be loaded or cannot be written, or holds no app by the
/// name the sign-in is for, and an error naming the store's refresh lock
/// when it cannot be opened or locked. Returns an error if the
/// token-exchange request fails or the response is missing an access token,
/// and the error [`pending::delete`] returns. A failed `/2/users/me` lookup is
/// warned, not returned.
pub(crate) async fn exchange_code_for_token(
    auth: &mut Auth,
    http: &reqwest::Client,
    code: &str,
    verifier: &str,
    username: &str,
    app_name: &str,
    pending_path: Option<&std::path::Path>,
) -> Result<String> {
    // A code is single-use: the store refuses before the code is spent on
    // tokens it could not keep.
    auth.token_store.reload();
    refuse_unless_store_keeps(auth, app_name)?;
    // Held to the save, so a move of the store waits for the exchange rather
    // than take the path the tokens are saved through. A store not written
    // yet takes it too, since another writer can create the file meanwhile;
    // only a missing directory, where no lock file can go, takes none.
    let store_dir = auth.token_store.file_path.parent();
    let _refresh_lock = if store_dir.is_some_and(std::path::Path::is_dir) {
        let lock = RefreshLock::acquire_off_runtime(auth.token_store.file_path.clone()).await?;
        auth.token_store.reload();
        refuse_unless_store_keeps(auth, app_name)?;
        Some(lock)
    } else {
        None
    };
    let token_url = auth.token_url().to_string();
    let request = token_endpoint::post(&token_url)?
        .timeout(Duration::from_secs(auth.http_timeout_secs()))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", auth.redirect_uri()),
            ("client_id", auth.client_id()),
            ("code_verifier", verifier),
        ])
        .basic_auth(auth.client_id(), Some(auth.client_secret()));
    // If the endpoint spent the code before it failed, sending it again
    // answers with the refusal that starts over.
    let token_endpoint::Answer {
        access_token,
        body: token_data,
    } = token_endpoint::answer(
        request,
        &token_url,
        Grant::Code,
        &Sent::new(auth.client_id(), auth.client_secret(), &[code, verifier]),
    )
    .await?;

    let refresh_token = token_data["refresh_token"]
        .as_str()
        .unwrap_or("")
        .to_string();

    let expires_in = token_data["expires_in"].as_u64().unwrap_or(7200);

    let expiration_time = epoch_secs(SystemTime::now()) + expires_in;

    let mut token = OAuth2Token {
        access_token: access_token.clone(),
        refresh_token,
        expiration_time,
        user_id: None,
        account_username: None,
        display_name: None,
    };
    if username.is_empty() {
        match auth.fetch_identity(http, &access_token).await {
            Ok(identity) => {
                identity.record_on(&mut token);
                auth.token_store.put_answered_oauth2_token(
                    app_name,
                    Some(&identity.username),
                    token,
                    false,
                )?;
            }
            Err(_) => {
                tracing::warn!(
                    target: "xdk::auth",
                    "token exchange succeeded but /2/users/me lookup failed; token stored under unnamed slot"
                );
                auth.token_store
                    .put_oauth2_token(app_name, None, token, false)?;
            }
        }
    } else {
        auth.token_store
            .put_oauth2_token(app_name, Some(username), token, false)?;
    }

    // First-signed-in-app auto-default: if the user authenticated against a
    // named app and the previous default app holds no credentials, promote
    // the just-signed-in app to default so subsequent invocations resolve
    // it without an explicit `--app NAME`. No-op on subsequent sign-ins or
    // when the user has already configured a credentialed default.
    let _ = auth
        .token_store
        .promote_to_default_if_first_credentialed(app_name)?;

    // Before the lock goes, so a move waiting for it has no spent flow to
    // carry into the directory.
    if let Some(pending_path) = pending_path {
        pending::delete(pending_path)?;
    }

    Ok(access_token)
}

/// Runs the full `OAuth2` PKCE authorization flow.
///
/// `browser_opener` receives the authorize URL after the callback listener
/// has bound and entered its accept loop, so a browser cannot reach the
/// callback before the socket is draining. The binary passes `open::that`;
/// tests pass a recording closure. When the opener fails the listener is
/// cancelled at once and the flow returns the browser-open error rather than
/// waiting out the callback timeout.
///
/// `cancel` is the caller's stop: the binary cancels it on a shutdown
/// signal. The flow never cancels it itself, however the sign-in ends, so a
/// cancelled token means the caller stopped it. The flow registers no signal
/// handler of its own.
///
/// # Errors
///
/// Returns the store's refusal, as [`Auth::oauth2_flow`] names it, before the
/// listener binds, and an error if the authorization URL is invalid, the
/// opener fails, the callback server fails, or the token exchange fails.
pub async fn run_oauth2_flow<F>(
    auth: &mut Auth,
    http: &reqwest::Client,
    username: &str,
    cancel: CancellationToken,
    browser_opener: F,
) -> Result<String>
where
    F: Fn(&str) -> std::io::Result<()> + Send + Sync + 'static,
{
    run_flow(auth, http, username, None, cancel, browser_opener).await
}

/// [`run_oauth2_flow`] with the callback served on `listener`, a socket the
/// caller has already bound at the port its redirect URI names, instead of
/// one the flow binds; see [`callback::wait_for_callback_on`].
///
/// # Errors
///
/// As [`run_oauth2_flow`], and an error when `listener` is bound to a port
/// other than the redirect URI's.
pub async fn run_oauth2_flow_on<F>(
    auth: &mut Auth,
    http: &reqwest::Client,
    username: &str,
    listener: std::net::TcpListener,
    cancel: CancellationToken,
    browser_opener: F,
) -> Result<String>
where
    F: Fn(&str) -> std::io::Result<()> + Send + Sync + 'static,
{
    run_flow(auth, http, username, Some(listener), cancel, browser_opener).await
}

async fn run_flow<F>(
    auth: &mut Auth,
    http: &reqwest::Client,
    username: &str,
    listener: Option<std::net::TcpListener>,
    cancel: CancellationToken,
    browser_opener: F,
) -> Result<String>
where
    F: Fn(&str) -> std::io::Result<()> + Send + Sync + 'static,
{
    let app_name = sign_in_app(auth);
    // The person's consent is asked for only when the store can keep the
    // tokens it buys.
    auth.token_store.reload();
    refuse_unless_store_keeps(auth, &app_name)?;
    let state = new_state();

    let (verifier, challenge) = generate_code_verifier_and_challenge();

    let auth_url_str = build_auth_url(auth, &state, &challenge)?;

    // Parse the resolved redirect URI; the listener binds host, port, and path
    // from it. Validation already accepted https or http+loopback at write and
    // resolve time, so a parse failure here is a programmer error.
    let redirect_parsed = Url::parse(auth.redirect_uri())
        .map_err(|e| Error::auth_with_cause("InvalidURL", &e).with_source(e))?;

    // The opener runs on the listener's bind-success hook. A failed open
    // stops the listener immediately rather than waiting out the callback
    // timeout, through a child token so the caller's stays as it was, and the
    // flag below turns that stop into the browser-open error the caller can
    // act on.
    let listener_stop = cancel.child_token();
    let opener_failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let opener_failed_for_closure = std::sync::Arc::clone(&opener_failed);
    let stop_for_closure = listener_stop.clone();
    let on_bound = move || {
        if browser_opener(&auth_url_str).is_err() {
            opener_failed_for_closure.store(true, std::sync::atomic::Ordering::SeqCst);
            stop_for_closure.cancel();
        }
    };

    let code_result = match listener {
        Some(listener) => {
            callback::wait_for_callback_on(
                listener,
                &redirect_parsed,
                &state,
                listener_stop,
                on_bound,
            )
            .await
        }
        None => {
            callback::wait_for_callback_with(&redirect_parsed, &state, listener_stop, on_bound)
                .await
        }
    };

    if opener_failed.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(Error::auth(BROWSER_OPEN_FAILED));
    }

    let code = code_result?;
    exchange_code_for_token(auth, http, &code, &verifier, username, &app_name, None).await
}

/// The app a sign-in stores its login under: the one `auth` took its client
/// from, read before the consent and the exchange, so an app another sign-in
/// makes the default meanwhile does not take the login. A default the store
/// does not hold stays unnamed, for the save to create.
fn sign_in_app(auth: &Auth) -> String {
    let active = auth.token_store.get_active_app_name(auth.app_name());
    if auth.token_store.get_app(active).is_some() {
        active.to_string()
    } else {
        auth.app_name().to_string()
    }
}

/// Runs step 1 of the remote `OAuth2` PKCE flow (headless machines).
///
/// Generates the PKCE verifier/challenge and state nonce, builds the
/// authorization URL, and persists the PKCE state to `pending_path` so
/// that a subsequent call to [`run_remote_step2`] can complete the exchange.
///
/// Returns the authorization URL that the user should open in a browser
/// on another machine. The saved flow names the app the sign-in is for: the
/// one `auth` names, else the store's active app.
///
/// # Errors
///
/// Returns the store's refusal when the store file exists but cannot be
/// loaded or cannot be written, or holds no app by the name the sign-in is
/// for, and an error if the authorization URL is invalid or the pending state
/// file cannot be written.
pub fn run_remote_step1(auth: &Auth, pending_path: &std::path::Path) -> Result<String> {
    check_remote_step1(auth, pending_path)?;

    let state = new_state();
    let (verifier, challenge) = generate_code_verifier_and_challenge();

    let auth_url_str = build_auth_url(auth, &state, &challenge)?;

    let now = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let pending_state = pending::PendingOAuth2State {
        code_verifier: verifier,
        state,
        client_id: auth.client_id().to_string(),
        app_name: auth
            .token_store
            .get_active_app_name(auth.app_name())
            .to_string(),
        created_at: now,
        scopes: auth
            .oauth2_scopes()
            .iter()
            .map(ToString::to_string)
            .collect(),
    };

    pending::save(&pending_state, pending_path)?;

    Ok(auth_url_str)
}

/// Runs step 2 of the remote `OAuth2` PKCE flow (headless machines).
///
/// Loads the pending PKCE state from `pending_path`, validates the state
/// and client ID, extracts the authorization code from `redirect_url`,
/// exchanges it for an access token, and saves the token to the store.
///
/// The scope set is the one step 1 saved: the consent the redirect URL
/// answers was given for it. A scope set chosen on `auth` since then
/// ([`Auth::with_oauth2_scopes`]) must name the same scopes.
///
/// The pending state file is deleted only on success — on any error the
/// file is preserved so the user can retry.
///
/// # Errors
///
/// Returns an error if the pending state is missing/expired/invalid,
/// the client ID or the chosen scope set doesn't match, the state
/// parameter doesn't match, the redirect URL is missing the code, or the
/// token exchange fails.
pub async fn run_remote_step2(
    auth: &mut Auth,
    http: &reqwest::Client,
    redirect_url: &str,
    username: &str,
    pending_path: &std::path::Path,
) -> Result<String> {
    let app_name = sign_in_app(auth);
    let pending_state = pending::load(pending_path)?;
    check_flow(auth, &pending_state)?;
    let code = redirect_code(&pending_state, redirect_url)?;

    let access_token = exchange_code_for_token(
        auth,
        http,
        &code,
        &pending_state.code_verifier,
        username,
        &app_name,
        Some(pending_path),
    )
    .await?;

    Ok(access_token)
}

/// [`Auth::check_remote_oauth2_step1`]: the refusals [`run_remote_step1`]
/// meets before it saves the flow, in the order it meets them, and the
/// warning it gives when the flow it saves replaces one.
///
/// # Errors
///
/// As [`run_remote_step1`], up to the save.
pub(crate) fn check_remote_step1(auth: &Auth, pending_path: &std::path::Path) -> Result<()> {
    refuse_unless_store_keeps(auth, auth.app_name())?;
    authorize_url(auth)?;
    pending::check_save_target(pending_path)?;
    if std::fs::symlink_metadata(pending_path).is_ok_and(|meta| meta.is_file()) {
        tracing::warn!(target: "xdk::auth", "overwriting previous pending auth flow");
    }
    Ok(())
}

/// [`Auth::check_remote_oauth2_step2`]: the refusals [`run_remote_step2`]
/// meets before it sends the code, in the order it meets them.
///
/// # Errors
///
/// As [`run_remote_step2`], up to the token exchange.
pub(crate) fn check_remote_step2(
    auth: &Auth,
    redirect_url: Option<&str>,
    pending_path: &std::path::Path,
) -> Result<()> {
    let pending_state = pending::peek(pending_path)?;
    check_flow(auth, &pending_state)?;
    if let Some(redirect_url) = redirect_url {
        redirect_code(&pending_state, redirect_url)?;
    }
    refuse_unless_store_keeps(auth, &sign_in_app(auth))
}

/// The store's refusal of the tokens a sign-in would buy: the file cannot be
/// loaded or written, or holds no app named `app_name`.
fn refuse_unless_store_keeps(auth: &Auth, app_name: &str) -> Result<()> {
    auth.token_store.refuse_unless_writable()?;
    auth.token_store.refuse_if_app_missing(app_name)
}

/// Refuses a saved flow that belongs to another client or names other scopes
/// than this run chose.
fn check_flow(auth: &Auth, pending_state: &pending::PendingOAuth2State) -> Result<()> {
    // Validate client_id matches runtime context
    if pending_state.client_id != auth.client_id() {
        return Err(Error::auth(format!(
            "{PENDING_APP_MISMATCH} {:?} (client_id: {}), \
             but current context uses client_id: {}. Re-run step 1 with the correct --app",
            pending_state.app_name,
            pending_state.client_id,
            auth.client_id()
        )));
    }

    if let Some(chosen) = auth.chosen_oauth2_scopes() {
        let saved = pending_state.requested_scopes();
        if chosen != saved {
            return Err(Error::auth(format!(
                "{PENDING_SCOPE_MISMATCH} {}, but this step names {}. \
                 Drop the scope choice from step 2, or re-run step 1 with it",
                saved.join(" "),
                chosen.join(" ")
            )));
        }
    }
    Ok(())
}

/// The authorization code `redirect_url` carries, if it answers the saved
/// flow.
fn redirect_code(
    pending_state: &pending::PendingOAuth2State,
    redirect_url: &str,
) -> Result<String> {
    // Parse redirect URL to extract query parameters
    let parsed = Url::parse(redirect_url)
        .map_err(|e| Error::auth_with_cause(REDIRECT_INVALID_URL, &e).with_source(e))?;

    let callback::RedirectParams {
        code,
        state,
        error,
        error_description,
    } = callback::redirect_params(parsed.query().unwrap_or(""));

    // Validate state first (CSRF check before revealing anything about code)
    let state = state.ok_or_else(|| Error::auth(REDIRECT_MISSING_STATE))?;

    if state != pending_state.state {
        return Err(Error::auth(REDIRECT_STATE_MISMATCH));
    }

    if let Some(error) = error {
        return Err(Error::auth(callback::provider_refusal(
            &error,
            error_description.as_deref(),
        )));
    }

    code.ok_or_else(|| Error::auth(REDIRECT_MISSING_CODE))
}

/// The stored OAuth2 token a request for `username` would use, if any.
///
/// An empty `username` follows the empty-caller precedence of
/// [`Auth::get_oauth2_header`]: `default_user` or the first named token in
/// the active app, then the unnamed (`/me`-failed salvage) slot. A named
/// caller reads its own entry in the active app. Both lookups are scoped to
/// the active app, so a `--app NAME` invocation reads NAME's tokens rather
/// than whichever app happens to be the default.
pub(crate) fn stored_oauth2_token(auth: &Auth, username: &str) -> Option<OAuth2Token> {
    stored_oauth2_user(auth, username).map(|(_, token)| token)
}

/// [`stored_oauth2_token`] with the name the token is stored under, which is
/// `None` for the unnamed slot.
pub(crate) fn stored_oauth2_user(
    auth: &Auth,
    username: &str,
) -> Option<(Option<String>, OAuth2Token)> {
    let app_name = auth.app_name();
    let store = &auth.token_store;
    let (stored_as, token) = if username.is_empty() {
        match store.first_oauth2_user_for_app(app_name) {
            Some((name, token)) => (Some(name.to_string()), token),
            None => (None, store.get_oauth2_token_unnamed_for_app(app_name)?),
        }
    } else {
        let token = store.get_oauth2_token_for_app(app_name, username)?;
        (Some(username.to_string()), token)
    };
    token.oauth2.clone().map(|token| (stored_as, token))
}

/// Whether the stored expiry has passed.
pub(crate) fn is_expired(token: &OAuth2Token) -> bool {
    epoch_secs(SystemTime::now()) >= token.expiration_time
}

/// Seconds since the Unix epoch, the store's expiry representation.
pub(crate) fn epoch_secs(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// What a refresh grant returned.
pub(crate) struct RefreshedToken {
    pub(crate) access_token: String,
    /// Empty when X returned no refresh token.
    /// `None` when the response carried no `refresh_token`: the caller keeps
    /// the one it sent, per RFC 6749 section 6.
    pub(crate) refresh_token: Option<String>,
    pub(crate) expires_at: SystemTime,
}

impl RefreshedToken {
    pub(crate) fn expiration_time(&self) -> u64 {
        epoch_secs(self.expires_at)
    }
}

/// POSTs the refresh grant and parses the new pair. The one refresh request
/// both the store-backed and the in-code credential paths send.
///
/// # Errors
///
/// Returns the failure [`token_endpoint`] reads from the answer: a refused
/// refresh token or client, or an answer with no access token, is
/// [`Error::Auth`], and one the endpoint did not process is the failure any
/// request to X reports.
pub(crate) async fn refresh_grant(
    token_url: &str,
    timeout: Duration,
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> Result<RefreshedToken> {
    let request = token_endpoint::post(token_url)?
        .timeout(timeout)
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
        ])
        .basic_auth(client_id, Some(client_secret));
    let token_endpoint::Answer {
        access_token,
        body: token_data,
    } = token_endpoint::answer(
        request,
        token_url,
        Grant::Refresh,
        &Sent::new(client_id, client_secret, &[refresh_token]),
    )
    .await?;
    let refresh_token = token_data["refresh_token"]
        .as_str()
        .filter(|token| !token.is_empty())
        .map(str::to_string);
    let expires_in = token_data["expires_in"].as_u64().unwrap_or(7200);

    Ok(RefreshedToken {
        access_token,
        refresh_token,
        expires_at: SystemTime::now() + Duration::from_secs(expires_in),
    })
}

/// Refreshes an `OAuth2` token if expired.
///
/// The refresh-token POST result is the sole source of truth for "is the
/// refresh successful". The new pair is minted from the stored one, so it
/// replaces it where that one is stored, and keeps the account id stored
/// beside it:
///
/// - a login stored under a name stays under that name, which is the
///   caller's label for it and need not be the username X knows;
/// - a login stored without a name is stored under the username X answers
///   with, and the unnamed slot is emptied; when that lookup fails it stays
///   in the unnamed slot, with a `tracing` warning, and it also stays there
///   when another login was stored under that username during the grant.
///
/// The pair is written only while the store still holds the token it was
/// minted from. A login another process signs in or clears in its place
/// while the grant is out is left as that process stored it, and the new
/// access token still goes out with the caller's request. A login stored
/// without a name that a `/2/users/me` answer stored under its username
/// meanwhile is refreshed there.
///
/// `/2/users/me` is asked only for what the store lacks of the account: a
/// name, or its id. A caller that supplies `username`, and a login that
/// holds both, send the grant and nothing else.
///
/// A refresh token is single-use, so an expired login is refreshed under
/// the store's refresh lock (`<store>.refresh.lock`), held from before the
/// stored token is re-read until the new pair is saved. A second process
/// holding the same expired login waits there, then finds the pair the first
/// saved and returns it without a request of its own. A login that has not
/// expired returns without taking the lock.
///
/// # Errors
///
/// Returns an error when no cached token is found or the refresh lock cannot
/// be taken, and [`Error::TokenStore`] when the store file exists but cannot
/// be loaded, or [`Error::Io`] when the store's directory cannot be created or
/// the save's temp file cannot be created beside the store, each refused
/// before the grant so the refresh token is not spent on a pair the store
/// could not keep. When the refresh itself fails:
/// [`Error::Auth`] when the token endpoint refuses the refresh token or the
/// client with an RFC 6749 section 5.2 error code, or answers with no access
/// token; [`Error::Http`] when it does not answer; [`Error::Api`] when it
/// answers a 404, a 408, a 429 (with `reset_at` when it names its reset), or a
/// 5xx that is no OAuth refusal; [`Error::TokenEndpointForbidden`] when that
/// status is a 403; [`Error::TokenEndpointUnexpected`] when it is any other
/// status, a 400 or a 401 with no such code and a redirect among them; and
/// [`Error::InvalidUrl`] when the token URL is not one a request can go to. A
/// failed refresh writes nothing to the store.
/// A failed `/2/users/me` lookup is not an error.
pub async fn refresh_oauth2_token(
    auth: &mut Auth,
    http: &reqwest::Client,
    username: &str,
) -> Result<String> {
    let oauth2 = stored_oauth2_token(auth, username)
        .ok_or_else(|| Error::auth(crate::error::NO_OAUTH2_TOKEN))?;

    // Token is still valid
    if !is_expired(&oauth2) {
        return Ok(oauth2.access_token.clone());
    }

    // The refresh lock is a new file beside the store, so a directory that
    // takes none is refused before it, naming the store as the save would.
    auth.token_store.refuse_unless_writable()?;
    let _refresh_lock =
        RefreshLock::acquire_off_runtime(auth.token_store.file_path.clone()).await?;
    auth.token_store.reload();
    auth.token_store.refuse_unless_writable()?;
    let (stored_as, oauth2) = stored_oauth2_user(auth, username)
        .ok_or_else(|| Error::auth(crate::error::NO_OAUTH2_TOKEN))?;
    if !is_expired(&oauth2) {
        return Ok(oauth2.access_token.clone());
    }
    // The default app is resolved at the read, so another app made the
    // default while the grant is out does not move where the pair is stored.
    let app_name = auth
        .token_store
        .get_active_app_name(auth.app_name())
        .to_string();

    let refreshed = refresh_grant(
        auth.token_url(),
        Duration::from_secs(auth.http_timeout_secs()),
        auth.client_id(),
        auth.client_secret(),
        &oauth2.refresh_token,
    )
    .await?;
    let expiration_time = refreshed.expiration_time();
    let new_access_token = refreshed.access_token;
    let new_refresh_token = refreshed
        .refresh_token
        .unwrap_or_else(|| oauth2.refresh_token.clone());

    // The new pair replaces the one it was minted from, where that one is
    // stored, and keeps the account id stored with it: a refresh never
    // changes whose token it is.
    let mut token = OAuth2Token {
        access_token: new_access_token.clone(),
        refresh_token: new_refresh_token,
        expiration_time,
        user_id: oauth2.user_id.clone(),
        account_username: oauth2.account_username.clone(),
        display_name: oauth2.display_name.clone(),
    };
    // The lookup is for what the store does not hold of the account: its
    // id, or a name for a login stored without one. A login that has both
    // has nothing to ask X for: the id is the account's for good, and the
    // name is the key the caller selects the login by.
    let complete = stored_as.is_some() && token.user_id.is_some();
    let from = MintedFrom {
        slot: stored_as.as_deref(),
        refresh_token: &oauth2.refresh_token,
    };
    // X retired the refresh token at the grant, so the new pair is the only
    // one that still refreshes: it is stored before the lookup, which a run
    // can end during.
    auth.token_store.put_refreshed_oauth2_token(
        &app_name,
        &from,
        stored_as.as_deref(),
        token.clone(),
        false,
        false,
    )?;
    if !username.is_empty() || complete {
        return Ok(new_access_token);
    }
    match auth.fetch_identity(http, &new_access_token).await {
        Ok(identity) => {
            identity.record_on(&mut token);
            let name = stored_as.as_deref().unwrap_or(&identity.username);
            let rotated_refresh_token = token.refresh_token.clone();
            let stored = MintedFrom {
                slot: stored_as.as_deref(),
                refresh_token: &rotated_refresh_token,
            };
            auth.token_store.put_refreshed_oauth2_token(
                &app_name,
                &stored,
                Some(name),
                token,
                stored_as.is_none(),
                true,
            )?;
        }
        Err(_) if stored_as.is_none() => {
            tracing::warn!(
                target: "xdk::auth",
                "refresh succeeded but /2/users/me lookup failed; token stored under unnamed slot"
            );
        }
        Err(_) => {}
    }

    Ok(new_access_token)
}
