//! One request in flight: a shortcut's endpoint plus the per-call options,
//! sent once.

use std::marker::PhantomData;
use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::api::auth_matrix::{WireScheme, endpoints};
use crate::api::pricing::RequestUnits;
use crate::api::response::types::{ApiResponse, User, decode};
use crate::error::{Error, Result};
use crate::store::STORE_TARGET;

use super::{AuthPreflight, CallOptions, Client, RequestOptions, RequestTarget};

/// A shortcut request that has not been sent.
///
/// Every shortcut on [`Client`] returns one of these; the per-call options
/// are set through its methods and [`Call::send`] performs the request.
/// `send` consumes the call, so a call goes out at most once:
///
/// ```compile_fail
/// # async fn run(client: xdk::api::Client) -> xdk::Result<()> {
/// let call = client.get_me();
/// call.send().await?;
/// call.send().await?; // error[E0382]: use of moved value: `call`
/// # Ok(()) }
/// ```
///
/// The call owns a clone of its client (an `Arc` increment), so it moves
/// into a spawned task with no lifetime parameter.
#[must_use = "a Call does nothing until it is sent"]
pub struct Call<T> {
    client: Client,
    options: CallOptions,
    request: RequestOptions,
    /// The query parameter a list endpoint reads its cursor from; `None`
    /// for an endpoint that takes no cursor.
    cursor_param: Option<&'static str>,
    /// The first handle a lookup by handle names: an answer that finds no
    /// account for any of them is [`Error::AccountNotFound`] for this one.
    handle: Option<String>,
    failed: Option<Error>,
    response: PhantomData<fn() -> T>,
}

// A `T` that is neither `Send` nor `Sync` is the only one that can catch the
// bound starting to depend on `T`.
crate::assert_send_sync!(Call<std::rc::Rc<()>>);

impl<T> std::fmt::Debug for Call<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Call")
            .field("method", &self.request.method)
            .field("target", &self.request.target)
            .field("cursor_param", &self.cursor_param)
            .field("failed", &self.failed)
            .finish_non_exhaustive()
    }
}

/// The stored login a `/2/users/me` request goes out with.
enum StoredLogin {
    /// An `OAuth2` token in `app`, under `stored_as` or unnamed.
    OAuth2 {
        app: String,
        stored_as: Option<String>,
    },
    /// The `OAuth1` access pair of `app`.
    OAuth1 { app: String },
}

impl Call<ApiResponse<User>> {
    /// Sends the call, and stores what the answer says of the login it went
    /// out with: when this is `GET /2/users/me` under a user credential from
    /// the store, the account's id is stored beside that credential, and an
    /// `OAuth2` token stored without a username is stored under the one X
    /// answered with. Each write lands only while the store still holds the
    /// access token the request carried, so a login stored in its place
    /// meanwhile keeps its own account.
    ///
    /// Any other call is sent as [`Call::send`] sends it. A lookup of
    /// another user says nothing about the stored login, so it stores
    /// nothing. A store that cannot be written is a warning on `xdk::auth`,
    /// not a failure: the answer is still X's.
    ///
    /// # Errors
    ///
    /// Everything [`Call::send`] returns.
    // `xr` is the caller: `whoami`, and the commands that resolve the
    // caller's id before they act (`crates/xurl-cli/src/cli/commands/`).
    #[doc(hidden)]
    pub async fn send_saving_identity(self) -> Result<ApiResponse<User>> {
        let asks_who_i_am = self.request.method == endpoints::GET_ME.method
            && matches!(
                &self.request.target,
                RequestTarget::Template { path, .. } if path == endpoints::GET_ME.path
            );
        let login = if asks_who_i_am {
            match self.auth_preflight().await {
                Ok(Some(AuthPreflight {
                    scheme: WireScheme::OAuth2,
                    app: Some(app),
                    username,
                    ..
                })) => Some(StoredLogin::OAuth2 {
                    app,
                    stored_as: username,
                }),
                Ok(Some(AuthPreflight {
                    scheme: WireScheme::OAuth1,
                    app: Some(app),
                    ..
                })) => Some(StoredLogin::OAuth1 { app }),
                _ => None,
            }
        } else {
            None
        };
        let client = self.client.clone();
        // An `OAuth1` pair is never refreshed, so the pair read here is the
        // one the send signs with.
        let oauth1_access_token = match &login {
            Some(StoredLogin::OAuth1 { app }) => client.oauth1_access_token(app).await?,
            _ => None,
        };
        let (response, authorization) = self.send_carrying().await?;
        let sent_under = match &login {
            Some(StoredLogin::OAuth2 { .. }) => authorization
                .as_deref()
                .and_then(|header| header.strip_prefix("Bearer "))
                .map(str::to_string),
            Some(StoredLogin::OAuth1 { .. }) => oauth1_access_token,
            None => None,
        };
        if let (Some(login), Some(sent_under)) = (login, sent_under)
            && let Err(error) = client
                .store_identity(&login, &sent_under, &response.data)
                .await
        {
            tracing::warn!(
                target: "xdk::auth",
                "the answer could not be stored with the login: {error}"
            );
        }
        Ok(response)
    }
}

