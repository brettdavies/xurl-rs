//! The library's error type and the exit codes that classify it.
//!
//! Display strings are lowercase fragments with no prefix and no trailing
//! period, so they read cleanly inside an embedder's error chain; `xr`
//! applies its own prefixes when it renders one.

use serde::{Deserialize, Serialize};

/// What the caller should do next. Closed set; agents branch on it.
///
/// A newer release can add a member, so a caller treats one it does not
/// recognize as its default branch.
// A new member goes last: one inserted earlier renumbers the members after
// it, which cargo-semver-checks reports as a major change
// (`enum_no_repr_variant_discriminant_changed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum NextAction {
    /// No app carries client credentials; register one.
    RegisterApp,
    /// The target app has credentials and no token; sign in.
    SignIn,
    /// Another app is the one to use; rerun naming it.
    SelectApp,
    /// The store could not be read or parsed; look at the file.
    InspectStore,
    /// X refused the app: it is not enrolled in a package that serves the
    /// endpoint, or the endpoint needs a higher X access level than its
    /// package, such as Enterprise; read the page the step names.
    EnrollApp,
    /// The invocation was not one the tool takes, a word that names no
    /// command or a usage error; read the help it names.
    // `xr` reaches this alone: its unknown-command envelope
    // (`crates/xurl-cli/src/cli/argv_refusal.rs`, `render_unknown_command`) and its
    // usage-error envelope (`crates/xurl-cli/src/cli/output/mod.rs`,
    // `print_invalid_args`) carry it, and no library error returns it.
    #[doc(hidden)]
    ShowHelp,
    /// The wait on an upload's processing ended before X reported a final
    /// state, and the upload is intact; wait on the same media id again.
    ResumeWait,
    /// X rate limited the request and said when the window resets; send it
    /// again once that time has passed.
    WaitAndRetry,
    /// Nothing is wrong with the request; send it again.
    Retry,
    /// The input, or the local state the command read, is what failed, and
    /// no other command repairs it; change it before another try.
    FixInput,
    /// The fault is in this software; report it.
    ReportIssue,
    /// The command destroys something and ran without its confirmation;
    /// run it again with the flag that confirms it.
    // `xr` reaches this alone: its `confirmation-required` envelope
    // (`crates/xurl-cli/src/cli/output/mod.rs`,
    // `print_confirmation_required`) carries it, and no library error
    // returns it.
    #[doc(hidden)]
    Confirm,
    /// One other command repairs this; run it.
    // `xr` reaches this alone: its skill envelopes
    // (`crates/xurl-cli/src/cli/skill_install/mod.rs`) carry it, as does a
    // `webhooks listen` `forward-failed` record, whose step is the replay
    // template from `NextStep::replay_window`
    // (`crates/xurl-cli/src/cli/hints.rs`). No library error returns it.
    #[doc(hidden)]
    RunCommand,
    /// X documents the endpoint and its API does not route it, so neither a
    /// change to the request nor another try succeeds until X serves it;
    /// read the page the step names.
    WaitForX,
}

/// The enrollment recipe for an app X refuses.
const ENROLLMENT_DOCS: &str = "https://github.com/brettdavies/xurl-rs#x-platform-enrollment";
/// The token endpoint, `TOKEN_URL`, and the proxy in front of them.
const TOKEN_ENDPOINT_DOCS: &str =
    "https://github.com/brettdavies/xurl-rs#the-oauth2-token-endpoint";
/// Where X documents its authentication methods.
const AUTHENTICATION_DOCS: &str = "https://docs.x.com/resources/fundamentals/authentication";
/// Where X documents its rate limits.
const RATE_LIMIT_DOCS: &str = "https://docs.x.com/resources/fundamentals/rate-limits";
/// Where X documents what each response status means.
const RESPONSE_CODE_DOCS: &str = "https://docs.x.com/x-api/fundamentals/response-codes-and-errors";
/// Where a fault of the library or of `xr` is reported.
const ISSUE_TRACKER: &str = "https://github.com/brettdavies/xurl-rs/issues";
/// The post drafts endpoints X documents and its API does not route.
const DRAFTS_NOT_SERVED_DOCS: &str = "https://github.com/brettdavies/xurl-rs/blob/main/crates/xurl-cli/README.md#post-drafts-are-not-served";
/// What makes a token store unwritable, and the two ways out.
const STORE_WRITE_DOCS: &str = "https://github.com/brettdavies/xurl-rs/blob/main/crates/xurl-cli/README.md#token-store-could-not-be-written";

/// X's `reason` for an app its package does not cover.
const CLIENT_NOT_ENROLLED: &str = "client-not-enrolled";
/// The marker X's other app refusals carry, and the `type` of a
/// `client-not-enrolled` body.
const CLIENT_FORBIDDEN: &str = "client-forbidden";

/// Whether an API refusal is X declining the app itself rather than the
/// request: a 403 whose body carries either enrollment marker.
#[must_use]
pub fn refuses_enrollment(status: u16, body: &str) -> bool {
    if status != 403 {
        return false;
    }
    let haystack = body.to_ascii_lowercase();
    haystack.contains(CLIENT_NOT_ENROLLED) || haystack.contains(CLIENT_FORBIDDEN)
}

/// Whether the body of an enrollment refusal carries X's `client-not-enrolled`
/// reason. X sends it for an app its package does not cover and for an
/// endpoint that needs a higher access level than the app's package, such as
/// Enterprise, so the body alone does not say which.
// `xr` words its text after a 403 by this reason
// (`crates/xurl-cli/src/cli/hints.rs`).
#[doc(hidden)]
#[must_use]
pub fn names_client_not_enrolled(body: &str) -> bool {
    body.to_ascii_lowercase().contains(CLIENT_NOT_ENROLLED)
}

/// The status an API answer classifies as: its own, except a 200, which X
/// sends with `errors` and no `data` when it refuses the request itself. That
/// one reads as the first error's problem `type` says: a resource that does
/// not exist, one the caller may not read, or anything else about the
/// request.
fn classified_status(status: u16, body: &str) -> u16 {
    if status != 200 {
        return status;
    }
    let problem = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| {
            Some(
                value
                    .get("errors")?
                    .get(0)?
                    .get("type")?
                    .as_str()?
                    .to_string(),
            )
        });
    match problem.as_deref() {
        Some(problem) if problem.ends_with("/resource-not-found") => 404,
        Some(problem) if problem.ends_with("/not-authorized-for-resource") => 403,
        _ => 400,
    }
}

