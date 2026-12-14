//! Sign-in flows: interactive and headless `OAuth2`, `OAuth1` credential save,
//! and bearer-token save.

use std::io::{IsTerminal, Write};

use serde_json::json;

use super::super::{is_interactive, make_client, with_flags};
use super::owner::{self, Named, OwnerArg, OwnerChange};
use super::secret::{self, SecretArg};
use super::{AuthCtx, AuthGlobalFlags, StoredAccountEntry, rehearsed};
use crate::cli::CommonFlags;
use crate::cli::envelope::{Envelope, ErrorBody, Reason};
use crate::cli::failure::{CommandResult, Failure};
use crate::cli::hints::{NextStep, quote_app_name, shell_word};
use crate::cli::output::OutputConfig;
use xdk::api::Client;
use xdk::auth::Auth;
use xdk::config::Config;
use xdk::error::{EXIT_USAGE_ERROR, Error};
use xdk::store::TokenStore;

/// The command a usage error of `xr auth oauth2` closes on the help of.
const OAUTH2_COMMAND: &str = "xr auth oauth2";

/// Arguments of `xr auth oauth2`: whether to suppress the browser and whether
/// `--no-browser` was typed, which manual step to run, the redirect URL that
/// step 2 exchanges, the scopes to request instead of every one, the username
/// label for the saved token, the account to record as the app's owner, and
/// the words the run was invoked with.
pub(super) struct Oauth2Args<'a> {
    pub(super) no_browser: bool,
    pub(super) no_browser_typed: bool,
    pub(super) step: Option<u8>,
    pub(super) auth_url: Option<String>,
    pub(super) scopes: Option<Vec<String>>,
    pub(super) username: Option<String>,
    pub(super) owner: Option<String>,
    pub(super) invocation: &'a [String],
}

