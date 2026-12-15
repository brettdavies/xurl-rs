//! Canonical agent-native JSON envelope shape.
//!
//! Every top-level `--output json|jsonl` document `xr` writes is shaped as one
//! of the variants of [`Envelope`]: a success, a dry run, an error, a sign-in
//! waiting on its redirect, or a run that was cancelled. Agents dispatch on
//! the `status` field; the typed `reason` discriminator carries the closed
//! kebab-case kind on errors. A stream's per-record lines are not envelopes.
//!
//! The `#[derive(JsonSchema)]` here is the source of truth for the
//! `schema/output.schema.json` committed at the repo root. The drift guard
//! at `tests/all/schema_tests.rs` asserts byte-equality between the file and
//! the runtime-emitted schema; regenerate via:
//!
//! ```text
//! cargo run -p xurl-rs --bin xr -- schema --envelope --output json > schema/output.schema.json
//! ```
//!
//! Field shape mirrors the corpus pattern documented in
//! `solutions/architecture-patterns/anc-cli-output-envelope-pattern-2026-04-29.md`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cli::rerun::CarriedStep;

/// The envelope variants, one per `status` value a top-level document carries.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Envelope {
    /// Success envelope. The command's own keys sit at the top level, beside
    /// `status`.
    Ok {
        /// What `xr` warned about during the run, on the document a successful
        /// run writes on stderr when a warning fired. Stdout's document never
        /// carries it.
        #[serde(skip_serializing_if = "Option::is_none")]
        warnings: Option<Vec<Warning>>,
        /// What the run's requests bill, on the document a successful run
        /// writes on stderr when it sent one. Stdout's document never
        /// carries it.
        #[serde(skip_serializing_if = "Option::is_none")]
        cost: Option<Box<Cost>>,
        /// Verb-specific payload fields. Encoded as additional top-level
        /// keys via `#[serde(flatten)]` at the call site.
        #[serde(flatten)]
        payload: Value,
    },
    /// Dry-run envelope. The keys declared here are the envelope's own; any
    /// other key is one of the command's inputs.
    // Boxed like the error body, for its size.
    DryRun(Box<DryRunBody>),
    /// Error envelope. Every key an error carries is declared here, so no
    /// other key reaches a caller.
    // Boxed because `ErrorBody` is much larger than the success variant.
    Error(Box<ErrorBody>),
    /// Sign-in envelope: `xr auth oauth2 --no-browser` has printed the
    /// authorization URL and waits for the redirect URL to come back through
    /// step 2. The flow is not finished, so the status is not `ok`.
    AwaitingCallback {
        /// The authorization URL to open in a browser.
        url: String,
        /// What to do with the URL, naming the step-2 command to run next.
        instructions: String,
    },
    /// A run that ended before it finished, in one of two shapes. A
    /// destructive command whose prompt was answered no writes it on stderr
    /// with `exit_code`, `message`, the command's context keys, and
    /// `warnings` when any fired. A stream that a signal ended writes it on
    /// stdout with `reason` `sigint` or `sigterm` and nothing else.
    Cancelled {
        /// Exit code of the run, on the declined prompt.
        #[serde(skip_serializing_if = "Option::is_none")]
        exit_code: Option<i32>,
        /// What stopped the run, in words, on the declined prompt.
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<String>,
        /// What ended the stream, on a stream a signal cancelled: `sigint` for
        /// Ctrl+C, `sigterm` for a terminate.
        /// A plain string, not one of the error `reason` codes: this is no
        /// error.
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        /// The command's context keys, flattened at the top level.
        #[serde(flatten)]
        context: serde_json::Map<String, Value>,
        /// What `xr` warned about before the run stopped, each distinct
        /// warning once. Omitted when none fired.
        #[serde(skip_serializing_if = "Option::is_none")]
        warnings: Option<Vec<Warning>>,
    },
}

