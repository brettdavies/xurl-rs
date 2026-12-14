//! Library CLI entrypoints — the canonical implementation lives in
//! [`run_with_overrides`]; the others are layered wrappers, each resolving one
//! input the layer below cannot invent.
//!
//! The four entrypoints together form the public library surface for the
//! `xr` CLI dispatcher:
//!
//! - [`run_argv`]: reads `std::env::args_os()` and uses real stdio. The binary
//!   calls this from `main`.
//! - [`run`]: takes args + writers; resolves the token-store path from
//!   `XURL_TOKEN_STORE`, falling back to the default.
//! - [`run_with_store_path`]: takes an explicit token-store path; resolves the
//!   environment from the process.
//! - [`run_with_overrides`]: the canonical implementation. Takes args, writers,
//!   a token-store path, and the environment as data, reading nothing from the
//!   process. Tests use it with a `TempDir`-rooted path so they never touch the
//!   real `~/.xurl` and never depend on ambient variables.
//!
//! All four return a structured exit code per
//! [`xdk::error::Error::exit_code`], matching the binary's exit-code
//! contract. They never call `process::exit`.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

use clap::FromArgMatches;
use tracing::instrument::WithSubscriber;

use crate::cli::argv_refusal::{
    Suggestion, render_misplaced_flags, render_parse_error, render_refused, render_schema_refusal,
    render_unknown_command,
};
use crate::cli::classify::{Classified, ROOT_COMMAND, classify, invoked_help, nearest_command};
use crate::cli::env::FlagEnv;
use crate::cli::failure::Failure;
use crate::cli::hints::NextStep;
use crate::cli::output::{Diagnostics, OutputConfig};
use crate::cli::settings::{self, Variables};
use crate::cli::skill_install::SkillEnv;
use crate::cli::{Cli, Commands};
use xdk::auth::Auth;
use xdk::config::Config;
use xdk::error::{EXIT_GENERAL_ERROR, EXIT_SUCCESS, EXIT_USAGE_ERROR};

/// What the structured rendering says when there is nothing to run.
///
/// Help text answers a person; an agent that asked for a machine-readable
/// format gets the usage error instead.
const NO_COMMAND_MESSAGE: &str = "No command given. Usage: xr [OPTIONS] [URL] [COMMAND].";

/// Runs the `xr` CLI using `std::env::args_os()` and real stdio.
///
/// The binary's `main` calls this, and it alone installs the panic hook, so
/// a panic anywhere answers the `internal` error and exits 1. Library
/// consumers wanting capture should call [`run`] or [`run_with_store_path`]
/// directly; they keep Rust's own panic behavior.
///
/// Stdout and stderr are locked per write rather than for the whole run, so
/// the hook can write from whichever thread panicked.
#[must_use]
pub async fn run_argv() -> i32 {
    crate::cli::panic_hook::install();
    let args: Vec<OsString> = std::env::args_os().collect();
    run(args, &mut std::io::stdout(), &mut std::io::stderr()).await
}

/// Runs the `xr` CLI with caller-supplied args + writers.
///
/// Resolves the token-store path from `XURL_TOKEN_STORE`, falling back to
/// [`Config::default_store_path`] (`~/.xurl/auth.yml`), and runs on what the
/// process reads, the rate card URL `XURL_RATES_URL` names included.
pub async fn run<I, S>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32
where
    I: IntoIterator<Item = S>,
    S: Into<OsString> + Clone,
{
    let overrides = crate::cli::env::from_process();
    let store_path = overrides
        .token_store
        .as_deref()
        .filter(|p| !p.is_empty())
        .map_or_else(Config::default_store_path, PathBuf::from);
    let skill_env = crate::cli::env::skill_from_process(&overrides);
    let flag_env = crate::cli::env::flags_from_process();
    let hooks = RunHooks {
        rates_url: crate::cli::env::rates_url_from_process(),
        ..RunHooks::default()
    };
    run_inner(
        args.into_iter().map(Into::into).collect(),
        stdout,
        stderr,
        &store_path,
        Environment {
            overrides: &overrides,
            skill: &skill_env,
            flags: &flag_env,
        },
        &hooks,
    )
    .await
}

