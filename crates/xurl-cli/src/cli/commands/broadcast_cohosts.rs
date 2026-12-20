//! `xr broadcasts cohosts`: the co-hosts of one of the caller's broadcasts.

use serde_json::json;

use super::{Invalid, Run, send_validated};
use crate::cli::BroadcastCohostsCommands;
use crate::cli::failure::CommandResult;
use xdk::api::Client;
use xdk::api::shortcuts;

pub(super) async fn run(action: BroadcastCohostsCommands, run: Run<'_>) -> CommandResult<()> {
    match action {
        BroadcastCohostsCommands::List {
            broadcast_id,
            common,
        } => {
            let ctx = json!({"command": "broadcasts-cohosts-list", "broadcast_id": broadcast_id});
            let validate = || {
                shortcuts::validate_broadcast_id(&broadcast_id)
                    .map_err(|rule| Invalid::naming(rule, &broadcast_id))
            };
            send_validated(run, ctx, validate, &common, |client: &Client| {
                client.get_broadcast_cohosts(&broadcast_id)
            })
            .await
        }
    }
}