impl Client {
    /// The access token of the `OAuth1` pair stored for `app`.
    async fn oauth1_access_token(&self, app: &str) -> Result<Option<String>> {
        Ok(self
            .auth()
            .await?
            .token_store
            .get_oauth1_tokens_for_app(app)
            .and_then(|token| token.oauth1.as_ref())
            .map(|token| token.access_token.clone()))
    }

    /// Stores `user` as the account behind `login`, whose request went out
    /// under the access token `sent_under`. A slot that holds another token
    /// by now belongs to a login stored there meanwhile, and keeps its own
    /// account.
    async fn store_identity(
        &self,
        login: &StoredLogin,
        sent_under: &str,
        user: &User,
    ) -> Result<()> {
        let mut auth = self.auth().await?;
        let store = &mut auth.token_store;
        let account_username = Some(user.username.as_str()).filter(|name| !name.is_empty());
        let display_name = Some(user.name.as_str()).filter(|name| !name.is_empty());
        match login {
            StoredLogin::OAuth1 { app } => {
                store.record_oauth1_account(
                    app,
                    sent_under,
                    &user.id,
                    account_username,
                    display_name,
                )?;
            }
            StoredLogin::OAuth2 {
                app,
                stored_as: Some(name),
            } => {
                store.record_oauth2_account(
                    app,
                    name,
                    sent_under,
                    &user.id,
                    account_username,
                    display_name,
                )?;
            }
            StoredLogin::OAuth2 {
                app,
                stored_as: None,
            } => {
                // A token already stored under the username is the newer
                // one, written by a refresh that learned the name; the
                // unnamed one is then not the login this answer is about.
                if store.name_unnamed_oauth2_token_holding(app, &user.username, sent_under)? {
                    tracing::info!(
                        target: STORE_TARGET,
                        kind = "login-named",
                        name = %user.username,
                        "stored the unnamed OAuth2 login under its username"
                    );
                    store.record_oauth2_account(
                        app,
                        &user.username,
                        sent_under,
                        &user.id,
                        account_username,
                        display_name,
                    )?;
                }
            }
        }
        Ok(())
    }
}

impl<T> Call<T> {
    /// The value the request sends for the query parameter `name`, when it
    /// sends one. A raw URL's query is the caller's own and is not read.
    // `xr`'s dry run reports the page size a request sends with it, in
    // `DryRun::sending` in `crates/xurl-cli/src/cli/commands/sending.rs`.
    #[doc(hidden)]
    #[must_use]
    pub fn query_value(&self, name: &str) -> Option<&str> {
        let RequestTarget::Template { query, .. } = &self.request.target else {
            return None;
        };
        query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn new(client: &Client, request: RequestOptions) -> Self {
        Self {
            client: client.clone(),
            options: CallOptions::default(),
            request,
            cursor_param: None,
            handle: None,
            failed: None,
            response: PhantomData,
        }
    }

    /// A call whose request could not be built; `send` returns `error`.
    pub(crate) fn failed(client: &Client, error: Error) -> Self {
        let mut call = Self::new(client, RequestOptions::default());
        call.failed = Some(error);
        call
    }

    /// Marks a list endpoint, the only kind that sends
    /// [`Call::pagination_token`], as `pagination_token`.
    pub(crate) fn paginated(self) -> Self {
        self.paginated_by("pagination_token")
    }

    /// Marks a lookup by handle, `handle` the first one it names.
    pub(crate) fn looking_up(mut self, handle: Option<String>) -> Self {
        self.handle = handle;
        self
    }

    /// [`Call::paginated`] for an endpoint that reads its cursor from
    /// `param`, such as the `next_token` of `/2/users/search`.
    pub(crate) fn paginated_by(mut self, param: &'static str) -> Self {
        self.cursor_param = Some(param);
        self
    }

    /// Sets the scheme from its wire string without validating it.
    ///
    /// Nothing checks that `scheme` names a scheme this client can send. An
    /// unknown string reaches scheme selection as typed and surfaces there as
    /// an auth-method mismatch, which is what `xr --auth <value>` relies on to
    /// report the user's own text back. Prefer [`Call::auth`], which takes a
    /// [`WireScheme`] and cannot be misspelled.
    #[doc(hidden)]
    pub fn auth_wire_unchecked(mut self, scheme: impl Into<String>) -> Self {
        self.options.auth_type = scheme.into();
        self
    }
}

impl<T: DeserializeOwned> Call<T> {
    /// Sends under `scheme` instead of the auto-detected one.
    pub fn auth(self, scheme: WireScheme) -> Self {
        self.auth_wire_unchecked(scheme.as_wire())
    }

