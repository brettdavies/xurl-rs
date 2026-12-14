/// Auth subcommand handlers — OAuth2, OAuth1, Bearer, app management.
use std::io::Write;

use serde::Serialize;

use super::{GlobalFlags, Run, destructive_dry_run_context, gate_destructive};
use crate::cli::failure::{CommandResult, Failure};
use crate::cli::hints::REGISTER_APP_TEMPLATE;
use crate::cli::output::{OutputConfig, printable};
use crate::cli::{AppCommands, AuthCommands};
use xdk::auth::Auth;
use xdk::config::{self, ResolveSource};
use xdk::error::Error;
use xdk::store::{AppKeys, AppOwners, TokenStore};

mod apps;
mod owner;
mod secret;
mod session;
mod signin;
mod types;

use secret::SecretArg;
use types::BearerSource;
pub(crate) use types::{RedirectUriGetResponse, RedirectUriSetResponse};

/// Bundle of global flags relevant to auth subcommands.
///
/// Mirrors the parent module's `GlobalFlags`, scoped to the subset auth needs.
#[derive(Debug, Clone, Copy)]
pub(super) struct AuthGlobalFlags {
    pub(super) no_interactive: bool,
    pub(super) dry_run: bool,
    pub(super) quiet: bool,
    pub(super) app_explicit: bool,
}

impl From<&GlobalFlags> for AuthGlobalFlags {
    fn from(flags: &GlobalFlags) -> Self {
        Self {
            no_interactive: flags.no_interactive,
            dry_run: flags.dry_run,
            quiet: flags.quiet,
            app_explicit: flags.app_explicit,
        }
    }
}

/// Per-app status/list entry rendered under `--output json`. It carries no
/// client secret or token.
// Built field-by-field from named accessors on `App` and `TokenStore`, never
// from a `From<&App>` conversion or `App`'s own `Serialize`, which writes the
// store file: `App` holds `client_secret`, OAuth2/OAuth1 tokens, and the
// bearer string, so forwarding it whole would leak credentials. A
// secret-exclusion test asserts no credential field name or value appears in
// the rendered JSON.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub(crate) struct AppStatusEntry {
    /// App name as stored in `~/.xurl`.
    name: String,
    /// First 8 characters of `client_id` (never the full value, never `client_secret`).
    client_id_hint: String,
    /// The `OAuth2` redirect URI in effect for the app.
    redirect_uri: String,
    /// Precedence layer that produced `redirect_uri`.
    redirect_uri_source: ResolveSource,
    /// Stored per-app redirect URI; only present when the env var overrides it.
    #[serde(skip_serializing_if = "Option::is_none")]
    redirect_uri_stored: Option<String>,
    /// `OAuth2` usernames present in the app (no tokens, just names).
    oauth2_users: Vec<String>,
    /// The account each name in `oauth2_users` belongs to, as far as the
    /// store holds it, in the same order.
    oauth2_accounts: Vec<StoredAccountEntry>,
    /// Whether the app has `OAuth1` credentials present (presence only).
    oauth1: bool,
    /// The account the `OAuth1` access pair belongs to, when the store
    /// holds its id.
    #[serde(skip_serializing_if = "Option::is_none")]
    oauth1_account: Option<StoredAccountEntry>,
    /// Whether a bearer credential is available for the app: stored on it,
    /// or supplied by `XURL_BEARER_TOKEN` for the active app (presence only).
    bearer: bool,
    /// Where the bearer comes from; omitted when `bearer` is `false`.
    #[serde(skip_serializing_if = "Option::is_none")]
    bearer_source: Option<BearerSource>,
    /// Whether this app is the default.
    default: bool,
    /// Whether the app holds an `OAuth2` login stored without a username,
    /// because `/2/users/me` failed.
    ///
    /// Omitted from JSON output when `false`.
    #[serde(skip_serializing_if = "is_false")]
    oauth2_unnamed: bool,
    /// The account recorded as owning the app's developer app, whose own-data
    /// reads take the Owned Reads price.
    #[serde(skip_serializing_if = "Option::is_none")]
    owner: Option<StoredAccountEntry>,
}

