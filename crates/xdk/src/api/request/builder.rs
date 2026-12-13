//! Building a client from credentials held in code.

use std::sync::Arc;
use std::time::Duration;

use crate::api::pricing::RequestLog;
use crate::auth::credentials::REDACTED;
use crate::auth::{DirectCredentials, OAuth1Credential, OAuth2Credential, OnTokenRefreshed};
use crate::config::{DEFAULT_API_BASE_URL, DEFAULT_TOKEN_URL};
use crate::error::{Error, Result};

use super::source::CredentialSource;
use super::{Client, DEFAULT_TIMEOUT_SECS};

/// Builds a [`Client`] from the credentials an embedder holds.
///
/// More than one scheme may be set; a call with no explicit scheme picks
/// per the endpoint's auth matrix in `OAuth2`, `OAuth1`, Bearer order.
///
/// ```rust,no_run
/// use xdk::api::Client;
///
/// # fn run() -> xdk::Result<()> {
/// let client = Client::builder().bearer("app-only-token").build()?;
/// # let _ = client;
/// # Ok(()) }
/// ```
#[must_use = "a ClientBuilder does nothing until build() is called"]
pub struct ClientBuilder {
    bearer: Option<String>,
    oauth2: Option<OAuth2Credential>,
    oauth1: Option<OAuth1Credential>,
    hook: Option<Arc<dyn OnTokenRefreshed>>,
    base_url: String,
    token_url: String,
    timeout: Duration,
    user_agent: Option<String>,
    rate_limit_max_wait: Option<Duration>,
    request_log: Option<RequestLog>,
}

impl std::fmt::Debug for ClientBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientBuilder")
            .field("bearer", &self.bearer.as_ref().map(|_| REDACTED))
            .field("oauth2", &self.oauth2)
            .field("oauth1", &self.oauth1)
            .field("hook", &self.hook.is_some())
            .field("base_url", &self.base_url)
            .field("token_url", &self.token_url)
            .field("timeout", &self.timeout)
            .field("user_agent", &self.user_agent)
            .field("rate_limit_max_wait", &self.rate_limit_max_wait)
            .field("request_log", &self.request_log.is_some())
            .finish()
    }
}

impl ClientBuilder {
    pub(crate) fn new() -> Self {
        Self {
            bearer: None,
            oauth2: None,
            oauth1: None,
            hook: None,
            base_url: DEFAULT_API_BASE_URL.to_string(),
            token_url: DEFAULT_TOKEN_URL.to_string(),
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            user_agent: None,
            rate_limit_max_wait: None,
            request_log: None,
        }
    }

    /// An app-only bearer token: reads public data, cannot act as a user.
    pub fn bearer(mut self, token: impl Into<String>) -> Self {
        self.bearer = Some(token.into());
        self
    }

    /// An `OAuth2` user token pair; the client refreshes it when it expires
    /// and hands the rotated pair to the [`Self::on_token_refreshed`] hook.
    pub fn oauth2(mut self, credential: OAuth2Credential) -> Self {
        self.oauth2 = Some(credential);
        self
    }

    /// `OAuth1` user credentials; every request under them is HMAC-SHA1
    /// signed.
    pub fn oauth1(mut self, credential: OAuth1Credential) -> Self {
        self.oauth1 = Some(credential);
        self
    }

    /// Receives every rotated `OAuth2` pair; see [`OnTokenRefreshed`].
    pub fn on_token_refreshed(mut self, hook: impl OnTokenRefreshed) -> Self {
        self.hook = Some(Arc::new(hook));
        self
    }

    /// The API origin every path is built on.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    /// The `OAuth2` token endpoint a refresh posts to.
    pub fn token_url(mut self, url: impl Into<String>) -> Self {
        self.token_url = url.into();
        self
    }

    /// Sets the `User-Agent` every request carries; the default is
    /// [`DEFAULT_USER_AGENT`](crate::api::DEFAULT_USER_AGENT).
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = Some(user_agent.into());
        self
    }

    /// Bounds every non-streaming request from connect to body end; a
    /// refresh uses the same bound. [`super::Call::timeout`] overrides it
    /// for one call.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Waits out a rate limit and retries once, when the wait fits
    /// `max_wait`; without this call a 429 is always returned as the error.
    ///
    /// The wait is the 429's own `x-rate-limit-reset`. A 429 that names no
    /// reset, or one whose reset lies past `max_wait`, is returned at once,
    /// and the second response is returned whatever it is.
    pub fn wait_on_rate_limit(mut self, max_wait: Duration) -> Self {
        self.rate_limit_max_wait = Some(max_wait);
        self
    }

    /// Records what the client's requests bill into `log`, which clients
    /// built with the same handle share; without this call the client has a
    /// log of its own.
    pub fn request_log(mut self, log: RequestLog) -> Self {
        self.request_log = Some(log);
        self
    }

    /// Builds the client.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when no credential was given and
    /// [`Error::Http`] when the HTTP client cannot be built.
    pub fn build(self) -> Result<Client> {
        let credentials = DirectCredentials {
            bearer: self.bearer,
            oauth1: self.oauth1,
            oauth2: self.oauth2,
            hook: self.hook,
            token_url: self.token_url,
            timeout: self.timeout,
        };
        if credentials.is_empty() {
            return Err(Error::validation("no-credential"));
        }
        Client::from_source(
            self.base_url,
            CredentialSource::Direct(credentials),
            self.timeout,
            self.user_agent
                .unwrap_or_else(|| super::DEFAULT_USER_AGENT.to_string()),
            self.rate_limit_max_wait,
            self.request_log,
        )
    }
}
