//! Command execution — dispatches CLI commands to API functions.

mod accounts;
mod articles;
mod auth;
mod bookmark_folders;
mod broadcast_chat;
mod broadcast_cohosts;
mod broadcast_scheduled;
mod broadcasts;
mod calls;
mod checks;
mod communities;
mod conversations;
mod dms;
mod drafts;
mod engagement;
pub mod examples;
mod graph;
mod lists;
mod media;
mod media_lookup;
mod news;
mod notes;
mod paging;
mod posts;
mod process_tree;
mod program_output;
mod reads;
pub mod schema;
mod sending;
mod sent;
pub mod skill;
mod spaces;
mod stream_rules;
mod streaming;
mod trends;
mod usage;
pub mod validate;
mod webhooks;
mod webhooks_checkpoint;
mod webhooks_forward;
mod webhooks_listen;
mod webhooks_program;

use std::io::Write;

use serde_json::json;

use crate::cli::envelope::Reason;
use crate::cli::failure::{CommandResult, Failure};
use crate::cli::output::OutputConfig;
use crate::cli::{Cli, Commands};
use xdk::api::{self, Client, RequestOptions, RequestTarget};
use xdk::auth::Auth;
use xdk::config::Config;
use xdk::error::{Error, Result};

use accounts::{
    UNRESOLVED_ID, account_lookup_call, act_from_me, act_from_me_on_post, act_from_me_on_user,
    act_on_user, act_on_user_with, id_behind, planned_my_id, resolve_account_id,
    resolve_my_user_id, send_confirmed_to_account, send_to_account, send_to_accounts, stand_in_ids,
};
use checks::{
    Checked, Invalid, checked, checked_each, checked_url, no_checks, valid_post, valid_post_id,
    valid_window, validate_account, without_userinfo,
};
use paging::{effective_limit, list_for_post, list_for_user, list_mine, list_owned_by, list_paged};
use sending::{
    Confirm, Credential, DryRun, Planned, destructive_dry_run_context, dry_run_or_validate,
    gate_destructive, is_interactive, print_typed, send_confirmed, send_or_report, send_validated,
    with_flags, without_unset,
};

/// The `User-Agent` `xr` sends: the binary's own name and version, not the
/// library's, so X sees the same client identity the CLI has always sent.
const USER_AGENT: &str = concat!("xurl/", env!("CARGO_PKG_VERSION"));

/// The one place the binary builds its API client.
pub(crate) fn make_client(cfg: &Config, auth: Auth) -> Result<Client> {
    Client::new_with_user_agent(cfg, auth, USER_AGENT)
}

/// Runs the CLI — dispatches to the appropriate handler.
///
/// `auth` is constructed by the caller (typically `xurl::cli::runner`) so the
/// token-store path is injected explicitly rather than resolved here. `stdout`
/// and `stderr` are the runner's writers; passing them through every command
/// handler lets library tests capture all output into `Vec<u8>`.
///
/// `overrides` carries the environment the run resolved at its entrypoint, so
/// nothing below this call reads the process. `invocation` is the argv the run
/// was parsed from, for a refusal whose step runs the same command again.
/// `no_browser_typed` says `--no-browser` stood on the command line, which the
/// sign-in's `bool` cannot. `page_token` is the page the run asked for, as
/// the settings resolver answered it.
///
/// # Errors
///
/// Returns an error if the command fails.
#[expect(
    clippy::too_many_arguments,
    reason = "the dispatcher takes each value the runner resolved before it chose a command"
)]
pub(crate) async fn run(
    cli: Cli,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    mut auth: Auth,
    overrides: &xdk::config::EnvOverrides,
    hooks: &crate::cli::runner::RunHooks,
    invocation: &[String],
    no_browser_typed: bool,
    page_token: Option<String>,
) -> CommandResult<()> {
    let mut cfg = Config::from_overrides(overrides);
    // Honour --timeout / XURL_TIMEOUT for every HTTP path: API client,
    // OAuth2 token exchange/refresh, and the `/2/users/me` lookup.
    cfg.http_timeout_secs = cli.timeout;
    cfg.rate_limit_max_wait = cli
        .wait_on_rate_limit
        .then(|| std::time::Duration::from_secs(cli.rate_limit_max_wait));

    // `--app ""` names the default app just as no `--app` does, so the empty
    // `auth.app_name()` below cannot tell them apart. The boolean captured
    // here threads through to the auth commands so the credential-less-default
    // warning fires only when the user passed no `--app`.
    let app_explicit = cli.app.is_some();

    if let Some(ref app_name) = cli.app {
        auth.with_app_name(app_name);
    }

    // `--page` is refused because the X API does not offer offset-style
    // pagination.
    if cli.page.is_some() {
        return Err(Failure::Refused {
            error: Error::validation("unsupported-pagination"),
            reason: Some(Reason::UnsupportedPagination),
        });
    }
    let flags = GlobalFlags {
        no_interactive: cli.no_interactive,
        verbose: cli.verbose,
        dry_run: cli.dry_run,
        global_limit: cli.limit,
        quiet: cli.quiet,
        app_explicit,
        cursor: page_token,
    };

    match cli.command {
        Some(cmd) => {
            let run = Run {
                cfg: &cfg,
                auth,
                flags,
                out,
                stdout,
                stderr,
                hooks,
                invocation,
                no_browser_typed,
            };
            run_subcommand(cmd, run).await
        }
        None => run_raw_mode(&cli, &cfg, auth, out, stdout, stderr).await,
    }
}

