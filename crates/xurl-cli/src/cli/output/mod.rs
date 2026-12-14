//! Output formatting helpers for `--output`, `--quiet`, `--color`, and
//! `NO_COLOR` support.
//!
//! `OutputConfig` is a pure `Send + Sync + Clone` configuration object — it
//! owns no I/O handles. Print methods accept `&mut dyn Write` at the call site
//! so the same config can drive real stdout, real stderr, or a captured
//! `Vec<u8>` in library tests.
//!
//! Nothing under `src/` outside `src/cli/` writes to a terminal: library
//! code routes its diagnostics through `tracing` events that the
//! `Diagnostics` subscriber renders, and every printed line goes through one
//! of [`OutputConfig`]'s methods. `scripts/lint-stdio.sh` enforces both.

mod cost;
mod delimited;
mod diagnostics;
mod dry_run;
mod format;
mod message;
mod thread;
mod validation;
mod warnings;
pub(crate) use validation::{account_rule, host_account_rule};

pub use cost::Ledger;
pub(crate) use diagnostics::Diagnostics;
pub(crate) use thread::thread_warnings;
pub(crate) use validation::user_search_rule;
pub use warnings::WarningLog;

use std::io::{IsTerminal, Write};

use clap::ValueEnum;
use serde_json::Value;

use crate::cli::ColorChoice;
use crate::cli::envelope::{DryRunAuth, Envelope, ErrorBody, Reason};
use crate::cli::rerun::FormatSpelling;
use delimited::write_flattened;
use xdk::error::Error;

/// The `target` of a warning the binary raises, which has no `tracing` target
/// to report.
const BINARY_WARNING_TARGET: &str = "xr";

/// What a run says when the person answers no at a destructive command's
/// prompt: the text line, and the `message` of the structured document.
const DECLINED_LINE: &str = "Cancelled: nothing was changed.";
const DECLINED_MESSAGE: &str = "cancelled at the prompt";

/// The `confirmation-required` refusal's sentence. The `message` of its
/// document leaves the command to the `command` key; its text line names the
/// command between the two parts.
const CONFIRMATION_REQUIRED: &str = "confirmation required";
const CONFIRMATION_HOW: &str = "pass --force or run interactively";

/// `text` that came from outside `xr`, such as a name X sent or the rate
/// card, with its control characters blanked so a terminal line holds them.
pub(crate) fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Output format for machine/human consumption.
#[derive(Clone, Debug, ValueEnum, PartialEq, Eq)]
pub enum OutputFormat {
    /// Default: colored, human-readable
    Text,
    /// Machine-readable JSON, no color
    Json,
    /// JSON Lines (useful for streaming)
    Jsonl,
    /// Newline-delimited JSON; alias of `jsonl`. Same wire shape, different name.
    Ndjson,
    /// YAML document (best-effort serialization of the JSON shape).
    #[value(alias = "yml")]
    Yaml,
    /// Comma-separated values (best-effort flattening of the top-level shape).
    Csv,
    /// Tab-separated values (best-effort flattening of the top-level shape).
    Tsv,
}

impl OutputFormat {
    /// Returns true for every machine-readable format. Equivalent to
    /// `*self != OutputFormat::Text`. Used by stderr-emitter methods
    /// (`info`, `status`, `warning`, `verbose`, `progress`) to suppress
    /// human-targeted chatter under any structured mode.
    #[must_use]
    pub fn is_structured(&self) -> bool {
        !matches!(self, OutputFormat::Text)
    }
}

/// Output configuration threaded through command handlers.
///
/// `OutputConfig` holds no I/O handles, which keeps it `Send + Sync + Clone`,
/// as the async `Client` requires. Its settings do not change once the runner
/// has built it; the one state its clones share is [`Self::warnings`].
///
/// `use_color` is the resolved color decision after combining `--color`, the
/// `NO_COLOR` env var, and stderr's TTY-ness. `no_color` is preserved as the
/// negation (`!use_color`) for source-compatibility with existing call sites
/// and tests that constructed `OutputConfig { … }` directly.
///
/// `raw` (from `--raw`) forces compact JSON (no pretty-printing) and strips
/// ANSI styling from text output. Useful for pipelines that line-buffer.
///
/// # Example
///
/// ```rust,no_run
/// use xurl::cli::ColorChoice;
/// use xurl::cli::output::{OutputConfig, OutputFormat};
///
/// let cfg = OutputConfig::new(OutputFormat::Json, false, false, ColorChoice::Never);
///
/// let mut buf: Vec<u8> = Vec::new();
/// let payload = serde_json::json!({ "status": "ok" });
/// cfg.print_response(&mut buf, &payload);
///
/// let rendered = String::from_utf8(buf).unwrap();
/// assert!(rendered.contains("\"status\""));
/// ```
#[derive(Clone, Debug)]
pub struct OutputConfig {
    /// Resolved output format from `--output` / `--json` / `--jsonl` /
    /// `XURL_OUTPUT`.
    pub format: OutputFormat,
    /// Suppress non-essential human chatter (`--quiet` / `XURL_QUIET`).
    pub quiet: bool,
    /// Negation of [`Self::use_color`], kept for source compatibility with
    /// call sites that pattern-match on the negative form.
    pub no_color: bool,
    /// Resolved color decision after combining `--color`, `NO_COLOR`, and
    /// stderr's TTY-ness. The single source of truth for "should I emit
    /// ANSI escapes".
    pub use_color: bool,
    /// Enable verbose request/response logging
    /// (`--verbose` / `-v` / `XURL_VERBOSE`).
    pub verbose: bool,
    /// Emit unstyled, compact output (`--raw` / `XURL_RAW`). Strips ANSI in
    /// text mode and forces compact JSON in machine modes.
    pub raw: bool,
    /// Set when the user passed `--no-interactive` (or `XURL_NO_INTERACTIVE`).
    ///
    /// Routed into `OutputConfig` so call sites that prompt can ask
    /// [`Self::is_interactive_terminal`] without re-reading the parsed `Cli`
    /// struct. Constructors default this to `false`; the runner sets it via
    /// [`Self::with_no_interactive`] right after construction.
    pub no_interactive: bool,
    /// The `xr schema` invocation that describes the running command's
    /// response, when the command has one. A dry run's envelope carries it as
    /// `response_schema`. The runner sets it via
    /// [`Self::with_response_schema`] once the command is parsed.
    pub response_schema: Option<String>,
    /// The app name `XURL_APP` gave when it is the name the run uses, so a
    /// refusal of that name says where it came from. The runner sets it via
    /// [`Self::with_app_from_env`].
    pub app_from_env: Option<String>,
    /// How the run's flags spelled `format`, which a step repeats. The runner sets it via
    /// [`Self::with_format_spelling`].
    pub format_spelling: FormatSpelling,
    /// The warnings a structured run has kept for its one document on
    /// stderr, shared by every clone of this config.
    pub warnings: WarningLog,
    /// The requests the run sends and the `cost` it has yet to write, shared
    /// by every clone of this config. The runner sets where it prices from.
    pub cost: Ledger,
}

