//! Authentication orchestration — `OAuth2` PKCE, `OAuth1` HMAC-SHA1, Bearer.
//!
//! Mirrors the Go `auth.Auth` struct. Credentials are resolved in order:
//! env-var config -> active app in `.xurl` store.

mod answer_text;
// The listener, the signing primitives, and the two-step pending state are
// driven by `oauth2::run_oauth2_flow`, the client's headers, and `xr auth`;
// an embedder reaches them through those, not directly.
#[doc(hidden)]
pub mod callback;
pub mod credentials;
#[doc(hidden)]
pub mod oauth1;
pub mod oauth2;
#[doc(hidden)]
pub mod pending;
mod token_endpoint;
pub(crate) use token_endpoint::cause_chain;

pub(crate) use credentials::DirectCredentials;
use credentials::REDACTED;
pub use credentials::{BoxError, OAuth1Credential, OAuth2Credential, OnTokenRefreshed};

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::api::auth_matrix::WireScheme;
use crate::api::pricing::{Answer, RequestLog};
use crate::config::Config;
use crate::error::{Error, Result};
use crate::store::{AppKeys, AppOwner, AppOwners, OAuth1Token, OAuth2Token, TokenStore};

/// Manages authentication for X API requests.
///
/// Holds the credential matrix (env-supplied vs store-derived `client_id` /
/// `client_secret`), the active app name, and the [`TokenStore`] that
/// persists tokens to disk. Constructed via [`Auth::new`] (the default
/// store path) or [`Auth::new_with_store_path`] (test-friendly explicit
/// path).
pub struct Auth {
    /// Token store backing this `Auth` instance.
    pub token_store: TokenStore,
    /// Owned application configuration. The redirect URI here is the
    /// resolver output (env > app-stored > built-in default), written by
    /// [`Auth::new_with_store_path`] and re-resolved by
    /// [`Auth::with_app_name`]. This is the single source of truth: no
    /// parallel `redirect_uri` field lives on `Auth`.
    config: Config,
    client_id: String,
    client_secret: String,
    /// `true` iff [`Self::client_id`] was supplied via the `CLIENT_ID` env
    /// var at construction. Preserved across [`Self::with_app_name`] switches
    /// so env precedence holds even after the active app changes. Without
    /// this flag, the older "preserve if non-empty" check could not
    /// distinguish env-supplied values from values copied off the previous
    /// app's store entry, so subsequent `--app NAME` switches silently
    /// re-used the previous app's stored client_id.
    client_id_from_env: bool,
    /// Counterpart to [`Self::client_id_from_env`] for client_secret.
    client_secret_from_env: bool,
    app_name: String,
    /// The app [`Self::client_id`] was read with, a sign-in's login is stored
    /// under: see [`client_app`].
    client_app: String,
    /// The `REDIRECT_URI` value supplied at construction, retained raw.
    ///
    /// [`Self::with_app_name`] re-runs the three-level resolution against the
    /// new app, so it needs the original top-of-precedence input rather than
    /// the previous resolution's output. A value that failed validation is
    /// retained too, so the re-resolution reports it the same way the first
    /// one did.
    redirect_uri_override: Option<String>,
    /// The `XURL_BEARER_TOKEN` value supplied at construction.
    bearer_token_override: Option<String>,
    /// Where the `/2/users/me` lookups record what they bill, when the caller
    /// handed one in; a `Client` built on this `Auth` records there too.
    request_log: Option<RequestLog>,
    /// The scopes a sign-in requests, when the caller narrowed them.
    oauth2_scopes: Option<Vec<&'static str>>,
    /// The token store's path as the caller named it, which the owners file
    /// sits beside.
    owners_beside: PathBuf,
    /// The owners file, read on the first question about an app's owner, so
    /// a run's requests read it once.
    owners: OnceLock<AppOwners>,
}

crate::assert_send_sync!(Auth);

/// What `/2/users/me` says of the account a token belongs to.
pub(crate) struct Identity {
    pub(crate) username: String,
    /// Absent when the answer carried no id.
    pub(crate) user_id: Option<String>,
    /// The display name, when the answer carried one.
    pub(crate) name: Option<String>,
}