/// Canonical CLI entrypoint — runs the `xr` dispatcher with explicit writers
/// and an explicit token-store path.
///
/// Library tests use this entrypoint with a `TempDir`-rooted store path to
/// stay parallel-safe (no env-var mutation, no `#[serial]`). It fetches no
/// rate card, whatever `XURL_RATES_URL` holds.
///
/// Clap parse errors map to exit codes as follows:
/// - `DisplayHelp` / `DisplayVersion` → write to `stdout`, return 0.
/// - All other kinds → write to `stderr`, return 2 (`EX_USAGE`).
///
/// When the un-parsed argv (or `XURL_OUTPUT`) names a structured format,
/// parse-error stderr is the canonical envelope
/// `{"status":"error","reason":"invalid-args","exit_code":2,"message":"..."}`
/// rendered in that format, and in JSON when it names a format `xr` does not
/// print. Otherwise it is the `Error:` line every error takes, closing on the
/// failing command's help. An unrecognized subcommand,
/// and a bare word that names no command, both render as `unknown-command` at
/// the same exit code, with or without a help or version flag or a word after
/// it, and a bare invocation prints the root help at exit 0.
pub async fn run_with_store_path<I, S>(
    args: I,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    store_path: &Path,
) -> i32
where
    I: IntoIterator<Item = S>,
    S: Into<OsString> + Clone,
{
    let overrides = crate::cli::env::from_process();
    let skill_env = crate::cli::env::skill_from_process(&overrides);
    let flag_env = crate::cli::env::flags_from_process();
    run_with_env(
        args, stdout, stderr, store_path, &overrides, &skill_env, &flag_env,
    )
    .await
}

/// The worker entrypoint — everything [`run_with_store_path`] does, with the
/// environment supplied as data instead of read from the process.
///
/// This and [`run_with_env`] are the entrypoints that read no environment
/// variables. The layers above them exist to resolve the inputs they cannot
/// invent: the token-store path and `overrides`. A library consumer that embeds
/// `xr`, or a test that must stay isolated from whatever else the process is
/// doing, calls this.
///
/// Skill destinations resolve against `overrides.home` alone: neither
/// `XURL_SKILL_HOME` nor a host's config- or base-directory variable applies.
///
/// Parse-error behavior matches [`run_with_store_path`], with the output
/// intent taken from `overrides` rather than `XURL_OUTPUT`.
pub async fn run_with_overrides<I, S>(
    args: I,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    store_path: &Path,
    overrides: &xdk::config::EnvOverrides,
) -> i32
where
    I: IntoIterator<Item = S>,
    S: Into<OsString> + Clone,
{
    run_with_hooks(
        args,
        stdout,
        stderr,
        store_path,
        overrides,
        &RunHooks::default(),
    )
    .await
}

/// Values an in-process run takes in place of the ones a process uses.
#[derive(Clone, Default)]
pub struct RunHooks {
    /// The clock `webhooks listen` stamps each arrival with, in place of the
    /// system clock.
    pub arrival_clock: Option<xdk::webhooks::ArrivalClock>,
    /// The retry rule `webhooks listen` forwards under, in place of the one
    /// `--forward-timeout` and the library's defaults make.
    pub retry_budget: Option<xdk::webhooks::RetryBudget>,
    /// Where the X API rate card that prices a run's requests is fetched
    /// from. `None`, the default every in-process run takes, fetches nothing;
    /// [`run`], the binary's own path, takes what `XURL_RATES_URL` names.
    pub rates_url: Option<String>,
}