impl OutputConfig {
    /// Creates an `OutputConfig` from resolved CLI flags, with `raw` off and
    /// no `NO_COLOR` override.
    ///
    /// `use_color` is computed from `color` and `std::io::stderr().is_terminal()`:
    /// - `--color always` overrides the TTY check.
    /// - `--color never` disables color unconditionally.
    /// - `--color auto` enables color only when stderr is a TTY.
    ///
    /// The runner reads `NO_COLOR` from the process and calls
    /// [`new_with_no_color`]; this constructor never consults the environment.
    ///
    /// [`new_with_no_color`]: Self::new_with_no_color
    #[must_use]
    pub fn new(format: OutputFormat, quiet: bool, verbose: bool, color: ColorChoice) -> Self {
        Self::new_with_no_color(format, quiet, verbose, color, false, false)
    }

    /// Prices the run's requests from the rate card at `url`, `None` for
    /// nowhere, which is where a new config leaves them.
    pub(crate) fn with_rates_url(mut self, url: Option<String>) -> Self {
        self.cost = Ledger::fetching_from(url);
        self
    }

    /// The full constructor, with the `raw` flag and the `NO_COLOR` decision
    /// supplied.
    ///
    /// `no_color_env` is `true` when `NO_COLOR` is set to a non-empty value,
    /// which disables colour regardless of `color` (per
    /// <https://no-color.org/>). `raw` forces `use_color = false` and switches
    /// JSON output to compact form. Callers that already resolved their
    /// environment, and tests, pass the flag directly rather than exporting
    /// the variable.
    #[must_use]
    pub fn new_with_no_color(
        format: OutputFormat,
        quiet: bool,
        verbose: bool,
        color: ColorChoice,
        raw: bool,
        no_color_env: bool,
    ) -> Self {
        let use_color = if raw || no_color_env {
            false
        } else {
            match color {
                ColorChoice::Always => true,
                ColorChoice::Never => false,
                ColorChoice::Auto => std::io::stderr().is_terminal(),
            }
        };
        Self {
            format,
            quiet,
            no_color: !use_color,
            use_color,
            verbose,
            raw,
            no_interactive: false,
            response_schema: None,
            app_from_env: None,
            format_spelling: FormatSpelling::default(),
            warnings: WarningLog::default(),
            cost: Default::default(),
        }
    }

    /// Returns a copy of this config with the `no_interactive` field set.
    ///
    /// Used by the runner immediately after construction to thread the parsed
    /// `--no-interactive` (or `XURL_NO_INTERACTIVE`) flag into
    /// [`Self::is_interactive_terminal`].
    #[must_use]
    pub fn with_no_interactive(mut self, no_interactive: bool) -> Self {
        self.no_interactive = no_interactive;
        self
    }

    /// Sets [`Self::response_schema`].
    #[must_use]
    pub fn with_response_schema(mut self, response_schema: Option<String>) -> Self {
        self.response_schema = response_schema;
        self
    }

    /// Sets [`Self::app_from_env`].
    #[must_use]
    pub fn with_app_from_env(mut self, app: Option<String>) -> Self {
        self.app_from_env = app;
        self
    }

    /// Sets [`Self::format_spelling`].
    #[must_use]
    pub fn with_format_spelling(mut self, spelling: FormatSpelling) -> Self {
        self.format_spelling = spelling;
        self
    }

    /// `step` with this run's output format on it: the only way a step reaches
    /// a document.
    #[must_use]
    pub fn carry(&self, step: crate::cli::hints::NextStep) -> crate::cli::rerun::CarriedStep {
        crate::cli::rerun::carry(step, &self.format, self.format_spelling)
    }

    /// `body` with its message saying `XURL_APP` gave the app it refuses, when
    /// it did. Only the refusal of an app the store does not hold carries
    /// `held`, so no other error's message changes.
    fn naming_app_source(&self, mut body: ErrorBody) -> ErrorBody {
        if body.held.is_some()
            && self.app_from_env.is_some()
            && body.value == self.app_from_env
            && let Some(message) = body.message.as_mut()
        {
            message.push_str(" (from XURL_APP)");
        }
        body
    }

    /// `ctx` with `response_schema` added when the running command has a
    /// schema. Both dry-run printers start here, so the text summary and the
    /// envelope carry the same pointer.
    fn with_pointer(&self, ctx: &Value) -> Value {
        let mut ctx = ctx.clone();
        if let (Some(pointer), Some(map)) = (&self.response_schema, ctx.as_object_mut()) {
            map.insert("response_schema".into(), Value::String(pointer.clone()));
        }
        ctx
    }

    /// Returns `true` when the active session can drive interactive prompts.
    ///
    /// True only when:
    /// - `--no-interactive` is NOT set,
    /// - stdin is a TTY,
    /// - stderr is a TTY (prompts render on stderr).
    ///
    /// A call site that prompts gates on this: without a terminal nobody is
    /// there to answer, and the prompt would read piped input or an EOF as
    /// the answer.
    #[must_use]
    pub fn is_interactive_terminal(&self) -> bool {
        !self.no_interactive && std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
    }

    /// Emits a canonical error envelope with an explicit `reason`.
    ///
    /// Mirrors [`Self::print_error`] but lets the caller pin the `reason`
    /// (e.g. [`Reason::NoTty`]) rather than reading it from `Error::kind()`.
    /// Under text mode falls back to a plain "Error: …" line.
    pub fn print_error_envelope(
        &self,
        err: &mut dyn Write,
        reason: Reason,
        exit_code: i32,
        message: &str,
    ) {
        self.emit_error_envelope(
            err,
            ErrorBody {
                reason,
                exit_code,
                message: Some(message.to_string()),
                ..ErrorBody::default()
            },
        );
    }

    /// Emits a usage error for `command`: the `invalid-args` envelope, closing
    /// on that command's help.
    ///
    /// The pointer in the message and the `show-help` step are built from the
    /// one `command`, so the line a person reads and the step an agent runs
    /// cannot name different pages. `separator` sits between `message` and the
    /// pointer.
    pub(crate) fn print_invalid_args(
        &self,
        err: &mut dyn Write,
        message: &str,
        separator: &str,
        command: &str,
    ) {
        self.emit_error_envelope(err, invalid_args_body(message, separator, command));
    }

