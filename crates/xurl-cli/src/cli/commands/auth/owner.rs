//! Which account owns an app's developer app. X bills reads of that account's
//! own data at its Owned Reads price and no X API says who it is, so the caller
//! says: by `--owner`, or by the question a sign-in at a terminal asks.

use std::io::{BufRead, Write};
use std::time::Duration;

use serde_json::{Value, json};
use xdk::api::auth_matrix::WireScheme;
use xdk::api::pricing::RequestUnits;
use xdk::api::{self, Call, Client, shortcuts};
use xdk::auth::{Auth, OAuth2Credential};
use xdk::config::Config;
use xdk::error::{EXIT_USAGE_ERROR, Error, Result};
use xdk::store::{AppKeys, AppOwners, TokenStore};

use super::super::{
    Invalid, USER_AGENT, account_lookup_call, checked, id_behind, resolve_account_id, with_flags,
};
use super::StoredAccountEntry;
use crate::cli::CommonFlags;
use crate::cli::classify::ROOT_COMMAND;
use crate::cli::envelope::{ErrorBody, Reason};
use crate::cli::failure::{CommandResult, Failure};
use crate::cli::hints::{NextAction, NextStep, OWNER_DOCS, quote_app_name, shell_word};
use crate::cli::output::{OutputConfig, printable, retry_times};

/// What `--owner` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum OwnerArg {
    /// `me`: the account the command acts as.
    Me,
    /// A numeric user id.
    Id(String),
    /// A handle, with or without `@`.
    Handle(String),
    /// `""`, which forgets the recorded owner.
    Clear,
}

impl OwnerArg {
    /// Reads `value`, refusing one that names no account before any request.
    pub(super) fn parse(value: &str) -> std::result::Result<Self, Invalid> {
        match value {
            "" => Ok(Self::Clear),
            "me" => Ok(Self::Me),
            id if shortcuts::is_user_id_form(id) => Ok(Self::Id(id.to_string())),
            handle => {
                checked(shortcuts::validate_username, handle)?;
                Ok(Self::Handle(handle.to_string()))
            }
        }
    }
}

/// The login a sign-in saved.
#[derive(Debug)]
pub(super) struct SavedLogin {
    pub(super) app: String,
    /// `None` for the unnamed slot, which no command selects.
    pub(super) name: Option<String>,
    pub(super) user_id: Option<String>,
}

/// Where the sign-in that returned `access_token` stored it.
pub(super) fn saved_login(store: &TokenStore, access_token: &str) -> Option<SavedLogin> {
    store.apps.iter().find_map(|(app, entry)| {
        let named = entry
            .oauth2_tokens
            .iter()
            .map(|(name, token)| (Some(name), token));
        let unnamed = entry.unnamed_oauth2_token.iter().map(|token| (None, token));
        named.chain(unnamed).find_map(|(name, token)| {
            let token = token.oauth2.as_ref()?;
            (token.access_token == access_token).then(|| SavedLogin {
                app: app.clone(),
                name: name.cloned(),
                user_id: token.user_id.clone(),
            })
        })
    })
}

/// The account `user_id`, under the names any credential in the store holds
/// for it.
pub(super) fn account_entry(store: &TokenStore, user_id: &str) -> StoredAccountEntry {
    let named = store
        .apps
        .values()
        .flat_map(|app| {
            let logins = app
                .oauth2_tokens
                .values()
                .chain(app.unnamed_oauth2_token.as_ref())
                .filter_map(|token| token.oauth2.as_ref())
                .map(|t| (&t.user_id, &t.account_username, &t.display_name));
            let pair = app
                .oauth1_token
                .as_ref()
                .and_then(|token| token.oauth1.as_ref())
                .map(|t| (&t.user_id, &t.account_username, &t.display_name));
            logins.chain(pair)
        })
        .find(|(id, username, _)| id.as_deref() == Some(user_id) && username.is_some());
    StoredAccountEntry {
        login: None,
        user_id: Some(user_id.to_string()),
        username: named.and_then(|(_, username, _)| username.clone()),
        display_name: named.and_then(|(_, _, display_name)| display_name.clone()),
    }
}