    /// Selects which stored `OAuth2` user a store-backed client sends as. A
    /// client built from credentials holds one user and ignores it.
    pub fn username(mut self, username: impl Into<String>) -> Self {
        self.options.username = username.into();
        self
    }

    /// Sends the `X-B3-Flags: 1` header that flags the request for upstream
    /// tracing.
    pub fn trace(mut self, on: bool) -> Self {
        self.options.trace = on;
        self
    }

    /// Sends with no `Authorization` header at all, skipping scheme
    /// selection; a probe of what an endpoint answers unauthenticated.
    pub fn no_auth(mut self, on: bool) -> Self {
        self.options.no_auth = on;
        self
    }

    /// Bounds this one request in place of the client-level timeout.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.options.timeout = Some(timeout);
        self
    }

    /// The cursor a list endpoint continues from; single-item endpoints
    /// ignore it.
    pub fn pagination_token(mut self, token: impl Into<String>) -> Self {
        self.options.pagination_token = token.into();
        self
    }

    /// Adds a request header. One the client would set itself
    /// (`Authorization`, `User-Agent`, `Content-Type`, `X-B3-Flags`) is
    /// replaced by yours.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.request
            .headers
            .push(format!("{}: {}", name.into(), value.into()));
        self
    }

    /// Reports the credential this call would be sent with, without sending
    /// it: [`Client::auth_preflight`] for the request as built so far.
    ///
    /// # Errors
    ///
    /// Everything [`Client::auth_preflight`] returns, plus the error of a
    /// request that could not be built.
    pub async fn auth_preflight(&self) -> Result<Option<AuthPreflight>> {
        self.client.auth_preflight(&self.preflight_request()?).await
    }

    /// [`Client::stored_credential`] for the request as built so far.
    ///
    /// # Errors
    ///
    /// Everything [`Client::stored_credential`] returns, plus the error of a
    /// request that could not be built.
    // `xr whoami --cached` reads the stored account with it, in
    // `crates/xurl-cli/src/cli/commands/reads.rs`, and every command's send
    // reads the credential before it goes out, in
    // `crates/xurl-cli/src/cli/commands/sent.rs`.
    #[doc(hidden)]
    pub async fn stored_credential(&self) -> Result<Option<AuthPreflight>> {
        self.client
            .stored_credential(&self.preflight_request()?)
            .await
    }

    /// The request a preflight reads: the one built so far, with the
    /// credential choices the call's options make.
    fn preflight_request(&self) -> Result<RequestOptions> {
        if let Some(error) = &self.failed {
            // `failed` holds only a body that did not serialize.
            return Err(Error::json(error.to_string()));
        }
        let mut request = self.request.clone();
        request.auth_type.clone_from(&self.options.auth_type);
        request.username.clone_from(&self.options.username);
        request.no_auth = self.options.no_auth;
        Ok(request)
    }

    /// What sending this call would bill, without sending it: exact for a
    /// write, and the most a read could return.
    ///
    /// # Errors
    ///
    /// What [`Client::quote`] returns for the request.
    pub async fn quote(&self) -> Result<RequestUnits> {
        self.client.quote(&self.preflight_request()?).await
    }

    /// Performs the request and decodes the response.
    ///
    /// # Errors
    ///
    /// Everything [`Client::send_request`] returns, plus [`Error::Json`]
    /// when the body does not decode into `T`. A 200 that carries only
    /// `errors` is [`Error::Api`] read by X's problem type, except a lookup
    /// by handle that finds no account, which is [`Error::AccountNotFound`]
    /// naming the first handle. A post drafts request that X answers as an
    /// API that routes no drafts endpoint is [`Error::PostDraftsNotServed`].
    pub async fn send(self) -> Result<T> {
        self.send_carrying().await.map(|(answer, _)| answer)
    }

    /// [`Self::send`], with the `Authorization` header the client attached
    /// to the attempt that answered.
    async fn send_carrying(self) -> Result<(T, Option<String>)> {
        let Self {
            client,
            options,
            mut request,
            cursor_param,
            handle,
            failed,
            ..
        } = self;
        if let Some(error) = failed {
            return Err(error);
        }
        request.auth_type = options.auth_type;
        request.username = options.username;
        request.trace = options.trace;
        request.no_auth = options.no_auth;
        if let Some(param) = cursor_param
            && !options.pagination_token.is_empty()
            && let RequestTarget::Template { query, .. } = &mut request.target
        {
            query.push((param.to_string(), options.pagination_token));
        }
        let timeout = options.timeout.unwrap_or_else(|| client.request_timeout());
        let (body, authorization) = client
            .send_request_carrying(&request, timeout)
            .await
            .map_err(|error| super::unserved::drafts(&request, error))?;
        match (decode(body), handle) {
            (Err(error), Some(account)) if error.finds_nothing() => {
                Err(Error::AccountNotFound { account })
            }
            (answer, _) => answer.map(|answer| (answer, authorization)),
        }
    }
}