    /// [`Self::print_invalid_args`] for a refusal that an environment variable
    /// causes. No help page shows which variable is set and no `xr` command
    /// clears it, so the step is `fix-input` with the README section on
    /// precedence, and the message still ends in the help pointer.
    pub(crate) fn print_invalid_args_from_variable(
        &self,
        err: &mut dyn Write,
        message: &str,
        separator: &str,
        command: &str,
    ) {
        let body = ErrorBody {
            next_step: Some(crate::cli::rerun::carry(
                crate::cli::hints::NextStep::fix_input(Some(
                    crate::cli::hints::PRECEDENCE_DOCS.to_string(),
                )),
                &OutputFormat::Text,
                FormatSpelling::default(),
            )),
            ..invalid_args_body(message, separator, command)
        };
        self.emit_error_envelope(err, body);
    }

    /// The dry-run answer to an argument [`Self::print_invalid_args`] would
    /// refuse in the real run: the same keys, at exit 0.
    pub(crate) fn print_dry_run_invalid_args(
        &self,
        out: &mut dyn Write,
        ctx: &Value,
        message: &str,
        separator: &str,
        command: &str,
    ) {
        let body = invalid_args_body(message, separator, command);
        self.print_refused_dry_run(out, ctx, body, &[]);
    }

    /// The dry-run answer to a refusal whose `body` the real run writes with
    /// [`Self::emit_error_envelope`]: the same keys, at exit 0.
    pub(crate) fn print_dry_run_error_body(
        &self,
        out: &mut dyn Write,
        ctx: &Value,
        body: ErrorBody,
    ) {
        self.print_refused_dry_run(out, ctx, body, &[]);
    }

    /// A dry run's answer for a refusal: in text, the summary with the
    /// message and `advice`; structured, `ctx` plus the keys of the error the
    /// real run would write, and the exit code it would end on.
    fn print_refused_dry_run(
        &self,
        out: &mut dyn Write,
        ctx: &Value,
        body: ErrorBody,
        advice: &[String],
    ) {
        let body = self.naming_app_source(body);
        let exit_code = body.exit_code;
        if !self.format.is_structured() {
            let refusal = dry_run::Refusal {
                message: body.message.as_deref().unwrap_or_default(),
                advice,
            };
            let ctx = &self.with_pointer(ctx);
            for line in dry_run::summary(false, exit_code, ctx, None, Some(&refusal)) {
                let _ = writeln!(out, "{line}");
            }
            return;
        }
        let mut merged = ctx.as_object().cloned().unwrap_or_default();
        if let Value::Object(body) = body.into_value() {
            merged.extend(
                body.into_iter()
                    .filter(|(key, _)| key != "status" && key != "exit_code"),
            );
        }
        self.print_dry_run(out, false, exit_code, &Value::Object(merged));
    }

    /// Prints an error with a recovery hint attached.
    ///
    /// Text mode puts the hint lines after the error line, outside the color
    /// wrap, and drops them under `--quiet`, which suppresses advice and
    /// never the error. Structured modes fold the typed step into the
    /// envelope instead, leaving every other key exactly as it was.
    pub(crate) fn print_error_with_hint(
        &self,
        err: &mut dyn Write,
        error: &Error,
        exit_code: i32,
        hint: &crate::cli::hints::Hint,
    ) {
        let body = error_body_with_step(error, exit_code, &self.carry(hint.next_step.clone()));
        self.emit_body_with_hint(err, body, hint);
    }

    /// [`Self::print_error_with_hint`] for a request X refused over its
    /// credential: the envelope also names the credential it went out under.
    pub(crate) fn print_rejected(
        &self,
        err: &mut dyn Write,
        error: &Error,
        exit_code: i32,
        hint: &crate::cli::hints::Hint,
        credential: DryRunAuth,
    ) {
        let body = ErrorBody {
            auth: Some(credential),
            ..error_body_with_step(error, exit_code, &self.carry(hint.next_step.clone()))
        };
        self.emit_body_with_hint(err, body, hint);
    }

    fn emit_body_with_hint(
        &self,
        err: &mut dyn Write,
        body: ErrorBody,
        hint: &crate::cli::hints::Hint,
    ) {
        self.emit_error_envelope(err, body);
        if self.format.is_structured() || self.quiet {
            return;
        }
        for line in &hint.text_lines {
            let _ = writeln!(err, "{line}");
        }
    }

    /// The error of a sign-in that saved its credential and could not change
    /// the owner record: the failure's own reason and exit code, its message
    /// ending in `saved`, with `step` to record the owner once the cause is
    /// fixed. A `refusal` of a stored credential answers with its own step,
    /// and names the credential.
    pub(crate) fn print_owner_unrecorded(
        &self,
        err: &mut dyn Write,
        error: &Error,
        exit_code: i32,
        saved: &str,
        step: crate::cli::hints::NextStep,
        refusal: Option<(crate::cli::hints::Hint, DryRunAuth)>,
    ) {
        let mut body = error_body(error, exit_code);
        let cause = body.message.take().unwrap_or_default();
        body.message = Some(format!("{}. {saved}", cause.trim_end_matches('.')));
        if let Some((hint, auth)) = refusal {
            body.auth = Some(auth);
            body.next_step = Some(self.carry(hint.next_step.clone()));
            self.emit_body_with_hint(err, body, &hint);
            return;
        }
        let step = self.carry(step);
        let shown = step.display_invocation().map(str::to_string);
        body.next_step = Some(step);
        self.emit_error_envelope(err, body);
        if let Some(command) = shown {
            self.info(err, &format!("To record it: {command}"));
        }
    }

    /// Prints an error that ended a wait after an upload finished. A failed
    /// status read's message says the upload finished and names the media, in
    /// every format and under `--quiet`: a run that fails prints no result, so
    /// nothing else names the upload, and X's answer alone can be an empty
    /// body. An error about the job itself already says both.
    pub(crate) fn print_error_after_upload(
        &self,
        err: &mut dyn Write,
        error: &Error,
        exit_code: i32,
        hint: Option<&crate::cli::hints::Hint>,
        media_id: &str,
    ) {
        let mut body = error_body(error, exit_code);
        body.media_id = Some(media_id.to_string());
        if !matches!(
            error,
            Error::ProcessingTimeout { .. } | Error::MediaProcessingFailed { .. }
        ) {
            let cause = body.message.take().unwrap_or_default();
            body.message = Some(format!(
                "media {media_id} finished uploading, but reading its status failed: {cause}"
            ));
        }
        if let Some(hint) = hint {
            body.next_step = Some(self.carry(hint.next_step.clone()));
        }
        self.emit_error_envelope(err, body);
        if self.format.is_structured() || self.quiet {
            return;
        }
        for line in hint.map_or(&[][..], |hint| hint.text_lines.as_slice()) {
            let _ = writeln!(err, "{line}");
        }
    }

