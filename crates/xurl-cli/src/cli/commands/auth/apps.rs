//! App registry commands under `auth apps`: add, update, remove, list, and the
//! per-app redirect-URI pair.

use std::io::Write;

use serde_json::json;

use super::super::{make_client, resolve_my_user_id};
use super::owner::{self, OwnerArg};
use super::secret::{self, SecretArg, SecretError};
use super::signin::{named_owner, refused_input};
use super::{
    AuthCtx, RedirectUriGetResponse, RedirectUriSetResponse, StoredAccountEntry,
    build_app_status_entries, env_bearer_app, gate_destructive, print_no_apps_registered,
    rehearsed, rehearsed_asking,
};
use crate::cli::CommonFlags;
use crate::cli::failure::{CommandResult, Failure};
use crate::cli::hints::NextStep;
use crate::cli::output::OutputConfig;
use crate::cli::{AppCommands, RedirectUriCommands};
use xdk::auth::Auth;
use xdk::config::{self, Config};
use xdk::error::Error;
use xdk::store::TokenStore;

pub(super) fn run_app_command(cmd: AppCommands, ctx: AuthCtx<'_>) -> CommandResult<()> {
    match cmd {
        AppCommands::Add {
            name,
            client_id,
            client_secret,
            client_secret_file,
            redirect_uri,
        } => {
            let secret = resolve_client_secret(client_secret, client_secret_file)
                .map_err(|e| e.report("xr auth apps add", ctx.out, ctx.stderr))?
                .unwrap_or_default();
            add(ctx, &name, &client_id, &secret, redirect_uri.as_deref())
        }
        AppCommands::Update { .. } => {
            unreachable!("`apps update` is dispatched before the store commands")
        }
        AppCommands::Remove { name, force } => remove(ctx, &name, force),
        AppCommands::RedirectUri { command } => {
            run_redirect_uri_command(command, ctx.auth, ctx.flags.dry_run, ctx.out, ctx.stdout)
        }
        AppCommands::List => list(ctx),
    }
}

fn add(
    ctx: AuthCtx<'_>,
    name: &str,
    client_id: &str,
    client_secret: &str,
    redirect_uri: Option<&str>,
) -> CommandResult<()> {
    let AuthCtx {
        auth,
        flags,
        out,
        stdout,
        ..
    } = ctx;
    let ctx = json!({
        "command": "app-add",
        "name": name,
        "has_redirect_uri": redirect_uri.is_some(),
    });
    refuse_redirect_uri(redirect_uri, flags.dry_run, &ctx)?;
    let register = |store: &mut TokenStore| {
        store.add_app(name, client_id, client_secret)?;
        match redirect_uri {
            Some(uri) => store.set_app_redirect_uri(name, uri),
            None => Ok(()),
        }
    };
    if flags.dry_run {
        return rehearsed(&auth.token_store, register, ctx, out, stdout);
    }
    register(&mut auth.token_store)?;
    let is_default = auth.token_store.get_default_app() == name;
    let structured = out.format.is_structured();
    let next = out.carry(NextStep::sign_in(
        (!is_default || structured).then_some(name),
        structured,
    ));
    if structured {
        let payload = json!({
            "message": format!("App {name:?} registered."),
            "default": is_default,
            "next_step": next,
        });
        out.print_success(stdout, &payload);
    } else {
        let suffix = if is_default { " (default)" } else { "" };
        let next_cmd = next.display_invocation().unwrap_or("xr auth oauth2");
        out.print_message(
            stdout,
            &format!("\x1b[32mApp {name:?} registered{suffix}.\x1b[0m Next: {next_cmd}"),
        );
    }
    Ok(())
}