/// The developer app keys a record for `app` binds to. An app with neither a
/// client id nor a consumer key has no user credential to own data with.
pub(super) fn keys_of(store: &TokenStore, app: &str) -> Result<AppKeys> {
    store
        .get_app(app)
        .map(AppKeys::of)
        .filter(|keys| !keys.is_empty())
        .ok_or_else(|| Invalid::naming("no-user-credential", app).into())
}

/// The developer app keys `app` holds now, none when the store lacks it.
pub(super) fn keys_now(store: &TokenStore, app: &str) -> AppKeys {
    store.get_app(app).map(AppKeys::of).unwrap_or_default()
}

/// Warns when a write that gave `app` a new `changed` left its recorded owner
/// behind `before`, the keys it held until then.
pub(super) fn warn_if_left_behind(
    auth: &Auth,
    app: &str,
    before: &AppKeys,
    changed: &str,
    out: &OutputConfig,
    stderr: &mut dyn Write,
) {
    let after = keys_now(&auth.token_store, app);
    if !auth.app_owners().left_behind(app, before, &after) {
        return;
    }
    let message = format!(
        "the recorded owner of \"{app}\" no longer applies to its new {changed}. Record it again: \
         xr auth apps update {} --owner <me|id>",
        quote_app_name(app)
    );
    out.warning(stderr, &printable(&message));
}

/// Forgets the recorded owner of `app`.
pub(super) fn clear(auth: &mut Auth, app: &str) -> Result<OwnerChange> {
    auth.update_app_owners(|owners| owners.clear_owner(app))?;
    Ok(OwnerChange::Cleared)
}

/// Records `user_id` as the owner of `app`'s developer app.
pub(super) fn record(auth: &mut Auth, app: &str, user_id: &str) -> Result<StoredAccountEntry> {
    let keys = keys_of(&auth.token_store, app)?;
    auth.update_app_owners(|owners| owners.set_owner(app, &keys, user_id))?;
    Ok(account_entry(&auth.token_store, user_id))
}

/// The line text output prints once an owner is recorded.
pub(super) fn recorded_line(owner: &StoredAccountEntry, app: &str) -> String {
    format!(
        "Recorded {} as the owner of \"{}\".",
        called(owner),
        printable(app)
    )
}

/// How text names the account: its handle, or its id.
pub(super) fn called(account: &StoredAccountEntry) -> String {
    match (&account.username, &account.user_id) {
        (Some(username), _) => printable(&format!("@{username}")),
        (None, Some(id)) => format!("account {id}"),
        (None, None) => "this account".to_string(),
    }
}

/// `--owner` on a sign-in: what it names, and the value as typed.
#[derive(Debug, Clone)]
pub(super) struct Named {
    pub(super) arg: OwnerArg,
    pub(super) given: String,
}

/// What `--owner` did to an app's record.
pub(super) enum OwnerChange {
    Recorded(StoredAccountEntry),
    Cleared,
}

impl OwnerChange {
    /// The line text output prints for it.
    pub(super) fn line(&self, app: &str) -> String {
        match self {
            Self::Recorded(owner) => recorded_line(owner, app),
            Self::Cleared => format!("Cleared the recorded owner of \"{}\".", printable(app)),
        }
    }

    /// Adds the key a success document carries for it.
    pub(super) fn add_to(&self, document: &mut Value) {
        match self {
            Self::Recorded(owner) => document["owner"] = json!(owner),
            Self::Cleared => document["owner_cleared"] = json!(true),
        }
    }
}