impl Envelope {
    /// Serializes this envelope into the document `xr` writes.
    ///
    /// The one conversion every emitter uses, so the `status` tag and the
    /// declared field set cannot drift between them. Only an `Ok` whose
    /// payload is not an object can fail to serialize; the fallback keeps the
    /// document an error rather than writing nothing.
    #[must_use]
    pub fn into_value(self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({"status": "error"}))
    }

    /// The `status` values a document can carry, in the order the variants are
    /// declared.
    #[must_use]
    pub fn statuses() -> Vec<String> {
        envelope_schema()["oneOf"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|variant| variant["properties"]["status"]["const"].as_str())
            .map(str::to_string)
            .collect()
    }
}

/// Every key a dry run's answer carries of its own, beside the `status` tag.
///
/// The object stays open, because each command adds its inputs. A refusal
/// carries the keys of the error envelope its real run would write, so `reason`
/// and those beside it mean what they mean on [`ErrorBody`]; each is absent
/// when the real run would succeed or the refusal does not name it.
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(inline)]
#[non_exhaustive]
pub struct DryRunBody {
    /// True iff every precondition checked clean.
    pub would_succeed: bool,
    /// Exit code the verb would have returned on actual execution.
    pub exit_code: i32,
    /// The `xr schema` invocation that describes the command's response,
    /// on a command with a typed response. A raw request carries none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_schema: Option<String>,
    /// The command the answer is about. A raw request carries none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The credential the request would go out under, read offline. Absent
    /// on a refusal, and on a command that sends no request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth: Option<DryRunAuth>,
    /// Present and `true` on a destructive command whose real run would stop
    /// to ask. Absent under `--force`, where nothing would stop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirmation_required: Option<bool>,
    /// Why the real run would fail, when it would: the `reason` of its error.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub reason: Option<Reason>,
    /// The input rule the real run would refuse, under `validation`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// The offending input, as it was given, when the broken `rule` names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// The apps the store holds, in name order, when `value` is an app name it
    /// does not hold; empty when the store holds none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<Vec<String>>,
    /// The message the real run's error would carry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The step the real run's error would carry; one that reruns the
    /// invocation keeps `--dry-run`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_step: Option<CarriedStep>,
    /// Endpoint template the request would target, when no stored scheme
    /// serves it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// HTTP method the request would use, on the same refusal or a raw
    /// request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// Auth scheme the caller asked for, on the same refusal; `null` when
    /// auto-detect ran.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested: Option<Value>,
    /// Auth schemes the endpoint accepts, on the same refusal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supported: Option<Vec<String>>,
    /// Auth schemes available for the active app, on the same refusal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available_in_app: Option<Vec<String>>,
    /// The app the refusal concerns: the active app on the same refusal,
    /// and on `confirmation-required` the app the command would act on,
    /// which the `confirm` template names with `--app`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// Other apps holding credentials, when the active one holds none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_apps_with_creds: Option<Vec<String>>,
    /// The most the run's priced lines could cost. Absent from a refusal and
    /// from a command that would send nothing to X.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<Box<Cost>>,
    /// The command's inputs, flattened at the top level.
    #[serde(flatten)]
    pub payload: Value,
}

/// The `auth` object of a dry-run envelope, the credential a request would go
/// out under, and of the error envelope of a request X refused over its
/// credential, the credential it went out under.
#[derive(Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct DryRunAuth {
    /// The auth scheme: `oauth1`, `oauth2`, or `app`.
    pub scheme: String,
    /// The app whose stored credential is sent, or would be. Absent for a
    /// bearer token the environment supplies, which belongs to no stored app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// The `OAuth2` login, the one credential with a user name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// Whether the `OAuth2` login's token has expired. An expired token is
    /// reported, not refreshed. Absent from an error envelope.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_expired: Option<bool>,
}

impl DryRunAuth {
    /// The report of a credential, naming a login only on `OAuth2`.
    #[must_use]
    pub fn new(
        scheme: &str,
        app: Option<String>,
        oauth2_login: Option<(Option<String>, bool)>,
    ) -> Self {
        let (username, token_expired) = match oauth2_login {
            Some((username, expired)) => (username, Some(expired)),
            None => (None, None),
        };
        Self {
            scheme: scheme.to_string(),
            app,
            username,
            token_expired,
        }
    }