/// Whether a [`Error::TokenStore`] message refuses a name the store does not
/// take: an app it already holds, or a login the app does not hold.
fn names_a_store_entry(message: &str) -> bool {
    message.ends_with(APP_NAME_TAKEN) || message.ends_with(USER_NOT_FOUND)
}

/// Whether an [`Error::Io`] message refuses a store write: the store's
/// directory cannot be created, a lock file in it cannot be opened, or the
/// save could not write the store file.
fn refuses_a_store_write(message: &str) -> bool {
    message.starts_with(STORE_DIR_UNCREATABLE)
        || message.starts_with(STORE_LOCK_UNOPENABLE)
        || message.starts_with(REFRESH_LOCK_UNOPENABLE)
        || message.starts_with(STORE_WRITE_REFUSED)
}

/// `Display` of [`Error::Validation`]: the rule, with the value after a colon.
fn validation_display(rule: &str, value: Option<&str>) -> String {
    match value {
        Some(value) => format!("{rule}: {value}"),
        None => rule.to_string(),
    }
}

/// A lower-level failure an [`Error`] wraps, as
/// [`std::error::Error::source`] returns it.
pub type Source = Box<dyn std::error::Error + Send + Sync + 'static>;

/// The library's error type.
///
/// The enum is `#[non_exhaustive]`: variants are added as the X API grows,
/// so a downstream match keeps a wildcard arm. In-crate, [`Self::kind`] and
/// [`Self::exit_code`] match every variant by name, so a new variant is
/// classified before it ships.
///
/// A variant that wraps a lower-level failure keeps it: `source()` returns
/// the `reqwest`, `std::io`, `serde_json`, or `serde_saphyr` error underneath,
/// so a caller can walk the chain or downcast to it. `Display` stays the
/// message alone.
///
/// # Example
///
/// ```rust,no_run
/// use xdk::Error;
/// # fn run() -> Result<(), Error> {
/// # let result: Result<(), Error> = Err(Error::validation("empty-body"));
/// match result {
///     Ok(()) => println!("ok"),
///     Err(Error::Api { status, body, .. }) => eprintln!("api {status}: {body}"),
///     Err(Error::Validation { rule, .. }) => eprintln!("validation: {rule}"),
///     Err(Error::InvalidUrl { message, .. }) => eprintln!("bad URL: {message}"),
///     Err(other) => eprintln!("{} (kind={})", other, other.kind()),
/// }
/// # Ok(()) }
/// ```
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// HTTP transport / request construction error.
    #[error("{message}")]
    Http {
        /// What failed.
        message: String,
        /// The failure underneath, typically a `reqwest::Error`.
        #[source]
        source: Option<Source>,
    },

    /// File / IO error.
    #[error("{message}")]
    Io {
        /// What failed.
        message: String,
        /// The failure underneath, typically a `std::io::Error`.
        #[source]
        source: Option<Source>,
    },

    /// Invalid HTTP method supplied.
    #[error("invalid HTTP method: {0}")]
    InvalidMethod(String),

    /// API returned an HTTP error response (status >= 400).
    #[error("{body}")]
    Api {
        /// HTTP status code from the API response.
        status: u16,
        /// Raw response body (typically JSON).
        body: String,
        /// When the rate-limit window resets, as seconds since the Unix
        /// epoch: the `x-rate-limit-reset` header of this response. `None`
        /// when the response named no reset, which is every response but a
        /// 429 and some 429s too. It is never the window an earlier response
        /// reported, so a caller that waits on it waits on what X said about
        /// this request.
        reset_at: Option<u64>,
    },

    /// The `OAuth2` token endpoint answered 403 with a body that is no OAuth
    /// refusal. X's handler refuses a code, a refresh token, or a client with
    /// an RFC 6749 section 5.2 `error` code in a JSON body, so this answer
    /// came from something in the way: a proxy or firewall in front of the
    /// endpoint, or a token URL that names another service. The token URL and
    /// the proxy are what to look at, which the 403 of an API request never
    /// calls for, so it is not [`Self::Api`].
    #[error("{body}")]
    TokenEndpointForbidden {
        /// Raw response body.
        body: String,
    },

    /// The `OAuth2` token endpoint answered a failure status that is no OAuth
    /// refusal and that no request to X reads as its own: a 400 or a 401 with
    /// no RFC 6749 section 5.2 `error` code, a redirect, or any status but a
    /// 403 ([`Self::TokenEndpointForbidden`]), a 404, a 408, a 429, or a 5xx
    /// (each [`Self::Api`]). Like the 403, it came from something in the way,
    /// so the token URL and the proxy are what to look at.
    #[error("{body}")]
    TokenEndpointUnexpected {
        /// The HTTP status the token endpoint answered.
        status: u16,
        /// Raw response body.
        body: String,
    },

    /// An input the library refused before sending anything. `rule` names
    /// the input rule it broke, as a kebab-case code (`invalid-username`,
    /// `no-list-changes`, ...), and `value` holds the offending input as it
    /// was given, when the rule names one. The error states the fact and
    /// leaves the wording to its consumer; `Display` is the code, with the
    /// value after a colon.
    #[error("{}", validation_display(rule, value.as_deref()))]
    Validation {
        /// The kebab-case code of the input rule the input broke.
        rule: &'static str,
        /// The offending input, as it was given, when the rule names one.
        value: Option<String>,
    },

    /// A URL that cannot be requested: a raw URL with a scheme other than
    /// `http://` or `https://`, or one that does not parse. Both are
    /// rejected before any network or filesystem activity.
    #[error("invalid URL: {message}")]
    InvalidUrl {
        /// What is wrong with the URL, naming it.
        message: String,
        /// The parse failure underneath, a `url::ParseError`, when the URL
        /// did not parse.
        #[source]
        source: Option<Source>,
    },

    /// Path-parameter value contained a character that would break URL
    /// semantics (`/`, `?`, `#`, or `%`). Surfaces real IDs that contain
    /// stray separators rather than silently encoding them.
    #[error("invalid path parameter {name:?}: value {value:?} contains a reserved character")]
    InvalidPathParam {
        /// Name of the offending `{param}` segment in the path template.
        name: String,
        /// Caller-supplied value that failed validation.
        value: String,
    },

    /// Internal invariant violated — typically a programmer error such as
    /// a path template referencing a `{name}` segment that the caller never
    /// supplied in `path_params`.
    #[error("internal error: {0}")]
    Internal(String),

    /// JSON serialization / deserialization error.
    #[error("{message}")]
    Json {
        /// What failed.
        message: String,
        /// The failure underneath, typically a `serde_json::Error`.
        #[source]
        source: Option<Source>,
    },

    /// Authentication error with sub-type context.
    #[error("{message}")]
    Auth {
        /// What failed.
        message: String,
        /// The failure underneath, when a lower-level error caused it.
        #[source]
        source: Option<Source>,
    },

    /// Token store persistence / lookup error.
    #[error("{message}")]
    TokenStore {
        /// What failed.
        message: String,
        /// The failure underneath, when a lower-level error caused it.
        #[source]
        source: Option<Source>,
    },

    /// A request or a store operation named an app the store does not hold.
    /// Nothing is sent and nothing is written under another app in its
    /// place. An empty name is the default app and never meets this.
    #[error("{} {name:?}", APP_NOT_FOUND)]
    AppNotFound {
        /// The app name as it was given.
        name: String,
        /// The apps the store holds, in name order.
        held: Vec<String>,
    },

    /// A wait on media processing reached its deadline with the job still
    /// running. The upload itself is intact: X keeps a media id valid for 24
    /// hours, so another wait on [`Self::ProcessingTimeout::media_id`] picks
    /// the job up where this one left it.
    #[error("media {media_id} was still processing when the {}-second wait ended", waited.as_secs())]
    ProcessingTimeout {
        /// The media id whose processing had not finished.
        media_id: String,
        /// The deadline the wait ran to.
        waited: std::time::Duration,
    },

    /// X finished processing an upload and refused it. Another upload of
    /// the same file meets the same refusal.
    #[error("media {media_id} failed processing: {detail}")]
    MediaProcessingFailed {
        /// The media id X refused.
        media_id: String,
        /// What X said about the failure.
        detail: String,
    },

    /// X found no account for `account`, a handle a lookup named; a lookup
    /// of several names the first handle it found no account for.
    #[error("user @{account} not found")]
    AccountNotFound {
        /// The handle, without its `@`, as the lookup sent it.
        account: String,
    },

    /// X answered a post drafts request as an API that routes no drafts
    /// endpoint: `GET /2/posts/drafts` reached post lookup, which refused
    /// `drafts` as the post id with a 400, or `POST /2/posts/drafts` or
    /// `DELETE /2/posts/drafts/{id}` met a 404 with an empty body. The request
    /// is the one X documents, so nothing in it is wrong, and X answers it
    /// this way until it serves the endpoint. Any other answer from those
    /// endpoints is [`Self::Api`].
    #[error("X does not serve post drafts")]
    PostDraftsNotServed {
        /// The HTTP status X answered: 400 or 404.
        status: u16,
        /// Raw response body, `{}` for an empty one.
        body: String,
    },

    /// A webhook receiver could not bind its address because another socket
    /// holds it. Any other bind failure is [`Self::Io`].
    #[error("could not bind {address}: the address is already in use")]
    AddressInUse {
        /// The address the receiver was asked to bind.
        address: std::net::SocketAddr,
        /// The error the operating system returned.
        #[source]
        source: std::io::Error,
    },

    /// Auth method mismatch: the caller asked for, or auto-detect resolved,
    /// a scheme the endpoint's matrix entry does not accept. The payload is
    /// boxed so the error stays small on every `Result` an embedder returns;
    /// [`AuthMismatch`] describes the three shapes it takes.
    #[error("{0}")]
    AuthMethodMismatch(Box<AuthMismatch>),
}

