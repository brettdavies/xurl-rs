//! One request, its dry run, and its confirmation.

use std::io::{IsTerminal, Write};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use super::{Checked, GlobalFlags, Invalid, Run, make_client, sent};
use crate::cli::CommonFlags;
use crate::cli::envelope::DryRunAuth;
use crate::cli::failure::{CommandResult, Failure};
use crate::cli::output::OutputConfig;
use xdk::api::auth_matrix::WireScheme;
use xdk::api::pricing::RequestUnits;
use xdk::api::{AuthPreflight, Call, Client};
use xdk::error::{Error, Result};

/// Returns true when the active session is a real interactive terminal.
///
/// Used to gate the confirmation prompt so it never fires under `--no-interactive`,
/// when stdin/stderr are not TTYs (piped runs, CI), or when `--quiet` is set.
pub(super) fn is_interactive(no_interactive: bool, quiet: bool) -> bool {
    !no_interactive && !quiet && std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// Confirms a destructive op interactively via stdin.
///
/// Writes the prompt with `[y/N]` to stderr, reads one line from stdin,
/// returns `Ok(true)` on a `y`/`yes` answer (case-insensitive), `Ok(false)`
/// otherwise (including EOF). `Err` only on IO failure.
///
/// Stays dialoguer-free so the binary doesn't carry an interactive prompt
/// library dependency — gating already happens in [`is_interactive`].
fn confirm_destructive(prompt: &str) -> Result<bool> {
    use std::io::{BufRead, Write as _};
    let stderr = std::io::stderr();
    let mut handle = stderr.lock();
    write!(handle, "{prompt} [y/N]: ")
        .map_err(|e| Error::io(format!("confirmation prompt failed: {e}")))?;
    handle
        .flush()
        .map_err(|e| Error::io(format!("confirmation prompt failed: {e}")))?;
    drop(handle);

    let stdin = std::io::stdin();
    let mut line = String::new();
    match stdin.lock().read_line(&mut line) {
        Err(_) => return Ok(false),
        Ok(0) => {
            let _ = writeln!(std::io::stderr());
        }
        Ok(_) => {}
    }
    let answer = line.trim().to_ascii_lowercase();
    Ok(matches!(answer.as_str(), "y" | "yes"))
}

/// The dry-run context of a destructive command: `ctx`, with
/// `confirmation_required` set when the invocation carries no `--force`.
///
/// `--dry-run` is answered before the confirmation gate, since nothing can be
/// destroyed under it. The key tells the caller that the same invocation
/// without the flag would stop to ask.
pub(super) fn destructive_dry_run_context(
    mut ctx: serde_json::Value,
    force: bool,
) -> serde_json::Value {
    if !force {
        ctx["confirmation_required"] = json!(true);
    }
    ctx
}

/// Gates a destructive op on `--force` / TTY confirmation: `Ok` to go ahead,
/// the `confirmation-required` refusal, carrying `ctx`, when nobody can be
/// asked, and the declined stop, carrying `ctx`, when the person answered no.
///
/// Callers answer `--dry-run` before they reach this gate.
///
/// Rules:
/// - `--force` → proceed.
/// - `--no-interactive` without `--force` → confirmation required.
/// - Interactive terminal without `--force` → ask on stdin.
pub(super) fn gate_destructive(
    force: bool,
    no_interactive: bool,
    quiet: bool,
    prompt: &str,
    ctx: &serde_json::Value,
) -> CommandResult<()> {
    if force {
        return Ok(());
    }
    if no_interactive || !is_interactive(no_interactive, quiet) {
        return Err(Failure::Unconfirmed(ctx.clone()));
    }
    if confirm_destructive(prompt)? {
        Ok(())
    } else {
        Err(Failure::Declined(ctx.clone()))
    }
}

/// What a destructive request asks before it goes out. It asks once the
/// request's inputs and credentials are known to serve, so the `--force`
/// invocation a refusal hands out is one that then runs.
#[derive(Clone, Copy)]
pub(super) struct Confirm<'a> {
    pub(super) force: bool,
    pub(super) prompt: &'a str,
}