    /// The credential a request went out under, as an error envelope reports
    /// it: no expiry, which the request's own answer has superseded.
    #[must_use]
    pub fn sent_under(scheme: &str, app: Option<String>, username: Option<String>) -> Self {
        Self {
            scheme: scheme.to_string(),
            app,
            username,
            token_expired: None,
        }
    }
}

/// The closed set of `reason` values, spelled in kebab-case on the wire.
///
/// A reason the library reports keeps the spelling of `xdk::Error::kind()`;
/// [`Reason::from_kind`] is where the two meet.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// No usable credential, or the API answered 401.
    AuthRequired,
    /// The endpoint does not accept the auth scheme the request would use.
    AuthMethodMismatch,
    /// The app holds no client credentials to sign in with.
    ClientCredentialsMissing,
    /// The API answered 429.
    RateLimited,
    /// The API answered 404.
    NotFound,
    /// The API answered 403.
    Forbidden,
    /// The API answered 400 or 422.
    InvalidRequest,
    /// The API answered with a 5xx status.
    ServerError,
    /// The API answered with any other error status.
    ApiError,
    /// The request got no response.
    NetworkError,
    /// The arguments did not parse.
    InvalidArgs,
    /// The first word names no command.
    UnknownCommand,
    /// The HTTP method is not one `xr` sends.
    InvalidMethod,
    /// The URL has a scheme other than `http` or `https`, or did not parse.
    InvalidUrl,
    /// A path parameter holds a character that would break the URL.
    InvalidPathParam,
    /// A value was refused without an HTTP error, before or after the request.
    Validation,
    /// A body could not be read or written as JSON.
    Serialization,
    /// A file or stream could not be read or written.
    Io,
    /// Another process holds the port `webhooks listen` was asked to bind.
    AddressInUse,
    /// The token store could not be read or written.
    TokenStore,
    /// An invariant inside `xr` or the library did not hold.
    #[default]
    Internal,
    /// Media was still processing when the wait ended.
    ProcessingTimeout,
    /// A destructive command ran under `--no-interactive` without `--force`.
    ConfirmationRequired,
    /// The command has to prompt and no terminal is attached.
    NoTty,
    /// `--page` asked for offset pagination, which the X API does not offer.
    UnsupportedPagination,
    /// `validate` was given input that is not JSON.
    InvalidJson,
    /// `validate` was given a schema name it does not know.
    UnknownSchema,
    /// `validate` found the document does not match its schema.
    ValidationFailed,
    /// `skill install` was given neither a host nor `--all`.
    MissingHost,
    /// A skill destination names the home directory and none is set.
    HomeNotSet,
    /// The skill destination already holds files: anything, under `skill
    /// install`, or something other than the bundle, under `skill update`.
    DestinationNotEmpty,
    /// The skill destination exists and is not a directory.
    DestinationIsFile,
    /// `git` was not found on `PATH`.
    GitNotFound,
    /// `git clone` exited with a non-zero status.
    GitCloneFailed,
    /// `skill update --all` passed over a host with nothing installed.
    NotInstalled,
    /// `skill update` could not swap a fresh clone in for the copy it was
    /// replacing, or remove that copy.
    RemoveFailed,
}

impl Reason {
    /// The reason spelled as the library spells `kind`, the value of
    /// `xdk::Error::kind()`; `None` for a kind this set does not hold.
    #[must_use]
    pub fn from_kind(kind: &str) -> Option<Self> {
        let kind: serde::de::value::StrDeserializer<'_, serde::de::value::Error> =
            serde::de::IntoDeserializer::into_deserializer(kind);
        Self::deserialize(kind).ok()
    }
}

/// A diagnostic `xr` raised during a run, as a structured document carries it.
/// It did not end the run: a failure is the envelope itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Warning {
    /// What was reported, in free text. The wording is not contract; branch on
    /// `target`.
    pub message: String,
    /// The part of `xr` that raised it, such as `xdk::config` or `xdk::store`.
    pub target: String,
}