pub(super) async fn oauth2(
    args: Oauth2Args<'_>,
    mut auth: Auth,
    cfg: &Config,
    flags: AuthGlobalFlags,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> CommandResult<()> {
    let Oauth2Args {
        no_browser,
        no_browser_typed,
        step,
        auth_url,
        scopes,
        username,
        owner,
        invocation,
    } = args;
    let AuthGlobalFlags {
        dry_run,
        app_explicit,
        ..
    } = flags;
    let dry_run_ctx = || {
        json!({
            "command": "auth-oauth2",
            "no_browser": no_browser,
            "step": step,
            "username": username,
        })
    };
    if no_browser_typed && !no_browser && step.is_some() {
        let message = "--no-browser=false cannot be used with --step: a typed --step runs the \
                       no-browser flow.";
        if dry_run {
            out.print_dry_run_invalid_args(stdout, &dry_run_ctx(), message, " ", OAUTH2_COMMAND);
            return Ok(());
        }
        return Err(refused_argument(message, out, stderr));
    }
    if let Some(scopes) = scopes
        && let Err(error) = auth.with_oauth2_scopes(&scopes)
    {
        return Err(if dry_run {
            Failure::DryRunInvalid {
                ctx: dry_run_ctx(),
                error,
            }
        } else {
            Failure::refused(error)
        });
    }
    let named = match named_owner(owner) {
        Ok(named) => named,
        Err(error) => return Err(refused_input(dry_run, dry_run_ctx(), error)),
    };
    let effective_no_browser =
        runs_no_browser_flow(no_browser, step, std::io::stdout().is_terminal());
    // The interactive flow reads neither `--step` nor `--auth-url`.
    let refused = if effective_no_browser {
        auth_url_refusal(step, auth_url.as_deref()).map(str::to_string)
    } else {
        None
    };
    let step_one_owner = (refused.is_none() && step == Some(1) && named.is_some())
        .then(|| owner::belongs_on_step_two(invocation, out));
    if dry_run {
        // The sign-in asks X whose the new token is once it has exchanged a
        // code, unless the caller named the login.
        let exchanges_a_code = !effective_no_browser || step == Some(2);
        let label = username.clone().filter(|name| !name.is_empty());
        return dry_run_answer(
            DryRun {
                cfg,
                auth,
                app_explicit,
                headless: effective_no_browser,
                step,
                auth_url: auth_url.as_deref(),
                exchanges_a_code,
                label,
                owner: named,
                step_one_owner,
                refused,
                ctx: dry_run_ctx(),
                invocation,
            },
            out,
            stdout,
        )
        .await;
    }
    if let Some(message) = refused {
        return Err(refused_argument(&message, out, stderr));
    }
    if let Some(body) = step_one_owner {
        out.emit_error_envelope(stderr, body);
        return Err(Failure::Emitted {
            exit_code: EXIT_USAGE_ERROR,
        });
    }
    let username_arg = username.as_deref().unwrap_or("");
    let client = make_client(cfg, auth)?;
    // Refuse before any URL is built or pending file written when the store
    // cannot be loaded or written, the store holds no app by the name `--app`
    // gives, or the target app has no client id to sign in with. An app the
    // store does not hold has no client id to lack, so it is named first.
    // Step 2 checks the app after the saved flow, whose owner names the app to
    // run it under, so it leaves an app the store does not hold to that check.
    let refusal = {
        let auth = client.auth().await?;
        auth.token_store.refuse_unless_writable()?;
        if named.is_some() {
            auth.app_owners().refuse_unless_writable()?;
        }
        match auth.token_store.refuse_if_app_missing(auth.app_name()) {
            Err(error) if !(effective_no_browser && step == Some(2)) => {
                return Err(Failure::from(error));
            }
            Err(_) => None,
            Ok(()) => client_credentials_missing(&auth, app_explicit, invocation, out),
        }
    };
    if let Some(body) = refusal {
        out.emit_error_envelope(stderr, body);
        return Err(Failure::Emitted {
            exit_code: EXIT_USAGE_ERROR,
        });
    }
    if !effective_no_browser {
        // Standard interactive flow. The opener records the URL it could not
        // open, so the paste-the-URL advice can name it once the flow returns.
        let unopened = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
        let opener = {
            let unopened = std::sync::Arc::clone(&unopened);
            move |url: &str| {
                let result = open::that(url);
                if result.is_err()
                    && let Ok(mut slot) = unopened.lock()
                {
                    *slot = Some(url.to_string());
                }
                result
            }
        };
        let cancel = crate::cli::shutdown::cancel_on_shutdown();
        let flow = client
            .oauth2_flow(username_arg, cancel.clone(), opener)
            .await;
        let access_token = flow.map_err(|e| {
            // The listener reports a cancellation in its own words; the shutdown
            // signal is this binary's, so the message stays the binary's too.
            let e = if cancel.is_cancelled() {
                xdk::Error::auth("Cancelled: oauth callback cancelled by signal")
            } else {
                e
            };
            if let Some(url) = unopened.lock().ok().and_then(|mut slot| slot.take()) {
                out.print_message(
                    stdout,
                    "Failed to open browser automatically. Re-run with --no-browser to use the paste-the-URL flow:",
                );
                out.print_message(stdout, &url);
            }
            name_the_failed_exchange(&e, out, stderr);
            Failure::from(e)
        })?;
        let signed_in = SignedIn {
            client: &client,
            cfg,
            access_token,
            owner: named,
            with_status: true,
        };
        report_sign_in(signed_in, flags, out, stdout, stderr).await?;
    } else {
        let pending_path =
            xdk::auth::pending::pending_path_for_store(&client.auth().await?.token_store.file_path);
        let effective_step = if step.is_none() && auth_url.is_none() {
            Some(1u8)
        } else {
            step
        };
        match effective_step {
            Some(1) => {
                let url = client.auth().await?.remote_oauth2_step1(&pending_path)?;
                let app = client.auth().await?.app_name().to_string();
                let carried = named.as_ref().map(|named| named.given.as_str());
                if out.format.is_structured() {
                    // Explicit `--no-browser` (no `--step`) and the
                    // auto-engaged path both emit the canonical
                    // `awaiting_callback` envelope; `--step 1` keeps a shape
                    // of its own, since agents pin against it.
                    if step.is_none() {
                        // The awaiting-callback envelope carries its
                        // own status: the flow is not finished, so
                        // reporting `ok` would be wrong.
                        let document = Envelope::AwaitingCallback {
                            url,
                            instructions: format!(
                                "Open the URL in a browser, authorize, then run '{}'",
                                crate::cli::rerun::name_format(
                                    &step_two(username_arg, &app, "<redirect-url>", carried),
                                    &out.format,
                                    out.format_spelling
                                )
                            ),
                        };
                        out.print_response(stdout, &document.into_value());
                    } else {
                        out.print_success(
                            stdout,
                            &serde_json::json!({
                                "auth_url": url,
                                "instructions": "Open the URL in a browser, authorize, then copy the redirect URL and run step 2"
                            }),
                        );
                    }
                } else {
                    out.print_message(
                        stdout,
                        "Open this URL in a browser on a machine with a display:",
                    );
                    out.print_message(stdout, "");
                    out.print_message(stdout, &format!("  {url}"));
                    out.print_message(stdout, "");
                    out.print_message(
                        stdout,
                        "After authorizing, copy the redirect URL from your browser's address bar",
                    );
                    out.print_message(stdout, "(it will show an error page — that's expected).");
                    out.print_message(stdout, "");
                    out.print_message(stdout, "Then run:");
                    out.print_message(
                        stdout,
                        &format!(
                            "  echo '<redirect-url>' | {}",
                            step_two(username_arg, &app, "-", carried)
                        ),
                    );
                }
            }
            Some(2) => {
                // `auth_url_refusal` has refused a step 2 with no URL or an empty one.
                let url_value = auth_url.unwrap_or_default();

                let redirect_url = if url_value == "-" {
                    match redirect_url_from_stdin() {
                        Ok(url) => url,
                        Err(message) => return Err(refused_argument(&message, out, stderr)),
                    }
                } else {
                    url_value
                };

                let access_token = client
                    .remote_oauth2_step2(&redirect_url, username_arg, &pending_path)
                    .await
                    .inspect_err(|e| name_the_failed_exchange(e, out, stderr))?;
                let signed_in = SignedIn {
                    client: &client,
                    cfg,
                    access_token,
                    owner: named,
                    with_status: false,
                };
                report_sign_in(signed_in, flags, out, stdout, stderr).await?;
            }
            None => {
                // Unreachable in practice: when `--step` is omitted and
                // `--auth-url` is also omitted, `effective_step` is set
                // to `Some(1)` above; when `--auth-url` is given without
                // `--step`, clap rejects it via `requires = "step"`.
                return Err(Error::auth("--no-browser requires --step 1 or --step 2").into());
            }
            _ => unreachable!("clap value_parser restricts to 1..=2"),
        }
    }
    Ok(())
}

const OAUTH2_SUCCESS: &str = "OAuth2 authentication successful!";

/// A sign-in that saved its token and has yet to be reported.
struct SignedIn<'a> {
    client: &'a Client,
    cfg: &'a Config,
    access_token: String,
    owner: Option<Named>,
    /// Whether the success document carries `status`, as the interactive
    /// flow's does.
    with_status: bool,
}