    /// Prints the `internal` error a panic answers with: the issue tracker
    /// as its step, and the backtrace when `RUST_BACKTRACE` asked for one.
    pub(crate) fn print_panic(
        &self,
        err: &mut dyn Write,
        error: &Error,
        backtrace: Option<String>,
    ) {
        let hint = crate::cli::hints::general_hint(error, "");
        if self.format.is_structured() {
            let body = ErrorBody {
                next_step: hint.map(|hint| self.carry(hint.next_step.clone())),
                backtrace,
                ..error_body(error, xdk::error::EXIT_GENERAL_ERROR)
            };
            self.emit_error_envelope(err, body);
            return;
        }
        match &hint {
            Some(hint) => {
                self.print_error_with_hint(err, error, xdk::error::EXIT_GENERAL_ERROR, hint);
            }
            None => self.print_error(err, error, xdk::error::EXIT_GENERAL_ERROR),
        }
        if let Some(backtrace) = backtrace {
            let _ = writeln!(err, "{backtrace}");
        }
    }

    /// Prints an argument the command refused, with the help that answers
    /// it. `reason` names the refusal when it has a name apart from the
    /// error's kind.
    pub(crate) fn print_refusal(
        &self,
        err: &mut dyn Write,
        error: &Error,
        reason: Option<Reason>,
        hint: &crate::cli::hints::Hint,
    ) {
        let exit_code = error.exit_code();
        if !self.format.is_structured() {
            self.print_error_with_hint(err, error, exit_code, hint);
            return;
        }
        let mut body = error_body_with_step(error, exit_code, &self.carry(hint.next_step.clone()));
        if let Some(reason) = reason {
            // `rule` names the input rule under `reason: validation`; a
            // refusal with a reason of its own carries that reason alone.
            body.reason = reason;
            body.rule = None;
        }
        self.emit_error_envelope(err, body);
    }

    /// The one path every error envelope takes.
    ///
    /// ```text
    ///   print_error ─┐
    ///   print_error_envelope ─┤
    ///   print_confirmation_required ─┼─> ErrorBody ─> text "Error:" line
    ///   print_invalid_args ─┘                         or structured document
    /// ```
    ///
    /// Building the typed [`ErrorBody`] here is what keeps the generated
    /// schema honest: a key no field declares cannot be emitted.
    pub(crate) fn emit_error_envelope(&self, err: &mut dyn Write, body: ErrorBody) {
        let body = self.naming_app_source(body);
        let display = body.message.clone().unwrap_or_default();
        self.emit_error_envelope_as(err, body, &display);
    }

    /// [`Self::emit_error_envelope`] with the text line `display` in place of
    /// the body's `message`, for an error whose text names what its
    /// structured form carries in a key of its own.
    fn emit_error_envelope_as(&self, err: &mut dyn Write, mut body: ErrorBody, display: &str) {
        let cost = self.cost.take();
        body.warnings = self.warnings.take();
        if self.format.is_structured() {
            body.cost = cost.map(Box::new);
        } else if let Some(cost) = cost.as_ref() {
            self.print_estimate(err, cost);
        }
        let envelope = body.into_value();
        self.write_envelope_or_text_error(err, &envelope, display);
    }

    /// Closes a run that succeeded on stderr with the warnings and the `cost`
    /// no error envelope carried: one status-ok document under a structured
    /// format, and the estimate's line in text. Writes nothing when the run
    /// kept no warning and sent no request.
    pub(crate) fn write_closing(&self, err: &mut dyn Write) {
        let cost = self.cost.take();
        let warnings = self.warnings.take();
        if !self.format.is_structured() {
            if let Some(cost) = cost.as_ref() {
                self.print_estimate(err, cost);
            }
            return;
        }
        let mut closing = serde_json::Map::new();
        if let Some(warnings) = warnings {
            closing.insert("warnings".into(), serde_json::json!(warnings));
        }
        if let Some(cost) = cost {
            closing.insert("cost".into(), serde_json::json!(cost));
        }
        if !closing.is_empty() {
            self.print_success(err, &Value::Object(closing));
        }
    }

    /// The text lines of a run's `cost`, silent under `--quiet`.
    fn print_estimate(&self, err: &mut dyn Write, cost: &crate::cli::envelope::Cost) {
        for line in cost::estimate_line(cost)
            .into_iter()
            .chain(cost::tip_line(cost))
        {
            self.info(err, &line);
        }
    }

    /// Prints an informational message (suppressed by --quiet or any
    /// structured `--output` mode).
    ///
    /// The runner passes a stderr writer here in the binary path; tests pass a `Vec<u8>`.
    pub fn info(&self, err: &mut dyn Write, msg: &str) {
        if self.quiet || self.format.is_structured() {
            return;
        }
        let _ = writeln!(err, "{msg}");
    }

    /// Prints a line, in text output, that says what the error after it is
    /// about. `--quiet` keeps it: it belongs to the error, which `--quiet`
    /// never drops.
    pub(crate) fn error_context(&self, err: &mut dyn Write, msg: &str) {
        if self.format.is_structured() {
            return;
        }
        let _ = writeln!(err, "{msg}");
    }

    /// Prints a success/status message with optional color.
    ///
    /// The runner passes a stderr writer here in the binary path; tests pass a `Vec<u8>`.
    pub fn status(&self, err: &mut dyn Write, msg: &str) {
        if self.quiet || self.format.is_structured() {
            return;
        }
        if self.no_color {
            let _ = writeln!(err, "{msg}");
        } else {
            let _ = writeln!(err, "\x1b[32m{msg}\x1b[0m");
        }
    }