impl Identity {
    /// Records the account on `token` when the answer named its id: the
    /// username and display name are stored only beside the id they came
    /// with.
    pub(crate) fn record_on(&self, token: &mut OAuth2Token) {
        if let Some(user_id) = &self.user_id {
            token.user_id = Some(user_id.clone());
            token.account_username = Some(self.username.clone());
            token.display_name.clone_from(&self.name);
        }
    }
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Auth")
            .field("app_name", &self.app_name)
            .field("store", &self.token_store.file_path)
            .field("client_id", &self.client_id)
            .field("client_secret", &REDACTED)
            .field("client_id_from_env", &self.client_id_from_env)
            .field("client_secret_from_env", &self.client_secret_from_env)
            .field("redirect_uri", &self.config.redirect_uri)
            .field(
                "bearer_token_override",
                &self.bearer_token_override.as_ref().map(|_| REDACTED),
            )
            .finish_non_exhaustive()
    }
}

/// The app a sign-in on an `Auth` named `app_name` stores its login under,
/// read when the `Auth` reads its client: the app `app_name` names, or with
/// none named the store's default when the store holds it. A reload of the
/// store since, or a default another sign-in sets meanwhile, does not move
/// it. Empty for a default the store does not hold, which the save creates.
fn client_app(store: &TokenStore, app_name: &str) -> String {
    let active = store.get_active_app_name(app_name);
    if store.get_app(active).is_some() {
        active.to_string()
    } else {
        app_name.to_string()
    }
}

impl Auth {
    /// Creates a new `Auth` object using the default token-store path,
    /// `~/.xurl/auth.yml`.
    ///
    /// Shim over [`Auth::new_with_store_path`] resolving to
    /// [`Config::default_store_path`]. A single-file store still at `~/.xurl`
    /// is opened where it is ([`locate_store`](crate::store::locate_store));
    /// nothing is moved. Credentials are resolved: env vars -> active app.
    #[must_use]
    pub fn new(cfg: &Config) -> Self {
        let configured = Config::default_store_path();
        let store_path = crate::store::locate_store(&configured);
        Self::new_with_store_path(cfg, &store_path).with_configured_store_path(&configured)
    }

    /// Creates a new `Auth` object backed by an explicit token-store path.
    ///
    /// The canonical constructor. Tests pass a `TempDir`-rooted path to avoid
    /// touching the real `~/.xurl`; the binary calls [`Auth::new`] which
    /// resolves to [`Config::default_store_path`]. Credentials are resolved:
    /// env vars -> active app at `store_path`.
    ///
    /// Runs the three-level redirect URI resolver (env > app-stored >
    /// built-in default) against the constructed token store and writes the
    /// result back into the owned `Config`, keeping that one field the
    /// single source of truth.
    #[must_use]
    pub fn new_with_store_path(cfg: &Config, store_path: &std::path::Path) -> Self {
        Self::new_with_store_path_and_overrides(
            cfg,
            store_path,
            &crate::config::EnvOverrides::from_env(),
        )
    }

    /// Same as [`Auth::new_with_store_path`], with the environment supplied
    /// explicitly instead of read from the process.
    ///
    /// The redirect URI and bearer token keep their documented precedence;
    /// `overrides` only decides what the top level of each precedence chain
    /// sees, so an absent value behaves exactly as an unset variable does.
    #[must_use]
    pub fn new_with_store_path_and_overrides(
        cfg: &Config,
        store_path: &std::path::Path,
        overrides: &crate::config::EnvOverrides,
    ) -> Self {
        let path_str = store_path.to_str().unwrap_or(".");
        let ts =
            TokenStore::new_with_credentials_and_path(&cfg.client_id, &cfg.client_secret, path_str);

        // Env-origin is recorded BEFORE falling back to the store so a later
        // `with_app_name` switch can correctly preserve env-supplied values
        // and re-resolve store-derived ones from the new app's entry.
        let client_id_from_env = !cfg.client_id.is_empty();
        let client_secret_from_env = !cfg.client_secret.is_empty();

        let mut client_id = cfg.client_id.clone();
        let mut client_secret = cfg.client_secret.clone();
        let app_name = cfg.app_name.clone();

        let app = ts.resolve_app(&app_name);
        let client_app = client_app(&ts, &app_name);
        if !client_id_from_env {
            client_id.clone_from(&app.client_id);
        }
        if !client_secret_from_env {
            client_secret.clone_from(&app.client_secret);
        }

        let mut config = cfg.clone();
        let resolved = crate::config::resolve_redirect_uri_from(
            overrides.redirect_uri.clone(),
            ts.get_app_redirect_uri(&app_name),
        );
        config.redirect_uri = resolved.uri;
        config.redirect_uri_source = resolved.source;
        config.redirect_uri_from_env = resolved.source.is_env_var();

        Self {
            token_store: ts,
            config,
            client_id,
            client_secret,
            client_id_from_env,
            client_secret_from_env,
            app_name,
            client_app,
            redirect_uri_override: overrides.redirect_uri.clone(),
            bearer_token_override: overrides.bearer_token.clone(),
            request_log: None,
            oauth2_scopes: None,
            owners_beside: store_path.to_path_buf(),
            owners: OnceLock::new(),
        }
    }