/// The account a stored user credential belongs to, as `/2/users/me` last
/// answered under it. No token or secret is part of it.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub(crate) struct StoredAccountEntry {
    /// The name the `OAuth2` login is stored under; absent for `OAuth1`.
    #[serde(skip_serializing_if = "Option::is_none")]
    login: Option<String>,
    /// The account's id; absent until X has answered under the login.
    #[serde(skip_serializing_if = "Option::is_none")]
    user_id: Option<String>,
    /// The account's username when the id was stored.
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<String>,
    /// The account's display name when the id was stored.
    #[serde(skip_serializing_if = "Option::is_none")]
    display_name: Option<String>,
}

impl StoredAccountEntry {
    /// The account as `xr auth status` names an app's owner: `@name (id)`,
    /// or the id alone when the store holds no username for it.
    pub(super) fn text_as_owner(&self) -> String {
        let id = self.user_id.as_deref().unwrap_or_default();
        match &self.username {
            Some(username) => printable(&format!("@{username} ({id})")),
            None => printable(&format!("account {id}")),
        }
    }

    /// The text that follows a login in `xr auth status`: `(id ..., name)`
    /// when the store holds the id, else nothing.
    pub(super) fn text_suffix(&self) -> String {
        let Some(id) = &self.user_id else {
            return String::new();
        };
        match &self.display_name {
            Some(name) => format!(" (id {id}, {name})"),
            None => format!(" (id {id})"),
        }
    }
}

/// Helper for `#[serde(skip_serializing_if)]` on `bool` fields that default false.
fn is_false(b: &bool) -> bool {
    !*b
}

/// State every auth verb handler shares: the credential store behind [`Auth`],
/// the global flags, the output configuration, and the two output streams.
struct AuthCtx<'a> {
    auth: &'a mut Auth,
    flags: AuthGlobalFlags,
    out: &'a OutputConfig,
    stdout: &'a mut dyn Write,
    stderr: &'a mut dyn Write,
}

pub(super) async fn run(cmd: AuthCommands, run: Run<'_>) -> CommandResult<()> {
    let Run {
        cfg,
        mut auth,
        flags,
        out,
        stdout,
        stderr,
        invocation,
        no_browser_typed,
        ..
    } = run;
    let flags = AuthGlobalFlags::from(&flags);
    // The commands that can talk to X take the `Auth` by value, since a
    // client built from it owns the HTTP connection and the credential lock.
    let cmd = match cmd {
        AuthCommands::Oauth2 {
            no_browser,
            step,
            auth_url,
            scopes,
            username,
            owner,
        } => {
            return signin::oauth2(
                signin::Oauth2Args {
                    no_browser,
                    no_browser_typed,
                    step,
                    auth_url,
                    scopes,
                    username,
                    owner,
                    invocation,
                },
                auth,
                cfg,
                flags,
                out,
                stdout,
                stderr,
            )
            .await;
        }
        AuthCommands::Oauth1 {
            consumer_key,
            consumer_secret,
            consumer_secret_file,
            access_token,
            access_token_file,
            token_secret,
            token_secret_file,
            owner,
        } => {
            let args = signin::Oauth1Args {
                consumer_key,
                consumer_secret: SecretArg {
                    file_flag: "--consumer-secret-file",
                    value: consumer_secret,
                    file: consumer_secret_file,
                },
                access_token: SecretArg {
                    file_flag: "--access-token-file",
                    value: access_token,
                    file: access_token_file,
                },
                token_secret: SecretArg {
                    file_flag: "--token-secret-file",
                    value: token_secret,
                    file: token_secret_file,
                },
                owner,
            };
            return signin::oauth1(args, auth, cfg, flags, out, stdout, stderr).await;
        }
        AuthCommands::Apps {
            command:
                AppCommands::Update {
                    name,
                    client_id,
                    client_secret,
                    client_secret_file,
                    redirect_uri,
                    owner,
                },
        } => {
            let args = apps::UpdateArgs {
                name,
                client_id,
                client_secret,
                client_secret_file,
                redirect_uri,
                owner,
            };
            return apps::update(args, auth, cfg, flags.dry_run, out, stdout, stderr).await;
        }
        other => other,
    };
    let ctx = AuthCtx {
        auth: &mut auth,
        flags,
        out,
        stdout,
        stderr,
    };
    store_command(cmd, ctx)
}