    /// Prints an API response according to the configured output format.
    ///
    /// I/O errors are intentionally swallowed (best-effort posture) so a
    /// closed downstream pipe doesn't abort the program — the SIGPIPE
    /// restoration in `main` handles the more general case.
    ///
    /// Json pretty-prints, and is one compact line under `--raw`. Jsonl and
    /// Ndjson are one compact line always: a record per line is the format.
    pub fn print_response(&self, out: &mut dyn Write, value: &serde_json::Value) {
        match self.format {
            OutputFormat::Json | OutputFormat::Jsonl | OutputFormat::Ndjson => {
                let body = if self.raw || self.format != OutputFormat::Json {
                    serde_json::to_string(value).unwrap_or_else(|_| value.to_string())
                } else {
                    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
                };
                let _ = writeln!(out, "{body}");
            }
            OutputFormat::Yaml => {
                let body = xdk::yaml::to_string(value).unwrap_or_else(|_| value.to_string());
                let _ = write!(out, "{body}");
            }
            OutputFormat::Csv => {
                let _ = write_flattened(out, value, ',');
            }
            OutputFormat::Tsv => {
                let _ = write_flattened(out, value, '\t');
            }
            OutputFormat::Text => {
                if self.no_color {
                    let pretty =
                        serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
                    let _ = writeln!(out, "{pretty}");
                } else {
                    let _ = format::format_response(out, value);
                }
            }
        }
    }

    /// Prints a streaming line according to the configured output format.
    pub fn print_stream_line(&self, out: &mut dyn Write, line: &str) {
        let _ = writeln!(out, "{line}");
    }

    /// Formats and prints an error to the supplied stderr writer.
    /// Under any structured `--output`, emits the canonical envelope shape:
    /// `{"status":"error","reason":<kind>,"exit_code":<code>,"message":<display>}`.
    /// Json/Jsonl/Ndjson emit one JSON line; Yaml emits a YAML document; Csv/Tsv
    /// emit a JSON line carrying the envelope (delimited formats are not a good
    /// fit for nested error metadata). A validation refusal's `message` is
    /// the sentence for its rule (`validation::sentence`) in every format, and
    /// the envelope carries the rule itself as `rule`.
    pub fn print_error(&self, err: &mut dyn Write, error: &Error, exit_code: i32) {
        self.emit_error_envelope(err, error_body(error, exit_code));
    }

    /// Emits a canonical success envelope under structured modes.
    ///
    /// Wraps `payload` (treated as a JSON object whose keys flatten in at
    /// the top level) with `{"status":"ok", ...payload}`. Under text mode
    /// the payload is passed through to [`Self::print_response`] so existing
    /// formatters keep their shape.
    pub fn print_success(&self, out: &mut dyn Write, payload: &Value) {
        if !self.format.is_structured() {
            self.print_response(out, payload);
            return;
        }
        let mut obj = serde_json::Map::new();
        obj.insert("status".into(), Value::String("ok".into()));
        if let Some(map) = payload.as_object() {
            for (k, v) in map {
                obj.insert(k.clone(), v.clone());
            }
        } else {
            obj.insert("payload".into(), payload.clone());
        }
        let envelope = Value::Object(obj);
        self.write_structured(out, &envelope);
    }

    /// Emits a canonical dry-run envelope under structured modes.
    ///
    /// Shape: `{"status":"dry_run","would_succeed":<bool>,"exit_code":<int>, ...ctx}`.
    /// Under text mode, prints the summary `dry_run::summary` builds from the
    /// same facts.
    pub fn print_dry_run(
        &self,
        out: &mut dyn Write,
        would_succeed: bool,
        exit_code: i32,
        ctx: &Value,
    ) {
        let ctx = &self.with_pointer(ctx);
        let cost = self.cost.take();
        if !self.format.is_structured() {
            let quote = cost.iter().flat_map(|cost| {
                let tip = cost::tip_line(cost).filter(|_| !self.quiet);
                cost::quote_sentence(cost).into_iter().chain(tip)
            });
            for line in dry_run::summary(would_succeed, exit_code, ctx, quote, None) {
                let _ = writeln!(out, "{line}");
            }
            return;
        }
        let mut obj = serde_json::Map::new();
        obj.insert("status".into(), Value::String("dry_run".into()));
        obj.insert("would_succeed".into(), Value::Bool(would_succeed));
        obj.insert("exit_code".into(), Value::from(exit_code));
        if let Some(map) = ctx.as_object() {
            for (k, v) in map {
                obj.insert(k.clone(), v.clone());
            }
        }
        if let Some(cost) = cost {
            obj.insert("cost".into(), serde_json::json!(cost));
        }
        let envelope = Value::Object(obj);
        self.write_structured(out, &envelope);
    }

    /// Emits the dry-run envelope of a command its inputs or the credentials
    /// at hand refuse: `would_succeed: false`, the exit code the real run
    /// would end on, and the keys its error envelope would carry, its
    /// `next_step` among them. A validator's code stays the `reason`, and
    /// the rule it names is the `message`.
    pub(crate) fn print_dry_run_refusal(
        &self,
        out: &mut dyn Write,
        ctx: &Value,
        error: &Error,
        hint: Option<&crate::cli::hints::Hint>,
    ) {
        let ctx = &self.with_pointer(ctx);
        let reworded = without_rendered_url(error);
        let error = reworded.as_ref().unwrap_or(error);
        let exit_code = error.exit_code();
        let advice = match hint {
            Some(hint) if !self.quiet => hint.text_lines.as_slice(),
            _ => &[],
        };
        let body = match hint {
            Some(hint) => {
                error_body_with_step(error, exit_code, &self.carry(hint.next_step.clone()))
            }
            None => error_body(error, exit_code),
        };
        self.print_refused_dry_run(out, ctx, body, advice);
    }

    /// Prints a canonical confirmation-required error envelope.
    ///
    /// Emitted when a destructive op was invoked under `--no-interactive`
    /// without `--force`. `ctx` carries verb-context fields; the helper folds
    /// `status: "error"`, `reason: "confirmation-required"`, and `exit_code`
    /// into the same object on stderr.
    pub fn print_confirmation_required(
        &self,
        err: &mut dyn Write,
        ctx: &serde_json::Value,
        exit_code: i32,
        next_step: crate::cli::hints::NextStep,
    ) {
        let map = match ctx {
            serde_json::Value::Object(m) => m.clone(),
            _ => serde_json::Map::new(),
        };
        let get_str = |k: &str| map.get(k).and_then(Value::as_str).map(str::to_string);
        let get_bool = |k: &str| map.get(k).and_then(Value::as_bool);
        let body = ErrorBody {
            reason: Reason::ConfirmationRequired,
            exit_code,
            message: Some(format!("{CONFIRMATION_REQUIRED} — {CONFIRMATION_HOW}")),
            command: get_str("command"),
            post_id: get_str("post_id"),
            name: get_str("name"),
            all: get_bool("all"),
            oauth1: get_bool("oauth1"),
            oauth2_username: map.get("oauth2_username").cloned(),
            bearer: get_bool("bearer"),
            app: get_str("app"),
            article_id: get_str("article_id"),
            broadcast_id: get_str("broadcast_id"),
            scheduled_id: get_str("scheduled_id"),
            source_id: get_str("source_id"),
            scheduled_call_id: get_str("scheduled_call_id"),
            scope: get_str("scope"),
            occurrence_start_time: get_str("occurrence_start_time"),
            notify_invitees: get_bool("notify_invitees"),
            event_id: get_str("event_id"),
            list_id: get_str("list_id"),
            note_id: get_str("note_id"),
            draft_id: get_str("draft_id"),
            rule_ids: map
                .get("rule_ids")
                .and_then(|ids| serde_json::from_value::<Vec<String>>(ids.clone()).ok()),
            validate_only: get_bool("validate_only"),
            webhook_id: get_str("webhook_id"),
            user_id: get_str("user_id"),
            next_step: Some(self.carry(next_step)),
            ..ErrorBody::default()
        };
        let text = match &body.command {
            Some(command) => format!("{CONFIRMATION_REQUIRED} for {command} — {CONFIRMATION_HOW}"),
            None => format!("{CONFIRMATION_REQUIRED} — {CONFIRMATION_HOW}"),
        };
        self.emit_error_envelope_as(err, body, &text);
    }