/// [`run_with_overrides`] with `hooks` in place of what a process uses.
pub async fn run_with_hooks<I, S>(
    args: I,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    store_path: &Path,
    overrides: &xdk::config::EnvOverrides,
    hooks: &RunHooks,
) -> i32
where
    I: IntoIterator<Item = S>,
    S: Into<OsString> + Clone,
{
    let skill_env = SkillEnv {
        home: overrides.home.clone(),
        ..SkillEnv::default()
    };
    let args_vec: Vec<OsString> = args.into_iter().map(Into::into).collect();
    run_inner(
        args_vec,
        stdout,
        stderr,
        store_path,
        Environment {
            overrides,
            skill: &skill_env,
            flags: &FlagEnv::default(),
        },
        hooks,
    )
    .await
}

/// [`run_with_overrides`] with the rest of the environment supplied as data
/// too: `XURL_SKILL_HOME` and each host's config- and base-directory variable
/// in `skill_env`, and `XURL_JSON`, `XURL_JSONL`, `XURL_CURSOR`, and
/// `XURL_AFTER` in `flag_env`, none of which `overrides` carries.
pub async fn run_with_env<I, S>(
    args: I,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    store_path: &Path,
    overrides: &xdk::config::EnvOverrides,
    skill_env: &SkillEnv,
    flag_env: &FlagEnv,
) -> i32
where
    I: IntoIterator<Item = S>,
    S: Into<OsString> + Clone,
{
    let args_vec: Vec<OsString> = args.into_iter().map(Into::into).collect();
    run_inner(
        args_vec,
        stdout,
        stderr,
        store_path,
        Environment {
            overrides,
            skill: skill_env,
            flags: flag_env,
        },
        &RunHooks::default(),
    )
    .await
}

/// The environment a run reads, as data.
struct Environment<'a> {
    overrides: &'a xdk::config::EnvOverrides,
    skill: &'a SkillEnv,
    flags: &'a FlagEnv,
}