impl Confirm<'_> {
    /// `Ok` when the real run goes ahead; otherwise the stop
    /// [`gate_destructive`] names. The stop carries `ctx` and the app whose
    /// stored credential the request would go out under, so the `--force`
    /// invocation a refusal hands out acts on that app wherever it runs,
    /// whether `--app`, `XURL_APP`, or the store's default chose it.
    pub(super) fn gate(
        self,
        flags: &GlobalFlags,
        ctx: &serde_json::Value,
        credential: Option<&AuthPreflight>,
    ) -> CommandResult<()> {
        let mut ctx = ctx.clone();
        if let Some(app) = credential.and_then(|found| found.app.as_deref()) {
            ctx["app"] = json!(app);
        }
        gate_destructive(
            self.force,
            flags.no_interactive,
            flags.quiet,
            self.prompt,
            &ctx,
        )
    }
}

/// One request's credential, read without sending the request.
pub(super) type Credential = Result<Option<AuthPreflight>>;

/// A dry run under way: the context its envelope carries, the reason its
/// inputs were refused, when they were, and for a destructive command whether
/// `--force` was given.
pub(super) struct DryRun {
    ctx: serde_json::Value,
    invalid: Option<Invalid>,
    forced: Option<bool>,
}

/// A dry-run context without the keys the command left unset, so an unset
/// flag is absent rather than `null`.
pub(super) fn without_unset(mut ctx: serde_json::Value) -> serde_json::Value {
    if let Some(keys) = ctx.as_object_mut() {
        keys.retain(|_, value| !value.is_null());
    }
    ctx
}

/// One request a command would send: the credential it would go out under and
/// what it could bill.
pub(super) struct Planned {
    pub(super) credential: Credential,
    quote: Vec<RequestUnits>,
}

impl Planned {
    pub(super) fn new(credential: Credential, quote: Vec<RequestUnits>) -> Self {
        Self { credential, quote }
    }

    /// The request `call` would send.
    pub(super) async fn of<T: DeserializeOwned>(call: &Call<T>) -> Self {
        Self::new(
            call.auth_preflight().await,
            call.quote().await.ok().into_iter().collect(),
        )
    }
}

impl DryRun {
    /// The dry run of a command with no inputs to check offline.
    pub(super) fn new(ctx: serde_json::Value) -> Self {
        Self {
            ctx,
            invalid: None,
            forced: None,
        }
    }

    /// The dry run of `call`, whose page size it reports as `max_results`:
    /// the size the request sends, after the command's bounds and the
    /// endpoint's have moved the one asked for.
    pub(super) fn sending<T>(mut self, call: &Call<T>) -> Self {
        if let Some(size) = call
            .query_value("max_results")
            .and_then(|size| size.parse::<i64>().ok())
        {
            self.ctx["max_results"] = json!(size);
        }
        self
    }

    /// The dry run of a command that asks `confirm` first. Its answer says
    /// the real run would ask only when the real run gets as far as asking.
    pub(super) fn confirming(mut self, confirm: Option<Confirm<'_>>) -> Self {
        self.forced = confirm.map(|confirm| confirm.force);
        self
    }

    /// Prints the answer. `would_succeed` is whether the inputs were valid
    /// and every request the command would send finds a credential.
    ///
    /// `planned` holds one entry per request, in the order the real run sends
    /// them. The last is the request that does the command's work, and its
    /// credential is the one the `auth` key reports. Whether X still honors
    /// that credential is left to a real request. An answer that would
    /// succeed carries what the requests could cost.
    ///
    /// A refusal goes back to the runner, which prints it with the step the
    /// real run would carry: invalid inputs as [`Failure::DryRunInvalid`],
    /// a credential refusal as [`Failure::DryRunRefusal`].
    pub(super) async fn answer(
        self,
        out: &OutputConfig,
        stdout: &mut dyn Write,
        planned: impl IntoIterator<Item = Planned>,
    ) -> CommandResult<()> {
        let Self {
            mut ctx,
            invalid,
            forced,
        } = self;
        if let Some(invalid) = invalid {
            return Err(Failure::DryRunInvalid {
                ctx,
                error: invalid.into(),
            });
        }
        let mut reported = None;
        let mut quoted = Vec::new();
        for Planned { credential, quote } in planned {
            match credential {
                Ok(found) => reported = found,
                Err(error) => return Err(Failure::DryRunRefusal { ctx, error }),
            }
            quoted.extend(quote);
        }
        if let Some(found) = reported {
            ctx["auth"] = credential_value(&found);
        }
        if let Some(force) = forced {
            ctx = destructive_dry_run_context(ctx, force);
        }
        out.cost.quote(&quoted, out).await;
        out.print_dry_run(stdout, true, 0, &ctx);
        Ok(())
    }
}