/// Refuses a redirect URI the store would refuse, as an argument `xr`
/// refused, ahead of the first write of a command that registers or changes
/// an app. An empty URI clears the stored one and takes no check.
fn refuse_redirect_uri(
    uri: Option<&str>,
    dry_run: bool,
    ctx: &serde_json::Value,
) -> CommandResult<()> {
    let Some(uri) = uri.filter(|uri| !uri.is_empty()) else {
        return Ok(());
    };
    config::Config::validate_redirect_uri(uri)
        .map(drop)
        .map_err(|error| {
            if dry_run {
                Failure::DryRunInvalid {
                    ctx: ctx.clone(),
                    error,
                }
            } else {
                Failure::refused(error)
            }
        })
}

/// Arguments of `xr auth apps update`: the app, the credentials and redirect
/// URI to change, and the account to record as its owner.
pub(super) struct UpdateArgs {
    pub(super) name: String,
    pub(super) client_id: Option<String>,
    pub(super) client_secret: Option<String>,
    pub(super) client_secret_file: Option<String>,
    pub(super) redirect_uri: Option<String>,
    pub(super) owner: Option<String>,
}

/// What a finished `apps update` did to the app's recorded owner.
enum OwnerChange {
    Recorded(StoredAccountEntry),
    Cleared,
}