/// What a run's requests bill under X's pay-per-use pricing, as the document
/// that closes stderr, the error envelope, and a dry run's envelope carry it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct Cost {
    /// `estimate`, counted from what X returned for the requests sent, and an
    /// upper bound across runs; or `quote`, the most a dry run's requests
    /// could cost.
    pub basis: String,
    /// `USD`. Every amount is a decimal string with the fewest decimals that
    /// are exact, and at least three, such as `"0.200"`.
    pub currency: String,
    /// The sum of the priced lines. Absent when no rate card is loaded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<String>,
    /// One entry per request, in the order sent.
    pub requests: Vec<CostRequest>,
    /// The rate card the amounts come from. Present when one is loaded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rates: Option<CostRates>,
    /// Why no amount is given. Present when no rate card is loaded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<CostUnavailable>,
    /// Present when a read of the signed-in account's own data took the normal
    /// rate, because that account is not the recorded owner of its app's
    /// developer app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owned_rate_withheld: Option<OwnedRateWithheld>,
}

/// Why own-data reads lost the Owned Reads price, and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct OwnedRateWithheld {
    /// What the record of the app's owner lacks.
    pub reason: WithheldReason,
    /// The app whose stored credential the reads went out under.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// The username of the account whose data was read, when the store holds
    /// it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// What was withheld, and what only the caller can confirm.
    pub message: String,
    /// What to run or read.
    pub next_step: CarriedStep,
}

/// What the record of an app's owner lacks. A newer release can add to the
/// set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum WithheldReason {
    /// No record names an owner of the app.
    OwnerUnknown,
    /// The record names another account, or says the signed-in one answered
    /// that it does not own the app.
    NotOwner,
}

/// One request a `cost` object counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct CostRequest {
    /// Uppercase HTTP method.
    pub method: String,
    /// The path template as X's spec writes it, or the request's own path,
    /// without its query, when no template fits.
    pub endpoint: String,
    /// One line per pricing row the request bills. Empty when X bills nothing
    /// for it: it answered outside 2xx, or a read returned no resource the run
    /// had not already been billed for. Absent when `unpriced` is `no-row`; a
    /// `row-not-in-card` request keeps its lines, each unpriced.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<Vec<CostLine>>,
    /// Why no line of the request has a price: `no-row` or `row-not-in-card`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unpriced: Option<String>,
}

/// One pricing row a request bills.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct CostLine {
    /// The row's name on X's pricing page.
    pub row: String,
    /// What the row is billed by: `resource` or `request`.
    pub unit: String,
    /// How many resources or requests the line bills.
    pub count: u64,
    /// `count` times the row's price. Absent when no rate card is loaded, or
    /// when `unpriced` is present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<String>,
    /// Why this line has no price while the rest of its request has one:
    /// `row-not-in-card`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unpriced: Option<String>,
}

/// The rate card the amounts of a `cost` object come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct CostRates {
    /// The day the card's prices were read.
    pub as_of: String,
    /// The page they were read from.
    pub source: String,
    /// Seconds since the card was fetched.
    pub age_secs: u64,
    /// `true` when a refresh failed and an older card served.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stale: Option<bool>,
}

/// Why a `cost` object has no amounts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct CostUnavailable {
    /// `fetching-off`, `fetch-failed`, `card-invalid`, or `not-cached`. A
    /// newer release can add to the set.
    pub reason: String,
    /// The underlying cause, in words.
    pub message: String,
    /// The README section on cost estimates.
    pub docs: String,
}