crate::assert_send_sync!(Error);

// A boxed `dyn Error` carries no unwind-safety auto traits, so wrapping a
// cause would silently take them from `Error` and from every type holding
// one. The cause is only ever read, through `source()`, so a panic cannot
// leave it half-written; `anyhow::Error` makes the same two impls.
impl std::panic::UnwindSafe for Error {}
impl std::panic::RefUnwindSafe for Error {}

/// What an [`Error::AuthMethodMismatch`] describes.
///
/// Three shapes share the type:
/// - **Explicit mismatch**: `requested = Some("app"|"oauth1"|"oauth2")`,
///   `available_in_app = None`. The caller asked for a scheme the endpoint
///   does not accept.
/// - **Empty intersection**: `requested = None`,
///   `available_in_app = Some([nonempty])`. Auto-detect found no stored
///   credential on the active app that the endpoint accepts.
/// - **Wrong app**: `requested = None`, `other_apps_with_creds =
///   Some([nonempty])`. The active app stores no credentials but other apps
///   in the store do. `available_in_app` is `Some([])`, or `Some(["app"])`
///   when `XURL_BEARER_TOKEN` supplies a bearer the endpoint does not accept.
///
/// `Display` is the lowercase fragment the library reports; `xr` composes
/// its own recovery wording from the same fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthMismatch {
    /// Path template (for example `/2/users/{id}/likes`), verbatim from the
    /// spec so an agent can match on it.
    pub endpoint: String,
    /// The path with `{param}` segments substituted (for example
    /// `/2/users/12345/likes`); messages prefer it over `endpoint`. `None`
    /// when no substitution context was available.
    pub rendered_url: Option<String>,
    /// HTTP method, already uppercased.
    pub method: String,
    /// What the caller asked for: `Some("app"|"oauth1"|"oauth2")` in the
    /// explicit-mismatch shape, `None` otherwise.
    pub requested: Option<String>,
    /// The schemes the endpoint accepts, as wire strings.
    pub supported: Vec<String>,
    /// The schemes the active app has stored: `None` in the
    /// explicit-mismatch shape, `Some([nonempty])` in the empty-intersection
    /// shape, `Some([])` in the wrong-app shape.
    pub available_in_app: Option<Vec<String>>,
    /// The active app's name, when one was resolved.
    pub app: Option<String>,
    /// Other apps in the store that hold credentials; populated only in the
    /// wrong-app shape.
    pub other_apps_with_creds: Option<Vec<String>>,
}

crate::assert_send_sync!(AuthMismatch);

impl AuthMismatch {
    /// Which of the three shapes these fields describe.
    #[doc(hidden)]
    #[must_use]
    pub fn shape(&self) -> MismatchShape<'_> {
        mismatch_shape(
            self.requested.as_deref(),
            self.available_in_app.as_deref(),
            self.other_apps_with_creds.as_deref(),
        )
    }
}