pub(super) async fn update(
    args: UpdateArgs,
    mut auth: Auth,
    cfg: &Config,
    dry_run: bool,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> CommandResult<()> {
    let UpdateArgs {
        name,
        client_id,
        client_secret,
        client_secret_file,
        redirect_uri,
        owner: given,
    } = args;
    let client_secret = resolve_client_secret(client_secret, client_secret_file)
        .map_err(|e| e.report("xr auth apps update", out, stderr))?;
    if client_id.is_none() && client_secret.is_none() && redirect_uri.is_none() && given.is_none() {
        return Err(Error::validation("no-app-changes").into());
    }
    let mut ctx = json!({
        "command": "app-update",
        "name": name,
        "has_client_id": client_id.is_some(),
        "has_client_secret": client_secret.is_some(),
        "has_redirect_uri": redirect_uri.is_some(),
    });
    refuse_redirect_uri(redirect_uri.as_deref(), dry_run, &ctx)?;
    let named = match named_owner(given, true) {
        Ok(named) => named,
        Err(error) => return Err(refused_input(dry_run, ctx, error)),
    };
    let change = |store: &mut TokenStore| {
        if client_id.is_some() || client_secret.is_some() {
            store.update_app(
                &name,
                client_id.as_deref().unwrap_or_default(),
                client_secret.as_deref().unwrap_or_default(),
            )?;
        }
        match redirect_uri.as_deref() {
            Some(uri) => store.set_app_redirect_uri(&name, uri),
            None => Ok(()),
        }
    };
    // Everything the run would be refused for is found before the first
    // lookup and the first store change.
    let checked = auth
        .token_store
        .rehearse(change)
        .and_then(|()| match &named {
            Some(_) => refuse_unless_recordable(&auth, &name, client_id.as_deref()),
            None => Ok(()),
        });
    if let Err(error) = checked {
        return Err(if dry_run {
            Failure::DryRunRefusal { ctx, error }
        } else {
            error.into()
        });
    }
    let updated = format!("App {name:?} updated.");
    let Some(named) = named else {
        if dry_run {
            out.print_dry_run(stdout, true, 0, &ctx);
        } else {
            change(&mut auth.token_store)?;
            out.print_ok_message(stdout, &format!("\x1b[32m{updated}\x1b[0m"));
        }
        return Ok(());
    };
    let owner_change = if matches!(named.arg, OwnerArg::Clear) {
        if dry_run {
            ctx["owner_cleared"] = json!(true);
            out.print_dry_run(stdout, true, 0, &ctx);
            return Ok(());
        }
        change(&mut auth.token_store)?;
        auth.update_app_owners(|owners| owners.clear_owner(&name))?;
        OwnerChange::Cleared
    } else {
        // `me` and a handle resolve under this app, whatever `--app` said.
        auth.with_app_name(&name);
        let client = make_client(cfg, auth)?;
        if dry_run {
            let me = client.get_me();
            let me_id = match me.auth_preflight().await {
                Ok(Some(found)) => found.user_id,
                _ => None,
            };
            let (account, lookup) =
                match owner::planned(&client, &named, me_id, Some(me), true).await {
                    Ok(planned) => planned,
                    Err(error) => return Err(Failure::DryRunRefusal { ctx, error }),
                };
            ctx["owner"] = account;
            let quoted: Vec<_> = lookup.into_iter().collect();
            out.cost.quote(&quoted, out).await;
            out.print_dry_run(stdout, true, 0, &ctx);
            return Ok(());
        }
        let user_id = match &named.arg {
            OwnerArg::Me => {
                let common = CommonFlags {
                    auth_type: None,
                    username: None,
                    trace: false,
                };
                resolve_my_user_id(&client, &common).await?
            }
            other => owner::account_id(&client, other).await?,
        };
        // The record is written after the change, so a new client id is the
        // one it binds to.
        let mut auth = client.auth().await?;
        change(&mut auth.token_store)?;
        OwnerChange::Recorded(owner::record(&mut auth, &name, &user_id)?)
    };
    let mut document = json!({"message": updated});
    let line = match &owner_change {
        OwnerChange::Recorded(account) => {
            document["owner"] = json!(account);
            owner::recorded_line(account, &name)
        }
        OwnerChange::Cleared => {
            document["owner_cleared"] = json!(true);
            format!("Cleared the recorded owner of \"{name}\".")
        }
    };
    if out.format.is_structured() {
        out.print_success(stdout, &document);
    } else {
        out.print_ok_message(stdout, &format!("\x1b[32m{updated}\x1b[0m"));
        out.info(stderr, &line);
    }
    Ok(())
}

/// What `--owner` needs of the app `name` beyond the change itself: the store
/// holds it, the owners file can be written, and it has a developer app key
/// for the record to bind to, which a new client id given beside it is.
fn refuse_unless_recordable(
    auth: &Auth,
    name: &str,
    client_id: Option<&str>,
) -> xdk::error::Result<()> {
    auth.token_store.refuse_unless_writable()?;
    auth.token_store.refuse_if_app_missing(name)?;
    auth.app_owners().refuse_unless_writable()?;
    if client_id.is_none_or(str::is_empty) {
        owner::keys_of(&auth.token_store, name)?;
    }
    Ok(())
}

fn remove(ctx: AuthCtx<'_>, name: &str, force: bool) -> CommandResult<()> {
    let AuthCtx {
        auth,
        flags,
        out,
        stdout,
        ..
    } = ctx;
    let ctx = json!({"command": "app-remove", "name": name});
    if flags.dry_run {
        return rehearsed_asking(
            &auth.token_store,
            |store| store.remove_app(name),
            ctx,
            Some(force),
            out,
            stdout,
        );
    }
    let prompt = format!("Remove app {name:?}?");
    auth.token_store.rehearse(|store| store.remove_app(name))?;
    gate_destructive(force, flags.no_interactive, flags.quiet, &prompt, &ctx)?;
    auth.token_store.remove_app(name)?;
    out.print_ok_message(stdout, &format!("\x1b[32mApp {name:?} removed.\x1b[0m"));
    Ok(())
}

fn list(ctx: AuthCtx<'_>) -> CommandResult<()> {
    let AuthCtx {
        auth, out, stdout, ..
    } = ctx;
    // Read through the runner-constructed store so tempdir-based
    // CLI tests observe the same `~/.xurl` the runner saw.
    let ts = &auth.token_store;
    let apps = ts.list_apps();
    let default_app = ts.get_default_app();

    if apps.is_empty() {
        return print_no_apps_registered(auth, out, stdout);
    }

    let entries = build_app_status_entries(
        ts,
        auth.app_owners(),
        &apps,
        default_app,
        auth.redirect_uri_override(),
        env_bearer_app(auth).as_deref(),
    );

    if out.format.is_structured() {
        let value =
            serde_json::json!({ "apps": serde_json::to_value(&entries).map_err(Error::from)? });
        out.print_success(stdout, &value);
        return Ok(());
    }
    for (name, entry) in apps.iter().zip(entries.iter()) {
        let Some(app) = ts.get_app(name) else {
            continue;
        };
        let marker = if name == default_app {
            "\u{25b8} "
        } else {
            "  "
        };
        let client_hint = if app.client_id.is_empty() {
            String::new()
        } else {
            format!(" (client_id: {}...)", entry.client_id_hint)
        };
        out.print_message(
            stdout,
            &format!(
                "{marker}{name}{client_hint} [redirect_uri: {} ({})]",
                entry.redirect_uri,
                entry.redirect_uri_source.as_text_label()
            ),
        );
    }
    Ok(())
}

/// The client secret from its plain flag or its file twin.
fn resolve_client_secret(
    value: Option<String>,
    file: Option<String>,
) -> std::result::Result<Option<String>, SecretError> {
    let [client_secret] = secret::resolve_from_process([SecretArg {
        file_flag: "--client-secret-file",
        value,
        file,
    }])?;
    Ok(client_secret)
}

fn run_redirect_uri_command(
    cmd: RedirectUriCommands,
    auth: &mut Auth,
    dry_run: bool,
    out: &OutputConfig,
    stdout: &mut dyn Write,
) -> CommandResult<()> {
    match cmd {
        RedirectUriCommands::Get { name } => {
            let target = match name.as_deref() {
                Some(n) => n.to_string(),
                None => {
                    let default = auth.token_store.get_default_app();
                    if default.is_empty() {
                        return Err(Error::validation("no-default-app").into());
                    }
                    default.to_string()
                }
            };

            let env = auth.redirect_uri_override().map(str::to_string);
            let stored = auth
                .token_store
                .get_app_redirect_uri(&target)
                .map(str::to_string);
            let resolved = config::resolve_redirect_uri_from(env.clone(), stored.as_deref());

            if out.format.is_structured() {
                let response = RedirectUriGetResponse {
                    app: target.clone(),
                    effective_redirect_uri: resolved.uri.clone(),
                    effective_source: resolved.source,
                    stored_redirect_uri: stored.clone(),
                };
                let value = serde_json::to_value(&response).map_err(Error::from)?;
                out.print_success(stdout, &value);
            } else {
                out.print_message(stdout, &format!("app: {target}"));
                out.print_message(stdout, &format!("effective_redirect_uri: {}", resolved.uri));
                out.print_message(
                    stdout,
                    &format!("effective_source: {}", resolved.source.as_text_label()),
                );
                let stored_display = stored.as_deref().unwrap_or("(none)");
                out.print_message(stdout, &format!("stored_redirect_uri: {stored_display}"));
            }
        }
        RedirectUriCommands::Set { name, uri } => {
            let ctx = json!({
                "command": "redirect-uri-set",
                "app": name,
                "redirect_uri": uri,
            });
            refuse_redirect_uri(Some(&uri), dry_run, &ctx)?;
            if dry_run {
                return rehearsed(
                    &auth.token_store,
                    |store| store.set_app_redirect_uri(&name, &uri),
                    ctx,
                    out,
                    stdout,
                );
            }
            auth.token_store.set_app_redirect_uri(&name, &uri)?;
            if out.format.is_structured() {
                let response = RedirectUriSetResponse {
                    status: "ok",
                    app: name.clone(),
                    redirect_uri: uri.clone(),
                };
                let value = serde_json::to_value(&response).map_err(Error::from)?;
                out.print_response(stdout, &value);
            } else {
                out.print_ok_message(stdout, &format!("Set redirect URI for {name:?}"));
            }
        }
    }
    Ok(())
}