/// Whether `xr auth apps update app --owner me` would ask under the
/// credential a sign-in just stored under `scheme` as `login`: a
/// `GET /2/users/me` naming no scheme or login goes out under it.
async fn me_asks_under(
    client: &Client,
    app: &str,
    scheme: WireScheme,
    login: Option<&str>,
) -> bool {
    matches!(
        client.get_me().stored_credential().await,
        Ok(Some(found)) if found.scheme == scheme
            && found.app.as_deref() == Some(app)
            && found.username.as_deref() == login
    )
}

/// The command that records `owner` for `app`.
fn update_command(app: &str, owner: &str) -> String {
    format!(
        "xr auth apps update {} --owner {owner}",
        quote_app_name(app)
    )
}

/// The step that records the owner a sign-in could not: `value` as given,
/// or for `me` the account's id, since `me` under `apps update` can be another
/// login's. A sign-in that stored no id takes `me` when `me_resolves` to what
/// it saved, and leaves the id to the caller when not.
fn record_step(
    app: &str,
    value: &str,
    arg: &OwnerArg,
    user_id: Option<&str>,
    me_resolves: bool,
) -> NextStep {
    let update = |owner: &str| update_command(app, owner);
    match (arg, user_id) {
        (OwnerArg::Me, Some(id)) => NextStep::fix_input_with(update(id)),
        (OwnerArg::Me, None) if me_resolves => NextStep::fix_input_with(update("me")),
        (OwnerArg::Me, None) => NextStep::fix_input_template(update("<user-id>")),
        _ => NextStep::fix_input_with(update(&shell_word(value))),
    }
}

/// `step` under the action and page of an `error` that passes by itself, and
/// unchanged for any other. A 429 takes the shape of the status read after an
/// upload: the invocation waits out a reset X named, and is a template to run
/// once the window passes when X named none, under the run's own `max_wait`.
fn once_it_passes(step: NextStep, error: &Error, max_wait: Option<Duration>) -> NextStep {
    let docs = error.docs_url().map(str::to_string);
    if error.next_action() == Some(NextAction::Retry) {
        return NextStep {
            action: NextAction::Retry,
            docs,
            ..step
        };
    }
    let Error::Api {
        status: 429,
        reset_at,
        ..
    } = error
    else {
        return step;
    };
    let wait = match reset_at {
        Some(reset_at) => Some(retry_times(*reset_at).0),
        None => max_wait.map(|wait| wait.as_secs()),
    };
    let mut invocation = step.display_invocation().unwrap_or_default().to_string();
    if let Some(secs) = wait {
        let waiting = format!("{ROOT_COMMAND} --wait-on-rate-limit --rate-limit-max-wait={secs}");
        invocation = invocation.replacen(ROOT_COMMAND, &waiting, 1);
    }
    let runnable = reset_at.is_some() && step.command.is_some();
    NextStep {
        action: NextAction::WaitAndRetry,
        command: runnable.then(|| invocation.clone()),
        template: (!runnable).then_some(invocation),
        docs,
    }
}

/// A sign-in's `failure` to change the owner record, naming what it `saved`.
/// A refusal of a stored credential is passed on, since `step` would repeat
/// the lookup under it; a client built from a token names no app, and `step`
/// does not go out under its token.
fn unrecorded(
    failure: Failure,
    step: NextStep,
    app: &str,
    saved: &str,
    clearing: bool,
    max_wait: Option<Duration>,
) -> Failure {
    let (error, refused) = match failure {
        Failure::Error(error) => (error, None),
        Failure::Rejected { error, credential } => {
            (error, credential.app.is_some().then_some(credential))
        }
        other => return other,
    };
    // A step that repeats a value X finds no account for fails the same way.
    let step = if matches!(error, Error::AccountNotFound { .. }) {
        NextStep {
            docs: Some(OWNER_DOCS.to_string()),
            ..NextStep::fix_input_template(update_command(app, "<handle-or-user-id>"))
        }
    } else {
        once_it_passes(step, &error, max_wait)
    };
    let unchanged = if clearing {
        "the recorded owner is not cleared"
    } else {
        "the owner is not recorded"
    };
    Failure::OwnerUnrecorded {
        error,
        step: Box::new(step),
        refused,
        sentence: format!("The {saved} is saved; {unchanged}."),
    }
}