    /// Reports a destructive command whose prompt the person answered no:
    /// the line `Cancelled: nothing was changed.` in text, and under a
    /// structured format the run's one document, `status: "cancelled"`
    /// with `exit_code`, a `message`, and the command's context, warnings
    /// included.
    pub(crate) fn print_declined(
        &self,
        err: &mut dyn Write,
        ctx: &serde_json::Value,
        exit_code: i32,
    ) {
        if !self.format.is_structured() {
            let _ = writeln!(err, "{DECLINED_LINE}");
            return;
        }
        let document = Envelope::Cancelled {
            exit_code: Some(exit_code),
            message: Some(DECLINED_MESSAGE.into()),
            reason: None,
            context: ctx.as_object().cloned().unwrap_or_default(),
            warnings: self.warnings.take(),
        };
        self.write_structured(err, &document.into_value());
    }

    /// Emits a verbose diagnostic line to `err` when verbose is on, quiet is
    /// off, and the format is text.
    ///
    /// Under `--output json` or `--output jsonl`, agents parsing structured
    /// output must not encounter interleaved human text on stderr, so
    /// `verbose` is suppressed (per the agent-native semantic-fields-over-
    /// stderr-warnings principle). Mirrors the `diag!` macro pattern from the
    /// bird CLI without the macro.
    pub fn verbose(&self, err: &mut dyn Write, msg: &str) {
        if !self.verbose || self.quiet || self.format.is_structured() {
            return;
        }
        let _ = writeln!(err, "{msg}");
    }

    /// How a warning reaches the caller, decided in this one place. Under a
    /// structured format it is kept for the run's one document on stderr, and
    /// this returns `true`. In text mode this returns `false`, and the caller
    /// prints its line. `--quiet` changes neither: a warning is a signal the
    /// caller must see, not chatter.
    pub(crate) fn keeps_warning(&self, message: &str, target: &str) -> bool {
        if !self.format.is_structured() {
            return false;
        }
        self.warnings.record(message, target);
        true
    }

    /// Emits a warning `xr` itself raises to `err` in text mode. Under a
    /// structured format it is kept for the run's one document instead, with
    /// `xr` as its target.
    pub fn warning(&self, err: &mut dyn Write, msg: &str) {
        if self.keeps_warning(msg, BINARY_WARNING_TARGET) {
            return;
        }
        if self.no_color {
            let _ = writeln!(err, "warning: {msg}");
        } else {
            let _ = writeln!(err, "\x1b[1;33mwarning:\x1b[0m {msg}");
        }
    }

    /// Emits a progress / status line to `err` when the format is text and
    /// stderr is a TTY. Quiet suppresses progress unconditionally.
    pub fn progress(&self, err: &mut dyn Write, msg: &str) {
        if self.quiet || self.format.is_structured() {
            return;
        }
        if !std::io::stderr().is_terminal() {
            return;
        }
        let _ = writeln!(err, "{msg}");
    }

    /// Prints a simple text message (e.g. version, auth status) to the supplied writer.
    /// Respects --output json by wrapping in a JSON object.
    pub fn print_message(&self, out: &mut dyn Write, msg: &str) {
        if self.format.is_structured() {
            let clean = strip_ansi(msg);
            let value = serde_json::json!({"message": clean});
            self.write_structured(out, &value);
            return;
        }
        if self.no_color {
            let _ = writeln!(out, "{}", strip_ansi(msg));
        } else {
            let _ = writeln!(out, "{msg}");
        }
    }

    /// Prints a success message: a status-ok envelope for a structured
    /// caller, the message itself for a human.
    ///
    /// The message-shaped verbs share one success contract this way, so an
    /// agent branches on `status` across the whole surface rather than
    /// inferring success from the absence of an error.
    pub fn print_ok_message(&self, out: &mut dyn Write, msg: &str) {
        if self.format.is_structured() {
            let clean = strip_ansi(msg);
            self.print_success(out, &serde_json::json!({"message": clean}));
            return;
        }
        self.print_message(out, msg);
    }

    /// Renders `value` to `w` in the active structured format.
    ///
    /// Json pretty-prints (compact under `--raw`); Jsonl and Ndjson always
    /// emit a single line; Yaml emits a YAML document; Csv/Tsv fall back to
    /// one line of JSON because nested envelope metadata isn't a good fit
    /// for a flat delimited table.
    fn write_structured(&self, w: &mut dyn Write, value: &Value) {
        match self.format {
            OutputFormat::Json => {
                let body = if self.raw {
                    serde_json::to_string(value).unwrap_or_else(|_| value.to_string())
                } else {
                    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
                };
                let _ = writeln!(w, "{body}");
            }
            OutputFormat::Jsonl | OutputFormat::Ndjson => {
                let body = serde_json::to_string(value).unwrap_or_else(|_| value.to_string());
                let _ = writeln!(w, "{body}");
            }
            OutputFormat::Yaml => {
                let body = xdk::yaml::to_string(value).unwrap_or_else(|_| value.to_string());
                let _ = write!(w, "{body}");
            }
            OutputFormat::Csv | OutputFormat::Tsv => {
                // Envelopes are nested by design; fall back to one JSON line.
                let body = serde_json::to_string(value).unwrap_or_else(|_| value.to_string());
                let _ = writeln!(w, "{body}");
            }
            OutputFormat::Text => {
                // Unreachable in practice — guarded by callers — but keep a
                // safe fallback rather than panic.
                let body =
                    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
                let _ = writeln!(w, "{body}");
            }
        }
    }