/// Changes the owner record as `--owner` says, or asks who owns the app, and
/// prints what the sign-in ends with.
async fn report_sign_in(
    signed_in: SignedIn<'_>,
    flags: AuthGlobalFlags,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> CommandResult<()> {
    let SignedIn {
        client,
        cfg,
        access_token,
        owner: named,
        with_status,
    } = signed_in;
    let success = format!("\x1b[32m{OAUTH2_SUCCESS}\x1b[0m");
    let print_success = |stdout: &mut dyn Write| {
        if with_status {
            out.print_ok_message(stdout, &success);
        } else {
            out.print_message(stdout, &success);
        }
    };
    let text = !out.format.is_structured();
    // Text says the sign-in worked before it says anything about the owner; a
    // structured run has one document, which carries the owner.
    if text {
        print_success(stdout);
    }
    let changed = match &named {
        Some(named) => {
            let (change, app) =
                owner::record_for_login(client, cfg, out, &access_token, named).await?;
            out.info(stderr, &change.line(&app));
            Some(change)
        }
        None => ask_who_owns(client, &access_token, flags, out, stderr)
            .await
            .map(OwnerChange::Recorded),
    };
    if !text {
        match changed {
            Some(change) => {
                let mut document = json!({"message": OAUTH2_SUCCESS});
                change.add_to(&mut document);
                out.print_success(stdout, &document);
            }
            None => print_success(stdout),
        }
    }
    Ok(())
}

/// Asks whether the account that signed in owns the app, when the run may
/// stop to ask. The question is `xr`'s own, so nothing here fails the sign-in.
async fn ask_who_owns(
    client: &Client,
    access_token: &str,
    flags: AuthGlobalFlags,
    out: &OutputConfig,
    stderr: &mut dyn Write,
) -> Option<StoredAccountEntry> {
    let can_prompt = is_interactive(flags.no_interactive, flags.quiet);
    let (app, keys, user_id, account) = {
        let auth = client.auth().await.ok()?;
        let login = owner::saved_login(&auth.token_store, access_token)?;
        let user_id = login.user_id?;
        let keys = owner::keys_of(&auth.token_store, &login.app).ok()?;
        let account = owner::account_entry(&auth.token_store, &user_id);
        (login.app, keys, user_id, account)
    };
    let named_as = match client.get_me().stored_credential().await {
        Ok(Some(found)) if found.user_id.as_deref() == Some(user_id.as_str()) => "me".to_string(),
        _ => user_id.clone(),
    };
    let question = owner::Question {
        app,
        keys,
        user_id,
        account,
        named_as,
        prices: out.cost.owned_price_amounts(),
    };
    let mut auth = client.auth().await.ok()?;
    auth.update_app_owners(|owners| {
        Ok(owner::ask(
            owners,
            question,
            can_prompt,
            out,
            &mut std::io::stdin().lock(),
            stderr,
        ))
    })
    .ok()
    .flatten()
}

/// `--owner`'s value read into the account it names, `None` without the flag.
pub(super) fn named_owner(given: Option<String>) -> std::result::Result<Option<Named>, Error> {
    let Some(given) = given else {
        return Ok(None);
    };
    let arg = OwnerArg::parse(&given)?;
    Ok(Some(Named { arg, given }))
}

/// An input the command refused: a refusal, or under `--dry-run` the answer
/// that says so.
pub(super) fn refused_input(dry_run: bool, ctx: serde_json::Value, error: Error) -> Failure {
    if dry_run {
        Failure::DryRunInvalid { ctx, error }
    } else {
        Failure::refused(error)
    }
}

/// Whether the sign-in runs the no-browser flow: it was asked for, a typed
/// `--step` names it, or stdout is no terminal. Opening a browser nobody can
/// see (a piped run, CI, an agent harness) would strand the flow, so the
/// auth URL goes to stdout instead.
fn runs_no_browser_flow(no_browser: bool, step: Option<u8>, stdout_is_terminal: bool) -> bool {
    no_browser || step.is_some() || !stdout_is_terminal
}

/// What a dry run of `xr auth oauth2` knows of the run it stands for.
struct DryRun<'a> {
    cfg: &'a Config,
    auth: Auth,
    app_explicit: bool,
    headless: bool,
    step: Option<u8>,
    auth_url: Option<&'a str>,
    /// Whether the real sign-in would exchange a code, which is when it looks
    /// the account up and records an owner.
    exchanges_a_code: bool,
    /// The name the caller gave the login, which skips the account lookup.
    label: Option<String>,
    owner: Option<Named>,
    /// The refusal of `--owner` beside `--step 1`.
    step_one_owner: Option<ErrorBody>,
    /// What the headless flow refuses about `--auth-url` itself.
    refused: Option<String>,
    ctx: serde_json::Value,
    invocation: &'a [String],
}

