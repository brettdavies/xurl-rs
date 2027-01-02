//! The `broadcasts` family: the caller's broadcasts, their chat moderators,
//! the people muted in their chats, and the RTMP and RTMPS stream sources
//! the caller broadcasts from, with the ingest region to create one in. The
//! scheduled broadcasts, a broadcast's chat, and its co-hosts have modules of
//! their own.

use serde_json::json;

use super::{
    Checked, DryRun, Invalid, Run, act_on_user, broadcast_chat, broadcast_cohosts,
    broadcast_scheduled, checked, list_paged, make_client, no_checks, send_confirmed,
    send_or_report, send_to_accounts, send_validated, valid_window, validate_account, with_flags,
    without_unset,
};
use crate::cli::failure::CommandResult;
use crate::cli::{BroadcastsCommands, ModeratorsCommands, MutesCommands, SourcesCommands};
use xdk::api::Client;
use xdk::api::shortcuts::{self, BroadcastChanges, ChatMuteScope};

pub(super) async fn run(target: BroadcastsCommands, run: Run<'_>) -> CommandResult<()> {
    match target {
        BroadcastsCommands::Moderators { action } => match action {
            ModeratorsCommands::List { common } => {
                let Run {
                    cfg,
                    auth,
                    flags,
                    out,
                    stdout,
                    ..
                } = run;
                let dry_run = flags
                    .dry_run
                    .then(|| DryRun::new(json!({"command": "broadcasts-moderators-list"})));
                let client = make_client(cfg, auth)?;
                let call = with_flags(client.get_chat_moderators(), &common, None);
                send_or_report(out, stdout, dry_run, call).await?;
            }
            ModeratorsCommands::Add {
                target_username,
                common,
            } => {
                act_on_user(
                    run,
                    "broadcasts-moderators-add",
                    &target_username,
                    &common,
                    Client::add_chat_moderator,
                )
                .await?;
            }
            ModeratorsCommands::Remove {
                target_username,
                common,
            } => {
                act_on_user(
                    run,
                    "broadcasts-moderators-remove",
                    &target_username,
                    &common,
                    Client::remove_chat_moderator,
                )
                .await?;
            }
        },
        BroadcastsCommands::Mutes { action } => mutes(action, run).await?,
        BroadcastsCommands::Sources { action } => sources(action, run).await?,
        BroadcastsCommands::List {
            max_results,
            common,
        } => {
            let ctx = json!({"command": "broadcasts-list"});
            list_paged(
                run,
                ctx,
                no_checks,
                max_results,
                &common,
                Client::list_broadcasts,
            )
            .await?;
        }
        BroadcastsCommands::Get {
            broadcast_id,
            common,
        } => {
            let ctx = json!({"command": "broadcasts-get", "broadcast_id": broadcast_id});
            let validate = || {
                shortcuts::validate_broadcast_id(&broadcast_id)
                    .map_err(|rule| Invalid::naming(rule, &broadcast_id))
            };
            send_validated(run, ctx, validate, &common, |client: &Client| {
                client.get_broadcast(&broadcast_id)
            })
            .await?;
        }
        BroadcastsCommands::Update {
            broadcast_id,
            title,
            chat_option,
            common,
        } => {
            let ctx = without_unset(json!({
                "command": "broadcasts-update",
                "broadcast_id": broadcast_id,
                "title": title,
                "chat_option": chat_option,
            }));
            let changes = BroadcastChanges {
                title,
                chat_option,
                live_category_id: None,
            };
            let validate = || {
                shortcuts::validate_broadcast_id(&broadcast_id)
                    .map_err(|rule| Invalid::naming(rule, &broadcast_id))?;
                shortcuts::validate_broadcast_changes(&changes).map_err(|rule| {
                    match (rule, changes.chat_option) {
                        ("invalid-chat-option", Some(option)) => {
                            Invalid::naming(rule, &option.to_string())
                        }
                        _ => Invalid::unnamed(rule),
                    }
                })
            };
            send_validated(run, ctx, validate, &common, |client: &Client| {
                client.update_broadcast(&broadcast_id, &changes)
            })
            .await?;
        }
        BroadcastsCommands::Remove {
            broadcast_id,
            force,
            common,
        } => {
            let ctx = json!({"command": "broadcasts-remove", "broadcast_id": broadcast_id});
            let prompt = format!("Delete broadcast {broadcast_id} and its replay?");
            let validate = || {
                shortcuts::validate_broadcast_id(&broadcast_id)
                    .map_err(|rule| Invalid::naming(rule, &broadcast_id))
            };
            send_confirmed(run, ctx, &prompt, force, validate, &common, |client| {
                client.delete_broadcast(&broadcast_id)
            })
            .await?;
        }
        BroadcastsCommands::Scheduled { action } => broadcast_scheduled::run(action, run).await?,
        BroadcastsCommands::Chat { action } => broadcast_chat::run(action, run).await?,
        BroadcastsCommands::Cohosts { action } => broadcast_cohosts::run(action, run).await?,
    }
    Ok(())
}