impl std::fmt::Display for AuthMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = self.rendered_url.as_deref().unwrap_or(&self.endpoint);
        let method = &self.method;
        let app_name = self.app.as_deref().unwrap_or("the active app");
        let list = |items: &[String]| {
            if items.is_empty() {
                "none".to_string()
            } else {
                items.join(", ")
            }
        };
        match self.shape() {
            MismatchShape::Explicit { requested } if self.supported.is_empty() => {
                write!(f, "{requested} auth is not accepted at {method} {path}")
            }
            MismatchShape::Explicit { requested } => {
                let accepts = list(&self.supported);
                write!(
                    f,
                    "{requested} auth is not accepted at {method} {path} (accepts {accepts})"
                )
            }
            MismatchShape::WrongApp { others } => {
                let alts = others.join(", ");
                write!(
                    f,
                    "app '{app_name}' holds no credentials for {method} {path} (other apps with credentials: {alts})"
                )
            }
            MismatchShape::EmptyIntersection { available } => {
                let has = list(available);
                let accepts = list(&self.supported);
                write!(
                    f,
                    "no stored auth method on app '{app_name}' is accepted at {method} {path} (app has {has}; endpoint accepts {accepts})"
                )
            }
            MismatchShape::Unknown => write!(f, "auth method is not accepted at {method} {path}"),
        }
    }
}

impl From<AuthMismatch> for Error {
    fn from(mismatch: AuthMismatch) -> Self {
        Self::AuthMethodMismatch(Box::new(mismatch))
    }
}

/// Which situation an `AuthMethodMismatch`'s fields describe.
///
/// The library's Display and the `xr` renderer both classify through
/// [`mismatch_shape`], so the two cannot sort one error into different
/// shapes.
#[doc(hidden)]
#[derive(Debug)]
pub enum MismatchShape<'a> {
    /// The caller asked for a scheme the endpoint does not accept.
    Explicit { requested: &'a str },
    /// The active app stores nothing, but other apps hold credentials.
    WrongApp { others: &'a [String] },
    /// Nothing the active app stores is accepted at the endpoint.
    EmptyIntersection { available: &'a [String] },
    /// No app context was available when the error was built.
    Unknown,
}

/// Classifies the three optional fields into one [`MismatchShape`].
///
/// Only the wrong-app branch sets `other_apps_with_creds`, so
/// `available_in_app` may still carry an env-supplied bearer there.
#[doc(hidden)]
pub fn mismatch_shape<'a>(
    requested: Option<&'a str>,
    available_in_app: Option<&'a [String]>,
    other_apps_with_creds: Option<&'a [String]>,
) -> MismatchShape<'a> {
    match (requested, available_in_app, other_apps_with_creds) {
        (Some(requested), _, _) => MismatchShape::Explicit { requested },
        (None, Some(_), Some(others)) if !others.is_empty() => MismatchShape::WrongApp { others },
        (None, Some(available), _) => MismatchShape::EmptyIntersection { available },
        (None, None, _) => MismatchShape::Unknown,
    }
}

impl Error {
    /// Create an API error with an HTTP status code and response body.
    pub fn api(status: u16, body: impl Into<String>) -> Self {
        Self::Api {
            status,
            body: body.into(),
            reset_at: None,
        }
    }

    /// Create a validation error for an input that broke `rule`.
    pub fn validation(rule: &'static str) -> Self {
        Self::Validation { rule, value: None }
    }

    /// Create a validation error for `value`, an input that broke `rule`.
    pub fn validation_of(rule: &'static str, value: impl Into<String>) -> Self {
        Self::Validation {
            rule,
            value: Some(value.into()),
        }
    }

    /// Create a transport error from a message alone.
    pub fn http(message: impl Into<String>) -> Self {
        Self::Http {
            message: message.into(),
            source: None,
        }
    }

    /// Create a file / IO error from a message alone.
    pub fn io(message: impl Into<String>) -> Self {
        Self::Io {
            message: message.into(),
            source: None,
        }
    }

    /// Create a serialization error from a message alone.
    pub fn json(message: impl Into<String>) -> Self {
        Self::Json {
            message: message.into(),
            source: None,
        }
    }

    /// Create an invalid-URL error from a message naming the URL.
    pub fn invalid_url(message: impl Into<String>) -> Self {
        Self::InvalidUrl {
            message: message.into(),
            source: None,
        }
    }

    /// Create an auth error with a descriptive message.
    pub fn auth(message: impl Into<String>) -> Self {
        Self::Auth {
            message: message.into(),
            source: None,
        }
    }

    /// Create an auth error with a message and underlying cause.
    pub fn auth_with_cause(message: &str, cause: &dyn std::fmt::Display) -> Self {
        Self::auth(format!("{message} (cause: {cause})"))
    }

    /// Create a token store error.
    pub fn token_store(message: impl Into<String>) -> Self {
        Self::TokenStore {
            message: message.into(),
            source: None,
        }
    }

    /// Attaches the lower-level failure this error was built from, so
    /// [`std::error::Error::source`] returns it. A variant that carries no
    /// source is returned unchanged.
    #[must_use]
    pub fn with_source(mut self, cause: impl Into<Source>) -> Self {
        if let Self::Http { source, .. }
        | Self::Io { source, .. }
        | Self::Json { source, .. }
        | Self::Auth { source, .. }
        | Self::TokenStore { source, .. }
        | Self::InvalidUrl { source, .. } = &mut self
        {
            *source = Some(cause.into());
        }
        self
    }

