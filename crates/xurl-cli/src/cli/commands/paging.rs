//! Paged lists: the page size, and the lists that belong to a user or a post.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use super::{
    Checked, Planned, Run, UNRESOLVED_ID, account_lookup_call, dry_run_or_validate, make_client,
    no_checks, planned_my_id, print_typed, resolve_account_id, resolve_my_user_id, send_or_report,
    sent, valid_post_id, validate_account, with_flags,
};
use crate::cli::CommonFlags;
use crate::cli::failure::CommandResult;
use xdk::api::{self, Call, Client};

/// Default page size when neither `--max-results` nor `--limit` is supplied.
const DEFAULT_PAGE_SIZE: i32 = 10;

/// Resolves the effective result limit.
///
/// Per-command `-n/--max-results` takes precedence when set. Otherwise the
/// global `--limit` applies. Otherwise the default falls back to
/// [`DEFAULT_PAGE_SIZE`]. The result is clamped to `1..=100`.
pub(super) fn effective_limit(per_cmd: Option<i32>, global: Option<i32>) -> i32 {
    per_cmd
        .or(global)
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .clamp(1, 100)
}

/// A paged read of a list that belongs to one user: resolve the user (the
/// handle `of` names, or the caller), call one shortcut with that id and the
/// page size, and print the typed response.
pub(super) async fn list_for_user<T>(
    run: Run<'_>,
    command: &str,
    max_results: Option<i32>,
    of: Option<&str>,
    common: &CommonFlags,
    shortcut: impl FnOnce(&Client, &str, i32) -> Call<api::ApiResponse<T>>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned + Default,
{
    let ctx = json!({"command": command});
    list_owned_by(run, ctx, no_checks, max_results, of, common, shortcut).await
}

/// A paged read of the caller's own list from a path that names no user,
/// such as `/2/users/me/followers` or `/2/dm_events`: one request, with no
/// id to look up first.
pub(super) async fn list_mine<T>(
    run: Run<'_>,
    command: &str,
    max_results: Option<i32>,
    common: &CommonFlags,
    shortcut: impl FnOnce(&Client, i32) -> Call<api::ApiResponse<T>>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned + Default,
{
    let ctx = json!({"command": command});
    list_paged(run, ctx, no_checks, max_results, common, shortcut).await
}

/// A paged read of the list a post owns, such as the users who liked it:
/// one request to a path that names the post.
pub(super) async fn list_for_post<T>(
    run: Run<'_>,
    command: &str,
    post_id: &str,
    max_results: Option<i32>,
    common: &CommonFlags,
    shortcut: impl FnOnce(&Client, &str, i32) -> Call<api::ApiResponse<T>>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned + Default,
{
    let ctx = json!({"command": command, "post_id": post_id});
    let validator = || valid_post_id(post_id);
    list_paged(run, ctx, validator, max_results, common, |client, n| {
        shortcut(client, post_id, n)
    })
    .await
}

/// A paged list one request reads, with no user id to resolve first: check
/// the inputs with `validator`, call one shortcut with the page size, and
/// print the typed response. `ctx` names the inputs in a dry run's answer.
pub(super) async fn list_paged<T>(
    run: Run<'_>,
    ctx: serde_json::Value,
    validator: impl FnOnce() -> Checked,
    max_results: Option<i32>,
    common: &CommonFlags,
    shortcut: impl FnOnce(&Client, i32) -> Call<api::ApiResponse<T>>,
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
    let n = effective_limit(max_results, flags.global_limit);
    let client = make_client(cfg, auth)?;
    let call = with_flags(shortcut(&client, n), common, flags.cursor.as_deref());
    send_or_report(out, stdout, dry_run, call).await
}

/// [`list_for_user`] for a list the command's own inputs pick out, such as
/// one folder: `ctx` names them in a dry run's answer, and `validator`
/// checks them before any request.
pub(super) async fn list_owned_by<T>(
    run: Run<'_>,
    mut ctx: serde_json::Value,
    validator: impl FnOnce() -> Checked,
    max_results: Option<i32>,
    of: Option<&str>,
    common: &CommonFlags,
    shortcut: impl FnOnce(&Client, &str, i32) -> Call<api::ApiResponse<T>>,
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
    if let Some(target) = of {
        ctx["of"] = json!(target);
    }
    let dry_run = dry_run_or_validate(flags.dry_run, ctx, || {
        of.map_or(Ok(()), validate_account)?;
        validator()
    })?;
    let n = effective_limit(max_results, flags.global_limit);
    let client = make_client(cfg, auth)?;
    if let Some(dry_run) = dry_run {
        let mut planned = Vec::new();
        // The caller's own list is priced by whose it is, so its quote takes
        // the stored id.
        let mut owner = UNRESOLVED_ID.to_string();
        match of {
            Some(target) => {
                if let Some(lookup) = account_lookup_call(&client, target, common) {
                    planned.push(Planned::of(&lookup).await);
                }
            }
            None => {
                let (lookup, stored) = planned_my_id(&client, common).await;
                planned.push(lookup);
                owner = stored.unwrap_or(owner);
            }
        }
        let list = with_flags(
            shortcut(&client, &owner, n),
            common,
            flags.cursor.as_deref(),
        );
        planned.push(Planned::of(&list).await);
        return dry_run.sending(&list).answer(out, stdout, planned).await;
    }
    let user_id = match of {
        Some(target) => resolve_account_id(&client, target, common).await?,
        None => resolve_my_user_id(&client, common).await?,
    };
    let call = shortcut(&client, &user_id, n);
    let response = sent::send(with_flags(call, common, flags.cursor.as_deref())).await?;
    print_typed(out, stdout, &response)?;
    Ok(())
}