async fn mutes(action: MutesCommands, run: Run<'_>) -> CommandResult<()> {
    match action {
        MutesCommands::List {
            max_results,
            common,
        } => {
            let ctx = json!({"command": "broadcasts-mutes-list"});
            list_paged(
                run,
                ctx,
                no_checks,
                max_results,
                &common,
                Client::get_chat_mutes,
            )
            .await
        }
        MutesCommands::Add {
            target_username,
            until,
            broadcast,
            host,
            common,
        } => {
            let ctx = json!({
                "command": "broadcasts-mutes-add",
                "target_username": target_username,
                "broadcast_id": broadcast,
                "host_account": host,
                "until": until,
            });
            let validate = || {
                validate_account(&target_username)?;
                valid_window(until.as_deref(), None)?;
                valid_mute_scope(broadcast.as_deref(), host.as_deref())
            };
            let accounts = mute_accounts(&target_username, host.as_deref());
            send_to_accounts(run, ctx, validate, &accounts, &common, |client, ids| {
                let scope = mute_scope(broadcast.as_deref(), ids.get(1));
                client.add_chat_mute(&ids[0], scope, until.as_deref(), None)
            })
            .await
        }
        MutesCommands::Remove {
            target_username,
            broadcast,
            host,
            common,
        } => {
            let ctx = json!({
                "command": "broadcasts-mutes-remove",
                "target_username": target_username,
                "broadcast_id": broadcast,
                "host_account": host,
            });
            let validate = || {
                validate_account(&target_username)?;
                valid_mute_scope(broadcast.as_deref(), host.as_deref())
            };
            let accounts = mute_accounts(&target_username, host.as_deref());
            send_to_accounts(run, ctx, validate, &accounts, &common, |client, ids| {
                let scope = mute_scope(broadcast.as_deref(), ids.get(1));
                client.remove_chat_mute(&ids[0], scope)
            })
            .await
        }
    }
}

/// The accounts a mute names, in the order its request takes their ids: the
/// one muted, then the host `--host` names.
fn mute_accounts(target: &str, host: Option<&str>) -> Vec<String> {
    std::iter::once(target)
        .chain(host)
        .map(str::to_string)
        .collect()
}

/// Checks the other host a mute names: a live broadcast's id, or the host's
/// account, whose all-digit form is held to the spec's host id pattern.
fn valid_mute_scope(broadcast: Option<&str>, host: Option<&str>) -> Checked {
    if let Some(id) = broadcast {
        shortcuts::validate_broadcast_id(id).map_err(|rule| Invalid::naming(rule, id))?;
    }
    match host {
        Some(host) if shortcuts::is_user_id_form(host) => {
            checked(shortcuts::validate_host_id, host)
        }
        Some(host) => validate_account(host),
        None => Ok(()),
    }
}

/// The scope a mute request carries: the broadcast `--broadcast` names, or
/// the id of the host `--host` names. Clap refuses the two together.
fn mute_scope<'a>(
    broadcast: Option<&'a str>,
    host_id: Option<&'a String>,
) -> Option<ChatMuteScope<'a>> {
    broadcast
        .map(ChatMuteScope::Broadcast)
        .or_else(|| host_id.map(|id| ChatMuteScope::Host(id)))
}

async fn sources(action: SourcesCommands, run: Run<'_>) -> CommandResult<()> {
    match action {
        SourcesCommands::List { common } => {
            let ctx = json!({"command": "broadcasts-sources-list"});
            send_validated(run, ctx, no_checks, &common, Client::get_stream_sources).await
        }
        SourcesCommands::Region { common } => {
            let ctx = json!({"command": "broadcasts-sources-region"});
            send_validated(run, ctx, no_checks, &common, Client::get_region).await
        }
        SourcesCommands::Get { source_id, common } => {
            let ctx = json!({"command": "broadcasts-sources-get", "source_id": source_id});
            let validate = || {
                shortcuts::validate_source_id(&source_id)
                    .map_err(|rule| Invalid::naming(rule, &source_id))
            };
            send_validated(run, ctx, validate, &common, |client| {
                client.get_stream_source(&source_id)
            })
            .await
        }
        SourcesCommands::StreamKey { source_id, common } => {
            let ctx = json!({"command": "broadcasts-sources-stream-key", "source_id": source_id});
            let validate = || {
                shortcuts::validate_source_id(&source_id)
                    .map_err(|rule| Invalid::naming(rule, &source_id))
            };
            send_validated(run, ctx, validate, &common, |client| {
                client.get_stream_source_key(&source_id)
            })
            .await
        }
        SourcesCommands::Add {
            name,
            region,
            common,
        } => {
            let ctx = json!({"command": "broadcasts-sources-add", "name": name, "region": region});
            let validate = || {
                checked(shortcuts::validate_source_name, &name)?;
                checked(shortcuts::validate_source_region, &region)
            };
            send_validated(run, ctx, validate, &common, |client| {
                client.create_stream_source(&name, &region)
            })
            .await
        }
        SourcesCommands::Update {
            source_id,
            name,
            common,
        } => {
            let ctx = json!({
                "command": "broadcasts-sources-update",
                "source_id": source_id,
                "name": name,
            });
            let validate = || {
                shortcuts::validate_source_id(&source_id)
                    .map_err(|rule| Invalid::naming(rule, &source_id))?;
                checked(shortcuts::validate_source_name, &name)
            };
            send_validated(run, ctx, validate, &common, |client| {
                client.rename_stream_source(&source_id, &name)
            })
            .await
        }
        SourcesCommands::Remove {
            source_id,
            force,
            common,
        } => {
            let ctx = json!({"command": "broadcasts-sources-remove", "source_id": source_id});
            let prompt = format!("Delete stream source {source_id}?");
            let validate = || {
                shortcuts::validate_source_id(&source_id)
                    .map_err(|rule| Invalid::naming(rule, &source_id))
            };
            send_confirmed(run, ctx, &prompt, force, validate, &common, |client| {
                client.delete_stream_source(&source_id)
            })
            .await
        }
    }
}