/// The auth commands that only read or write the credential store.
fn store_command(cmd: AuthCommands, ctx: AuthCtx<'_>) -> CommandResult<()> {
    match cmd {
        AuthCommands::Oauth2 { .. } | AuthCommands::Oauth1 { .. } => {
            unreachable!("sign-ins are dispatched before the store commands")
        }
        AuthCommands::App {
            bearer_token,
            bearer_token_file,
        } => signin::bearer(
            SecretArg {
                file_flag: "--bearer-token-file",
                value: bearer_token,
                file: bearer_token_file,
            },
            ctx,
        ),
        AuthCommands::Status => session::status(ctx.auth, ctx.out, ctx.stdout),
        AuthCommands::Clear {
            all,
            oauth1,
            oauth2_username,
            bearer,
            force,
        } => session::clear(
            session::ClearArgs {
                all,
                oauth1,
                oauth2_username,
                bearer,
                force,
            },
            ctx,
        ),
        AuthCommands::Apps { command } => apps::run_app_command(command, ctx),
        AuthCommands::Default { app_name, username } => {
            session::set_default(session::SetDefaultArgs { app_name, username }, ctx)
        }
    }
}

/// Answers the dry run of an `auth` command that writes the store: the
/// refusal its real run would meet, from a rehearsal of `write` on the store,
/// or `would_succeed: true` with `ctx`.
fn rehearsed<R>(
    store: &TokenStore,
    write: impl FnOnce(&mut TokenStore) -> xdk::error::Result<R>,
    ctx: serde_json::Value,
    out: &OutputConfig,
    stdout: &mut dyn Write,
) -> CommandResult<()> {
    rehearsed_asking(store, write, ctx, None, out, stdout)
}

/// [`rehearsed`] for a command that asks before it destroys: `ask` is
/// `Some(force)` for one that does. The answer says the real run would ask
/// only when the rehearsal passes, since the real run refuses before it asks.
fn rehearsed_asking<R>(
    store: &TokenStore,
    write: impl FnOnce(&mut TokenStore) -> xdk::error::Result<R>,
    ctx: serde_json::Value,
    ask: Option<bool>,
    out: &OutputConfig,
    stdout: &mut dyn Write,
) -> CommandResult<()> {
    if let Err(error) = store.rehearse(write) {
        return Err(Failure::DryRunRefusal { ctx, error });
    }
    let ctx = match ask {
        Some(force) => destructive_dry_run_context(ctx, force),
        None => ctx,
    };
    out.print_dry_run(stdout, true, 0, &ctx);
    Ok(())
}

/// Truncates a string to a maximum length.
fn truncate(s: &str, max_len: usize) -> &str {
    if s.len() <= max_len {
        s
    } else {
        match s.char_indices().nth(max_len) {
            Some((byte_idx, _)) => &s[..byte_idx],
            None => s,
        }
    }
}

/// Renders the zero-app state for `auth status` and `auth apps list`.
///
/// Text names the command that fixes it, and reports the environment bearer
/// when one is set, since that alone can already drive app-only calls.
/// Structured output carries an empty `apps` array inside the same success
/// envelope, so a caller iterates it without a zero-app special case.
fn print_no_apps_registered(
    auth: &Auth,
    out: &OutputConfig,
    stdout: &mut dyn Write,
) -> CommandResult<()> {
    // An empty `apps` map means two different things. Saying "nothing is
    // registered" about a file the loader could not read would send the
    // reader to `apps add`, which then refuses.
    if auth.token_store.load_failed() {
        return Err(Error::token_store(format!(
            "cannot read the token store at {}: it exists but could not be loaded; inspect or move it",
            auth.token_store.file_path.display()
        ))
        .into());
    }
    if out.format.is_structured() {
        out.print_success(stdout, &serde_json::json!({ "apps": [] }));
        return Ok(());
    }
    out.print_message(
        stdout,
        &format!("No apps registered. Run: {REGISTER_APP_TEMPLATE}"),
    );
    if auth.env_bearer_token_present() {
        out.print_message(
            stdout,
            &format!("bearer: \u{2713}{}", BearerSource::Env.as_text_label()),
        );
    }
    Ok(())
}