async fn run_inner(
    args_vec: Vec<OsString>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    store_path: &Path,
    environment: Environment<'_>,
    hooks: &RunHooks,
) -> i32 {
    let Environment {
        overrides,
        skill: skill_env,
        flags: flag_env,
    } = environment;
    let variables = Variables::new(overrides.output.as_deref(), flag_env);
    // Parsed in two steps, formatting a failure as `Cli::try_parse_from`
    // does, so the matches stay to name the command that ran.
    let parsed = crate::cli::parse::try_matches(args_vec.iter(), std::convert::identity)
        .and_then(|matches| Cli::from_arg_matches(&matches).map(|cli| (cli, matches)))
        .map_err(|e| e.format(&mut crate::cli::parse::root()));
    let (cli, matches) = match parsed {
        Ok(parsed) => parsed,
        Err(e) => {
            return render_parse_error(&e, &args_vec, overrides, variables, stdout, stderr);
        }
    };

    let output = match settings::resolve_output(&matches, &args_vec, variables) {
        Ok(answer) => answer,
        Err(refused) => {
            return render_refused(&refused, &args_vec, overrides, variables, stderr);
        }
    };
    let out = OutputConfig::new_with_no_color(
        output.value.clone(),
        cli.quiet,
        cli.verbose,
        cli.color,
        cli.raw,
        overrides.no_color,
    )
    .with_no_interactive(cli.no_interactive)
    .with_response_schema(crate::cli::commands::schema::pointer_for(&matched_path(
        &matches,
    )))
    .with_app_from_env(app_from_env(&cli, &matches))
    .with_rates_url(hooks.rates_url.clone())
    .with_format_spelling(crate::cli::rerun::FormatSpelling::of(output.decision));
    crate::cli::panic_hook::publish(&out);
    let page_token = match settings::resolve_page_token(&matches, &args_vec, variables) {
        Ok(answer) => answer,
        Err(refused) => {
            return render_refused(&refused, &args_vec, overrides, variables, stderr);
        }
    };
    if let Err(refused) =
        settings::refuse_conflicts(&matches, &[output.decision, page_token.decision])
    {
        return render_refused(&refused, &args_vec, overrides, variables, stderr);
    }
    let page_token = page_token.value;
    let invocation = crate::cli::rerun::explicit_invocation(&args_vec, &cli);

    // ── Tier 1: Meta-commands (need only parsed args) ──────────────────
    if let Some(ref cmd) = cli.command {
        match cmd {
            Commands::Completions { shell } => {
                let mut cmd = crate::cli::parse::root();
                clap_complete::generate(*shell, &mut cmd, "xr", stdout);
                return EXIT_SUCCESS;
            }
            // The plain line is a pinned contract that scripts parse; the library
            // version rides only on the verbose and structured forms, so a bug
            // report can name both without the plain line gaining a field.
            Commands::Version => {
                let cli_version = env!("CARGO_PKG_VERSION");
                if out.format.is_structured() {
                    out.print_response(
                        stdout,
                        &serde_json::json!({
                            "name": "xr",
                            "version": cli_version,
                            "xdk_rs": xdk::CRATE_VERSION,
                        }),
                    );
                } else if out.verbose {
                    let _ = writeln!(stdout, "xr {cli_version} (xdk-rs {})", xdk::CRATE_VERSION);
                } else {
                    let _ = writeln!(stdout, "xr {cli_version}");
                }
                return EXIT_SUCCESS;
            }
            Commands::Examples => {
                return match crate::cli::commands::examples::run_examples(stdout) {
                    Ok(()) => EXIT_SUCCESS,
                    Err(e) => {
                        let help = invoked_help(&args_vec);
                        match crate::cli::hints::general_hint(&e, &help) {
                            Some(hint) => {
                                out.print_error_with_hint(stderr, &e, EXIT_GENERAL_ERROR, &hint);
                            }
                            None => out.print_error(stderr, &e, EXIT_GENERAL_ERROR),
                        }
                        EXIT_GENERAL_ERROR
                    }
                };
            }
            Commands::Schema {
                command,
                full,
                common,
                path,
                list,
                all,
                envelope,
            } => {
                let request = crate::cli::commands::schema::Request {
                    command,
                    list: *list,
                    all: *all,
                    envelope: *envelope,
                    full: *full,
                    common: *common,
                    path: path.as_deref(),
                };
                return match crate::cli::commands::schema::run_schema(&request, &out, stdout) {
                    Ok(()) => EXIT_SUCCESS,
                    Err(refusal) => render_schema_refusal(refusal, &args_vec, &out, stderr),
                };
            }
            Commands::Skill { .. } => {
                // Move out of `cli` so the handler owns the enum (avoids clone).
                let Some(Commands::Skill { cmd }) = cli.command else {
                    unreachable!("matched Commands::Skill above")
                };
                return crate::cli::commands::skill::run_skill(cmd, &out, stdout, skill_env);
            }
            Commands::Validate { file, schema } => {
                return crate::cli::commands::validate::run_validate(
                    file.as_deref(),
                    schema.as_deref(),
                    &out,
                    stdout,
                    stderr,
                );
            }
            _ => {}
        }
    }

    // ── Tier 2: Classification, ahead of every load ────────────────────
    match classify(&cli) {
        Classified::Help => {
            return if out.format.is_structured() {
                out.print_invalid_args(stderr, NO_COMMAND_MESSAGE, " ", ROOT_COMMAND);
                EXIT_USAGE_ERROR
            } else {
                let _ = write!(stdout, "{}", crate::cli::parse::root().render_help());
                EXIT_SUCCESS
            };
        }
        Classified::UnknownCommand(word) => {
            let suggestion = nearest_command(&word);
            return render_unknown_command(
                &word,
                Suggestion::nearest(suggestion.as_deref()),
                ROOT_COMMAND,
                &out,
                stderr,
            );
        }
        Classified::Raw => {}
    }
    let explicit_args: Vec<OsString> = invocation.iter().map(OsString::from).collect();
    if let Some(misplaced) = crate::cli::misplaced_flags::misplaced(&cli, &explicit_args) {
        return render_misplaced_flags(&misplaced, &args_vec, &out, stderr);
    }

    // ── Tier 3: Everything else (needs config + auth) ──────────────────
    let mut cfg = Config::from_overrides(overrides);
    // Honour --timeout / XURL_TIMEOUT for every HTTP path: API client,
    // OAuth2 token exchange/refresh, and the `/2/users/me` lookup.
    cfg.http_timeout_secs = cli.timeout;
    // Store loading and redirect-URI resolution warn through `tracing` too,
    // and they run before the dispatch future the renderer below is attached
    // to, so the same renderer covers them for the duration of this call. A
    // single-file store is moved into its directory here, on the first
    // command that opens it, and the renderer prints the move.
    let auth = tracing::subscriber::with_default(Diagnostics::new(out.clone()), || {
        let opened = xdk::store::adopt_directory_layout(store_path);
        out.cost.keep_beside(&opened);
        Auth::new_with_store_path_and_overrides(&cfg, &opened, overrides)
            .with_configured_store_path(store_path)
    })
    .with_request_log(out.cost.log());

    // Taken before `Auth` moves into dispatch: the recovery hint is chosen at
    // the error site, which is after the store is gone. The snapshot carries
    // presence flags and names, never a secret. `--app` is read here rather
    // than from `Auth`, because the override lands inside dispatch, and the
    // environment client id is read from the overrides rather than from the
    // resolved credential, which already falls back to the store.
    let snapshot = xdk::store::snapshot::StoreSnapshot::new(
        &auth.token_store,
        cli.app.as_deref().unwrap_or_default(),
        overrides
            .client_id
            .as_deref()
            .is_some_and(|value| !value.is_empty()),
    )
    .with_env_bearer(auth.env_bearer_token_present());
    let structured = out.format.is_structured();
    let media = media_credential(&cli);

    // The library reports its diagnostics as `tracing` events; this renderer
    // turns them into the stderr lines the flags call for, for this dispatch
    // and this thread only.
    let diagnostics = Diagnostics::new(out.clone());
    let recovery = Recovery {
        snapshot: &snapshot,
        args: &args_vec,
        invocation: &invocation,
        structured,
        media: &media,
    };
    let dispatched = crate::cli::commands::run(
        cli,
        &out,
        stdout,
        stderr,
        auth,
        overrides,
        hooks,
        &invocation,
        no_browser_typed(&matches),
        page_token,
    )
    .with_subscriber(diagnostics)
    .await;
    // The card is loaded once the run's requests are known and before any
    // document below is written, since loading it can raise a warning.
    out.cost
        .settle(dispatched.is_err(), &out)
        .with_subscriber(Diagnostics::new(out.clone()))
        .await;
    let code = match dispatched {
        Ok(()) => EXIT_SUCCESS,
        Err(Failure::Emitted { exit_code }) => exit_code,
        Err(Failure::Refused { error, reason }) => {
            let hint = crate::cli::hints::show_help_hint(&invoked_help(&args_vec));
            out.print_refusal(stderr, &error, reason, &hint);
            error.exit_code()
        }
        Err(Failure::Unconfirmed(ctx)) => {
            let app = ctx.get("app").and_then(serde_json::Value::as_str);
            let next_step = NextStep::confirm(&invocation, app);
            out.print_confirmation_required(stderr, &ctx, EXIT_GENERAL_ERROR, next_step);
            EXIT_GENERAL_ERROR
        }
        Err(Failure::Declined(ctx)) => {
            out.print_declined(stderr, &ctx, EXIT_GENERAL_ERROR);
            EXIT_GENERAL_ERROR
        }
        Err(Failure::DryRunRefusal { ctx, error }) => {
            let hint = recovery.hint(&error);
            out.print_dry_run_refusal(stdout, &ctx, &error, hint.as_ref());
            EXIT_SUCCESS
        }
        Err(Failure::DryRunInvalid { ctx, error }) => {
            let hint = crate::cli::hints::show_help_hint(&invoked_help(&args_vec));
            out.print_dry_run_refusal(stdout, &ctx, &error, Some(&hint));
            EXIT_SUCCESS
        }
        Err(Failure::AfterUpload {
            error,
            media_id,
            waited,
        }) => {
            let code = error.exit_code();
            let hint =
                crate::cli::hints::resume_after_upload_hint(&error, &media_id, waited, &media)
                    .or_else(|| recovery.hint(&error));
            out.print_error_after_upload(stderr, &error, code, hint.as_ref(), &media_id);
            code
        }
        Err(Failure::OwnerUnrecorded {
            error,
            step,
            refused,
            clearing,
        }) => {
            let code = error.exit_code();
            let refusal = refused.and_then(|credential| {
                let hint = crate::cli::credential_step::rejected_hint(
                    &snapshot,
                    &error,
                    &credential,
                    &invocation,
                    structured,
                )?;
                let auth = crate::cli::envelope::DryRunAuth::sent_under(
                    credential.scheme.as_wire(),
                    credential.app,
                    credential.username,
                );
                Some((hint, auth))
            });
            let unrecorded = if clearing {
                "The login is saved; the recorded owner is not cleared."
            } else {
                "The login is saved; the owner is not recorded."
            };
            out.print_owner_unrecorded(stderr, &error, code, unrecorded, *step, refusal);
            code
        }
        Err(Failure::Rejected { error, credential }) => {
            let code = error.exit_code();
            let hint = crate::cli::credential_step::rejected_hint(
                &snapshot,
                &error,
                &credential,
                &invocation,
                structured,
            );
            match hint {
                Some(hint) => {
                    let auth = crate::cli::envelope::DryRunAuth::sent_under(
                        credential.scheme.as_wire(),
                        credential.app.clone(),
                        credential.username.clone(),
                    );
                    out.print_rejected(stderr, &error, code, &hint, auth);
                }
                None => recovery.print(&out, stderr, &error),
            }
            code
        }
        Err(Failure::Error(e)) => {
            recovery.print(&out, stderr, &e);
            e.exit_code()
        }
    };
    // Every failure above wrote its envelope, which took the warnings and the
    // `cost` with it.
    out.write_closing(stderr);
    code
}