/// The `auth` object of a dry-run envelope.
fn credential_value(found: &AuthPreflight) -> serde_json::Value {
    let login =
        (found.scheme == WireScheme::OAuth2).then(|| (found.username.clone(), found.token_expired));
    let auth = DryRunAuth::new(found.scheme.as_wire(), found.app.clone(), login);
    serde_json::to_value(auth).unwrap_or_default()
}

/// Checks a write's inputs: `validator` answers `Ok(())` or the refusal,
/// which names the input it refused.
///
/// A real run with invalid inputs is refused here and one with valid inputs
/// gets `None`. A dry run gets its [`DryRun`] either way, and carries a
/// refusal to its answer as `would_succeed: false` with the reason.
pub(super) fn dry_run_or_validate(
    dry_run: bool,
    ctx: serde_json::Value,
    validator: impl FnOnce() -> Checked,
) -> CommandResult<Option<DryRun>> {
    let invalid = validator().err();
    if dry_run {
        return Ok(Some(DryRun {
            ctx,
            invalid,
            forced: None,
        }));
    }
    match invalid {
        Some(invalid) => Err(Failure::refused(invalid.into())),
        None => Ok(None),
    }
}

/// Sends `call` and prints its typed response. Under `--dry-run` nothing is
/// sent, and the answer names the credential the call would go out with.
pub(super) async fn send_or_report<T>(
    out: &OutputConfig,
    stdout: &mut dyn Write,
    dry_run: Option<DryRun>,
    call: Call<T>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned,
{
    if let Some(dry_run) = dry_run {
        let planned = Planned::of(&call).await;
        return dry_run.sending(&call).answer(out, stdout, [planned]).await;
    }
    Ok(print_typed(out, stdout, &sent::send(call).await?)?)
}

/// Sends the one request `build` makes once `validator` passes its inputs,
/// and prints the typed response; under `--dry-run` it answers with `ctx`
/// and sends nothing.
pub(super) async fn send_validated<T>(
    run: Run<'_>,
    ctx: serde_json::Value,
    validator: impl FnOnce() -> Checked,
    common: &CommonFlags,
    build: impl FnOnce(&Client) -> Call<T>,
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
    let call = with_flags(build(&client), common, None);
    send_or_report(out, stdout, dry_run, call).await?;
    Ok(())
}

/// [`send_validated`] for a request that destroys something: once the inputs
/// and the credential check out, it asks `prompt` unless `force`, and refuses
/// under `--no-interactive` without it. A dry run says whether the real run
/// would ask, when the real run would get as far as asking.
pub(super) async fn send_confirmed<T>(
    run: Run<'_>,
    ctx: serde_json::Value,
    prompt: &str,
    force: bool,
    validator: impl FnOnce() -> Checked,
    common: &CommonFlags,
    build: impl FnOnce(&Client) -> Call<T>,
) -> CommandResult<()>
where
    T: Serialize + DeserializeOwned,
{
    let confirm = Confirm { force, prompt };
    let Run {
        cfg,
        auth,
        flags,
        out,
        stdout,
        ..
    } = run;
    let dry_run = dry_run_or_validate(flags.dry_run, ctx.clone(), validator)?
        .map(|dry_run| dry_run.confirming(Some(confirm)));
    let client = make_client(cfg, auth)?;
    let call = with_flags(build(&client), common, None);
    if dry_run.is_none() {
        let credential = call.auth_preflight().await?;
        confirm.gate(&flags, &ctx, credential.as_ref())?;
    }
    send_or_report(out, stdout, dry_run, call).await
}

/// Converts a typed response to Value and prints it.
pub(super) fn print_typed<T: Serialize>(
    out: &OutputConfig,
    stdout: &mut dyn Write,
    response: &T,
) -> Result<()> {
    let value = serde_json::to_value(response)?;
    out.print_response(stdout, &value);
    Ok(())
}

/// Applies the shared per-command flags to a call: `--auth`, `--username`,
/// `--trace`, and the resolved cursor.
pub(super) fn with_flags<T: DeserializeOwned>(
    call: Call<T>,
    common: &CommonFlags,
    cursor: Option<&str>,
) -> Call<T> {
    let mut call = call.trace(common.trace);
    if let Some(auth_type) = &common.auth_type {
        call = call.auth_wire_unchecked(auth_type.clone());
    }
    if let Some(username) = &common.username {
        call = call.username(username.clone());
    }
    if let Some(cursor) = cursor {
        call = call.pagination_token(cursor);
    }
    call
}