/// Answers a dry run of `xr auth oauth2` with the verdict the real run
/// reaches, from the arguments, the environment, the store, and the saved
/// flow, in the order the real run checks them. Nothing is sent, and the one
/// file the checks create is the store probe's empty temp file, removed at once.
///
/// On a terminal a person pastes the URL when the real run asks for it, so
/// there is nothing to read yet and the checks of its contents are left out;
/// piped stdin is read as the real run reads it.
async fn dry_run_answer(
    plan: DryRun<'_>,
    out: &OutputConfig,
    stdout: &mut dyn Write,
) -> CommandResult<()> {
    let DryRun {
        cfg,
        auth,
        app_explicit,
        headless,
        step,
        auth_url,
        exchanges_a_code,
        label,
        owner: named,
        step_one_owner,
        refused,
        mut ctx,
        invocation,
    } = plan;
    if let Some(message) = refused {
        out.print_dry_run_invalid_args(stdout, &ctx, &message, " ", OAUTH2_COMMAND);
        return Ok(());
    }
    if let Some(body) = step_one_owner {
        out.print_dry_run_error_body(stdout, &ctx, body);
        return Ok(());
    }
    if let Err(error) = auth.token_store.refuse_unless_writable() {
        return Err(Failure::DryRunRefusal { ctx, error });
    }
    if named.is_some()
        && let Err(error) = auth.app_owners().refuse_unless_writable()
    {
        return Err(Failure::DryRunRefusal { ctx, error });
    }
    let step2 = headless && step == Some(2);
    match auth.token_store.refuse_if_app_missing(auth.app_name()) {
        Err(error) if !step2 => return Err(Failure::DryRunRefusal { ctx, error }),
        Err(_) => {}
        Ok(()) => {
            if let Some(body) = client_credentials_missing(&auth, app_explicit, invocation, out) {
                out.print_dry_run_error_body(stdout, &ctx, body);
                return Ok(());
            }
        }
    }
    if step2 {
        let redirect_url = match auth_url {
            Some("-") if std::io::stdin().is_terminal() => None,
            Some("-") => match redirect_url_from_stdin() {
                Ok(url) => Some(url),
                Err(message) => {
                    out.print_dry_run_invalid_args(stdout, &ctx, &message, " ", OAUTH2_COMMAND);
                    return Ok(());
                }
            },
            other => other.map(str::to_string),
        };
        let pending_path = xdk::auth::pending::pending_path_for_store(&auth.token_store.file_path);
        if let Err(error) = auth.check_remote_oauth2_step2(redirect_url.as_deref(), &pending_path) {
            return Err(Failure::DryRunRefusal { ctx, error });
        }
    } else if headless {
        let pending_path = xdk::auth::pending::pending_path_for_store(&auth.token_store.file_path);
        if let Err(error) = auth.check_remote_oauth2_step1(&pending_path) {
            return Err(Failure::DryRunRefusal { ctx, error });
        }
    }
    let client = make_client(cfg, auth)?;
    let mut quoted = Vec::new();
    if exchanges_a_code && label.is_none() {
        quoted.extend(client.get_me().quote().await.ok());
    }
    if let Some(named) = &named {
        // `me` can take a lookup of its own: under a named login, which the
        // sign-in does not look up, and again when the sign-in's lookup fails.
        let mut me_lookup = client.get_me();
        if let Some(label) = label {
            me_lookup = me_lookup.username(label);
        }
        let lookup = owner::planned(&mut ctx, &client, named, None, Some(me_lookup), false).await?;
        quoted.extend(lookup.filter(|_| exchanges_a_code));
    }
    out.cost.quote(&quoted, out).await;
    out.print_dry_run(stdout, true, 0, &ctx);
    Ok(())
}