/// Every field an error envelope can carry, beside the `status` tag.
///
/// The emitter in [`crate::cli::output`] constructs this value and serializes it,
/// which is what lets the generated schema describe exactly what agents see.
/// Optional fields are skipped when absent, so a consumer feature-detects by
/// key presence. `reason` is one of the closed set [`Reason`] declares.
///
/// The declaration is the whole error surface, not one emitter's: the
/// verb-local fields the `validate` and `skill` commands carry are declared
/// here too, because the generated schema closes the object and a key it
/// does not name would make that schema wrong about what callers receive.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct ErrorBody {
    /// Typed kebab-case kind; agents pattern-match on this.
    ///
    /// The runtime emits: `auth-required`, `auth-method-mismatch`,
    /// `client-credentials-missing`, `rate-limited`, `not-found`, `forbidden`,
    /// `invalid-request`, `server-error`, `api-error`, `network-error`,
    /// `invalid-args`, `unknown-command`, `invalid-method`,
    /// `invalid-url`, `invalid-path-param`, `validation`, `serialization`,
    /// `io`, `address-in-use`, `token-store`, `internal`, `processing-timeout`,
    /// `confirmation-required`, `no-tty`, `unsupported-pagination`, and the
    /// verb-local `invalid-json`, `unknown-schema`, `validation-failed`,
    /// `missing-host`, `home-not-set`, `destination-not-empty`,
    /// `destination-is-file`, `git-not-found`, `git-clone-failed`,
    /// `not-installed`, and `remove-failed`. The set is closed, and a newer
    /// release can add to it: treat a value you do not recognize as your
    /// default branch.
    // The schema keeps a plain string: a closed list there would make this
    // release's schema reject a reason a later release adds.
    #[schemars(with = "String")]
    pub reason: Reason,
    /// The code the process exits with, one of those under `EXIT CODES` in
    /// `xr --help`.
    pub exit_code: i32,
    /// Human-readable message. Omitted entirely (not `null`) when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The input rule a `validation` refusal broke, as the validator's
    /// kebab-case code (`invalid-username`, `no-list-changes`, ...);
    /// `message` is the sentence for it. Present under `validation`, and on
    /// a dry run that refuses its input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// The offending input, as it was given, when the broken `rule` names
    /// one: an app name, a redirect URI, a header's position among the `-H`
    /// headers (counted from 1), the seconds a checkpoint runs ahead. Under
    /// `token-store`, the app name the store does not hold. Always a string;
    /// a number goes in as its decimal digits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// The apps the store holds, in name order, when `value` is an app name it
    /// does not hold; empty when the store holds none. Its text hint lists the
    /// same apps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<Vec<String>>,

    /// What the caller should do next, when a recovery step exists.
    ///
    /// `action` is closed: `register-app`, `sign-in`, `select-app`,
    /// `inspect-store`, `enroll-app`, `show-help`, `resume-wait`,
    /// `wait-and-retry`, `retry`, `wait-for-x`, `fix-input`, `report-issue`,
    /// `confirm`, `run-command`. `wait-for-x` says X documents the endpoint
    /// and does not serve it, so no change and no resend succeeds until X
    /// does. A newer release can add an action, so treat one you do not
    /// recognize as your default branch. A step carries either a
    /// `command`, runnable verbatim by a non-TTY caller, or a `template`
    /// the caller finishes or decides on first, never both: a template
    /// holds angle-bracket placeholders only the caller can fill; under
    /// `confirm`, the invocation that destroys once it runs; or, on the status
    /// read after `xr media upload`, the resumed wait, to run once the
    /// credential works (after a 401 from X's API), once `TOKEN_URL` and any
    /// proxy in front of the token endpoint are fixed (after a token endpoint
    /// answer with a status outside 2xx, other than 404, 408, 429, or 5xx,
    /// whose body names none of the error codes of RFC 6749 section 5.2), or
    /// once the window passes (after a 429 with no reset). One whose recovery
    /// is not an `xr` invocation carries neither, and `docs` when a page
    /// covers it: `enroll-app`, `wait-and-retry`, `retry`, `wait-for-x`,
    /// `fix-input`, `report-issue`, and `inspect-store` when a store command
    /// is what failed. A sign-in that could not record the app's owner carries the
    /// command that records it: under `retry` after a failure that passes by
    /// itself, and under `wait-and-retry` after a 429, as a template when X
    /// named no reset. After `xr media upload` finished, a `wait-and-retry` on the
    /// status read carries the resumed wait: a command that waits out the
    /// reset X named under `--wait-on-rate-limit`, or a template when X named
    /// none or the media command was given `-H`. A `fix-input` step carries an
    /// invocation: `listen` again on a free port, under `address-in-use`;
    /// under `invalid-args`, the invocation with `-u`, `--auth`, or `-t`
    /// moved after the command word it came before, and the `xr schema`
    /// invocation that works for an old name or a scope word; under
    /// `auth-required` and `auth-method-mismatch`, the invocation rerun under
    /// the `--auth` scheme the app holds; and `xr auth status`, under
    /// `token-store`. A step carries a template for: the `xr schema --path`
    /// invocation with the segment that named nothing left as `<property>`,
    /// under `invalid-args`; under `auth-required`, the command that stores
    /// the secret `webhooks listen` lacks, `auth oauth2 --step 2` again with
    /// its redirect URL left as `<redirect-url>`, and the resumed wait after
    /// a 401 on the status read after `xr media upload`, to run once the
    /// credential works; under `forbidden`, `invalid-request`, and
    /// `api-error`, the resumed wait in a `fix-input` step that carries
    /// `docs`, when a token refresh on that status read got such a token
    /// endpoint answer, to run once `TOKEN_URL` and any proxy are fixed; under
    /// `auth-required` and `auth-method-mismatch`, the command that stores a
    /// credential the endpoint accepts, each secret left as a placeholder, and
    /// a `fix-input` or `select-app` rerun whose invocation held a `-H`
    /// header; `resume-wait` when the media command was given `-H`; and
    /// `wait-and-retry` when X named no reset or under `-H`. Each `-H` header
    /// keeps its name in a template and has its value left as `<value>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_step: Option<CarriedStep>,
    /// What `xr` warned about before the run failed, each distinct warning
    /// once. Omitted when none fired.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Vec<Warning>>,
    /// What the run's requests bill, present when X billed one of them
    /// before the failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<Box<Cost>>,
    /// The offending value, echoed verbatim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The nearest real command, when one is within the threshold, or the
    /// command that replaced a retired word.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,

    /// Endpoint template the request targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// Endpoint path with path parameters substituted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rendered_url: Option<String>,
    /// HTTP method the request would have used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// Auth scheme the caller asked for; `null` when auto-detect ran.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub requested: Option<Value>,
    /// Auth schemes the endpoint accepts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supported: Option<Vec<String>>,
    /// Auth schemes available for the active app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available_in_app: Option<Vec<String>>,
    /// The active app name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// Other apps holding credentials, when the active one holds none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_apps_with_creds: Option<Vec<String>>,
    /// The credential X refused: the scheme, the app that stores it, and for
    /// `oauth2` the login's name, as a dry run reports the credential a
    /// request would go out under. Present on a 401 to a request sent under
    /// a stored credential or `XURL_BEARER_TOKEN`, and on a 403 whose problem
    /// `type` is `unsupported-authentication` and whose command's accepted
    /// schemes `xr` lists. Absent from a request that carries its own
    /// `Authorization` header, from a 401 on the status read after
    /// `xr media upload` finished, and from every other error.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth: Option<DryRunAuth>,

    /// Media id whose processing a wait gave up on, under
    /// `processing-timeout`, where the upload is intact; or the one X
    /// refused after processing it, under `invalid-request`. `media upload`
    /// carries it on any error that ends its wait, since the upload finished
    /// and stdout holds no result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_id: Option<String>,

    /// The handle, without its `@`, a lookup found no account for, under
    /// `not-found`: the first such handle when the lookup named several.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,

    /// Seconds until the rate limit resets, zero once it has; present on a
    /// `rate-limited` error whose own response named the reset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_secs: Option<u64>,
    /// The same reset as an RFC 3339 UTC timestamp, for a caller that
    /// schedules the retry instead of sleeping.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<String>,

    /// Post id a destructive verb targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub post_id: Option<String>,
    /// App name a destructive verb targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether `auth clear` targeted every credential.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all: Option<bool>,
    /// Whether `auth clear` targeted the `OAuth1` token.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oauth1: Option<bool>,
    /// The `OAuth2` user `auth clear` targeted; `null` when unset.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub oauth2_username: Option<Value>,
    /// Whether `auth clear` targeted the bearer token.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bearer: Option<bool>,
    /// Article `articles publish` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub article_id: Option<String>,
    /// Broadcast `broadcasts remove` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub broadcast_id: Option<String>,
    /// Scheduled broadcast `broadcasts scheduled cancel` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheduled_id: Option<String>,
    /// Stream source `broadcasts sources remove` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    /// Scheduled call `calls scheduled cancel` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheduled_call_id: Option<String>,
    /// Occurrences of a recurring call `calls scheduled cancel` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Start time of the one occurrence `calls scheduled cancel` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occurrence_start_time: Option<String>,
    /// Whether `calls scheduled cancel` notifies the invitees.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify_invitees: Option<bool>,
    /// Direct message event `dm-events remove` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    /// List `lists remove` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_id: Option<String>,
    /// Community Note `notes remove` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_id: Option<String>,
    /// Post draft `drafts remove` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft_id: Option<String>,
    /// Filtered-stream rules `stream rules remove` targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_ids: Option<Vec<String>>,
    /// Whether `stream rules remove` only validates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validate_only: Option<bool>,
    /// Webhook a destructive `webhooks` verb targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webhook_id: Option<String>,
    /// Account whose subscription `webhooks subscriptions remove` ends.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,

    /// Schema name a `validate` invocation named.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// Dot path an `xr schema --path` invocation named.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Property names at the last node an `xr schema --path` resolved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_properties: Option<Vec<String>>,
    /// Schema names `validate` accepts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_schemas: Option<Vec<String>>,
    /// Whether the document validated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid: Option<bool>,
    /// Skill verb the envelope reports on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// Agent hosts `skill install` accepts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_hosts: Option<Vec<String>>,
    /// One report per host on a skill verb's `--all` run. The top-level
    /// `reason` and `next_step` speak for the host with the worst exit code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installations: Option<Vec<Value>>,
    /// Agent host a skill verb targeted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// Directory a skill verb would install into.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_dir: Option<String>,
    /// The `git clone` a skill verb would run, its hardening flags omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command_preview: Option<String>,
    /// What a skill verb found at `install_dir` before it cloned: `absent`,
    /// `empty-dir`, `non-empty-dir`, or `file`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination_status: Option<String>,
    /// A copy of the skill bundle at a location the host still reads but `xr`
    /// does not install to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_install_dir: Option<String>,
    /// Directory `skill update` refused to replace, because it holds
    /// something other than the bundle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused_dir: Option<String>,
    /// Whether a dry-run skill verb would have succeeded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub would_succeed: Option<bool>,

    /// The stack at a panic, as Rust prints it; present on the `internal`
    /// error a panic answers with when `RUST_BACKTRACE` asks for one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backtrace: Option<String>,
}

/// Reads a key that is present as `Some`, `null` included. Serde's own
/// reading of an `Option` turns a present `null` into `None`, which would
/// drop a key the envelope documents `null` as a value of.
fn present<'de, D>(deserializer: D) -> Result<Option<Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Value::deserialize(deserializer).map(Some)
}

impl ErrorBody {
    /// Serializes this body into the error envelope agents receive.
    ///
    /// The one conversion every emitter uses, so the `status` tag and the
    /// declared field set cannot drift between them.
    #[must_use]
    pub fn into_value(self) -> Value {
        Envelope::Error(Box::new(self)).into_value()
    }
}

/// Returns the JSON Schema (Draft 2020-12) for the [`Envelope`] type.
///
/// The runtime emitter; the committed `schema/output.schema.json` is the
/// pinned snapshot.
#[must_use]
pub fn envelope_schema() -> Value {
    let schema = schemars::schema_for!(Envelope);
    serde_json::to_value(schema).expect("Envelope schema serializes")
}