    /// Narrows the scopes a sign-in requests to `requested`, plus
    /// [`oauth2::OFFLINE_ACCESS`]. Without this call a sign-in requests every
    /// scope [`oauth2::get_oauth2_scopes`] lists. `media.write` is a deprecated
    /// name for `media`, which covers access to media as well as upload, and
    /// naming it warns on the `xdk::auth` target.
    ///
    /// # Errors
    ///
    /// Returns a validation error naming the valid scopes when `requested`
    /// carries an unknown name; the selection is left as it was.
    pub fn with_oauth2_scopes<S: AsRef<str>>(&mut self, requested: &[S]) -> Result<()> {
        self.oauth2_scopes = Some(oauth2::narrow_oauth2_scopes(requested)?);
        let deprecated = requested
            .iter()
            .map(AsRef::as_ref)
            .find(|name| oauth2::canonical_scope(name) != *name);
        if let Some(name) = deprecated {
            let current = oauth2::canonical_scope(name);
            tracing::warn!(
                target: "xdk::auth",
                "`{name}` is deprecated; X names this scope `{current}`"
            );
        }
        Ok(())
    }

    /// The scopes a sign-in requests.
    #[must_use]
    pub fn oauth2_scopes(&self) -> Vec<&'static str> {
        self.oauth2_scopes
            .clone()
            .unwrap_or_else(oauth2::get_oauth2_scopes)
    }

    /// The narrowed scope set, when [`Self::with_oauth2_scopes`] chose one.
    pub(crate) fn chosen_oauth2_scopes(&self) -> Option<&[&'static str]> {
        self.oauth2_scopes.as_deref()
    }

    /// Whether a non-empty `XURL_BEARER_TOKEN` was supplied at construction.
    ///
    /// The env bearer sits at the top of the bearer precedence chain for
    /// every app, so shortcut auth resolution and `auth status` count it as
    /// an available `app` credential without reading the store.
    #[must_use]
    pub fn env_bearer_token_present(&self) -> bool {
        self.bearer_token_override
            .as_deref()
            .is_some_and(|token| !token.is_empty())
    }

    /// Returns the `REDIRECT_URI` value this `Auth` was constructed with.
    ///
    /// Command handlers that run their own redirect-URI resolution — the
    /// status listing and `auth apps redirect-uri get` — take the top of the
    /// precedence chain from here instead of reading the process, so every
    /// resolution in a run sees the same input.
    #[must_use]
    pub fn redirect_uri_override(&self) -> Option<&str> {
        self.redirect_uri_override.as_deref()
    }

    /// Sets the explicit app name override and re-resolves the redirect URI.
    ///
    /// Credentials honor env precedence per the internal
    /// `client_id_from_env` / `client_secret_from_env` flags:
    /// env-supplied values survive the switch; store-derived values
    /// get re-resolved from the new app's
    /// entry, even when the previous app's stored value was non-empty.
    /// The redirect URI is always re-resolved (env-precedence is enforced
    /// inside the resolver itself, so re-running unconditionally produces
    /// the right value).
    ///
    /// A name the store does not hold names no credential: the store-derived
    /// values come out empty, and a request through a [`Client`](crate::api::Client)
    /// refuses it with [`Error::AppNotFound`]. [`Self::refuse_if_app_missing`]
    /// is that check on its own.
    pub fn with_app_name(&mut self, app_name: &str) {
        self.app_name = app_name.to_string();
        self.client_app = client_app(&self.token_store, app_name);
        let app = self.token_store.resolve_app(app_name);
        if !self.client_id_from_env {
            self.client_id = app.client_id.clone();
        }
        if !self.client_secret_from_env {
            self.client_secret = app.client_secret.clone();
        }

        let resolved = crate::config::resolve_redirect_uri_from(
            self.redirect_uri_override.clone(),
            self.token_store.get_app_redirect_uri(app_name),
        );
        self.config.redirect_uri = resolved.uri;
        self.config.redirect_uri_source = resolved.source;
        self.config.redirect_uri_from_env = resolved.source.is_env_var();
    }

    /// Gets the `OAuth1` Authorization header for a request.
    ///
    /// # Errors
    ///
    /// Returns an error if no `OAuth1` token is found or signature generation fails.
    pub fn get_oauth1_header(
        &self,
        method: &str,
        url_str: &str,
        additional_params: Option<&std::collections::BTreeMap<String, String>>,
    ) -> Result<String> {
        oauth1::build_oauth1_header(method, url_str, self.oauth1_token()?, additional_params)
    }

    /// The `OAuth1` Authorization header of a request whose body, when set,
    /// goes out form-encoded.
    pub(crate) fn oauth1_header_for_request(
        &self,
        method: &str,
        url_str: &str,
        form_body: Option<&str>,
    ) -> Result<String> {
        oauth1::build_oauth1_header_for_request(method, url_str, self.oauth1_token()?, form_body)
    }

    fn oauth1_token(&self) -> Result<&OAuth1Token> {
        // Multi-app resolution: read the OAuth1 token from the active app
        // (set by `with_app_name` from the `--app NAME` CLI flag) rather
        // than from the no-arg `get_oauth1_tokens()` which falls
        // back to the default app. Without this scoping, a token saved
        // under NAME via `xr auth oauth1 --app NAME` would be invisible
        // to subsequent `--app NAME --auth oauth1` invocations.
        self.token_store
            .get_oauth1_tokens_for_app(&self.app_name)
            .and_then(|token| token.oauth1.as_ref())
            .ok_or_else(|| Error::auth(crate::error::NO_OAUTH1_TOKEN))
    }

    /// Gets or refreshes an `OAuth2` token and returns the Authorization header.
    ///
    /// Lookup precedence is split by intent:
    ///
    /// - non-empty `username` (named caller): try the username's own token
    ///   first; on miss, fall through to
    ///   [`TokenStore::get_first_oauth2_token_for_app`] (which itself prefers
    ///   `default_user`, then arbitrary-first); on total miss, trigger the
    ///   full OAuth2 flow. The unnamed (`/me`-failed salvage) slot is
    ///   **never** consulted on this branch — a caller who supplies a
    ///   username has explicit identity intent and must not silently receive
    ///   a salvage-state token under their name.
    /// - empty `username`: try `get_first_oauth2_token_for_app` (which
    ///   prefers `default_user`, then arbitrary-first); on miss, fall through
    ///   to the unnamed slot via
    ///   [`TokenStore::get_oauth2_token_unnamed_for_app`]; on total miss,
    ///   trigger the OAuth2 flow.
    ///
    /// In both branches the cached-token path delegates to
    /// [`Auth::refresh_oauth2_token`], which is a no-op if the token is still
    /// valid.
    ///
    /// # Errors
    ///
    /// Returns an error if no token is stored or the refresh fails.
    pub async fn get_oauth2_header(
        &mut self,
        http: &reqwest::Client,
        username: &str,
    ) -> Result<String> {
        if !self.has_oauth2_token(username) {
            // No stored token means no header: the library never starts an
            // interactive sign-in inside a request. The binary decides
            // whether to sign in and retry.
            return Err(Error::auth(crate::error::NO_OAUTH2_TOKEN));
        }
        let access_token = self.refresh_oauth2_token(http, username).await?;
        Ok(format!("Bearer {access_token}"))
    }

    /// Refuses the app this `Auth` names when the store does not hold it. An
    /// empty name is the default app, and a store that could not be loaded is
    /// left to the credential refusal that names the file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::AppNotFound`] naming the app and the apps the store
    /// holds.
    pub fn refuse_if_app_missing(&self) -> Result<()> {
        if self.token_store.load_failed() {
            return Ok(());
        }
        self.token_store.refuse_if_app_missing(&self.app_name)
    }

    /// Whether a stored `OAuth2` token would serve a request for `username`.
    ///
    /// Empty-caller precedence: `default_user` (via the first named token),
    /// then the unnamed slot. Named-caller precedence: the caller's own
    /// token, then the first named token; the unnamed slot is never
    /// consulted for a named caller, who has explicit identity intent and
    /// must not silently receive a salvage-state token under their name.
    #[must_use]
    pub fn has_oauth2_token(&self, username: &str) -> bool {
        if self.refuse_if_app_missing().is_err() {
            return false;
        }
        let app_name = self.app_name.as_str();
        let first = self
            .token_store
            .get_first_oauth2_token_for_app(app_name)
            .is_some();
        if username.is_empty() {
            first
                || self
                    .token_store
                    .get_oauth2_token_unnamed_for_app(app_name)
                    .is_some()
        } else {
            self.token_store
                .get_oauth2_token_for_app(app_name, username)
                .is_some()
                || first
        }
    }

    /// The stored `OAuth2` access token for `username` when it has not
    /// expired, so a caller can skip the refresh entirely.
    #[must_use]
    pub fn unexpired_oauth2_access_token(&self, username: &str) -> Option<String> {
        oauth2::stored_oauth2_token(self, username)
            .filter(|token| !oauth2::is_expired(token))
            .map(|token| token.access_token)
    }

    /// Starts the `OAuth2` PKCE flow, handing the authorize URL to
    /// `browser_opener` once the callback listener is bound.
    ///
    /// The library never opens a browser itself: the binary passes
    /// `open::that`, a test passes a recording closure, and a headless caller
    /// passes whatever delivers the URL to a person. `cancel` is the
    /// caller's stop; the flow registers no signal handler.
    ///
    /// # Errors
    ///
    /// Returns an error if the authorization flow or the opener fails, or if
    /// the token exchange does: [`Error::Http`] when the token endpoint does
    /// not answer, [`Error::Api`] when it answers a 404, a 408, a 429 (with
    /// `reset_at` when it names its reset), or a 5xx that is no OAuth refusal,
    /// [`Error::TokenEndpointForbidden`] when that status is a 403,
    /// [`Error::TokenEndpointUnexpected`] when it is any other status, a 400
    /// or a 401 with no RFC 6749 section 5.2 error code and a redirect among
    /// them, [`Error::InvalidUrl`] when the token URL is not one a request can
    /// go to, and [`Error::Auth`] when it refuses the code or the client with
    /// such a code. A store file that exists but cannot be loaded is
    /// [`Error::TokenStore`]; one that holds no app by the name set with
    /// [`Self::with_app_name`], or with none set no longer holds the default
    /// app this `Auth` read its client with, is [`Error::AppNotFound`]; and a
    /// store the save cannot write is [`Error::Io`] as the save would return
    /// it, each met before the listener binds and again before the code is
    /// sent. A refresh lock beside the
    /// store that cannot be opened or locked is [`Error::Io`], before the code
    /// is sent.
    pub async fn oauth2_flow<F>(
        &mut self,
        http: &reqwest::Client,
        username: &str,
        cancel: tokio_util::sync::CancellationToken,
        browser_opener: F,
    ) -> Result<String>
    where
        F: Fn(&str) -> std::io::Result<()> + Send + Sync + 'static,
    {
        oauth2::run_oauth2_flow(self, http, username, cancel, browser_opener).await
    }

    /// Validates and refreshes an `OAuth2` token if needed.
    ///
    /// # Errors
    ///
    /// Returns the errors [`oauth2::refresh_oauth2_token`] documents. A failed
    /// refresh writes nothing to the store.
    pub async fn refresh_oauth2_token(
        &mut self,
        http: &reqwest::Client,
        username: &str,
    ) -> Result<String> {
        oauth2::refresh_oauth2_token(self, http, username).await
    }

    /// Runs step 1 of the remote `OAuth2` PKCE flow.
    ///
    /// Returns the authorization URL that the user should open in a browser
    /// on another machine.
    ///
    /// # Errors
    ///
    /// Returns the store's refusal, as [`Self::oauth2_flow`] names it, before
    /// anything else, and an error if the authorization URL is invalid or the
    /// pending state file cannot be written.
    pub fn remote_oauth2_step1(&self, pending_path: &std::path::Path) -> Result<String> {
        oauth2::run_remote_step1(self, pending_path)
    }

    /// Every refusal [`Self::remote_oauth2_step1`] meets before it saves the
    /// flow, in the order that step meets them, and the warning it gives when
    /// the flow it saves replaces one.
    ///
    /// Sends nothing and writes nothing.
    ///
    /// # Errors
    ///
    /// The errors [`Self::remote_oauth2_step1`] names, up to the save.
    // `xr --dry-run auth oauth2 --step 1` is the only caller; an embedder runs
    // the step itself.
    #[doc(hidden)]
    pub fn check_remote_oauth2_step1(&self, pending_path: &std::path::Path) -> Result<()> {
        oauth2::check_remote_step1(self, pending_path)
    }

    /// Runs step 2 of the remote `OAuth2` PKCE flow.
    ///
    /// Takes the redirect URL from the browser, extracts the authorization
    /// code, exchanges it for an access token, and saves the token.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Auth`] if the pending state is missing, expired, or
    /// invalid, or the redirect URL does not answer it, and the errors
    /// [`Self::oauth2_flow`] names for a failed token exchange.
    pub async fn remote_oauth2_step2(
        &mut self,
        http: &reqwest::Client,
        redirect_url: &str,
        username: &str,
        pending_path: &std::path::Path,
    ) -> Result<String> {
        oauth2::run_remote_step2(self, http, redirect_url, username, pending_path).await
    }

    /// Every refusal [`Self::remote_oauth2_step2`] meets before it sends the
    /// code, read from the saved flow, this context, and `redirect_url`, in
    /// the order that step meets them. A `redirect_url` of `None` is one the
    /// caller does not have yet, so the checks of its contents are left out.
    ///
    /// Sends nothing and writes nothing: an expired flow stays where it is.
    ///
    /// # Errors
    ///
    /// The errors [`Self::remote_oauth2_step2`] names, up to the token
    /// exchange.
    // `xr --dry-run auth oauth2 --step 2` is the only caller; an embedder runs
    // the step itself.
    #[doc(hidden)]
    pub fn check_remote_oauth2_step2(
        &self,
        redirect_url: Option<&str>,
        pending_path: &std::path::Path,
    ) -> Result<()> {
        oauth2::check_remote_step2(self, redirect_url, pending_path)
    }

    /// Gets the bearer token Authorization header.
    ///
    /// Resolution order: `XURL_BEARER_TOKEN` env var first (one-shot agent
    /// flows that pipe a secret without persisting it to disk), then the
    /// token store entry on the resolved app. Empty env values fall through
    /// to the store. The env var matches the precedence shape used by every
    /// other agentic flag (`XURL_VERBOSE`, `XURL_OUTPUT`, `XURL_NO_BROWSER`,
    /// etc.) and pairs with `XURL_OUTPUT=json xr ... --auth app` for stateless
    /// container invocations.
    ///
    /// Production code reads `XURL_BEARER_TOKEN` from the process environment.
    /// The resolution logic is factored into [`resolve_bearer_token`] so unit
    /// tests can exercise every precedence path without mutating the global
    /// environment, which tests never set or remove: a test that did would
    /// race every test beside it that reads the process.
    ///
    /// # Errors
    ///
    /// Returns an error if `XURL_BEARER_TOKEN` is unset (or empty) AND no
    /// bearer token is stored for the resolved app.
    pub fn get_bearer_token_header(&self) -> Result<String> {
        resolve_bearer_token(
            self.bearer_token_override.clone(),
            &self.token_store,
            &self.app_name,
        )
    }

    /// Asks `/2/users/me` whose `access_token` this is: the account's
    /// username and its id.
    pub(crate) async fn fetch_identity(
        &self,
        http: &reqwest::Client,
        access_token: &str,
    ) -> Result<Identity> {
        let resp = http
            .get(&self.config.info_url)
            .timeout(std::time::Duration::from_secs(
                self.config.http_timeout_secs,
            ))
            .header("Authorization", format!("Bearer {access_token}"))
            .send()
            .await
            .map_err(|e| Error::auth_with_cause("NetworkError", &e).with_source(e))?;

        let succeeded = resp.status().is_success();
        let body: Result<serde_json::Value> = resp
            .json()
            .await
            .map_err(|e| Error::auth_with_cause("JSONDeserializationError", &e).with_source(e));
        if let Some(log) = &self.request_log {
            let answer = Answer {
                succeeded,
                body: body.as_ref().ok(),
            };
            log.record_lookup(&self.config.info_url, &self.config.api_base_url, &answer);
        }
        let body = body?;

        let field = |name: &str| {
            body.get("data")
                .and_then(|data| data.get(name))
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        };
        let username = field("username").ok_or_else(|| {
            Error::auth("UsernameNotFound: username not found when fetching username")
        })?;
        Ok(Identity {
            username,
            user_id: field("id"),
            name: field("name"),
        })
    }

    /// Records what the sign-in and refresh lookups bill into `log`. A
    /// [`Client`](crate::api::Client) built on this `Auth` records its
    /// requests there too.
    #[must_use]
    pub fn with_request_log(mut self, log: RequestLog) -> Self {
        self.request_log = Some(log);
        self
    }

    /// The log this `Auth` was handed.
    pub(crate) const fn request_log(&self) -> Option<&RequestLog> {
        self.request_log.as_ref()
    }

    /// Names the token store's path as configured, before [`locate_store`] or
    /// [`adopt_directory_layout`] resolved it, so the owners file sits beside
    /// it. Without this call it sits beside the path the `Auth` was built
    /// with.
    ///
    /// [`locate_store`]: crate::store::locate_store
    /// [`adopt_directory_layout`]: crate::store::adopt_directory_layout
    // `xr` calls it in `crates/xurl-cli/src/cli/runner.rs`, after it moves a
    // single-file store into its directory.
    #[doc(hidden)]
    #[must_use]
    pub fn with_configured_store_path(mut self, store_path: &Path) -> Self {
        self.owners_beside = store_path.to_path_buf();
        self.owners = OnceLock::new();
        self
    }

    /// The owners file beside the token store, read once per `Auth`.
    #[must_use]
    pub fn app_owners(&self) -> &AppOwners {
        self.owners
            .get_or_init(|| AppOwners::beside(&self.owners_beside))
    }

    /// Runs `change` on the owners file, whose writes this `Auth` then
    /// answers from.
    ///
    /// # Errors
    ///
    /// The error `change` returns.
    pub fn update_app_owners<T>(
        &mut self,
        change: impl FnOnce(&mut AppOwners) -> Result<T>,
    ) -> Result<T> {
        let mut owners = self
            .owners
            .take()
            .unwrap_or_else(|| AppOwners::beside(&self.owners_beside));
        let changed = change(&mut owners);
        self.owners = OnceLock::from(owners);
        changed
    }

    /// Whether `user_id` owns the developer app a request under `scheme`
    /// signs with.
    pub(crate) fn app_owner(&self, scheme: WireScheme, user_id: &str) -> AppOwner {
        let app = self.token_store.get_active_app_name(&self.app_name);
        let Some(entry) = self.token_store.get_app(app) else {
            return AppOwner::Unknown;
        };
        let keys = AppKeys::of(entry).signing(scheme);
        self.app_owners().status(app, &keys, user_id)
    }

    /// Replaces the token store (used in integration tests).
    ///
    /// Honors the internal env-precedence flags
    /// (`client_id_from_env` / `client_secret_from_env`):
    /// env-supplied values survive the swap; store-derived values get
    /// re-resolved from the new store's
    /// active app. Replaces the older equality-based heuristic
    /// (`self.client_id == old_app.client_id`) which produced false
    /// negatives when the old and new stores happened to share a value.
    #[must_use]
    pub fn with_token_store(mut self, token_store: TokenStore) -> Self {
        let new_app = token_store.resolve_app(&self.app_name);
        self.client_app = client_app(&token_store, &self.app_name);
        if !self.client_id_from_env {
            self.client_id = new_app.client_id.clone();
        }
        if !self.client_secret_from_env {
            self.client_secret = new_app.client_secret.clone();
        }
        self.owners_beside.clone_from(&token_store.file_path);
        self.owners = OnceLock::new();
        self.token_store = token_store;
        self
    }

    /// Returns a reference to the token store.
    #[must_use]
    pub fn token_store(&self) -> &TokenStore {
        &self.token_store
    }

    // Accessors

    /// Returns the active app name resolved against `--app` / `XURL_APP`.
    #[must_use]
    pub fn app_name(&self) -> &str {
        &self.app_name
    }
    /// Returns the active `OAuth2` client ID (env-supplied or store-derived).
    #[must_use]
    pub fn client_id(&self) -> &str {
        &self.client_id
    }
    pub(crate) fn client_app(&self) -> &str {
        &self.client_app
    }
    /// Returns the active `OAuth2` client secret (env-supplied or store-derived).
    #[must_use]
    pub fn client_secret(&self) -> &str {
        &self.client_secret
    }
    /// Returns the `OAuth2` authorization URL.
    #[must_use]
    pub fn auth_url(&self) -> &str {
        &self.config.auth_url
    }
    /// Returns the `OAuth2` token-exchange URL.
    #[must_use]
    pub fn token_url(&self) -> &str {
        &self.config.token_url
    }
    /// Returns the resolved `OAuth2` redirect URI.
    ///
    /// The value already reflects the three-level precedence (env >
    /// app-stored > built-in default) applied at construction by
    /// [`Auth::new_with_store_path`].
    #[must_use]
    pub fn redirect_uri(&self) -> &str {
        &self.config.redirect_uri
    }
    /// Per-request HTTP timeout in seconds for OAuth2 token exchange,
    /// refresh, and `/2/users/me` lookups. Mirrors the `--timeout` flag.
    #[must_use]
    pub fn http_timeout_secs(&self) -> u64 {
        self.config.http_timeout_secs
    }
}