/// Tells a person what X's answer is an answer to. An API error prints as the
/// response body alone, and a sign-in's caller never named the endpoint.
fn name_the_failed_exchange(error: &Error, out: &OutputConfig, stderr: &mut dyn Write) {
    if error.is_api() {
        out.error_context(
            stderr,
            "The token endpoint's answer ended the sign-in. It answered:",
        );
    }
}

/// The redirect URL `--auth-url -` reads from stdin, or the sentence that
/// refuses what it read.
fn redirect_url_from_stdin() -> Result<String, String> {
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|e| format!("Failed to read redirect URL from stdin: {e}."))?;
    let url = line.trim();
    if url.is_empty() {
        return Err("No redirect URL provided on stdin. \
                    Pipe the URL or paste it and press Enter."
            .to_string());
    }
    Ok(url.to_string())
}

/// What the headless flow refuses about `--auth-url` itself, before any stdin
/// is read or any saved flow is loaded, so a dry run can say it too. An empty
/// value is a missing one, as an empty line on stdin is.
fn auth_url_refusal(step: Option<u8>, auth_url: Option<&str>) -> Option<&'static str> {
    match (step, auth_url) {
        (Some(1), Some(_)) => Some("--auth-url is only used with --step 2, not --step 1."),
        (Some(2), None) => Some(
            "--auth-url is required for step 2. Pass the redirect URL from your browser, \
             or use --auth-url - to read from stdin.",
        ),
        (Some(2), Some(url)) if url.trim().is_empty() => Some(
            "--auth-url is empty. Pass the redirect URL from your browser, \
             or use --auth-url - to read from stdin.",
        ),
        _ => None,
    }
}