    /// Common helper for the error printers: routes the structured envelope
    /// through [`Self::write_structured`] in machine modes, falling back to a
    /// colored "Error: {display}" line in text mode.
    fn write_envelope_or_text_error(&self, err: &mut dyn Write, envelope: &Value, display: &str) {
        if self.format.is_structured() {
            self.write_structured(err, envelope);
        } else if self.no_color {
            let _ = writeln!(err, "Error: {display}");
        } else {
            let _ = writeln!(err, "\x1b[31mError: {display}\x1b[0m");
        }
    }
}

/// The envelope body for a usage error of `command`, closing on its help. The
/// pointer in the message and the `show-help` step are built from the one
/// `command`, so they cannot name different pages.
fn invalid_args_body(message: &str, separator: &str, command: &str) -> ErrorBody {
    let help = format!("{command} --help");
    ErrorBody {
        reason: Reason::InvalidArgs,
        exit_code: xdk::error::EXIT_USAGE_ERROR,
        message: Some(format!("{message}{separator}Try '{help}'.")),
        next_step: Some(crate::cli::rerun::carry(
            crate::cli::hints::NextStep::show_help(help),
            &OutputFormat::Text,
            FormatSpelling::default(),
        )),
        ..ErrorBody::default()
    }
}

/// [`error_body`] with `step` as its `next_step`, and a message that names
/// the step's command wherever the message names one.
fn error_body_with_step(
    error: &Error,
    exit_code: i32,
    step: &crate::cli::rerun::CarriedStep,
) -> ErrorBody {
    ErrorBody {
        message: Some(message::render_with_step(error, step)),
        next_step: Some(step.clone()),
        ..error_body(error, exit_code)
    }
}

/// The envelope body for a library error: its `reason`, the message `xr`
/// prints for it, and the facts the variant carries as fields of their own,
/// so an agent reads them without parsing the message.
fn error_body(error: &Error, exit_code: i32) -> ErrorBody {
    let mut body = ErrorBody {
        reason: reason_of(error),
        exit_code,
        message: Some(message::render(error)),
        ..ErrorBody::default()
    };
    match error {
        Error::AuthMethodMismatch(mismatch) => {
            let xdk::error::AuthMismatch {
                endpoint,
                rendered_url,
                method,
                requested,
                supported,
                available_in_app,
                app,
                other_apps_with_creds,
            } = &**mismatch;
            body.endpoint = Some(endpoint.clone());
            body.rendered_url = rendered_url.clone();
            body.method = Some(method.clone());
            body.requested = Some(match requested {
                Some(s) => Value::String(s.clone()),
                None => Value::Null,
            });
            body.supported = Some(supported.clone());
            body.available_in_app = available_in_app.clone();
            body.app = app.clone();
            body.other_apps_with_creds = other_apps_with_creds.clone();
        }
        Error::ProcessingTimeout { media_id, .. } => {
            body.media_id = Some(media_id.clone());
        }
        Error::Validation { rule, value } => {
            body.rule = Some((*rule).to_string());
            body.value.clone_from(value);
        }
        Error::MediaProcessingFailed { media_id, .. } => {
            body.media_id = Some(media_id.clone());
        }
        Error::AccountNotFound { account } => {
            body.account = Some(account.clone());
        }
        Error::AppNotFound { name, held } => {
            body.value = Some(name.clone());
            body.held = Some(held.clone());
        }
        Error::Api {
            status: 429,
            reset_at: Some(reset_at),
            ..
        } => {
            let (retry_after_secs, retry_at) = retry_times(*reset_at);
            body.retry_after_secs = Some(retry_after_secs);
            body.retry_at = Some(retry_at);
        }
        _ => {}
    }
    body
}

/// `error` with the path it rendered taken out, when it carries one and
/// names it: a request built with a stand-in for an id not yet looked up
/// renders a path no real request has, so the message names the endpoint's
/// template instead.
pub(crate) fn without_rendered_url(error: &Error) -> Option<Error> {
    match error {
        Error::AuthMethodMismatch(mismatch) if mismatch.rendered_url.is_some() => {
            Some(Error::from(xdk::error::AuthMismatch {
                rendered_url: None,
                ..(**mismatch).clone()
            }))
        }
        _ => None,
    }
}

/// The reason for a library error: its `kind()`, which the set spells the
/// same way. `tests/all/golden_tests.rs` reads every kind the library declares
/// and fails for one the set does not hold, so no released build takes the
/// `internal` fallback.
fn reason_of(error: &Error) -> Reason {
    Reason::from_kind(error.kind()).unwrap_or(Reason::Internal)
}

/// The two forms of a rate limit's reset: the seconds left until it, zero
/// once it has passed, and the moment itself as an RFC 3339 UTC timestamp.
pub(crate) fn retry_times(reset_at: u64) -> (u64, String) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    (
        reset_at.saturating_sub(now),
        xdk::time::utc_rfc3339(reset_at),
    )
}

impl Default for OutputConfig {
    /// Library-friendly default: text format, color-auto, no verbose, no quiet,
    /// no raw. Matches what an interactive operator gets without flags. Used
    /// when a `Client` is constructed before the runner has resolved the
    /// real `OutputConfig`.
    fn default() -> Self {
        Self {
            format: OutputFormat::Text,
            quiet: false,
            no_color: true,
            use_color: false,
            verbose: false,
            raw: false,
            no_interactive: false,
            response_schema: None,
            app_from_env: None,
            format_spelling: FormatSpelling::default(),
            warnings: WarningLog::default(),
            cost: Ledger::default(),
        }
    }
}