/// Pure resolver for the bearer Authorization header.
///
/// Encapsulates the precedence between an env-supplied bearer (typically
/// `XURL_BEARER_TOKEN`) and the active app's stored bearer in the token
/// store. Factored out of [`Auth::get_bearer_token_header`] so unit tests
/// can exercise every branch (env-only, store-only, env-overrides-store,
/// env-empty-falls-through, neither-set) without touching the process
/// environment, per the test-isolation policy.
///
/// `env_token` is `None` when the env var is unset, `Some("")` when it is set
/// to the empty string (which falls through to the store), and `Some(value)`
/// when it carries a non-empty token that wins.
///
/// `app_name` scopes the store lookup so multi-app callers reading a bearer
/// via `xr <cmd> --app NAME --auth app` correctly target NAME's stored
/// bearer rather than the default app's. Pass an empty string to fall back
/// to the default app.
///
/// # Errors
///
/// Returns an error if `env_token` is `None` or `Some("")` AND no bearer
/// token is stored for the resolved app.
pub fn resolve_bearer_token(
    env_token: Option<String>,
    store: &TokenStore,
    app_name: &str,
) -> Result<String> {
    if let Some(token) = env_token
        && !token.is_empty()
    {
        return Ok(format!("Bearer {token}"));
    }

    let token = store
        .get_bearer_token_for_app(app_name)
        .ok_or_else(|| Error::auth(crate::error::NO_BEARER_TOKEN))?;

    let bearer = token
        .bearer
        .as_ref()
        .ok_or_else(|| Error::auth(crate::error::NO_BEARER_TOKEN))?;

    Ok(format!("Bearer {bearer}"))
}