    /// The recovery step this error carries, when the library can name one.
    ///
    /// A 403 that says X refused the app is `EnrollApp`; a bare 403 on X's
    /// Pay-per-use enrollment failure is unactionable without it. A
    /// processing timeout is `ResumeWait`, and a 429 that named its reset is
    /// `WaitAndRetry`; a 429 that named none has no time to wait for. A
    /// request that got no response, a 5xx, and a 408, whose server never
    /// received the whole request (RFC 9110 section 15.5.9), are `Retry`. A
    /// 400, a 404, or a 422, a file that could not be read, and an input
    /// refused before it was sent are `FixInput`. A status with no reading of
    /// its own, a body that could not be read, and a broken invariant are
    /// `ReportIssue`. A post drafts request X answers as an API that routes
    /// no drafts endpoint is `WaitForX`: the request is the one X documents,
    /// and it succeeds unchanged once X serves the endpoint, not before. A
    /// credential failure is `None` here: the steps that
    /// depend on a credential store are the binary's to choose. The token
    /// endpoint's answers that are no OAuth refusal, a 403 or a status of
    /// [`Self::TokenEndpointUnexpected`], are `FixInput`: the token URL or the
    /// proxy in front of it is what to change. So is a store operation
    /// that names an app the store does not hold, registers a name it already
    /// holds, or names a login the app does not hold: the name is what to
    /// change.
    ///
    /// [`NextAction`] is library API by intent, not a rendering detail: an
    /// embedder branches on it the way `xr` renders it, so it stays on the
    /// error rather than in any one consumer. The enum is `#[non_exhaustive]`,
    /// so a new action is a minor release and a `match` needs a wildcard arm.
    #[must_use]
    pub fn next_action(&self) -> Option<NextAction> {
        match self {
            Self::Api {
                status,
                body,
                reset_at,
            } => {
                let status = classified_status(*status, body);
                if refuses_enrollment(status, body) {
                    return Some(NextAction::EnrollApp);
                }
                match status {
                    429 if reset_at.is_some() => Some(NextAction::WaitAndRetry),
                    408 | 500..=599 => Some(NextAction::Retry),
                    400 | 404 | 422 => Some(NextAction::FixInput),
                    // The stored-credential recovery steps are the binary's:
                    // it knows which apps hold what and names the
                    // invocation. A 401, a 403 that is not about enrollment,
                    // and a 429 that names no reset are credential and quota
                    // questions of the same kind.
                    401 | 403 | 429 => None,
                    _ => Some(NextAction::ReportIssue),
                }
            }
            Self::ProcessingTimeout { .. } => Some(NextAction::ResumeWait),
            Self::Http { .. } => Some(NextAction::Retry),
            Self::PostDraftsNotServed { .. } => Some(NextAction::WaitForX),
            Self::Io { .. }
            | Self::TokenEndpointForbidden { .. }
            | Self::TokenEndpointUnexpected { .. }
            | Self::AddressInUse { .. }
            | Self::InvalidMethod(_)
            | Self::Validation { .. }
            | Self::InvalidUrl { .. }
            | Self::InvalidPathParam { .. }
            | Self::MediaProcessingFailed { .. }
            | Self::AccountNotFound { .. }
            | Self::AppNotFound { .. } => Some(NextAction::FixInput),
            Self::TokenStore { message, .. } if names_a_store_entry(message) => {
                Some(NextAction::FixInput)
            }
            Self::Auth { .. } | Self::TokenStore { .. } | Self::AuthMethodMismatch(_) => None,
            Self::Internal(_) | Self::Json { .. } => Some(NextAction::ReportIssue),
        }
    }