/// The global flags every subcommand needs.
#[derive(Debug, Clone)]
struct GlobalFlags {
    no_interactive: bool,
    verbose: bool,
    dry_run: bool,
    global_limit: Option<i32>,
    quiet: bool,
    app_explicit: bool,
    /// The `pagination_token` from `--cursor` or `--after`, sent with every
    /// list call; `None` when neither flag gave one.
    cursor: Option<String>,
}

/// What a command runs with: the configuration and credentials the run
/// resolved, its global flags, and where its output goes.
struct Run<'a> {
    cfg: &'a Config,
    auth: Auth,
    flags: GlobalFlags,
    out: &'a OutputConfig,
    stdout: &'a mut dyn Write,
    stderr: &'a mut dyn Write,
    /// What an in-process run takes in place of what a process uses.
    hooks: &'a crate::cli::runner::RunHooks,
    /// The words the run was invoked with, program word first.
    invocation: &'a [String],
    /// Whether `--no-browser` stood on the command line of `xr auth oauth2`.
    no_browser_typed: bool,
}

/// Runs raw curl-style mode.
async fn run_raw_mode(
    cli: &Cli,
    cfg: &Config,
    auth: Auth,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> CommandResult<()> {
    let url = if let Some(u) = &cli.url {
        u.clone()
    } else {
        out.print_invalid_args(
            stderr,
            "No URL provided. Usage: xr [OPTIONS] [URL] [COMMAND].",
            " ",
            crate::cli::classify::ROOT_COMMAND,
        );
        return Err(Failure::Emitted {
            exit_code: xdk::error::EXIT_USAGE_ERROR,
        });
    };

    let method = cli.method.clone().unwrap_or_else(|| "GET".to_string());
    let media_file = cli.file.clone().unwrap_or_default();

    let client = make_client(cfg, auth)?;
    // Raw mode accepts either an absolute http(s) URL or an absolute path
    // (e.g. `xr /2/users/me`). A `RawUrl` target must be an absolute URL,
    // which the scheme allowlist enforces, so `api_base_url` is prepended to
    // a path here.
    let absolute_url = if url.starts_with("http://") || url.starts_with("https://") {
        url.clone()
    } else if url.starts_with('/') {
        format!("{}{}", cfg.api_base_url, url)
    } else {
        return Err(Failure::refused(Error::invalid_url(format!(
            "{url:?} is neither an absolute http(s) URL nor an absolute path starting with `/`"
        ))));
    };
    // Raw mode threads the absolute URL through as a `RawUrl` target. The
    // matrix validator short-circuits for `RawUrl`; the streaming and
    // media-append checks below read the URL string, since a raw request
    // names its endpoint no other way.
    let options = RequestOptions {
        method,
        target: RequestTarget::RawUrl(absolute_url.clone()),
        headers: cli.headers.clone(),
        data: cli.data.clone().unwrap_or_default(),
        auth_type: cli.auth_type.clone().unwrap_or_default(),
        username: cli.username.clone().unwrap_or_default(),
        no_auth: false,
        trace: cli.trace,
    };

    // A raw request is whatever the caller wrote, a write as readily as a
    // read, so under `--dry-run` none is sent.
    if cli.dry_run {
        let ctx = json!({"method": options.method, "url": url});
        // A stream bills each event as it arrives, so none is quoted.
        let quote = if cli.stream || api::is_streaming_endpoint(&absolute_url) {
            Vec::new()
        } else {
            client.quote(&options).await.ok().into_iter().collect()
        };
        let planned = Planned::new(client.auth_preflight(&options).await, quote);
        return DryRun::new(ctx).answer(out, stdout, [planned]).await;
    }

    let credential = sent::raw_credential(&client, &options).await;
    let refused = |error| Failure::of_request(error, credential.clone());

    if api::is_media_append_request(&absolute_url, &media_file) {
        let response = api::handle_media_append_request(&options, &media_file, &client)
            .await
            .map_err(&refused)?;
        out.print_response(stdout, &response);
        return Ok(());
    }

    let should_stream = cli.stream || api::is_streaming_endpoint(&absolute_url);

    if should_stream {
        streaming::stream_request_with_output(&client, &options, out, stdout, stderr)
            .await
            .map_err(&refused)?;
        Ok(())
    } else {
        let response = client.send_request(&options).await.map_err(&refused)?;
        // A body that is not JSON arrives as a string holding it. Text mode
        // prints those bytes as they are; a structured mode still prints
        // JSON, so it keeps the string form.
        match &response {
            serde_json::Value::String(text) if !out.format.is_structured() => {
                out.print_message(stdout, text);
            }
            _ => out.print_response(stdout, &response),
        }
        Ok(())
    }
}

/// Routes a subcommand to the group that owns it. Each group's module
/// matches the variants its line names here.
async fn run_subcommand(cmd: Commands, run: Run<'_>) -> CommandResult<()> {
    match cmd {
        Commands::Post { .. }
        | Commands::Reply { .. }
        | Commands::Quote { .. }
        | Commands::Delete { .. } => posts::run(cmd, run).await,
        Commands::Read { .. }
        | Commands::Posts { .. }
        | Commands::Users { .. }
        | Commands::UserPosts { .. }
        | Commands::SearchUsers { .. }
        | Commands::SearchCounts { .. }
        | Commands::Analytics { .. }
        | Commands::Search { .. }
        | Commands::Thread { .. }
        | Commands::Whoami { .. }
        | Commands::User { .. }
        | Commands::Timeline { .. }
        | Commands::Mentions { .. }
        | Commands::Likers { .. }
        | Commands::Reposters { .. }
        | Commands::Quotes { .. } => reads::run(cmd, run).await,
        Commands::Like { .. }
        | Commands::Unlike { .. }
        | Commands::Hide { .. }
        | Commands::Unhide { .. }
        | Commands::Repost { .. }
        | Commands::Unrepost { .. }
        | Commands::Bookmark { .. }
        | Commands::Unbookmark { .. }
        | Commands::Bookmarks { .. }
        | Commands::Likes { .. } => engagement::run(cmd, run).await,
        Commands::Follow { .. }
        | Commands::Unfollow { .. }
        | Commands::Following { .. }
        | Commands::Followers { .. }
        | Commands::Mute { .. }
        | Commands::Unmute { .. }
        | Commands::Muted { .. }
        | Commands::Block { .. }
        | Commands::Unblock { .. }
        | Commands::Blocked { .. } => graph::run(cmd, run).await,
        Commands::Dm { .. }
        | Commands::Dms { .. }
        | Commands::DmBlock { .. }
        | Commands::DmUnblock { .. } => dms::run(cmd, run).await,
        Commands::Drafts { action } => drafts::run(action, run).await,
        Commands::Conversations { action } => conversations::run(action, run).await,
        Commands::DmEvents { action } => conversations::dm_events(action, run).await,
        Commands::Usage { target, common } => usage::run(target, &common, run).await,
        Commands::Broadcasts { target } => broadcasts::run(target, run).await,
        Commands::Lists { action } => lists::run(action, run).await,
        Commands::Communities { action } => communities::run(action, run).await,
        Commands::News { action } => news::run(action, run).await,
        Commands::Spaces { action } => spaces::run(action, run).await,
        Commands::Stream { action } => stream_rules::run(action, run).await,
        Commands::Articles { action } => articles::run(action, run).await,
        Commands::Notes { action } => notes::run(action, run).await,
        Commands::Trends { action } => trends::run(action, run).await,
        Commands::BookmarkFolders { action } => bookmark_folders::run(action, run).await,
        Commands::Calls { target } => calls::run(target, run).await,
        Commands::Webhooks { action } => webhooks::run(action, run).await,
        Commands::Auth { command } => auth::run(command, run).await,
        Commands::Media { command } => media::run(command, run).await,
        Commands::Schema { .. }
        | Commands::Completions { .. }
        | Commands::Version
        | Commands::Skill { .. }
        | Commands::Examples
        | Commands::Validate { .. } => {
            unreachable!("the runner handles the tooling commands before it loads configuration")
        }
    }
}

#[cfg(test)]
mod url_authority_tests;