/// What a recovery hint is chosen from: the store as this run loaded it, the
/// invocation as given and as
/// [`explicit_invocation`](crate::cli::rerun::explicit_invocation) writes
/// it, and the media command's credential.
struct Recovery<'a> {
    snapshot: &'a xdk::store::snapshot::StoreSnapshot,
    args: &'a [OsString],
    invocation: &'a [String],
    structured: bool,
    media: &'a crate::cli::hints::MediaCredential,
}

impl Recovery<'_> {
    /// Prints `error`, with the step [`Self::hint`] chooses when it chooses one.
    fn print(&self, out: &OutputConfig, stderr: &mut dyn Write, error: &xdk::error::Error) {
        let code = error.exit_code();
        match self.hint(error) {
            Some(hint) => out.print_error_with_hint(stderr, error, code, &hint),
            None => out.print_error(stderr, error, code),
        }
    }

    /// The recovery hint for a library error. A dry run's refusal takes the
    /// same hint its real run would, and a step that runs the invocation
    /// again names `--dry-run` because the invocation does.
    fn hint(&self, error: &xdk::error::Error) -> Option<crate::cli::hints::Hint> {
        let Self {
            snapshot,
            args,
            invocation,
            structured,
            media,
        } = *self;
        if let Some(missing) = crate::cli::credential_step::missing_credential(error) {
            return Some(crate::cli::credential_step::no_credential_hint(
                missing, snapshot, invocation, structured,
            ));
        }
        crate::cli::hints::unloadable_store_hint(snapshot, error)
            .or_else(|| crate::cli::hints::store_name_hint(error))
            .or_else(|| crate::cli::hints::enrollment_hint(error))
            .or_else(|| crate::cli::hints::resume_wait_hint(error, media))
            .or_else(|| crate::cli::hints::address_in_use_hint(error, invocation))
            .or_else(|| crate::cli::hints::no_signing_secret_hint(snapshot, error, invocation))
            .or_else(|| crate::cli::hints::sign_in_again_hint(error, invocation))
            .or_else(|| crate::cli::hints::redirect_url_again_hint(error, invocation))
            .or_else(|| crate::cli::hints::pending_app_hint(snapshot, error, invocation))
            .or_else(|| crate::cli::hints::sign_in_fault_hint(error))
            .or_else(|| {
                crate::cli::hints::refresh_refused_hint(snapshot, error, invocation, structured)
            })
            .or_else(|| crate::cli::hints::wait_and_retry_hint(error))
            .or_else(|| {
                crate::cli::credential_step::mismatch_hint(snapshot, error, invocation, structured)
            })
            .or_else(|| crate::cli::hints::general_hint(error, &invoked_help(args)))
    }
}