    /// The page that documents this error's recovery, when one exists.
    ///
    /// An enrollment refusal names the page on its two causes, an app that
    /// is not enrolled in the right package and an endpoint that needs a
    /// higher access level than the app's package. A credential failure
    /// points at X's authentication overview, and a 429 at its rate-limit
    /// rules. A store write refused because the store's directory takes no
    /// new file names the page on writing the store, and a post drafts
    /// request X does not serve names the page on those endpoints. One arm per variant, so
    /// a new variant decides its pointer before it ships.
    #[must_use]
    pub fn docs_url(&self) -> Option<&'static str> {
        match self {
            Self::Api { status, body, .. } => {
                let status = classified_status(*status, body);
                if refuses_enrollment(status, body) {
                    return Some(ENROLLMENT_DOCS);
                }
                match status {
                    401 => Some(AUTHENTICATION_DOCS),
                    429 => Some(RATE_LIMIT_DOCS),
                    400 | 404 | 408 | 422 | 500..=599 => Some(RESPONSE_CODE_DOCS),
                    403 => None,
                    _ => Some(ISSUE_TRACKER),
                }
            }
            Self::TokenEndpointForbidden { .. } | Self::TokenEndpointUnexpected { .. } => {
                Some(TOKEN_ENDPOINT_DOCS)
            }
            Self::Io { message, .. } if refuses_a_store_write(message) => Some(STORE_WRITE_DOCS),
            Self::PostDraftsNotServed { .. } => Some(DRAFTS_NOT_SERVED_DOCS),
            Self::Auth { .. } | Self::AuthMethodMismatch(_) => Some(AUTHENTICATION_DOCS),
            Self::Http { .. }
            | Self::Io { .. }
            | Self::InvalidMethod(_)
            | Self::Validation { .. }
            | Self::InvalidUrl { .. }
            | Self::InvalidPathParam { .. }
            | Self::TokenStore { .. }
            | Self::AppNotFound { .. }
            | Self::ProcessingTimeout { .. }
            | Self::AddressInUse { .. }
            | Self::MediaProcessingFailed { .. }
            | Self::AccountNotFound { .. } => None,
            Self::Internal(_) | Self::Json { .. } => Some(ISSUE_TRACKER),
        }
    }

    /// Returns true if this is a failure answer from X's API (an HTTP status
    /// of 400 or more), or from the token endpoint: its 403, and any other
    /// status it answered with no reading of its own, a redirect included.
    #[must_use]
    pub fn is_api(&self) -> bool {
        matches!(
            self,
            Self::Api { .. }
                | Self::PostDraftsNotServed { .. }
                | Self::TokenEndpointForbidden { .. }
                | Self::TokenEndpointUnexpected { .. }
        )
    }

    /// Whether X answered with `errors`, no `data`, and a problem type that
    /// says what the request named does not exist.
    pub(crate) fn finds_nothing(&self) -> bool {
        matches!(self, Self::Api { status: 200, body, .. } if classified_status(200, body) == 404)
    }

    /// Returns true if this is a validation error.
    #[must_use]
    pub fn is_validation(&self) -> bool {
        matches!(self, Self::Validation { .. })
    }

    /// Returns a typed kebab-case identifier for this error.
    ///
    /// The closed set is the envelope `reason` vocabulary that agents
    /// pattern-match on. Never returns English; never embeds state.
    ///
    /// | Variant                | `kind()`         |
    /// | ---------------------- | ---------------- |
    /// | `Auth`                 | `auth-required`  |
    /// | `TokenStore`           | `token-store`    |
    /// | `AppNotFound`          | `token-store`    |
    /// | `Api { 401, .. }`      | `auth-required`  |
    /// | `Api { 403, .. }`      | `forbidden`      |
    /// | `Api { 404, .. }`      | `not-found`      |
    /// | `Api { 429, .. }`      | `rate-limited`   |
    /// | `Api { 400 \| 422, .. }` | `invalid-request` |
    /// | `Api { 200, .. }`      | by X's problem `type`: `not-found`, `forbidden`, or `invalid-request` |
    /// | `Api { 5xx, .. }`      | `server-error`   |
    /// | `Api { other, .. }`    | `api-error`      |
    /// | `Http`                 | `network-error`  |
    /// | `Io`                   | `io`             |
    /// | `Json`                 | `serialization`  |
    /// | `InvalidMethod`        | `invalid-method` |
    /// | `Validation`           | `validation`     |
    /// | `InvalidUrl`           | `invalid-url`    |
    /// | `InvalidPathParam`     | `invalid-path-param` |
    /// | `Internal`             | `internal`       |
    /// | `AuthMethodMismatch`   | `auth-method-mismatch` |
    /// | `ProcessingTimeout`    | `processing-timeout` |
    /// | `AddressInUse`         | `address-in-use` |
    /// | `MediaProcessingFailed` | `invalid-request` |
    /// | `AccountNotFound`      | `not-found`      |
    /// | `PostDraftsNotServed { 404, .. }` | `not-found` |
    /// | `PostDraftsNotServed { 400, .. }` | `invalid-request` |
    /// | `TokenEndpointForbidden` | `forbidden`    |
    /// | `TokenEndpointUnexpected { 400 \| 422, .. }` | `invalid-request` |
    /// | `TokenEndpointUnexpected { other, .. }` | `api-error` |
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Auth { .. } => "auth-required",
            Self::TokenStore { .. } | Self::AppNotFound { .. } => "token-store",
            Self::Api { status, body, .. } => match classified_status(*status, body) {
                401 => "auth-required",
                403 => "forbidden",
                404 => "not-found",
                429 => "rate-limited",
                400 | 422 => "invalid-request",
                500..=599 => "server-error",
                _ => "api-error",
            },
            Self::Http { .. } => "network-error",
            Self::Io { .. } => "io",
            Self::Json { .. } => "serialization",
            Self::InvalidMethod(_) => "invalid-method",
            Self::AuthMethodMismatch(_) => "auth-method-mismatch",
            Self::Validation { .. } => "validation",
            Self::InvalidUrl { .. } => "invalid-url",
            Self::InvalidPathParam { .. } => "invalid-path-param",
            Self::Internal(_) => "internal",
            Self::ProcessingTimeout { .. } => "processing-timeout",
            Self::AddressInUse { .. } => "address-in-use",
            Self::MediaProcessingFailed { .. } => "invalid-request",
            Self::AccountNotFound { .. } | Self::PostDraftsNotServed { status: 404, .. } => {
                "not-found"
            }
            Self::PostDraftsNotServed { .. } => "invalid-request",
            Self::TokenEndpointForbidden { .. } => "forbidden",
            Self::TokenEndpointUnexpected {
                status: 400 | 422, ..
            } => "invalid-request",
            Self::TokenEndpointUnexpected { .. } => "api-error",
        }
    }

    /// Returns the structured exit code for this error.
    ///
    /// Pattern-matches on `Api { status, .. }` for HTTP errors; a transport
    /// failure (`Http`) never carries a status, and its message quotes the
    /// URL, so it is never read for one. One arm per variant, with no
    /// wildcard: a variant added without an exit-code decision is a compile
    /// error, not a silent exit 1.
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Auth { .. } | Self::TokenStore { .. } | Self::AppNotFound { .. } => {
                EXIT_AUTH_REQUIRED
            }
            Self::Api { status, body, .. } => match classified_status(*status, body) {
                401 => EXIT_AUTH_REQUIRED,
                429 => EXIT_RATE_LIMITED,
                404 => EXIT_NOT_FOUND,
                _ => EXIT_GENERAL_ERROR,
            },
            Self::AccountNotFound { .. } | Self::PostDraftsNotServed { status: 404, .. } => {
                EXIT_NOT_FOUND
            }
            Self::Http { .. } | Self::Io { .. } | Self::AddressInUse { .. } => EXIT_NETWORK_ERROR,
            Self::Json { .. }
            | Self::InvalidMethod(_)
            | Self::Validation { .. }
            | Self::InvalidUrl { .. }
            | Self::InvalidPathParam { .. }
            | Self::Internal(_)
            | Self::ProcessingTimeout { .. }
            | Self::TokenEndpointForbidden { .. }
            | Self::TokenEndpointUnexpected { .. }
            | Self::PostDraftsNotServed { .. }
            | Self::MediaProcessingFailed { .. } => EXIT_GENERAL_ERROR,
            Self::AuthMethodMismatch(_) => EXIT_AUTH_MISMATCH,
        }
    }
}

impl From<reqwest::Error> for Error {
    fn from(err: reqwest::Error) -> Self {
        Self::http(err.to_string()).with_source(err)
    }
}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Self::io(err.to_string()).with_source(err)
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Self::json(err.to_string()).with_source(err)
    }
}

// The conversion carries the parse error's full text, which crops the input around the
// failure. A parse of a file that holds secrets names its failure with
// `crate::yaml::failure_site` instead of converting through this.
impl From<serde_saphyr::Error> for Error {
    fn from(err: serde_saphyr::Error) -> Self {
        Self::token_store(err.to_string()).with_source(err)
    }
}

impl From<url::ParseError> for Error {
    fn from(err: url::ParseError) -> Self {
        Self::invalid_url(err.to_string()).with_source(err)
    }
}

/// Convenience alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

// ── Auth failure messages ──────────────────────────────────────────
//
// One constant per message so its construction sites and the runner's
// hint seam agree on the exact string; the runner matches on them to
// decide whether a recovery hint applies.

/// The message every no-credentials failure carries.
pub const NO_AUTH_METHOD: &str = "NoAuthMethod: no authentication method available";

/// The message every missing-`OAuth2`-token failure carries.
pub const NO_OAUTH2_TOKEN: &str = "TokenNotFound: oauth2 token not found";

/// The message every missing-`OAuth1`-token failure carries.
pub const NO_OAUTH1_TOKEN: &str = "TokenNotFound: OAuth1 token not found";

/// The message every missing-bearer-token failure carries.
pub const NO_BEARER_TOKEN: &str = "TokenNotFound: bearer token not found";