/// Strips ANSI escape codes from a string.
fn strip_ansi(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // Skip until 'm' (end of ANSI escape)
            for inner in chars.by_ref() {
                if inner == 'm' {
                    break;
                }
            }
        } else {
            result.push(c);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_ansi_removes_color_codes() {
        assert_eq!(strip_ansi("\x1b[32mhello\x1b[0m"), "hello");
        assert_eq!(strip_ansi("\x1b[1;31mError\x1b[0m"), "Error");
        assert_eq!(strip_ansi("no codes here"), "no codes here");
    }

    #[test]
    fn test_output_config_json_format() {
        let cfg = OutputConfig {
            format: OutputFormat::Json,
            quiet: false,
            no_color: false,
            use_color: true,
            verbose: false,
            raw: false,
            no_interactive: false,
            response_schema: None,
            app_from_env: None,
            format_spelling: FormatSpelling::default(),
            warnings: WarningLog::default(),
            cost: Default::default(),
        };
        assert!(!cfg.quiet);
    }

    #[test]
    fn test_print_error_envelope_json_shape() {
        let cfg = OutputConfig::new(OutputFormat::Json, false, false, ColorChoice::Never);
        let mut buf: Vec<u8> = Vec::new();
        cfg.print_error_envelope(&mut buf, Reason::NoTty, 1, "stdin is not a terminal");
        let s = String::from_utf8(buf).expect("utf8");
        let v: serde_json::Value = serde_json::from_str(s.trim()).expect("valid json");
        assert_eq!(v["status"], "error");
        assert_eq!(v["reason"], "no-tty");
        assert_eq!(v["exit_code"], 1);
        assert_eq!(v["message"], "stdin is not a terminal");
    }

    #[test]
    fn test_print_declined_json_is_the_cancelled_document() {
        let cfg = OutputConfig::new(OutputFormat::Json, false, false, ColorChoice::Never);
        assert!(cfg.keeps_warning("a value was rejected", "xdk::config"));
        let ctx = serde_json::json!({"command": "auth-clear", "app": "work", "all": true});
        let mut buf: Vec<u8> = Vec::new();
        cfg.print_declined(&mut buf, &ctx, 1);
        let expected = serde_json::json!({
            "status": "cancelled",
            "exit_code": 1,
            "message": "cancelled at the prompt",
            "command": "auth-clear",
            "app": "work",
            "all": true,
            "warnings": [{"message": "a value was rejected", "target": "xdk::config"}],
        });
        assert_eq!(
            String::from_utf8(buf).expect("utf8"),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&expected).expect("json")
            )
        );
    }

    #[test]
    fn test_color_never_disables_color() {
        let cfg = OutputConfig::new_with_no_color(
            OutputFormat::Text,
            false,
            false,
            ColorChoice::Never,
            false,
            false,
        );
        assert!(!cfg.use_color);
    }

    #[test]
    fn test_verbose_emits_under_text_when_verbose_flag_set() {
        let cfg = OutputConfig::new(OutputFormat::Text, false, true, ColorChoice::Never);
        let mut buf = Vec::new();
        cfg.verbose(&mut buf, "hello");
        assert_eq!(buf, b"hello\n");
    }

    #[test]
    fn test_verbose_suppressed_under_json() {
        let cfg = OutputConfig::new(OutputFormat::Json, false, true, ColorChoice::Never);
        let mut buf = Vec::new();
        cfg.verbose(&mut buf, "hello");
        assert!(buf.is_empty(), "verbose must not leak under JSON");
    }

    #[test]
    fn test_verbose_suppressed_under_quiet() {
        let cfg = OutputConfig::new(OutputFormat::Text, true, true, ColorChoice::Never);
        let mut buf = Vec::new();
        cfg.verbose(&mut buf, "hello");
        assert!(buf.is_empty());
    }

    #[test]
    fn test_warning_emits_under_text() {
        let cfg = OutputConfig::new(OutputFormat::Text, false, false, ColorChoice::Never);
        let mut buf = Vec::new();
        cfg.warning(&mut buf, "rate limited");
        let s = String::from_utf8(buf).unwrap();
        assert!(s.contains("warning: rate limited"));
    }

    #[test]
    fn a_confirmation_refusal_names_the_command_in_text_and_in_a_key_of_its_own() {
        let ctx = serde_json::json!({"command": "lists-remove", "list_id": "456"});
        let step = || crate::cli::hints::NextStep::confirm(&["xr".to_string()], None);

        let text = OutputConfig::new(OutputFormat::Text, false, false, ColorChoice::Never);
        let mut line = Vec::new();
        text.print_confirmation_required(&mut line, &ctx, 1, step());
        let line = String::from_utf8(line).unwrap();
        assert!(
            line.contains("confirmation required for lists-remove — pass --force"),
            "{line}"
        );

        let json = OutputConfig::new(OutputFormat::Json, false, false, ColorChoice::Never);
        let mut doc = Vec::new();
        json.print_confirmation_required(&mut doc, &ctx, 1, step());
        let doc: serde_json::Value = serde_json::from_slice(&doc).unwrap();
        assert_eq!(doc["command"], "lists-remove");
        assert_eq!(
            doc["message"],
            "confirmation required — pass --force or run interactively"
        );
    }

    #[test]
    fn a_warning_under_json_rides_in_the_next_document() {
        let cfg = OutputConfig::new(OutputFormat::Json, false, false, ColorChoice::Never);
        let mut buf = Vec::new();
        cfg.warning(&mut buf, "rate limited");
        cfg.write_closing(&mut buf);
        let document: Value = serde_json::from_slice(&buf).expect("one JSON document");
        assert_eq!(
            document,
            serde_json::json!({
                "status": "ok",
                "warnings": [{"message": "rate limited", "target": "xr"}],
            })
        );

        let mut buf = Vec::new();
        cfg.write_closing(&mut buf);
        assert!(buf.is_empty(), "the log was emptied: {buf:?}");
    }

    #[test]
    fn a_panic_under_a_structured_format_carries_its_backtrace() {
        let cfg = OutputConfig::new(OutputFormat::Json, false, false, ColorChoice::Never);
        let mut buf: Vec<u8> = Vec::new();

        cfg.print_panic(
            &mut buf,
            &Error::Internal("boom".to_string()),
            Some("frame 0\nframe 1".to_string()),
        );

        let document: Value = serde_json::from_slice(&buf).expect("one envelope");
        assert_eq!(document["reason"], "internal", "{document}");
        assert_eq!(document["backtrace"], "frame 0\nframe 1", "{document}");
    }

    #[test]
    fn a_mismatch_with_no_rendered_url_has_nothing_to_take_out() {
        let mismatch = |rendered_url: Option<&str>| {
            Error::from(xdk::error::AuthMismatch {
                endpoint: "/2/users/me".into(),
                rendered_url: rendered_url.map(str::to_string),
                method: "GET".into(),
                requested: None,
                supported: vec!["oauth2".into()],
                available_in_app: None,
                app: None,
                other_apps_with_creds: None,
            })
        };

        assert!(without_rendered_url(&mismatch(None)).is_none());
        let stripped = without_rendered_url(&mismatch(Some("/2/users/1"))).expect("a copy");
        let Error::AuthMethodMismatch(mismatch) = stripped else {
            panic!("a mismatch stays a mismatch: {stripped:?}");
        };
        assert_eq!(mismatch.rendered_url, None);
    }
}