/// A client that sends under the token a sign-in returned and nothing else,
/// for a login saved where no command can select it.
fn signed_in_client(cfg: &Config, out: &OutputConfig, access_token: &str) -> Result<Client> {
    let mut builder = Client::builder()
        .oauth2(OAuth2Credential {
            client_id: String::new(),
            client_secret: String::new(),
            access_token: access_token.to_string(),
            refresh_token: None,
            expires_at: None,
        })
        .base_url(cfg.api_base_url.clone())
        .token_url(cfg.token_url.clone())
        .timeout(Duration::from_secs(cfg.http_timeout_secs))
        .user_agent(USER_AGENT)
        .request_log(out.cost.log());
    if let Some(max_wait) = cfg.rate_limit_max_wait {
        builder = builder.wait_on_rate_limit(max_wait);
    }
    builder.build()
}

/// Records the owner `named` gives for the login `access_token` belongs to,
/// where `me` is that login and no other.
pub(super) async fn record_for_login(
    client: &Client,
    cfg: &Config,
    out: &OutputConfig,
    access_token: &str,
    named: &Named,
) -> CommandResult<(OwnerChange, String)> {
    let login = saved_login(&client.auth().await?.token_store, access_token)
        .ok_or_else(|| Error::auth("the sign-in's login is not in the token store"))?;
    let me_resolves = match (&named.arg, &login.user_id, &login.name) {
        (OwnerArg::Me, None, Some(name)) => {
            me_asks_under(client, &login.app, WireScheme::OAuth2, Some(name)).await
        }
        _ => false,
    };
    let step = record_step(
        &login.app,
        &named.given,
        &named.arg,
        login.user_id.as_deref(),
        me_resolves,
    );
    let clearing = named.arg == OwnerArg::Clear;
    let changed: CommandResult<OwnerChange> = async {
        if clearing {
            return Ok(clear(&mut *client.auth().await?, &login.app)?);
        }
        let user_id = match &named.arg {
            OwnerArg::Me => match (&login.user_id, &login.name) {
                (Some(id), _) => id.clone(),
                (None, Some(name)) => {
                    let lookup = client.get_me().username(name.clone());
                    id_behind(lookup).await?
                }
                // The unnamed slot holds the login because the sign-in's own
                // lookup failed, so the token is all that can ask again.
                (None, None) => {
                    id_behind(signed_in_client(cfg, out, access_token)?.get_me()).await?
                }
            },
            other => account_id(client, other).await?,
        };
        let owner = record(&mut *client.auth().await?, &login.app, &user_id)?;
        Ok(OwnerChange::Recorded(owner))
    }
    .await;
    match changed {
        Ok(change) => Ok((change, login.app)),
        Err(failure) => Err(unrecorded(
            failure,
            step,
            &login.app,
            "login",
            clearing,
            cfg.rate_limit_max_wait,
        )),
    }
}

