//! The caller's id and the accounts a request names: lookups, stand-ins, and the writes on them.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use super::{
    Checked, Confirm, Credential, Planned, Run, dry_run_or_validate, make_client, no_checks,
    print_typed, sent, valid_post_id, validate_account, with_flags,
};
use crate::cli::CommonFlags;
use crate::cli::failure::CommandResult;
use crate::cli::output::without_rendered_url;
use xdk::api::{self, Call, Client, shortcuts};
use xdk::error::{Error, Result};

/// The id a dry run puts where the real run would have looked one up.
/// Scheme selection reads a request's method and path template, never the
/// id the path carries.
pub(super) const UNRESOLVED_ID: &str = "0";

/// The request that resolves the caller's id.
///
/// With no `--username` it is `/2/users/me`, the default identity for the
/// active credential. With one it is `/2/users/by/username/<u>`, so the
/// shortcut works when `/me` is unavailable or when the caller wants to act
/// under a known handle without consulting `/me`.
fn my_id_call(client: &Client, common: &CommonFlags) -> Call<api::ApiResponse<api::User>> {
    let call = match common.username.as_deref().filter(|u| !u.is_empty()) {
        None => client.get_me(),
        Some(username) => client.lookup_user(username),
    };
    with_flags(call, common, None)
}

/// The caller's id as the credential of the lookup holds it.
fn stored_id(credential: &Credential) -> Option<String> {
    match credential {
        Ok(Some(found)) => found.user_id.clone(),
        _ => None,
    }
}

/// The lookup of the caller's id as a dry run plans it, and the id the store
/// already holds: with one, the real run sends no lookup, so none is quoted.
pub(super) async fn planned_my_id(
    client: &Client,
    common: &CommonFlags,
) -> (Planned, Option<String>) {
    let call = my_id_call(client, common);
    let credential = call.auth_preflight().await;
    let stored = stored_id(&credential);
    let quote = match stored {
        Some(_) => Vec::new(),
        None => call.quote().await.ok().into_iter().collect(),
    };
    (Planned::new(credential, quote), stored)
}

/// Resolves the authenticated user's ID.
///
/// The store holds it beside the login once `/2/users/me` has answered
/// under that login, and an account's id never changes, so a stored id is
/// used as it is and no request is sent. Without one the lookup is sent, and
/// its answer is stored for the next command.
pub(super) async fn resolve_my_user_id(
    client: &Client,
    common: &CommonFlags,
) -> CommandResult<String> {
    id_behind(my_id_call(client, common)).await
}

/// The id of the one account `call` looks up: the id the store holds beside
/// its credential when it holds one, else the answer's, which is stored for
/// the next command.
pub(super) async fn id_behind(call: Call<api::ApiResponse<api::User>>) -> CommandResult<String> {
    if let Some(id) = stored_id(&call.auth_preflight().await) {
        return Ok(id);
    }
    let id = sent::send_saving_identity(call).await?.data.id;
    if id.is_empty() {
        return Err(Error::auth("user ID was empty -- check your auth tokens").into());
    }
    Ok(id)
}