/// The message of an interactive sign-in whose callback carried a `state`
/// other than the one its authorize URL sent: a stale browser tab, a second
/// sign-in, or a forged request.
pub const CALLBACK_INVALID_STATE: &str = "CallbackError: invalid state parameter";

/// The message of an interactive sign-in whose callback carried no
/// authorization code.
pub const CALLBACK_EMPTY_CODE: &str = "CallbackError: empty authorization code";

/// The message of an interactive sign-in whose callback did not arrive
/// within five minutes.
pub const CALLBACK_TIMED_OUT: &str = "Timeout: authentication timed out";

/// The start of the message of a sign-in whose redirect carried the
/// authorization server's `error` in place of a code (RFC 6749 section
/// 4.1.2.1), as a denied consent does. The provider's `error` follows, and
/// its `error_description` when it sent one.
pub const CALLBACK_PROVIDER_REFUSED: &str =
    "CallbackError: the authorization server refused the sign-in";

/// The message of an interactive sign-in that could not open the browser.
pub const BROWSER_OPEN_FAILED: &str =
    "browser-open failed; re-run with --no-browser to paste the URL manually";

/// The message of a headless step 2 with no flow saved to finish.
pub const PENDING_NOT_FOUND: &str = "PendingStateNotFound: no pending OAuth2 state file found";

/// The message of a headless step 2 whose saved flow outlived its 15 minutes.
pub const PENDING_EXPIRED: &str =
    "PendingStateExpired: pending OAuth2 state is older than 15 minutes";

/// The start of the message of a saved flow's file whose mode, owner, or link
/// `xr` will not read or write through. The file and what is wrong follow.
pub const PENDING_PERMISSIONS: &str = "PendingStatePermissions";

/// The start of the message of a saved flow's file that does not parse. The
/// file and the position the parser stopped at follow; the message never
/// quotes the file's content, which holds the PKCE verifier.
pub const PENDING_INVALID: &str =
    "PendingStateInvalid: the pending OAuth2 state file does not parse";

/// The start of the message of a token exchange that refused the client's own
/// credentials: a 401, or `invalid_client` or `unauthorized_client` (RFC 6749
/// section 5.2). Another authorization code would be refused the same way.
pub const TOKEN_EXCHANGE_CLIENT_REFUSED: &str =
    "TokenExchangeError: the token endpoint refused the client";

/// The start of the message of a token exchange refused for any other reason:
/// the authorization code is single-use, so only a new consent gets another.
pub const TOKEN_EXCHANGE_CODE_REFUSED: &str =
    "TokenExchangeError: the token endpoint refused the authorization code";

/// The start of the message of a token exchange answered with a success that
/// holds no token. The code is spent.
pub const TOKEN_EXCHANGE_NO_TOKEN: &str = "TokenExchangeError: no access_token in response";

/// The start of the message of a refresh that refused the client's own
/// credentials: a 401, or `invalid_client` or `unauthorized_client` (RFC 6749
/// section 5.2). Another sign-in would be refused the same way.
pub const REFRESH_CLIENT_REFUSED: &str = "RefreshTokenError: the token endpoint refused the client";

/// The start of the message of a refresh whose refresh token the token
/// endpoint refused: expired, revoked, or spent. Only a new sign-in gets
/// another.
pub const REFRESH_TOKEN_REFUSED: &str =
    "RefreshTokenError: the token endpoint refused the refresh token";

/// The start of the message of a refresh answered with a success that holds no
/// token. The refresh token may be spent, so the login needs a new sign-in.
pub const REFRESH_NO_TOKEN: &str = "RefreshTokenError: no access_token in response";

/// The start of the message of an [`Error::InvalidUrl`] for a token URL no
/// request can go to. The URL follows, quoted.
pub const TOKEN_URL_UNUSABLE: &str = "the token URL";

/// The start of the message of an [`Error::InvalidUrl`] for an authorization
/// URL no URL can be built from. The URL follows, quoted, then the parser's
/// cause in parentheses.
pub const AUTH_URL_UNUSABLE: &str = "the authorization URL";

/// The start of the message of a headless step 2 whose client id is not the
/// one step 1 saved. The saved app's name follows, as a quoted string.
pub const PENDING_APP_MISMATCH: &str = "AppMismatch: pending state was created for app";

/// The start of the message of a headless step 2 that names scopes other than
/// the ones step 1 saved.
pub const PENDING_SCOPE_MISMATCH: &str = "ScopeMismatch: step 1 requested the scopes";

/// The start of the message of a headless step 2 whose redirect URL does not
/// parse. The parser's cause follows.
pub const REDIRECT_INVALID_URL: &str = "InvalidRedirectURL: failed to parse redirect URL";

/// The message of a headless step 2 whose redirect URL carried no `state`.
pub const REDIRECT_MISSING_STATE: &str = "MissingState: no 'state' parameter found in redirect URL";

/// The message of a headless step 2 whose redirect URL carried a `state` other
/// than the one step 1 saved: a stale URL, a later step 1, or a forged request.
pub const REDIRECT_STATE_MISMATCH: &str = "StateMismatch: the state parameter in the redirect URL does not match \
     the pending auth flow. This may indicate a CSRF attack or that step 1 \
     was re-run. Please start over with step 1";

/// The message of a headless step 2 whose redirect URL carried the saved
/// `state` and no authorization code.
pub const REDIRECT_MISSING_CODE: &str = "MissingCode: no 'code' parameter found in redirect URL. \
     Make sure you copied the full URL from your browser's address bar";

// ── Store failure messages ─────────────────────────────────────────

/// The start of the `Display` of [`Error::AppNotFound`]. The name follows,
/// quoted.
const APP_NOT_FOUND: &str = "the store holds no app named";

/// The start of the message of an [`Error::Io`] for a token store whose
/// directory cannot be created. The directory and the cause follow.
// `xr` appends its recovery to this message in
// `crates/xurl-cli/src/cli/output/message.rs`; an embedder classifies the
// error through `next_action()` and `docs_url()`.
#[doc(hidden)]
pub const STORE_DIR_UNCREATABLE: &str = "cannot create the token store's directory";

/// The words in the message of an [`Error::Io`] for a save that could not
/// create its temp file beside the store. The directory and the cause follow.
pub(crate) const STORE_FILE_UNCREATABLE: &str = "cannot create a file in";

/// The start of the message of an [`Error::Io`] for a save that could not
/// write the store file. The file and the cause follow.
pub(crate) const STORE_WRITE_REFUSED: &str = "cannot write ";