/// Refuses an argument of `xr auth oauth2`: a usage error, closing on the
/// command's help. `xr` parses its own arguments, so the library has no part in
/// this one.
fn refused_argument(message: &str, out: &OutputConfig, stderr: &mut dyn Write) -> Failure {
    out.print_invalid_args(stderr, message, " ", OAUTH2_COMMAND);
    Failure::Emitted {
        exit_code: EXIT_USAGE_ERROR,
    }
}

/// Step 2 of the headless sign-in, reading the redirect URL from `auth_url`.
/// Step 1 saves neither the login's name nor the app, so each comes back
/// here: without the name the login is stored under its username, and
/// without the app step 2 refuses another app's pending state. `--owner`
/// records nothing until step 2 completes, so it comes back too.
fn step_two(login: &str, app: &str, auth_url: &str, owner: Option<&str>) -> String {
    let mut command = "xr auth oauth2".to_string();
    if !login.is_empty() {
        command.push(' ');
        command.push_str(&shell_word(login));
    }
    command.push_str(" --no-browser --step 2 --auth-url ");
    command.push_str(auth_url);
    if !app.is_empty() {
        command.push_str(" --app ");
        command.push_str(&quote_app_name(app));
    }
    if let Some(owner) = owner {
        command.push_str(" --owner ");
        command.push_str(&shell_word(owner));
    }
    command
}

/// Arguments of `xr auth oauth1`: the consumer key/secret pair identifying the
/// app, the access token/secret pair identifying the user, and the account to
/// record as the app's owner.
pub(super) struct Oauth1Args {
    pub(super) consumer_key: String,
    pub(super) consumer_secret: SecretArg,
    pub(super) access_token: SecretArg,
    pub(super) token_secret: SecretArg,
    pub(super) owner: Option<String>,
}

const OAUTH1_SUCCESS: &str = "OAuth1 credentials saved successfully!";