/// A verb that acts on another user from the caller's account: gate on the
/// account, a handle or a numeric user id, resolve the caller's id and the
/// target's, call one shortcut with both, and print the typed response.
pub(super) async fn act_from_me_on_user<T>(
    run: Run<'_>,
    command: &str,
    target_username: &str,
    common: &CommonFlags,
    shortcut: impl FnOnce(&Client, &str, &str) -> Call<api::ApiResponse<T>>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned + Default,
{
    let Run {
        cfg,
        auth,
        flags,
        out,
        stdout,
        ..
    } = run;
    let ctx = json!({"command": command, "target_username": target_username});
    let dry_run = dry_run_or_validate(flags.dry_run, ctx, || validate_account(target_username))?;
    let client = make_client(cfg, auth)?;
    if let Some(dry_run) = dry_run {
        let act = shortcut(&client, UNRESOLVED_ID, UNRESOLVED_ID);
        let target = [target_username.to_string()];
        let mut planned = vec![planned_my_id(&client, common).await.0];
        planned.extend(planned_for_accounts(&client, &target, common, act).await);
        return dry_run.answer(out, stdout, planned).await;
    }
    let my_id = resolve_my_user_id(&client, common).await?;
    let target_id = resolve_account_id(&client, target_username, common).await?;
    let response = sent::send(with_flags(
        shortcut(&client, &my_id, &target_id),
        common,
        None,
    ))
    .await?;
    print_typed(out, stdout, &response)?;
    Ok(())
}

/// A verb that acts on another user without naming the caller: gate on the
/// account, a handle or a numeric user id, resolve it, call one shortcut,
/// and print the typed response.
pub(super) async fn act_on_user<T>(
    run: Run<'_>,
    command: &str,
    target_username: &str,
    common: &CommonFlags,
    shortcut: impl FnOnce(&Client, &str) -> Call<api::ApiResponse<T>>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned + Default,
{
    let ctx = json!({"command": command});
    act_on_user_with(run, ctx, no_checks, target_username, common, shortcut).await
}

/// [`act_on_user`] for a verb whose other inputs ride along, such as the
/// list a member joins: `ctx` names them in a dry run's answer, and
/// `validator` checks them, after the account, before any request.
pub(super) async fn act_on_user_with<T>(
    run: Run<'_>,
    mut ctx: serde_json::Value,
    validator: impl FnOnce() -> Checked,
    target_username: &str,
    common: &CommonFlags,
    shortcut: impl FnOnce(&Client, &str) -> Call<api::ApiResponse<T>>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned + Default,
{
    ctx["target_username"] = json!(target_username);
    let validate = || {
        validate_account(target_username)?;
        validator()
    };
    send_to_account(run, ctx, validate, target_username, common, shortcut).await
}

/// A verb that acts on a post from the caller's account: gate on the post
/// id, resolve the caller's id, call one shortcut, and print the typed
/// response.
pub(super) async fn act_from_me_on_post<T>(
    run: Run<'_>,
    command: &str,
    post_id: &str,
    common: &CommonFlags,
    shortcut: impl FnOnce(&Client, &str, &str) -> Call<api::ApiResponse<T>>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned + Default,
{
    let ctx = json!({"command": command, "post_id": post_id});
    let validator = || valid_post_id(post_id);
    act_from_me(run, ctx, validator, common, |client, my_id| {
        shortcut(client, my_id, post_id)
    })
    .await
}

/// A verb that acts from the caller's account: check its inputs with
/// `validator`, resolve the caller's id, call one shortcut with it, and
/// print the typed response. `ctx` names the inputs in a dry run's answer.
pub(super) async fn act_from_me<T>(
    run: Run<'_>,
    ctx: serde_json::Value,
    validator: impl FnOnce() -> Checked,
    common: &CommonFlags,
    shortcut: impl FnOnce(&Client, &str) -> Call<api::ApiResponse<T>>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned + Default,
{
    let Run {
        cfg,
        auth,
        flags,
        out,
        stdout,
        ..
    } = run;
    let dry_run = dry_run_or_validate(flags.dry_run, ctx, validator)?;
    let client = make_client(cfg, auth)?;
    if let Some(dry_run) = dry_run {
        let act = shortcut(&client, UNRESOLVED_ID);
        let planned = [
            planned_my_id(&client, common).await.0,
            Planned::of(&with_flags(act, common, None)).await,
        ];
        return dry_run.answer(out, stdout, planned).await;
    }
    let my_id = resolve_my_user_id(&client, common).await?;
    let response = sent::send(with_flags(shortcut(&client, &my_id), common, None)).await?;
    print_typed(out, stdout, &response)?;
    Ok(())
}

/// The request that resolves every handle among `accounts` at once, or
/// `None` when each one is a numeric user id.
fn handles_lookup_call(
    client: &Client,
    accounts: &[String],
    common: &CommonFlags,
) -> Option<Call<api::ApiResponse<Vec<api::User>>>> {
    let handles: Vec<&String> = accounts
        .iter()
        .filter(|account| !shortcuts::is_user_id_form(account))
        .collect();
    (!handles.is_empty())
        .then(|| with_flags(client.lookup_users_by_username(&handles), common, None))
}

/// Resolves accounts named in any mix of numeric ids and handles to user
/// ids, in order, with one lookup for every handle among them.
async fn resolve_account_ids(
    client: &Client,
    accounts: &[String],
    common: &CommonFlags,
) -> CommandResult<Vec<String>> {
    let found = match handles_lookup_call(client, accounts, common) {
        Some(call) => sent::send(call).await?.data,
        None => Vec::new(),
    };
    Ok(shortcuts::user_ids_for_accounts(accounts, &found)?)
}

/// The request that looks `account` up when it is a handle, or `None` when
/// it is a numeric user id.
pub(super) fn account_lookup_call(
    client: &Client,
    account: &str,
    common: &CommonFlags,
) -> Option<Call<api::ApiResponse<Vec<api::User>>>> {
    handles_lookup_call(client, &[account.to_string()], common)
}

/// Resolves one account, a numeric user id or a handle, to a user id.
pub(super) async fn resolve_account_id(
    client: &Client,
    account: &str,
    common: &CommonFlags,
) -> CommandResult<String> {
    let ids = resolve_account_ids(client, &[account.to_string()], common).await?;
    // One account, so the lookup answers with one id.
    Ok(ids.concat())
}

/// The ids a dry run puts in a request that names `accounts`: a numeric id
/// as it is, and [`UNRESOLVED_ID`] where the real run looks a handle up.
pub(super) fn stand_in_ids(accounts: &[String]) -> Vec<String> {
    accounts
        .iter()
        .map(|account| {
            if shortcuts::is_user_id_form(account) {
                account.clone()
            } else {
                UNRESOLVED_ID.to_string()
            }
        })
        .collect()
}

/// The requests `request`, which names `accounts`, takes: the lookup when a
/// handle is among them, then the request.
async fn planned_for_accounts<T>(
    client: &Client,
    accounts: &[String],
    common: &CommonFlags,
    request: Call<T>,
) -> Vec<Planned>
where
    T: Serialize + DeserializeOwned,
{
    let mut planned = Vec::new();
    if let Some(lookup) = handles_lookup_call(client, accounts, common) {
        planned.push(Planned::of(&lookup).await);
    }
    planned.push(Planned::of(&with_flags(request, common, None)).await);
    planned
}

/// Sends the one request `build` makes for `accounts`, numeric ids and
/// handles in any mix, once `validator` passes the inputs: every handle is
/// resolved first, all in one lookup, and an id goes out as it is. Under
/// `--dry-run` nothing is sent, and the answer names the credentials the
/// lookup and the request would go out with.
pub(super) async fn send_to_accounts<T>(
    run: Run<'_>,
    ctx: serde_json::Value,
    validator: impl FnOnce() -> Checked,
    accounts: &[String],
    common: &CommonFlags,
    build: impl FnOnce(&Client, &[String]) -> Call<T>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned,
{
    let Run {
        cfg,
        auth,
        flags,
        out,
        stdout,
        ..
    } = run;
    let dry_run = dry_run_or_validate(flags.dry_run, ctx, validator)?;
    let client = make_client(cfg, auth)?;
    if let Some(dry_run) = dry_run {
        let request = build(&client, &stand_in_ids(accounts));
        let planned = planned_for_accounts(&client, accounts, common, request).await;
        return dry_run.answer(out, stdout, planned).await;
    }
    let ids = resolve_account_ids(&client, accounts, common).await?;
    let response = sent::send(with_flags(build(&client, &ids), common, None)).await?;
    print_typed(out, stdout, &response)?;
    Ok(())
}

/// [`send_to_account`] for a request that destroys something: once the
/// inputs and the credentials of the lookup and the request check out, and
/// before the lookup goes out, it asks as [`send_confirmed`](super::send_confirmed) does.
pub(super) async fn send_confirmed_to_account<T>(
    run: Run<'_>,
    ctx: serde_json::Value,
    confirm: Confirm<'_>,
    validator: impl FnOnce() -> Checked,
    account: &str,
    common: &CommonFlags,
    build: impl Fn(&Client, &str) -> Call<T>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned,
{
    let Run {
        cfg,
        auth,
        flags,
        out,
        stdout,
        ..
    } = run;
    let accounts = [account.to_string()];
    let dry_run = dry_run_or_validate(flags.dry_run, ctx.clone(), validator)?
        .map(|dry_run| dry_run.confirming(Some(confirm)));
    let client = make_client(cfg, auth)?;
    // One account, so the lookup answers with one id.
    let request = build(&client, &stand_in_ids(&accounts).concat());
    let planned = planned_for_accounts(&client, &accounts, common, request).await;
    if let Some(dry_run) = dry_run {
        return dry_run.answer(out, stdout, planned).await;
    }
    let stands_in = !shortcuts::is_user_id_form(account);
    let found = planned
        .into_iter()
        .map(|planned| planned.credential)
        .collect::<Result<Vec<_>>>()
        .map_err(|error| match stands_in {
            true => without_rendered_url(&error).unwrap_or(error),
            false => error,
        })?;
    confirm.gate(&flags, &ctx, found.last().and_then(Option::as_ref))?;
    let id = resolve_account_id(&client, account, common).await?;
    let response = sent::send(with_flags(build(&client, &id), common, None)).await?;
    print_typed(out, stdout, &response)?;
    Ok(())
}

/// [`send_to_accounts`] for a request that names one account.
pub(super) async fn send_to_account<T>(
    run: Run<'_>,
    ctx: serde_json::Value,
    validator: impl FnOnce() -> Checked,
    account: &str,
    common: &CommonFlags,
    build: impl FnOnce(&Client, &str) -> Call<T>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned,
{
    let accounts = [account.to_string()];
    // One account, so the lookup answers with one id.
    send_to_accounts(run, ctx, validator, &accounts, common, |client, ids| {
        build(client, &ids.concat())
    })
    .await
}