/// The start of the message of an [`Error::Io`] for a store lock file that
/// cannot be opened. The path and the cause follow.
pub(crate) const STORE_LOCK_UNOPENABLE: &str = "cannot open the store lock";

/// The start of the message of an [`Error::Io`] for a refresh lock file that
/// cannot be opened. The path and the cause follow.
pub(crate) const REFRESH_LOCK_UNOPENABLE: &str = "cannot open the refresh lock";

/// The end of the message of an [`Error::TokenStore`] for registering an app
/// under a name the store already holds. The quoted name comes before it.
// `xr` names the apps the store holds when a message ends with this, in
// `crates/xurl-cli/src/cli/hints.rs`; an embedder classifies the error through
// `next_action()`.
#[doc(hidden)]
pub const APP_NAME_TAKEN: &str = "already exists";

/// The end of the message of an [`Error::TokenStore`] for a login the named
/// app does not hold. The quoted name comes before it.
// `xr` names what the store holds when a message ends with this, in
// `crates/xurl-cli/src/cli/hints.rs`; an embedder classifies the error through
// `next_action()`.
#[doc(hidden)]
pub const USER_NOT_FOUND: &str = "not found in app";

// ── Exit codes ─────────────────────────────────────────────────────

/// Structured exit codes for machine-readable error handling.
///
/// Follows the sysexits-style matrix from the agent-native CLI envelope
/// pattern (corpus doc #1):
/// - `0` (`EXIT_SUCCESS`): success.
/// - `1` (`EXIT_GENERAL_ERROR`): general / user-recoverable error.
/// - `2` (`EXIT_USAGE_ERROR`): clap usage error (invalid args). Not surfaced
///   here; emitted directly by the runner on parse failure.
/// - `3` (`EXIT_RATE_LIMITED`): API rate limit hit — agent should back off.
/// - `4` (`EXIT_NOT_FOUND`): resource not found.
/// - `5` (`EXIT_NETWORK_ERROR`): network / connectivity issue.
/// - `77` (`EXIT_AUTH_REQUIRED`): authentication required. Matches sysexits
///   `EX_NOPERM`; disambiguates from clap `EX_USAGE` (2).
/// - `2` (`EXIT_AUTH_MISMATCH`): auth method mismatch — the user supplied
///   `--auth X` for an endpoint that does not accept `X`. Distinct from
///   `EXIT_AUTH_REQUIRED` (missing credential) — this signals a *wrong*
///   credential request that's fixable by changing `--auth`. Shares the
///   `EX_USAGE` numeric value with clap because both are usage faults.
pub const EXIT_SUCCESS: i32 = 0;
/// General / user-recoverable error. Sysexits default for anything not
/// covered by a more specific code.
pub const EXIT_GENERAL_ERROR: i32 = 1;
/// Auth method mismatch. `EX_USAGE` from sysexits — `2`.
///
/// Surfaces when `--auth X` is in the user's invocation and the endpoint's
/// matrix entry does not accept `X`. Also surfaces on the auto-detect
/// empty-intersection path when no stored credential on the active app
/// satisfies the endpoint. Distinct from [`EXIT_AUTH_REQUIRED`] (= `77`,
/// missing credential).
pub const EXIT_AUTH_MISMATCH: i32 = 2;
/// Usage error. `EX_USAGE` from sysexits — `2`.
///
/// Clap parse failures share this value, as do the errors a caller can fix
/// by changing the invocation rather than the credentials. Distinct in
/// meaning from [`EXIT_AUTH_MISMATCH`], which shares the number.
pub const EXIT_USAGE_ERROR: i32 = 2;
/// Authentication required. `EX_NOPERM` from sysexits — `77`.
///
/// Auth-required errors exit `77` rather than `2`, so the code unambiguously
/// distinguishes an auth failure from a clap usage error (`EX_USAGE` = `2`).
pub const EXIT_AUTH_REQUIRED: i32 = 77;
/// API rate limit hit (HTTP 429). Agents should back off and retry per
/// the response's rate-limit headers.
pub const EXIT_RATE_LIMITED: i32 = 3;
/// Resource not found (HTTP 404).
pub const EXIT_NOT_FOUND: i32 = 4;
/// A transport or filesystem failure: [`Error::Http`], [`Error::Io`], and an
/// address another socket holds, [`Error::AddressInUse`]. An API response
/// whose status has no code of its own exits [`EXIT_GENERAL_ERROR`].
pub const EXIT_NETWORK_ERROR: i32 = 5;

/// Maps an [`Error`] to a structured exit code.
///
/// Free-function shim delegating to [`Error::exit_code`].
#[must_use]
pub fn exit_code_for_error(e: &Error) -> i32 {
    e.exit_code()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_enrollment_names_the_enroll_step() {
        let refused = Error::api(403, r#"{"reason":"client-not-enrolled","detail":"x"}"#);
        assert_eq!(refused.next_action(), Some(NextAction::EnrollApp));
        let forbidden = Error::api(403, "CLIENT-FORBIDDEN");
        assert_eq!(forbidden.next_action(), Some(NextAction::EnrollApp));
    }

    #[test]
    fn only_the_not_enrolled_reason_is_named() {
        let body = r#"{"reason":"client-not-enrolled","type":"https://api.x.com/2/problems/client-forbidden"}"#;
        assert!(names_client_not_enrolled(body));
        assert!(names_client_not_enrolled("CLIENT-NOT-ENROLLED"));
        assert!(!names_client_not_enrolled("client-forbidden"));
        assert!(!names_client_not_enrolled("{}"));
    }

    #[test]
    fn only_a_store_write_refusal_names_the_store_write_page() {
        let refused = [
            format!("{STORE_DIR_UNCREATABLE} /x: denied"),
            format!("{STORE_LOCK_UNOPENABLE} /x: denied"),
            format!("{REFRESH_LOCK_UNOPENABLE} /x: denied"),
            format!("{STORE_WRITE_REFUSED}/x/auth.yml: {STORE_FILE_UNCREATABLE} /x: denied"),
        ];
        for message in refused {
            assert_eq!(
                Error::io(message.clone()).docs_url(),
                Some(STORE_WRITE_DOCS),
                "{message}"
            );
        }
        let unrelated = format!(
            "could not write the checkpoint /x/cp.json: {STORE_FILE_UNCREATABLE} /x: denied"
        );
        assert_eq!(Error::io(unrelated).docs_url(), None);
    }
}