pub(super) async fn oauth1(
    args: Oauth1Args,
    mut auth: Auth,
    cfg: &Config,
    flags: AuthGlobalFlags,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> CommandResult<()> {
    let Oauth1Args {
        consumer_key,
        consumer_secret,
        access_token,
        token_secret,
        owner: given,
    } = args;
    let AuthGlobalFlags { dry_run, .. } = flags;
    let [consumer_secret, access_token, token_secret] =
        secret::resolve_from_process([consumer_secret, access_token, token_secret])
            .map_err(|e| e.report("xr auth oauth1", out, stderr))?
            .map(Option::unwrap_or_default);
    let mut ctx = json!({"command": "auth-oauth1"});
    let named = match named_owner(given) {
        Ok(named) => named,
        Err(error) => return Err(refused_input(dry_run, ctx, error)),
    };
    // An owner that could not be recorded is refused before the pair is saved.
    if named.is_some()
        && let Err(error) = auth.app_owners().refuse_unless_writable()
    {
        return Err(if dry_run {
            Failure::DryRunRefusal { ctx, error }
        } else {
            error.into()
        });
    }
    // Multi-app save: OAuth1 tokens go to the active app (set by `--app NAME`,
    // or the default). `save_oauth1_tokens` takes no app name and writes the
    // default app: saving through it, `xr auth oauth1 --app NAME …` would
    // silently overwrite the default app's OAuth1 pair instead of populating NAME.
    let candidate = auth.app_name().to_string();
    // Auto-default the first signed-in app so the user does not
    // need an explicit `xr auth default <name>` follow-up.
    let save = |store: &mut TokenStore| {
        store.save_oauth1_tokens_for_app(
            &candidate,
            &access_token,
            &token_secret,
            &consumer_key,
            &consumer_secret,
        )?;
        store.promote_to_default_if_first_credentialed(&candidate)
    };
    if dry_run {
        let Some(named) = &named else {
            return rehearsed(&auth.token_store, save, ctx, out, stdout);
        };
        if let Err(error) = auth.token_store.rehearse(save) {
            return Err(Failure::DryRunRefusal { ctx, error });
        }
        let client = make_client(cfg, auth)?;
        // The pair this run would store holds no id yet, so `me` takes a
        // lookup under it.
        let under_the_pair = CommonFlags {
            auth_type: Some("oauth1".to_string()),
            username: None,
            trace: false,
        };
        let me_lookup = with_flags(client.get_me(), &under_the_pair, None);
        let lookup = owner::planned(&mut ctx, &client, named, None, Some(me_lookup), false).await?;
        let quoted: Vec<_> = lookup.into_iter().collect();
        out.cost.quote(&quoted, out).await;
        out.print_dry_run(stdout, true, 0, &ctx);
        return Ok(());
    }
    let app = auth.token_store.get_active_app_name(&candidate).to_string();
    let before = owner::keys_now(&auth.token_store, &app);
    save(&mut auth.token_store)?;
    let success = format!("\x1b[32m{OAUTH1_SUCCESS}\x1b[0m");
    let Some(named) = named else {
        out.print_message(stdout, &success);
        owner::warn_if_left_behind(&auth, &app, &before, "consumer key", out, stderr);
        return Ok(());
    };
    let text = !out.format.is_structured();
    if text {
        out.print_message(stdout, &success);
    }
    let client = make_client(cfg, auth)?;
    let change = owner::record_for_pair(&client, cfg, &app, &named).await?;
    if text {
        out.info(stderr, &change.line(&app));
    } else {
        let mut document = json!({"message": OAUTH1_SUCCESS});
        change.add_to(&mut document);
        out.print_success(stdout, &document);
    }
    Ok(())
}

pub(super) fn bearer(bearer_token: SecretArg, ctx: AuthCtx<'_>) -> CommandResult<()> {
    let AuthCtx {
        auth,
        flags,
        out,
        stdout,
        stderr,
    } = ctx;
    let AuthGlobalFlags { dry_run, .. } = flags;
    let [bearer_token] = secret::resolve_from_process([bearer_token])
        .map_err(|e| e.report("xr auth app", out, stderr))?
        .map(Option::unwrap_or_default);
    // Multi-app save: the bearer goes to the active app (set by `--app NAME`,
    // or the default). `save_bearer_token` takes no app name and writes the
    // default app: saving through it, `xr auth app --bearer-token … --app NAME`
    // would silently overwrite the default app's bearer instead of populating
    // NAME's entry.
    let candidate = auth.app_name().to_string();
    let save = |store: &mut TokenStore| {
        store.save_bearer_token_for_app(&candidate, &bearer_token)?;
        store.promote_to_default_if_first_credentialed(&candidate)
    };
    if dry_run {
        return rehearsed(
            &auth.token_store,
            save,
            json!({"command": "auth-app"}),
            out,
            stdout,
        );
    }
    save(&mut auth.token_store)?;
    out.print_ok_message(stdout, "\x1b[32mApp authentication successful!\x1b[0m");
    Ok(())
}

/// Builds the refusal body when the target app has no client id to sign in
/// with, or `None` when sign-in may proceed.
///
/// The effective client id comes from the [`Auth`] accessor, so `CLIENT_ID`
/// exported in the environment counts regardless of how the app was
/// selected. When another app does carry credentials the hint names it, and
/// runs `invocation` again from its first step under that app; otherwise the
/// hint is registration, whose values only the caller has. `invocation` names
/// `--dry-run` when the run is one, so a dry run's hint reruns the sign-in as
/// a rehearsal.
fn client_credentials_missing(
    auth: &Auth,
    app_explicit: bool,
    invocation: &[String],
    out: &OutputConfig,
) -> Option<ErrorBody> {
    let structured = out.format.is_structured();
    if !auth.client_id().is_empty() {
        return None;
    }
    let target = auth.token_store.get_active_app_name(auth.app_name());
    let credentialed: Vec<String> = auth
        .token_store
        .list_apps()
        .into_iter()
        .filter(|name| name != target)
        .filter(|name| {
            auth.token_store
                .get_app(name)
                .is_some_and(|app| !app.client_id.is_empty())
        })
        .collect();

    let (prose, next_step) = match credentialed.first() {
        Some(alternative) => (
            format!("app {target:?} has no client credentials; app {alternative:?} does."),
            NextStep::select_app_sign_in(invocation, structured, alternative),
        ),
        None => (
            if app_explicit {
                format!("app {target:?} has no client credentials.")
            } else {
                "no app carries client credentials.".to_string()
            },
            NextStep::register_app(),
        ),
    };
    let next_step = out.carry(next_step);
    // The text derives from the built value, so the prose and the
    // machine-readable step cannot name different commands.
    let message = match next_step.display_invocation() {
        Some(invocation) => format!("{prose} Run: {invocation}"),
        None => prose,
    };

    Some(ErrorBody {
        reason: Reason::ClientCredentialsMissing,
        exit_code: EXIT_USAGE_ERROR,
        message: Some(message),
        app: (!target.is_empty()).then(|| target.to_string()),
        next_step: Some(next_step),
        ..ErrorBody::default()
    })
}

#[cfg(test)]
mod tests {
    use super::{runs_no_browser_flow, step_two};

    #[test]
    fn a_typed_step_names_the_no_browser_flow_on_a_terminal() {
        assert!(runs_no_browser_flow(false, Some(1), true));
        assert!(runs_no_browser_flow(false, Some(2), true));
    }

    #[test]
    fn step_two_carries_the_name_and_app_step_one_was_given() {
        assert_eq!(
            step_two("", "", "-", None),
            "xr auth oauth2 --no-browser --step 2 --auth-url -"
        );
        assert_eq!(
            step_two("work", "side project", "<redirect-url>", Some("@jack")),
            "xr auth oauth2 work --no-browser --step 2 --auth-url <redirect-url> --app 'side project' \
             --owner @jack"
        );
    }
}