/// Records the owner `named` gives for the `OAuth1` pair just saved in `app`,
/// where `me` is that pair's account.
pub(super) async fn record_for_pair(
    client: &Client,
    cfg: &Config,
    app: &str,
    named: &Named,
) -> CommandResult<OwnerChange> {
    let pair_id = client
        .auth()
        .await?
        .token_store
        .get_oauth1_tokens_for_app(app)
        .and_then(|token| token.oauth1.as_ref())
        .and_then(|pair| pair.user_id.clone());
    let me_resolves = named.arg == OwnerArg::Me
        && pair_id.is_none()
        && me_asks_under(client, app, WireScheme::OAuth1, None).await;
    let step = record_step(
        app,
        &named.given,
        &named.arg,
        pair_id.as_deref(),
        me_resolves,
    );
    let clearing = named.arg == OwnerArg::Clear;
    let changed: CommandResult<OwnerChange> = async {
        if clearing {
            return Ok(clear(&mut *client.auth().await?, app)?);
        }
        let user_id = match &named.arg {
            OwnerArg::Me => match &pair_id {
                Some(id) => id.clone(),
                None => {
                    let common = CommonFlags {
                        auth_type: Some("oauth1".to_string()),
                        username: None,
                        trace: false,
                    };
                    id_behind(with_flags(client.get_me(), &common, None)).await?
                }
            },
            other => account_id(client, other).await?,
        };
        let owner = record(&mut *client.auth().await?, app, &user_id)?;
        Ok(OwnerChange::Recorded(owner))
    }
    .await;
    changed.map_err(|failure| {
        let max_wait = cfg.rate_limit_max_wait;
        unrecorded(failure, step, app, "OAuth1 pair", clearing, max_wait)
    })
}

/// The id a numeric or handle `arg` names, under the run's own credential
/// choice.
pub(super) async fn account_id(client: &Client, arg: &OwnerArg) -> CommandResult<String> {
    match arg {
        OwnerArg::Id(id) => Ok(id.clone()),
        OwnerArg::Handle(handle) => resolve_account_id(client, handle, &plain_flags()).await,
        OwnerArg::Me | OwnerArg::Clear => {
            Err(Error::Internal("`me` is resolved by its own command".to_string()).into())
        }
    }
}

/// What the sign-in question is about, read from the token store.
pub(super) struct Question {
    pub(super) app: String,
    /// The developer app keys an answer binds to.
    pub(super) keys: AppKeys,
    pub(super) user_id: String,
    /// The account that signed in, under the names the store holds for it.
    pub(super) account: StoredAccountEntry,
    /// What `xr auth apps update --owner` takes to name this account: `me`
    /// when that resolves to it, its id otherwise.
    pub(super) named_as: String,
    /// The cached card's Owned Reads and normal prices, when it holds them.
    pub(super) prices: Option<(String, String)>,
}

/// Asks whether the account that signed in owns the app, when the run can
/// prompt, the answer can be kept, and nothing has answered it yet. A yes
/// records the account as owner; a no is remembered for that account.
pub(super) fn ask(
    owners: &mut AppOwners,
    question: Question,
    can_prompt: bool,
    out: &OutputConfig,
    input: &mut dyn BufRead,
    stderr: &mut dyn Write,
) -> Option<StoredAccountEntry> {
    let Question {
        app,
        keys,
        user_id,
        account,
        named_as,
        prices,
    } = question;
    let answered = owners.owner(&app, &keys).is_some() || owners.declined(&app, &keys, &user_id);
    if !can_prompt || answered || owners.refuse_unless_writable().is_err() {
        return None;
    }
    let who = called(&account);
    let shown = printable(&app);
    let command = printable(&format!(
        "xr auth apps update {} --owner {named_as}",
        quote_app_name(&app)
    ));
    let price = match prices {
        Some((owned, normal)) => format!("at {owned} per resource, not {normal},"),
        None => "at its Owned Reads price, a fraction of the normal price,".to_string(),
    };
    let _ = write!(
        stderr,
        "Does {who} own the X developer app \"{shown}\"?\n  \
         - X bills reads of your own posts, likes, followers, and lists {price} only when the \
         signed-in account owns the app.\n  \
         - No X API says who owns an app, so xr prices those reads at the normal rate until you \
         say.\n  \
         - Change it any time: {command}\n\
         Own this app? [y/N] "
    );
    let _ = stderr.flush();
    let mut line = String::new();
    match input.read_line(&mut line) {
        Ok(0) | Err(_) => {
            let _ = writeln!(stderr);
            return None;
        }
        Ok(_) => {}
    }
    if matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        return match owners.set_owner(&app, &keys, &user_id) {
            Ok(()) => {
                out.info(stderr, &recorded_line(&account, &app));
                Some(account)
            }
            Err(error) => {
                out.warning(stderr, &format!("the owner is not recorded: {error}"));
                None
            }
        };
    }
    match owners.decline(&app, &keys, &user_id) {
        Ok(()) => out.info(
            stderr,
            &format!("xr will not ask {who} about \"{shown}\" again. To change it: {command}"),
        ),
        Err(error) => out.warning(stderr, &format!("the answer is not kept: {error}")),
    }
    None
}