/// Name of the app `XURL_BEARER_TOKEN` applies to, when it is set.
///
/// The env bearer wins the bearer precedence for whichever app is active:
/// the `--app` selection when given, otherwise the store's default.
fn env_bearer_app(auth: &Auth) -> Option<String> {
    if !auth.env_bearer_token_present() {
        return None;
    }
    Some(
        auth.token_store
            .get_active_app_name(auth.app_name())
            .to_string(),
    )
}

/// Builds the typed JSON intermediate for `auth status` and `auth apps list`.
///
/// Constructs each `AppStatusEntry` field-by-field from named accessors,
/// never through a `From<&App>` or by serializing `App`. The caller
/// supplies the `REDIRECT_URI` value that drives the resolver and, when
/// `XURL_BEARER_TOKEN` is set, the name of the app the env bearer applies to.
fn build_app_status_entries(
    ts: &TokenStore,
    owners: &AppOwners,
    apps: &[String],
    default_app: &str,
    redirect_uri_override: Option<&str>,
    env_bearer_app: Option<&str>,
) -> Vec<AppStatusEntry> {
    let env = redirect_uri_override.map(str::to_string);
    apps.iter()
        .filter_map(|name| {
            let app = ts.get_app(name)?;
            let bearer_source = if env_bearer_app == Some(name.as_str()) {
                Some(BearerSource::Env)
            } else if app.bearer_token.is_some() {
                Some(BearerSource::Store)
            } else {
                None
            };
            let stored = ts.get_app_redirect_uri(name).map(str::to_string);
            let resolved = config::resolve_redirect_uri_from(env.clone(), stored.as_deref());
            let stored_field = if resolved.source.is_env_var() && stored.is_some() {
                stored
            } else {
                None
            };
            Some(AppStatusEntry {
                name: name.clone(),
                client_id_hint: truncate(&app.client_id, 8).to_string(),
                redirect_uri: resolved.uri,
                redirect_uri_source: resolved.source,
                redirect_uri_stored: stored_field,
                oauth2_users: ts.get_oauth2_usernames_for_app(name),
                oauth2_accounts: ts
                    .get_oauth2_usernames_for_app(name)
                    .into_iter()
                    .map(|login| {
                        let token = ts
                            .get_oauth2_token_for_app(name, &login)
                            .and_then(|token| token.oauth2.as_ref());
                        StoredAccountEntry {
                            user_id: token.and_then(|t| t.user_id.clone()),
                            username: token.and_then(|t| t.account_username.clone()),
                            display_name: token.and_then(|t| t.display_name.clone()),
                            login: Some(login),
                        }
                    })
                    .collect(),
                oauth1: app.oauth1_token.is_some(),
                oauth1_account: ts
                    .get_oauth1_tokens_for_app(name)
                    .and_then(|token| token.oauth1.as_ref())
                    .filter(|token| token.user_id.is_some())
                    .map(|token| StoredAccountEntry {
                        login: None,
                        user_id: token.user_id.clone(),
                        username: token.account_username.clone(),
                        display_name: token.display_name.clone(),
                    }),
                bearer: bearer_source.is_some(),
                bearer_source,
                default: name == default_app,
                oauth2_unnamed: app.unnamed_oauth2_token.is_some(),
                owner: owners
                    .owner(name, &AppKeys::of(app))
                    .map(|user_id| owner::account_entry(ts, user_id)),
            })
        })
        .collect()
}