/// The credential words of `media upload` and `media status`, the commands
/// whose waits a step resumes; empty for every other command.
fn media_credential(cli: &Cli) -> crate::cli::hints::MediaCredential {
    use crate::cli::{Commands, MediaCommands};
    let (auth, username, headers) = match &cli.command {
        Some(Commands::Media {
            command:
                MediaCommands::Upload {
                    auth_type,
                    username,
                    headers,
                    ..
                }
                | MediaCommands::Status {
                    auth_type,
                    username,
                    headers,
                    ..
                },
        }) => (auth_type.clone(), username.clone(), headers.clone()),
        _ => return crate::cli::hints::MediaCredential::default(),
    };
    crate::cli::hints::MediaCredential {
        app: cli.app.clone(),
        auth,
        username,
        headers,
        rate_limit_max_wait: cli.wait_on_rate_limit.then_some(cli.rate_limit_max_wait),
    }
}

/// The app name `XURL_APP` gave, when `--app` did not override it and the
/// command was not also given the name as an argument of its own: a store
/// command that takes an app's name reads that name, not `XURL_APP`.
fn app_from_env(cli: &Cli, matches: &clap::ArgMatches) -> Option<String> {
    let name = cli.app.as_deref()?;
    let from_env = matches.value_source("app") == Some(clap::parser::ValueSource::EnvVariable);
    (from_env && !given_as_argument(matches, name)).then(|| name.to_string())
}