/// The flags of a lookup this module sends under the run's own credential
/// choice.
fn plain_flags() -> CommonFlags {
    CommonFlags {
        auth_type: None,
        username: None,
        trace: false,
    }
}

/// Puts in a dry run's `ctx` what `named` would do: `owner_cleared` under
/// `""`, else the `owner` it would record, returning the lookup the real run
/// would send to learn the id. `me_id` is the id `me` already stands for, and
/// `me_lookup` the request that learns it when none is stored and the
/// command's own requests do not answer it. `under_stored_credential` says the
/// lookup goes out under a credential already in the store, so one that is
/// missing refuses the run as it refuses the real one.
pub(super) async fn planned(
    ctx: &mut Value,
    client: &Client,
    named: &Named,
    me_id: Option<String>,
    me_lookup: Option<Call<api::ApiResponse<api::User>>>,
    under_stored_credential: bool,
) -> Result<Option<RequestUnits>> {
    if named.arg == OwnerArg::Clear {
        ctx["owner_cleared"] = json!(true);
        return Ok(None);
    }
    let id = match &named.arg {
        OwnerArg::Id(id) => Some(id.clone()),
        OwnerArg::Me => me_id,
        OwnerArg::Handle(_) | OwnerArg::Clear => None,
    };
    if let Some(id) = id {
        ctx["owner"] = json!(account_entry(&client.auth().await?.token_store, &id));
        return Ok(None);
    }
    let quote = match &named.arg {
        OwnerArg::Handle(handle) => match account_lookup_call(client, handle, &plain_flags()) {
            Some(call) => {
                if under_stored_credential {
                    call.auth_preflight().await?;
                }
                call.quote().await.ok()
            }
            None => None,
        },
        _ => match me_lookup {
            Some(call) => {
                if under_stored_credential {
                    call.auth_preflight().await?;
                }
                call.quote().await.ok()
            }
            None => None,
        },
    };
    ctx["owner"] = json!({"given": named.given});
    Ok(quote)
}

/// The refusal of `--owner` beside a typed `--step 1`, whose fixed sentence
/// cannot carry the flag into step 2. The step runs `invocation` under
/// `--no-browser` instead, whose step 2 command does.
pub(super) fn belongs_on_step_two(invocation: &[String], out: &OutputConfig) -> ErrorBody {
    let next_step = out.carry(NextStep::fix_input_with(under_no_browser(invocation)));
    let message = format!(
        "--owner rides into step 2 under --no-browser, not under a typed --step 1. Run: {}",
        next_step.display_invocation().unwrap_or_default()
    );
    ErrorBody {
        reason: Reason::InvalidArgs,
        exit_code: EXIT_USAGE_ERROR,
        message: Some(message),
        next_step: Some(next_step),
        ..ErrorBody::default()
    }
}

/// `invocation` with `--no-browser` in place of its `--step`.
fn under_no_browser(invocation: &[String]) -> String {
    let browserless = invocation
        .iter()
        .any(|arg| arg == "--no-browser" || arg.starts_with("--no-browser="));
    let mut words = vec!["xr".to_string()];
    let mut args = invocation.iter().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--step" || arg.starts_with("--step=") {
            if arg == "--step" {
                args.next();
            }
            if !browserless {
                words.push("--no-browser".to_string());
            }
        } else {
            words.push(shell_word(arg));
        }
    }
    words.join(" ")
}

#[cfg(test)]
mod tests;