/// Whether `--no-browser` was typed on `xr auth oauth2`. The sign-in reads a
/// `bool`, which cannot tell a typed `false` from the default.
fn no_browser_typed(matches: &clap::ArgMatches) -> bool {
    if matched_path(matches) != "auth oauth2" {
        return false;
    }
    let mut leaf = matches;
    while let Some((_, sub)) = leaf.subcommand() {
        leaf = sub;
    }
    leaf.value_source("no_browser") == Some(clap::parser::ValueSource::CommandLine)
}

/// Whether any argument of the matched command other than `--app` carries `name`.
fn given_as_argument(matches: &clap::ArgMatches, name: &str) -> bool {
    let mut current = matches;
    loop {
        let carried = current.ids().any(|id| {
            id.as_str() != "app"
                && current
                    .get_raw(id.as_str())
                    .is_some_and(|mut raw| raw.any(|value| value == name))
        });
        if carried {
            return true;
        }
        match current.subcommand() {
            Some((_, sub)) => current = sub,
            None => return false,
        }
    }
}

/// The words of the subcommand clap matched, empty for a raw request.
fn matched_path(matches: &clap::ArgMatches) -> String {
    let mut words = Vec::new();
    let mut current = matches;
    while let Some((name, sub)) = current.subcommand() {
        words.push(name);
        current = sub;
    }
    words.join(" ")
}
