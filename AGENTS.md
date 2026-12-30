---
name: xurl-rs
binary: xr
description: Fast, ergonomic CLI for the X (Twitter) API. Rust port of the Go xurl, with OAuth1 / OAuth2-PKCE / Bearer auth, high-level shortcut commands, chunked media upload, streaming, and webhooks.
homepage: https://github.com/brettdavies/xurl-rs
repository: https://github.com/brettdavies/xurl-rs
---

# AGENTS.md

## Running xr

The CLI package is `xurl-rs` and the installed binary is `xr`. The library is the `xdk-rs` package, imported as `xdk`;
the `xurl` library target inside the CLI crate exists for its own tests and is not an API.

```bash
# Raw request — full control over verb, path, body, headers
xr /2/users/me
xr -X POST /2/tweets -d '{"text":"hello"}'
xr '/2/tweets/search/recent?query=from:jack'

# Shortcut command — one of the high-level wrappers over common endpoints
xr whoami
xr post "hello"
xr search "from:jack"
xr thread 1234567890    # the conversation a post belongs to, as a reply tree
xr like 1234567890
xr follow @jack

# JSON output for parsing
xr whoami --output json
xr search "from:jack" --output json | jaq -r '.data[]?.id'

# JSONL — one record per line on streaming endpoints
xr -s /2/tweets/search/stream --output jsonl | jaq -c '.data.id'

# Media upload — chunked INIT/APPEND/FINALIZE/STATUS state machine
xr media upload ./image.png

# Schema introspection — emit the JSON shape of a typed response
xr schema --list
xr schema whoami

# Auth — see § Auth paths below
xr auth oauth2                   # interactive OAuth2-PKCE in a browser
xr auth oauth2 --no-browser      # headless OAuth2 (copy-paste URL flow)
xr auth status                   # list configured apps and token freshness
```

Bare `xr` (no arguments) prints the root help on stdout at exit 0. A word that names no command exits 2 with reason
`unknown-command`, echoing the word in `command` and naming the nearest real command in `suggestion` when one is close
enough, or the command that replaced a word its family retired. Read those rather than parsing the message. A flag only
a raw request reads (`-X`, `-H`, `-d`, `--auth`, `-u`, `-t`, `-s`, `-F`), given before a command word, exits 2 with
reason `invalid-args`, since the command reads only its own copy: for `-u`, `--auth`, or `-t` on a command that takes
it, `next_step` is `fix-input` carrying the invocation with the flag after the word.

## Auth paths

Four auth modes, selected by what's available in the token store and the environment.

| Path               | When used                                                                                                    | Surface                                                 |
| ------------------ | ------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------- |
| OAuth1 (HMAC-SHA1) | User tokens stored in `~/.xurl/auth.yml` via `xr auth oauth1` (consumer key + secret, access token + secret) | v2 user-context endpoints whose spec entry lists OAuth1 |
| OAuth2 PKCE        | User-scoped flow via `xr auth oauth2` (browser-driven) or `xr auth oauth2 --no-browser`                      | All v2 user-scoped endpoints                            |
| OAuth2 headless    | `xr auth oauth2 --no-browser`: copy-paste the URL flow on a graphical-display-less host                      | Same as OAuth2 PKCE                                     |
| Bearer (app-only)  | `XURL_BEARER_TOKEN=…` in env, or stored via `xr auth app --bearer-token`                                     | v2 read-only endpoints + search                         |

With no `--auth`, the CLI picks per request the first scheme the active app's credentials (and `XURL_BEARER_TOKEN`) can
serve and the endpoint accepts, trying OAuth2, then OAuth1, then the Bearer. A stored login therefore wins over a Bearer
on an endpoint that accepts both, and the Bearer drives the call only when no login serves the endpoint or `--auth app`
names it. Multi-app is supported in the token store; `xr auth status` enumerates them.

An app named with `--app` (or `XURL_APP`) is one the store holds, or the run is refused: a name the store does not hold
exits 77 with reason `token-store` before any request goes out, with the name in `value` and the apps the store holds
in `held`, and no other app's credential (nor `XURL_BEARER_TOKEN`) stands in for it. The `message` ends with
`(from XURL_APP)` when `XURL_APP` gave the name, no `--app` overrode it, and the command was not given the name as an
argument of its own (a store command such as `auth default <name>` reads that one): `OutputConfig::app_from_env`
carries that, read from clap's value source, so the library's `Error::AppNotFound` stays free of it. An empty name is
the default app.
A `--dry-run` answers the same refusal with `would_succeed: false` and no `auth` key. `Error::AppNotFound` carries the
name and the apps the store holds, and store commands return it too. A store file that could not be loaded holds no apps
to check the name against: the name is not refused there, the stored credentials are out of reach, and
`XURL_BEARER_TOKEN`, when set, serves the run as it does without `--app`.

On exit 77 the error names what to do next. Read it from the envelope rather than guessing:

```bash
xr --output json auth status            # {"status":"ok","apps":[...]}; each entry carries client_id_hint and bearer
xr --output json whoami 2>&1 >/dev/null # the failure itself, carrying next_step
```

Branch on `next_step.action`: `register-app` means nothing is registered, so run its `template` with real values;
`sign-in` and `select-app` carry a `command` to run verbatim; `inspect-store` means the store file exists and could not
be loaded. It carries `docs`, the README section on recovering the file, and its `command` is the `xr auth status` that
names the file. When a store command is what failed (reason `token-store`), the message already names the file and the
step carries `docs` alone.

A request that no stored credential serves (`auth-required` for a missing credential, `auth-method-mismatch`) takes its
step from `crates/xurl-cli/src/cli/credential_step.rs`, which reads the schemes the command's row in
`crates/xurl-cli/src/cli/accepted_auth.rs` accepts, the schemes each app stores, and the scheme `--auth` named. The
active app storing an accepted scheme gives `fix-input` with the invocation under that `--auth`; another app storing one
gives `select-app`; when the scheme to get is OAuth2, the step is the sign-in; and otherwise `fix-input` carries a
`template` that stores that scheme, such as `xr auth app --bearer-token-file <path>`. The scheme to get is the one
`--auth` named when the command accepts it, else the first the command accepts. The message's `Add credentials with:`
tail names the step's `command` or `template` when the step adds a credential (a sign-in, `register-app`, or a
`fix-input` template), and is left off otherwise. A request that names a login with `-u` is served only by OAuth2 held
by an app that stores that login, or by a bearer token on an endpoint that accepts no OAuth2; a caller who named OAuth1
or the bearer token with `--auth` has not asked for a login. A raw request is held to the schemes the auth matrix lists
for its method and path, a path that carries an id taking those of the template it fits, and to every scheme when the
matrix lists none.

A request X refused over its credential carries `auth`, the object its dry run carries without `token_expired`, and the
step `rejected_hint` in `crates/xurl-cli/src/cli/credential_step.rs` chooses. `crates/xurl-cli/src/cli/commands/sent.rs`
reads the credential with `Call::stored_credential` before each send and hands it to `Failure::Rejected`, so no library
error changes. A request that carries its own `Authorization` header reads none, so its 401 and 403 keep their envelope.
A 401 (exit 77, `auth-required`) takes the step that gets the same credential again: the sign-in for an OAuth2 login,
under its name and always `--app` its app; `fix-input` with the `template` that stores an OAuth1 pair or a bearer token
in its app; and `fix-input` with `docs` alone for `XURL_BEARER_TOKEN`, which belongs to no app. A 403 (exit 1,
`forbidden`) is a credential refusal only when its problem `type` ends in `/problems/unsupported-authentication`, which
X gives a scheme the endpoint does not take; its step is the one a request no stored credential serves takes, over the
schemes the command accepts but the refused one, and a command with no row in `accepted_auth.rs` keeps its envelope.
Every other 403 keeps its envelope, with no `auth` key: X's generic `about:blank` 403 for a login that lacks a scope
names no credential, and an enrollment refusal is about the app. A 401 on the status read after `xr media upload`
finished keeps the `resume-wait` template and carries no `auth` key.

Nine actions answer failures that are not about credentials. `show-help` rides on an argument `xr` refused, reasons
`invalid-args`, `unknown-command`, and `missing-host` (exit 2) and the refusals that exit 1 (`validation`,
`invalid-url`, `invalid-method`, `invalid-path-param`, `unsupported-pagination`, `invalid-json`, `unknown-schema`):
`command` is the `xr <command> --help` to read, the help of the nearest command when the word was mistyped. An
`invalid-args` refusal with an environment variable on a side takes `fix-input` instead. `resume-wait` rides on reason
`processing-timeout` (exit 1): a wait on media processing reached its deadline with the job still running. The upload is
intact, the envelope names it in `media_id`, and `command` is the `xr media status <media_id> --wait=<secs>` that waits
again for twice as long. It also rides on `network-error`, `server-error`, and `api-error` on a 408 when the request
that failed was a status read after `xr media upload` finished: `retry` would send the file again, so the step waits
again for as long as the wait that failed. Either way the step repeats the `--app`, `--auth`, and `-u` the media command
ran under, so the read goes out under the same credential, and with `-H` it is a `template` that hides each header's
value. `wait-and-retry` rides on reason `rate-limited` (exit 3) when the 429 named its reset. The envelope carries
`retry_after_secs`, the seconds until the reset and zero once it has passed, and `retry_at`, the same moment in RFC 3339
UTC; the step carries `docs` and no command, because the request to send again is the caller's own. A 429 that names no
reset carries neither key and no `next_step`, except on the status read after `xr media upload` finished: there the
caller's own request is the upload, so a 429 carries `wait-and-retry` whether or not it named a reset, with the resumed
wait as what to send again: when X named the reset, a command that waits it out under `--wait-on-rate-limit`, with the
time left as `--rate-limit-max-wait`, and a `template` under `-H`; when X named none, a `template` to run once the
window passes, under the upload's own `--wait-on-rate-limit`. A sign-in that saved its credential and could not record
the app's owner does the same with the command that records it (`once_it_passes` in
`crates/xurl-cli/src/cli/commands/auth/owner.rs`): `wait-and-retry` on a 429, that command under `--wait-on-rate-limit`
when X named its reset and a `template` when it named none, and `retry` on a 408, a 5xx, or a dropped connection; a
lookup that finds no account takes a `template` instead. `--wait-on-rate-limit` does the wait and one retry inside `xr`
when it fits `--rate-limit-max-wait` (60 seconds unless set).

`wait-for-x` rides on `not-found` (exit 4) and `invalid-request` (exit 1) when X answers a drafts command as an API that
does not serve post drafts: post lookup's 400 refusing `drafts` as a post id, or a 404 with an empty body
(`crates/xdk/src/api/request/unserved.rs`). The request is the one X documents, and neither a change to it nor another
try succeeds until X routes the endpoints, so the step carries `docs` alone, the README section on them, and no command.

`retry` (`network-error`, `server-error`, and `api-error` on a 408) says nothing was wrong with the
request. `fix-input` (`not-found`, `invalid-request`, `validation-failed`, `io`, `forbidden` for a token endpoint's 403,
`api-error` for a token endpoint answer with no OAuth error code, `token-store` for an app or login name the store
refuses, and the skill verbs' machine-state reasons) says the same invocation fails again until its input or the state
it read changes. Under `token-store`, it carries `xr auth status`,
which lists what the store holds. Under `address-in-use`, a port another process holds, it carries `listen` again on
`--port 0`: a `command`, or a `template` that hides each `-H` value. Under `invalid-args`, for a refusal with an
environment variable on a side, it carries `docs` alone, the README section on how a flag and a variable resolve, since
no help page shows which variable is set and no `xr` command changes a caller's environment; for `-u`, `--auth`, or
`-t` given before a command word that takes it, it carries the invocation with the flag after the word, and for an old `xr
schema` name or a bare scope word (`envelope`), the `xr schema` invocation that works; for an `xr schema --path` segment
that names no property, it carries a `template` ending in `<property>` beside `known_properties`. Under `auth-required`,
for a `webhooks listen` whose app has no secret to verify X's signatures by, it carries a `template` that stores the
secret `--secret` names: the OAuth1 credentials under `--secret oauth1`, the app's client secret otherwise. For an `auth
oauth2 --step 2` whose redirect URL did not parse, or whose saved flow belongs to another stored app, it carries a
`template` that runs step 2 again with the URL, which holds an authorization code, left as `<redirect-url>`. For a 401
on the status read after `xr media upload` finished, it carries the command that resumes the wait as a `template`, to
run once the credential works, since reading again under the same credential fails the same way. So does a failure
answer from the token endpoint on that read, which a refresh during the wait meets, a status outside 2xx whose JSON
`error` is none of the six codes of
RFC 6749 section 5.2 (`REFUSAL_CODES` in `crates/xdk/src/auth/token_endpoint.rs`), other than a 404, a 408, a 429, or a
5xx: the template runs once `TOKEN_URL` and the proxy are fixed, and `docs` names the README section on the token
endpoint, `TOKEN_URL`, and proxies. `report-issue` (`internal`, `serialization`, and `api-error` on any other status)
names the issue tracker in `docs`. `confirm` rides on `confirmation-required` and
carries a `template`, the invocation with `--force`, under the `--app` the refusal's `app` key names: it is never a
`command`, so an agent that runs every command it is handed cannot confirm a deletion by accident. `run-command` names
the sibling skill verb that
repairs `destination-not-empty` or `not-installed`, and on a `webhooks listen` `forward-failed` record it carries the
`xr webhooks replay` template that delivers the event again. Under `destination-not-empty` from `skill update`
itself, whose directory holds anything but an unedited copy, the step is `fix-input` and `refused_dir` names the
directory, since nothing but the caller moves what `xr` did not install.

`crates/xdk/src/auth/` holds the four implementations. OAuth1 signing follows RFC 5849 (HMAC-SHA1, percent-encoded base
string, sorted parameter list). PKCE is the standard `code_verifier`/`code_challenge` flow with refresh-token rotation.

## Token store

YAML at `~/.xurl/auth.yml`, the file Go `xurl` 1.3.0 and later use. `crates/xdk/src/store/layout.rs` owns the path. A
library constructor opens the store wherever it sits and moves nothing (`locate_store`). `xr` moves a single-file store
at `~/.xurl` into the directory on the first command that opens it (`adopt_directory_layout`), and `Diagnostics` prints
the move in text output. Schema is documented in `crates/xdk/src/store/types.rs`.
The account that owns each app's developer app is recorded in `app-owners.yml` beside it
(`crates/xdk/src/store/owners.rs`), never in `auth.yml`, since Go `xurl` drops keys it does not know when it rewrites
that file. Migration logic lives in
`crates/xdk/src/store/migration.rs` and runs on every load: older formats upgrade transparently and the upgraded file is
written back. Multiple apps are stored under the same file with a per-app block.

Each OAuth2 login and each OAuth1 access pair carries `user_id`, the id of the account it belongs to, with the account's
`account_username` and `display_name` from the same answer. The id is written only from `/2/users/me` answered under
that credential (at sign-in, at the refresh of a login that lacks the id, by `xr whoami`, and by the first command that
resolves the caller's id); a new id drops the names, and a credential that replaces another starts without any, so they
cannot name another account. An answer's names are also written onto every other credential the store holds for the same
id, in any app, since the id is the account's for good; a refresh that asks X nothing keeps the names the store holds
when it writes. `xr whoami --cached` and `xr auth status` read them. `resolve_my_user_id` in
`crates/xurl-cli/src/cli/commands/accounts.rs` reads the id through `Call::auth_preflight` and sends the lookup only
when it is absent. A refresh replaces the token where it is stored: the key is the caller's label for the login, which
`xr auth oauth2 NAME` lets them choose. Another user's handle is never cached, since a handle can pass to another account.

`xr auth status` is the operator-facing surface. Programmatic access uses `xdk::store::TokenStore`.

## Output formats

`OutputConfig` (`crates/xurl-cli/src/cli/output/mod.rs`) drives seven formats, selected with `--output`:

- `text` (default): human-readable tables / formatted responses. `xr thread` prints an indented tree instead
  (`crates/xurl-cli/src/cli/output/thread.rs`), with the control characters in what X sent escaped.
- `json`: pretty-printed JSON envelope
- `jsonl` (alias `ndjson`): one JSON record per line; ideal for streaming + pipeline composition with `jaq`
- `yaml` (alias `yml`), `csv`, `tsv`: tabular and config-friendly renderings of the same envelope

Streaming endpoints emit a continuous JSONL stream when `--output jsonl` is set; non-streaming endpoints emit one record
then close.

Under a structured format, each stream carries at most one document, and warnings ride inside it. Only the record
streams write more: `-s` prints one record per line on stdout, and `webhooks listen` prints one JSON record per line. A
`tracing` event at WARN or ERROR never prints as a line of its own: `OutputConfig::keeps_warning`, the one place that
decides how a warning renders, keeps it as `{message, target}`, each distinct pair once. A failed run's error envelope
carries them as `warnings`. A run that exits 0, a dry run included, leaves stdout as it would be without the warning and
closes stderr with one `{"status":"ok"}` document that carries `warnings` when any fired and `cost` when the run sent a
request to X, and writes nothing there when it has neither. Text output prints a `warning:` line as each one fires, and
`--quiet` changes neither form.

`cost` is what a run's requests bill (`xdk::pricing`; README § "Cost Estimates"). `OutputConfig::cost`, a `Ledger` in
`crates/xurl-cli/src/cli/output/cost.rs`, holds the run's `RequestLog`, which the runner sets on `Auth` so every client
built from it records there. After dispatch the runner settles the ledger, loading the rate card only when the log holds
a request, and then the closing document, the error envelope, or the text line takes the result. A dry run quotes
instead: `DryRun::answer` takes one `Planned` per request, its credential and what it could bill. The card comes from
`XURL_RATES_URL`, which only the binary's own path reads; an in-process run takes `RunHooks::rates_url`, which fetches
nothing unless set.

Text output is written for humans and the structured formats for agents, and the two need not match word for word: text
carries prose and a help pointer, structured output carries stable fields to branch on. Every structured error carries a
kebab-case `reason` from a closed set, an `exit_code`, a human `message`, and the offending value when there is one. A
`validation` refusal also carries `rule`, the validator's kebab-case code for the input rule it broke, and its `message`
is the sentence for that rule, from the one function in `crates/xurl-cli/src/cli/output/validation.rs` that text output
and any help stating the rule also call. When the rule names the offending input, `value` carries it as given, always a
string: a validator's closure answers `Result<(), Invalid>`, and `checked` and `checked_each` in
`crates/xurl-cli/src/cli/commands/checks.rs` build the refusal with the input, the first one a batch refused. A rule no
single input broke (`too-many-ids`, `mixed-ids-and-handles`, `no-list-changes`) carries none, and so does a blank input
to those two builders, which has nothing to name. For `--forward` and `webhooks add`, `value` never repeats a URL with
an `@` in it, and a dry run's `url` and `forward.url` drop its username and password, since it may hold a credential. It
also carries a `next_step` object `{action, command | template, docs}` wherever a step exists; the table under "Which
Errors Carry a Step" in `crates/xurl-cli/README.md` gives every reason a row, and
`crates/xurl-cli/tests/all/next_step_tests.rs` holds the table to the closed set of reasons and to the step each golden
fixture shows. `action` is a closed set; `command` is runnable verbatim by a non-TTY caller, while `template` is one the
caller finishes or decides on first: angle-bracket placeholders to fill; under `confirm`, the invocation that destroys
once it runs; or, after a 401 or a 429 with no reset on the status read after `xr media upload`, the resumed wait to run
once the credential works or the window passes; and, after a 429 with no reset on a sign-in's owner lookup, the command
that records the owner. A new error picks an existing action where one fits, and does not ship without a step. Prefer
additive envelope changes: add keys rather than renaming or retyping existing ones.

A step that runs `xr` answers in the output format the failed run did. `NextStep` has no `Serialize`, and every envelope
field that holds a step holds a `CarriedStep`, which only `OutputConfig::carry` makes: it puts the format after the
program word of each step but `show-help`, spelled as the run chose it: `--json` or `--jsonl` when that flag,
`XURL_JSON`, or `XURL_JSONL` decided the format, `--output <format>` otherwise. A step built by running the invocation
again also keeps `--dry-run` and `--app` as flags: `explicit_invocation` writes what `XURL_DRY_RUN` and `XURL_APP` chose
after the program word, so the step runs the same in a shell without the variable; the sign-in that answers a refused
`auth oauth2 --step 2` is such a step. Any other step that signs in or stores a credential is not a rehearsal and takes
no `--dry-run`, and a sign-in names the app the run used, the default one included. `crates/xurl-cli/src/cli/rerun.rs`
holds the tables.

Two settings resolve by layer in `crates/xurl-cli/src/cli/settings.rs`: the output format (`--output`, `--json`,
`--jsonl`) and the page token (`--cursor`, `--after`). A typed spelling beats every variable of its setting, and of
several typed spellings the last wins, across the command word too, which the resolver reads from argv. With none typed,
two variables that name a value are refused with both named, and one decides. A boolean variable that reads false
(`XURL_JSON=0`) and an empty variable name no value. `crates/xurl-cli/src/cli/env.rs` reads `XURL_JSON`, `XURL_JSONL`,
`XURL_CURSOR`, and `XURL_AFTER` into `FlagEnv`, which `run_with_env` takes as data beside `XURL_OUTPUT` on
`EnvOverrides`, and none of the five binds in clap, since clap counts a value read from the environment as typed. A
variable that decides a setting is then checked against the arguments clap declares in conflict with its spelling, so
`XURL_CURSOR` beside `--page` is refused, and a refusal that has a variable on a side names it as an environment
variable, carries a `tip:` line that says which edit clears it, and takes a `fix-input` step with `docs` alone. A
refusal is `invalid-args` at exit 2, in the format
the caller named, which `output_intent` reads from the same layers and never refuses. Every parse of argv goes through
`crates/xurl-cli/src/cli/parse.rs`, which removes the binding of a boolean flag whose variable reads as the flag's
absent value, so a false variable is unset for the flags that keep a binding;
`crates/xurl-cli/tests/all/parse_path_guard.rs` fails for a parse anywhere else. A flag with a second spelling and a
variable goes in the settings table with no `env =` and overrides every spelling of its setting;
`crates/xurl-cli/tests/all/flag_env_guard.rs` fails for a variable bound to an overriding flag, for an override outside
the table, and for a conflict between a flag and a variable whose refusal leaves the variable unnamed.

`--dry-run` sends nothing and changes no stored credential on any command, raw mode included, and answers at exit 0 with
`{"status":"dry_run","would_succeed","exit_code", ...}` plus the command's context. `would_succeed` is `false` for an
invalid input, for a request no stored credential serves, for a sign-in whose arguments, client id, authorize URL, saved
flow, or redirect URL the real run refuses, or for a store write or an expired OAuth2 login's refresh the token store
would refuse; `reason` says which, `exit_code` is the code the real run would end on, and each refusal carries the keys
of the real run's error envelope, `message` and `next_step` among them. An invalid input answers with its real run's
`reason`, `validation`, its `rule`, and the sentence for that rule as `message`; a step that reruns the invocation keeps
`--dry-run`. `auth` names the credential the request would go out under (the `app` it is stored under, its `scheme`, and
for OAuth2 `username` and `token_expired`), read offline: an expired token is reported and not refreshed once the store
passes the check the refresh makes before it asks X, and whether X still accepts the credential is not checked. The flag
outranks `--force` and the confirmation prompt, so a destructive command's dry run answers either way;
`confirmation_required: true` appears only when the real run would stop to ask, so under `--force` the key is absent.
It is absent too when the real run refuses first: a destructive command checks its inputs and its credential before it
asks, and a store command checks the write itself, so the `confirm` template is handed out only for an invocation that
passes those checks. The `confirmation-required` refusal carries every key of the command's context that its dry run
carries, with the same value, each declared on `ErrorBody` and copied by `print_confirmation_required`; its `message`
leaves the command's name to `command`. A prompt answered no stops the command before it writes and ends the run at exit
1 through `Failure::Declined`: text prints `Cancelled: nothing was changed.` on stderr, and a structured format prints
one document there, `status` `cancelled` with `exit_code`, `message`, the command's context keys, and any `warnings`.
`response_schema` names the `xr schema` invocation for a command with a typed response, and raw mode carries none; the
same command's `--help` ends with a `Response schema:` block, both read from the schema registry. Text output summarizes
the same facts in lines (`crates/xurl-cli/src/cli/output/dry_run.rs`). The first command to open an old-format store
upgrades it once, a dry run included: a single-file `~/.xurl` moves into the directory layout and a legacy-format store
is rewritten as the current YAML (§ "Token store").

## Shortcut commands

`crates/xdk/src/api/shortcuts.rs` ships `pub fn` wrappers over the X API endpoints documented in
`crates/xdk/vendor/x-api-openapi.json`; the file is the list. Each shortcut names its endpoint through the constants
`crates/xdk/build.rs` generates from its `SHORTCUT_TEMPLATES` rows (`auth_matrix::endpoints`), maps to one CLI command
via `crates/xurl-cli/src/cli/`, and returns a typed response from `crates/xdk/src/api/response/types/`. The build script
also generates the auth matrix from the vendored spec and fails the build if a declared endpoint is absent from it;
`crates/xdk/src/api/auth_matrix.rs` wraps the generated table for runtime lookup.

### Adding a command family

A family touches the surfaces below, about ten files across the two crates. Every surface a contributor could forget is
covered by a walk that reads the live declaration (clap's command tree, the schema registry, the alias table, or the
declared endpoint list) and names what is missing, the likely cause, and the file to edit. Forget a surface, and a test
says which one. No walk checks against a list written into the test, so adding a family means editing the surfaces,
never the tests.

- **Endpoint declaration.** A `SHORTCUT_TEMPLATES` row in `crates/xdk/build.rs`: the constant name, the method, and the
  spec path. The build panics when the path is not in the vendored spec, and
  `crates/xdk/tests/all/auth_matrix_coverage.rs` fails when the generated auth matrix has no entry for it.
- **Pricing row.** The endpoint, listed in `TABLE` in `crates/xdk/src/api/pricing/rows.rs` under the row X's pricing
  page names for it, or under `Nothing` when the page lists none. `crates/xdk/tests/all/pricing_coverage.rs` fails for a
  declared endpoint the table leaves out, for a row the fixture rate card does not hold, and for an Owned Reads endpoint
  no declared read spells.
- **Sign-in scopes.** Any OAuth2 scope the endpoint requires that `get_oauth2_scopes` in
  `crates/xdk/src/auth/oauth2.rs` does not request yet. `crates/xdk/tests/all/auth_tests.rs` fails for a shortcut whose
  endpoint needs a scope the sign-in leaves out, and for a requested scope the vendored spec does not declare.
- **Shortcut.** A `pub fn` in `crates/xdk/src/api/shortcuts.rs` that reads `endpoints::<NAME>` for its method and path.
  `crates/xdk/tests/all/path_literal_guard.rs` fails on a `/2/` literal in the request layer or the mock.
- **Typed response.** A struct deriving `JsonSchema`, or an existing one, under `crates/xdk/src/api/response/types/`:
  in the file of the domain it describes, or in `mod.rs` when no one domain owns it, as with `DeletedResult` and
  `FollowingResult`, which actions in more than one domain return.
  `crates/xdk/tests/all/spec_types_validation.rs` fails when a struct field is not in the spec's schema.
- **Response fixture.** A key in `crates/xdk/tests/fixtures/openapi/example_responses.json`, with a `spec_*` test and a
  `FIXTURE_ENDPOINTS` row in `crates/xdk/tests/all/spec_validation.rs`. That file fails for a fixture with no test, no
  endpoint mapping, or a shape the spec does not give the endpoint.
- **Mock route.** A `Route` in `crates/xdk/src/testing/mod.rs` naming the endpoint constant and the fixture that answers
  it. `crates/xdk/tests/all/mock_endpoint_coverage.rs` fails for a declared endpoint the running mock does not answer.
- **Clap command.** A `Commands` variant in `crates/xurl-cli/src/cli/mod.rs` with its `after_help`. A family also has a
  file under `crates/xurl-cli/src/cli/families/` holding its subcommand enums, and, when it has several verbs, its
  declaration in the shape `crates/xurl-cli/src/cli/family_help.rs` gives. That file is declared with `pub mod` in
  `crates/xurl-cli/src/cli/families/mod.rs`, and `crates/xurl-cli/src/cli/mod.rs` re-exports its enums with `pub use`.
  `crates/xurl-cli/tests/all/golden_tests.rs` demands a `help-<command>.golden` fixture for every command.
- **Dispatch arm.** An arm in the group's module beside `crates/xurl-cli/src/cli/commands/mod.rs` (posts, reads,
  engagement, the social graph, DMs, or the family's own), and the variant on that group's line in `run_subcommand` in
  that file. The helpers an arm calls sit beside it too: input checks in `checks.rs`, single requests, dry runs, and
  confirmations in `sending.rs`, paged lists in `paging.rs`, and accounts in `accounts.rs`. A verb that acts on one
  account or on a post from the caller's account goes through `act_from_me_on_user`, `act_on_user` (`act_on_user_with`
  when other inputs ride along, as `lists members add` takes a list), or `act_from_me_on_post`, and any other write from
  the caller's account through `act_from_me`. A paged list that belongs to one user goes through `list_for_user`, or
  `list_owned_by` when the command's own inputs pick the list out, the caller's own list from a path that names no user
  (`followers` without `--of`, `dms`) through `list_mine`, a list a post owns (`likers`) through `list_for_post`, and
  any other list one request reads through `list_paged`. A verb that sends one request hands its call to
  `send_or_report`, through `send_validated` when its inputs are checked first, or `send_confirmed` when it destroys
  something, and `send_confirmed_to_account` puts the same confirmation in front of a request that names one account.
  Both stop through `Confirm::gate`, which names in the refusal the app the request's credential belongs to. One whose
  request names accounts goes through `send_to_accounts`, or `send_to_account` for one, which every helper above that
  takes an account shares: an all-digit account is a numeric id and goes out as it is, and every handle is looked up in
  one request. Each of those answers `--dry-run` with the credential its requests would go out under and what they could
  cost. `crates/xurl-cli/tests/all/dispatch_guard.rs` fails when a group's arms and its routing line disagree,
  `crates/xurl-cli/tests/all/dry_run_guard.rs` fails for a command that sends a request or changes stored state under
  `--dry-run`, or whose dry run and real run disagree on the credential, or whose `cost` leaves out a request, and the
  dry-run golden fixtures pin the envelope. `crates/xurl-cli/tests/all/confirmation_context_guard.rs` fails for a
  destructive command whose `confirmation-required` refusal leaves out a key its dry run carries, or leaves the app of
  the dry run's `auth` out of its `app` key or its `confirm` template. `crates/xurl-cli/tests/all/help_claims_guard.rs`
  fails for a command with `--max-results` that ignores the global `--limit`, for one whose endpoint declares a page
  token in the vendored spec but whose request drops `--cursor`, for one whose `-n` help states a larger page size than
  its request sends, and for one whose dry run reports a page size its request does not send; a paged list through the
  list helpers passes all four. A command with a post id argument checks it with `valid_post_id` before any other input,
  so a value that is neither digits nor a post URL is refused as `invalid-post-id` before a request goes out (`post
  --clip` has its own rule, `invalid-clip-post-id`); `crates/xurl-cli/tests/all/post_id_guard.rs` fails for a command
  that accepts one or sends first. Every input a command validates is named in the refusal:
  `crates/xurl-cli/tests/all/validation_value_guard.rs` runs each command once per argument with a malformed value, for
  real and under `--dry-run`, and fails for a validation refusal that leaves that value out of `value`.
- **Accepted auth.** A row in `crates/xurl-cli/src/cli/accepted_auth.rs` naming the endpoints the command's requests
  reach, and for a command that takes `--of`, the endpoints `--of` reaches. Each command's `--auth` help lists the
  schemes every one of them accepts. `crates/xurl-cli/tests/all/help_claims_guard.rs` fails for a command that takes
  `--auth` with no row, for a row naming no such command, and for a row whose schemes differ from the ones the
  command's dry run accepts. `crates/xurl-cli/tests/all/credential_step_walk.rs` runs each of those commands over every
  shape a store can have and with each scheme the caller can name, and fails for a credential refusal that carries no
  step, names a scheme the row refuses, or sends the caller to a step that is refused again.
- **Schema registry.** A `SCHEMA_ENTRIES` row, or a `SCHEMA_LESS_COMMANDS` name for a command with no typed response, in
  `crates/xurl-cli/src/cli/commands/schema/mod.rs`, named by the command's words as `xr help` takes them, then
  `scripts/generate-response-schemas.sh`, which writes the words joined with `-` as the file name.
  `crates/xurl-cli/tests/all/schema_tests.rs` fails for a command in neither set or in both, and for a committed schema
  that drifted.
- **Validate alias.** A `typed_alias` row, or an `UNVALIDATED_TYPES` entry for a shape the CLI builds itself, in
  `crates/xurl-cli/src/cli/commands/validate.rs`. The walk in `crates/xurl-cli/tests/all/schema_tests.rs` fails for a
  registry response type with neither, and `crates/xurl-cli/tests/all/validate_tests.rs` fails when the `--schema` help
  and the `unknown-schema` envelope disagree.
- **Examples page.** An `xr <family>` line under the use-case section it belongs to in
  `crates/xurl-cli/src/cli/commands/examples.rs`. `crates/xurl-cli/tests/all/agentic_tests.rs` fails for a family the
  page never invokes.
- **Step context.** Nothing to add for a command: its steps reach an envelope through `OutputConfig::carry`, which the
  type of each envelope's `next_step` demands. A new global flag takes a row in `CARRIED_GLOBALS` or in
  `DROPPED_GLOBALS` with its reason, and a new `NextAction` a row in `FORMAT_POLICY`, both in
  `crates/xurl-cli/src/cli/rerun.rs`. `crates/xurl-cli/tests/all/rerun_walk.rs` fails for a flag or an action with
  neither, and runs every command over every store shape, as a real run, a dry run, and a run under `--app`, failing for
  a step that drops what its run asked for. `crates/xurl-cli/tests/all/rerun_env_tests.rs` spawns `xr` with the
  variables set and none of the flags.
- **Completions.** `scripts/generate-completions.sh`; CI's completions freshness gate fails when they are stale.
- **Audit vocabulary.** A new top-level command word that anc does not count as a standard verb goes in
  `domain_verbs` in `.anc.toml`. CI's `Agent-native audit` warns once too few of `xr`'s commands use standard or
  declared words, and that warning takes its score below the job's floor.

Re-bless a golden fixture only where a surface above says the content moved, with
`XURL_GOLDEN_BLESS=1 cargo test -p xurl-rs --test all golden_tests::`; a fixture that moves for any other reason is a
defect.

`crates/xurl-cli/tests/all/recipe_guard.rs` checks this section: every file it names exists, every walk (a test whose
failure message carries a `Cause:` line) is named here, and no document lists the shortcut functions by hand.

### Command grammar: flags vs subcommands

- Flags never select endpoints. A flag tunes one endpoint's request (auth method, output shape, pagination, fields); it
  never retargets the path. One exception: a flag naming another user may pick that user's endpoint over the caller's
  own, so `xr followers` reads the caller's own list from the endpoint for the signed-in user, and `xr followers --of
  @jack` reads jack's.
- A standalone action or read in the core domain gets its own top-level command word: `dm`/`dms`,
  `bookmark`/`bookmarks`, and `timeline`/`mentions` are separate commands because they are separate endpoints.
- A subcommand family groups a noun that owns several operations: tooling nouns (`auth`, `skill`, `schema`,
  `completions`) and API namespaces with sibling endpoints (`media` over `/2/media/*`, `usage` over `/2/usage/*`).
- An action is a verb, and sibling families name the same action with the same verb. A change to a resource is
  `update`, its fields given as flags (`lists update --name`); deleting one is `remove`; taking a scheduled event off the
  calendar is `cancel`, under `calls scheduled` and `broadcasts scheduled` alike. A read can be named for what it
  returns (`conversations history`, `lists pinned`, `notes written`).
- A renamed command word gets a row in `crates/xurl-cli/src/cli/retired_verbs.rs`, so the old word refuses naming its
  replacement rather than running as an alias.
- A command is an admin shortcut or a read: it adds, updates, removes, or cancels a resource, or reads one. No command
  acts inside a live broadcast or call, such as going live, ending one, or sending, removing, or muting in its chat;
  that belongs to the app that drives the session. So does an action X allows during a live broadcast or call that can
  change who is on air, even when it reads as roster admin: inviting or removing a co-host, and putting a speaker on
  air. The library keeps its shortcuts for these endpoints in `crates/xdk/src/api/shortcuts.rs` for an embedder that
  drives a session, and raw mode reaches them.

Routing a new endpoint: when an existing family noun owns it (an API-namespace sibling), add a subcommand there; when it
stands alone in the core domain, add a top-level command; never add an endpoint-selecting flag to an existing command.

## Architecture

The repository is a Cargo workspace with two members: `crates/xdk` (package `xdk-rs`, library target `xdk`) and
`crates/xurl-cli` (package `xurl-rs`, binary `xr`). Paths below are relative to the member's `src/`.

- `crates/xdk/src/api/`: HTTP client (`request/`: client and option types in `mod.rs`, URL rendering in `url.rs`,
  auth-scheme selection in `auth_header.rs`, transport in `transport.rs`), endpoints (`endpoints.rs`), shortcuts
  (`shortcuts.rs`), media upload (`media.rs`), and typed responses (`response/`).
- `crates/xdk/src/auth/`: OAuth1 (HMAC-SHA1 per RFC 5849), OAuth2 PKCE (interactive + headless via callback handler),
  Bearer token. PKCE pending-state is in `pending.rs`; the callback HTTP server is `callback.rs`.
- `crates/xurl-cli/src/cli/`: clap-based CLI. `commands/mod.rs` builds the client, runs raw mode, and routes each
  command to its group; `checks.rs`, `sending.rs`, `paging.rs`, and `accounts.rs` beside it hold what the groups share,
  and the other files hold one group each (posts, reads, engagement, the social graph, DMs, usage, broadcasts, calls,
  webhooks, media), the tooling commands (schema, skill, validate, examples), streaming, and `commands/auth/`, where
  `mod.rs` routes to `signin.rs`, `session.rs`, and `apps.rs` and owns `AppStatusEntry`, while
  `types.rs` holds the bearer-source enum and the redirect-URI shapes.
- `crates/xdk/src/webhooks/`: the webhook receiver. It binds an address, answers X's CRC check, and yields each event
  whose signature verifies, on hyper's HTTP/1 server; `xr webhooks listen` prints what it yields.
- `crates/xdk/src/config/`: env-var-based configuration.
- `crates/xdk/src/store/`: YAML token store at `~/.xurl/auth.yml`; multi-app, with `migration.rs` for transparent
  upgrades.
- `crates/xurl-cli/src/cli/output/`: `OutputConfig` for text/json/jsonl formatting; `delimited.rs` holds the csv/tsv
  serializer.
- `crates/xdk/src/error.rs`: `Error` (re-exported as `xdk::Error`) via `thiserror`; `Error::exit_code()` encodes the
  exit-code contract.
- `crates/xdk/src/lib.rs`: public library surface. The `xdk` library is consumable from downstream Rust crates; the
  binary `xr` is one consumer among potentially several. `crates/xurl-cli/src/lib.rs` exposes the CLI module only so the
  binary's own tests can drive it in-process; it is not an embedder API.

### Where a change goes

The line between the crates holds on four rules; a change that crosses one belongs on the other side.

1. **Dependencies.** The library's graph carries no `clap`, `clap_complete`, `colored`, or `open` on any feature
   combination: `cargo tree -p xdk-rs --all-features -i <crate>` is empty for each, and CI's `Consumer check` compiles
   an out-of-package embedder against the documented surface.
2. **I/O.** The library returns data, URLs, and `tracing` events (targets `xdk::wire`, `xdk::media`, `xdk::vocabulary`,
   `xdk::auth`, `xdk::store`, `xdk::config`, `xdk::webhooks`, `xdk::pricing`); it never writes to stdout or stderr and
   never opens a browser. It reads the process environment in one place, `EnvOverrides::from_env`, which takes the
   client variables (`CLIENT_ID`, `CLIENT_SECRET`, `REDIRECT_URI`, `AUTH_URL`, `TOKEN_URL`, `API_BASE_URL`, `INFO_URL`,
   `XURL_BEARER_TOKEN`); `HOME`, `XURL_OUTPUT`, `XURL_JSON`, `XURL_JSONL`, `XURL_CURSOR`, `XURL_AFTER`,
   `XURL_TOKEN_STORE`, `NO_COLOR`, `XURL_SKILL_HOME`, `XURL_RATES_URL`, the skill hosts' config- and base-directory
   variables (named in `crates/xurl-cli/src/cli/skill_install/skill.json`), and the `PATH` and `PATHEXT` that find a
   `webhooks listen` program are read once, in `crates/xurl-cli/src/cli/env.rs`. Binding the loopback OAuth2 callback
   listener, binding the webhook receiver, and reading or writing `~/.xurl/auth.yml` are network and file I/O, and
   belong to the library.
3. **Surface.** Every published module is one an embedder calls (`api`, `auth`, `config`, `error`, `store`, `webhooks`,
   and `testing` behind its feature). Machinery only `xr` reaches is `pub` and `#[doc(hidden)]`, with a comment naming
   the `xr` path that uses it. The CLI crate's `xurl` library target is doc-hidden and exists so its integration tests
   can drive the dispatcher in-process.
4. **Errors.** The library states the fact: an `Error` variant plus `kind()`, `exit_code()`, `next_action()`, and
   `docs_url()`, each matched exhaustively in-crate. A refused input is `Error::Validation { rule, value }`, the rule's
   kebab-case code and the offending input, never prose. The binary composes the sentence: the `Auth Error:` prefixes,
   the recovery wording, `next_step.command` and `template`, and the envelope live in `crates/xurl-cli/src/cli/output/`.
   Exit codes sit on the library side because they are part of the closed classification an embedder branches on; the
   wording is not.

Deciding where a new feature lands:

- It talks to X (an endpoint, an auth scheme, a media phase, a stream), reads or writes the credential store, or
  classifies a failure: `crates/xdk`. The shortcut, its typed response, and its `Error` arm land there; the `xr` command
  that exposes it is a separate change in `crates/xurl-cli`.
- It parses argv, renders output in any format, reads terminal-shaped environment, prompts, opens a browser, installs a
  skill bundle, or turns an error into prose: `crates/xurl-cli`.
- `xr` needs a library internal no embedder would call: `pub` plus `#[doc(hidden)]` in the library with a comment naming
  the `xr` path; never `pub(crate)` (it does not cross crates) and never a copy in the binary.
- A new dependency goes in the library only when an embedder's build needs it; test-only helpers sit behind the
  `testing` feature; anything terminal-shaped goes to the binary.

Three placements are fixed: `schemars::JsonSchema` derives on the response types are library (an embedder can emit the
same schemas an MCP tool definition needs; `xr schema` is the binary); the token store is library and shared by both
crates, while `XURL_TOKEN_STORE` is the binary's alone; sign-in logic (PKCE, the callback listener, the token exchange)
is library, and opening the browser and printing the paste-the-URL advice is binary.

## Quality bar

- Clippy clean, edition 2024 (`cargo clippy -- -D warnings`)
- Formatted with rustfmt (`cargo fmt --check`); style edition pinned in `rustfmt.toml`
- No `unwrap()` in production code
- Comprehensive tests (`cargo nextest run`, plus `cargo test --doc`): unit and integration
- Zero broken tests policy: a failing test on `dev` blocks new work until it's fixed or reverted, not until "later"
- `cargo deny check` passes (advisories, licenses, bans, sources)
- Cross-platform: Linux, macOS, Windows (MSVC). Pre-push and CI both run a Windows compatibility check.

The pinned toolchain (`rust-toolchain.toml`) is the supply-chain anchor. Rustup verifies component SHA256s from the
distribution manifest; the pin is effectively a SHA pin. Bump via reviewed PR only after a new stable has aged ≥3 days.

## Testing

```bash
scripts/dev-setup.sh                        # install the tools below at the versions in .github/tool-versions
cargo nextest run --workspace               # unit + integration; stops at the first failure
cargo nextest run --workspace --profile ci  # what CI's `Tests` jobs run: all but surface_bump_tests::, and a failed one once more
cargo nextest run -p xurl-rs --test all cli_tests::  # one file's tests
cargo nextest run -p xurl-rs --test all -E 'test(/^cli_tests::.*help/)'  # one file's tests, filtered by name
cargo test --doc --workspace                # doc tests, which nextest does not run
cargo nextest run --workspace --run-ignored only  # the TLS probe, and the live smoke under XURL_LIVE_SMOKE=1
XR_BIN="$PWD/target/debug/xr" bash crates/xurl-cli/tests/skill/contract.sh  # the skill against a built xr
scripts/hooks/pre-push                      # local CI mirror (fmt, clippy, nextest, doc tests, msrv, doc, doc over
                                            # private items, examples, the offline example run, TLS feature cells,
                                            # the docs.rs feature set, deny, shellcheck, Windows cross-clippy,
                                            # markdownlint, actionlint, the release scripts' bats suite when
                                            # scripts/release/ changes, the rate card scripts' bats suite when
                                            # they or pricing/ change; cargo-hack powerset when installed)
```

Each crate's integration tests build as two binaries, `tests/all/` and `tests/isolated/`. A new test file goes in
`tests/all/<name>.rs`, with `mod <name>;` in `tests/all/main.rs` and `use crate::common;` for the shared helpers, and a
test that sets or removes a process variable goes in `tests/isolated/`. `-p` goes with every `--test all`, since both
crates have that target. A `<file>::` filter matches by substring, so in `xurl-rs` `schema_tests::` also runs
`envelope_schema_tests::`; `-E 'test(/^schema_tests::/)'` runs the one file. `test_layout_guard` holds the layout
(`test-layout/undeclared-module`, `test-layout/stray-file`, `test-layout/isolation`), and `test_invocation_guard` holds
each command that names a test target (`test-invocation/unknown-target`).

cargo-nextest is the one test runner, locally, in CI's four `Tests` jobs, and in the `Features` cells `all features` and
`testing`, each test in its own process across every binary at once. The doc tests run under `cargo test --doc`, and two
CI jobs run a target of their own under `cargo test`: `Windows program target` the `webhooks_program_tests::` tests and
one `webhooks_tests::` test, and `Consumer check` the consumer crate. `.config/nextest.toml` holds two profiles:
`default`, which the hook runs and which stops at the first failure, and `ci`, which runs everything, eight tests at a
time, and reruns a failed test once. Under either, a test that fails and then passes on a retry fails the run, labeled
`FLKY-FL`, which says to hunt a race rather than a regression; a retry from `--retries` counts the same. Both end a hung
test after five minutes and name it, as `TIMEOUT` under `default` and `TRY n TMT` under `ci`'s retry. Each `Tests` job
adds `--partition hash:k/4`, which picks the quarter of the tests it runs. Tests that cannot share a machine go in a
nextest test group with limited concurrency, not a serial run of everything.

The tests of `scripts/check-surface-bump.sh`, `surface_bump_tests::`, are the one group the `ci` profile leaves out, by
its `default-filter`. `scripts/gated-tests` lists each such group on a line: the nextest filterset that selects it, a
tab, and the regex of the paths it reads (for these, the script, the changelog generator, the PR template, the test
file, `completions/`, `schema/`, `ci.yml`, and `nextest.toml`). `Release scripts` in `ci.yml` takes the filterset of
each line whose paths changed, every line on a release PR, from the `Classify the surface bump inputs` step, and runs
them with `--ignore-default-filter` over the `all` binary of `xurl-rs`; a PR that changes none of those paths runs the
job's bats suites alone and still reports it, and a list the step cannot read fails the step. `scripts/hooks/pre-push`
reads the same file and leaves a gate's tests out of its `cargo nextest run` when the push changes none of its paths; a
hand run runs everything. `crates/xurl-cli/tests/all/gated_tests_guard.rs` fails, naming `.config/nextest.toml` and
`scripts/gated-tests`, when the `ci` profile's `default-filter` is anything but `not (<filterset>)` for each line, joined
by ` and `, so a line cannot leave tests running in `Tests` and a leftover exclusion cannot leave tests running nowhere.
Each case reads a copy of the files `check` needs, not every schema of the repository, because the script spawns one
`jq` per schema file for each tree; only `surface_reads_commands_flags_values_and_schema_leaves` reads them all.

A development build run by hand moves a single-file `~/.xurl` into the directory layout like any other `xr`, and a
released `xr` 4.3.0 or earlier cannot read the store afterwards. Set `XURL_TOKEN_STORE` to a scratch path for a manual
run unless the move is intended.

Tests never resolve the real home directory. Build stores and auth on an explicit path under a `tempfile::TempDir`
(`TokenStore::new_with_path`, `Auth::new_with_store_path_and_overrides`, `run_with_store_path`).
`crates/xurl-cli/tests/all/store_isolation_guard.rs` fails the suite when a test file names `Auth::new(`,
`TokenStore::new()`, `TokenStore::with_credentials(`, `Client::from_env(`, `default_store_path()`,
`default_pending_path()`, any `dirs::` call or `env::home_dir(`, sets, removes, or reads `HOME` or another home variable
(`USERPROFILE`, `TMPDIR`, `CARGO_HOME`, `RUSTUP_HOME`, an `XDG_` directory), clears or bulk-sets a child's environment,
or spawns the `xr` binary outside `common::xr()` and `common::xr_with_store` (which point `XURL_TOKEN_STORE` at an
unwritable scratch path or the test's own temp store); a test that must touch the real path goes on its allowlist with
the reason. A companion guard in `crates/xurl-cli/tests/all/agentic_tests.rs` derives every environment variable either
crate reads and fails when `xr --help` does not advertise one.

Tests never read the process environment either: they pass `EnvOverrides` carrying the values the test names on top of
`common::offline()`, to `Config::from_overrides` and `Auth::new_with_store_path_and_overrides`. `#[serial]` orders the
few tests that export a variable against one another, not against a test beside them that reads the process, and a
reading test also picks up whatever the developer's shell exports. `crates/xurl-cli/tests/all/env_mutation_guard.rs`
fails the suite when a test sets or removes a variable, or calls `Config::new()`, `Config::default()`,
`Auth::new_with_store_path(`, `EnvOverrides::from_env()`, or `env::from_process(`, outside its allowlists of the tests
that prove the process read.

Tests send nothing to X either. A config that names no endpoint falls back to `DEFAULT_API_BASE_URL` and
`DEFAULT_TOKEN_URL`, so `common::offline()` (`crates/xdk/tests/support/offline.rs`, which both crates' tests include
with `#[path]`) points the API, the token endpoint, and the authorize URL at `http://127.0.0.1:1`, where nothing
listens, and a test names its mock's URL on top of it. `common::xr()` and its siblings set the same three variables on a
spawn, and `XURL_RATES_URL` to `off`, which a test overrides with its own after them.
`crates/xurl-cli/tests/all/offline_guard.rs` fails the suite, naming file and line, for an `EnvOverrides` built on a
`default()` call, a `Client::builder()` with no `.base_url(` or with an OAuth2 credential and no `.token_url(`, `run`,
`run_with_store_path`, and a config built from the process, which read it, a spawn that removes an endpoint variable or
`XURL_RATES_URL` or sets one outside the loopback (the rates URL may be `off`), and a production host or default
constant, `DEFAULT_RATES_URL` included, named as an endpoint. Its `ALLOWLIST` names the tests that check a default and
send nothing, and its `LIVE` list names the `#[ignore]`d probes that reach X on purpose (the TLS handshake and
`live_smoke`); the guard fails when a `LIVE` test is not ignored.

A test that awaits through a long loop and sends no request, such as a walk over every command or endpoint, can end with
tokio's coop budget spent, and a `MockServer` dropped then never returns: its drop blocks on a tokio lock, whose wake
tokio defers to the scheduler that blocked thread would have to run. Run such a loop through `walk` in
`crates/xurl-cli/tests/common/invoke.rs`, which drops its state outside the runtime, or end the test with
`tokio::task::yield_now().await`, which refills the budget. `crates/xurl-cli/tests/all/walk_tests.rs` holds `walk` to
this.

A test waits on the code under test only for a bounded time, so a change that never delivers what it waits for fails the
test in seconds and does not hold the run until the runner's five-minute kill. `crates/xdk/tests/support/bounded.rs`
(`common::bounded` in both crates) holds `PATIENCE` and `within`, which awaits a future for that long and panics naming
the wait; a test on a paused clock takes `within_for` with its limit in that clock's time. A server a test stands up
to send what a mock cannot, such as an answer that breaks off, is `common::stub::Stub` in `crates/xurl-cli`, whose
`finish` fails the test when no request reached it. A wait that spins or blocks the test's own thread never reaches a
timer, so it has no bounded form.

`scripts/hooks/` holds a pair, activated together by `git config core.hooksPath scripts/hooks`: `pre-commit` runs
format, workflow, and markdown checks when a file of their kind is staged (the format check is `cargo fmt -- --check`
over every crate, the others read only the staged files), and `pre-push` runs the CI mirror over the repo. Run
`scripts/hooks/pre-push` by hand when `core.hooksPath` is unset; invoked that way it sweeps everything, where the hook
path scopes each step to what the push changes.

Six CI gates have no hook counterpart and fail only on the PR: completions freshness, the package check, the public-API
semver gate, the agent-native audit (with the release binary's size ceiling on a release PR), `Skill contract`, and
`Windows program target`, the `webhooks listen` program-target tests on a Windows runner. Run the first five yourself
when a change touches the CLI surface, the library API, the release profile, or the skill; the sixth needs a Windows
machine.

The skill that teaches an agent to drive `xr` is `crates/xurl-cli/skills/xurl-rs/`, and `crates/xurl-cli/tests/skill/`
holds its harness and evals. `build.rs` embeds the skill directory in `xr`, and `xr skill install` and `xr skill update`
write it to disk with a `.xr-skill.json` record of each file's SHA-256. `update` replaces a copy only when it matches
that record, or when it is a clone of the repository an earlier `xr` installed from whose files match
`skill_install/legacy_clone_files.txt`. A change to behavior the skill states updates the skill in the same PR.
`Skill contract` builds `xr` (`cargo build --locked --bin xr`) and runs the harness: `contract.sh` runs what the skill
documents against that binary and a loopback stub, `run.sh` tests the skill's two scripts against a stand-in `xr`, and
`core-env-guard.sh` fails a test script that could read the developer's own environment. To refresh the skill, probe the
build only through `tests/skill/xr-sandbox.sh`, which isolates the store and sends nothing to X, correct each claim the
binary contradicts, and move the harness rows with the text. `metadata.xr-version` in `SKILL.md`'s frontmatter is the
one place the skill names a release, and `skill_bundle_tests` fails when it differs from the crate version.

On `dev`, `.claude/skills/spec-refresh/backtest/run.sh <case> --phase decide` replays a past spec refresh through the
spec-refresh skill in an isolated container and scores the run's decisions against what the refresh settled on; its
`README.md` gives the prerequisites and how to read the report. Commit a change to the skill, or to the task's model
that `references/task-setup.md` names, then replay a case it bears on. `run.sh all` replays every case and takes the
host for hours, so it starts only when no other build runs.

### `pre-push/missing-tool`

`scripts/hooks/pre-push` runs the tests through nextest, and `cargo nextest show-config version` exited 101, because
cargo finds no nextest, or 92, because nextest is older than `.config/nextest.toml` requires. The hook prints that error
above the code. Run `scripts/dev-setup.sh`, which installs the version `.github/tool-versions` names; nextest's own
hint, `cargo nextest self update`, moves past that version. The hook stops before its first cargo step, and a push that
reaches no cargo input does not need the tool.

### `pre-push/nextest-config`

`cargo nextest show-config version` exited 96: nextest cannot parse `.config/nextest.toml` as TOML. The hook prints
nextest's error, which names the line and column, above the code. Fix the file and push again; installing nextest again
changes nothing. A value nextest parses but rejects, such as an unknown `flaky-result`, passes this check and fails at
the test step. When nextest meets the required version but not a recommended one, it exits 10 and warns, and the push
goes on.

### `nextest-config/unsafe-retry`

A profile in `.config/nextest.toml` does not resolve `flaky-result = "fail"`, or one of its overrides sets another
value, so a test that fails and then passes on a retry would turn the run green. The retry can come from `retries` in
the file, `--retries`, or `NEXTEST_RETRIES`, so every profile is held to this whether it retries or not.
`[profile.default]` sets it and every profile inherits it. The message names the profile that writes the key, or
`profile.default` when none does; set `flaky-result = "fail"` there.

### `nextest-config/no-termination`

A profile's `slow-timeout`, or an override's, has no `terminate-after`, so a hung test runs until the runner kills the
job and the log never names it, or sets `on-timeout = "pass"`, which counts the test it ends as passed. A profile that
neither sets nor inherits one is on nextest's built-in, which never ends a test. The message names the profile that
writes the key, or `profile.default` when none does. Set `slow-timeout = { period = "60s", terminate-after = 5 }`. Under
the `ci` profile's retry, `period` × `terminate-after` × 2 plus the build stays under a `Tests` job's 20-minute timeout.

### `test-layout/undeclared-module`

A `.rs` file under a member's `tests/all/` or `tests/isolated/` is reached by no `mod` line from that binary's
`main.rs`. Cargo never compiles it, so its tests never run and the run stays green. Add the `mod <name>;` line the
message names, in `main.rs` for a file beside it and in the parent module's file for a nested one.

### `test-layout/stray-file`

A `.rs` file sits directly under a member's `tests/`. Cargo builds each such file as a test binary of its own, which
links the crate once more. Move it with `git mv` to `tests/all/<name>.rs`, add `mod <name>;` to `tests/all/main.rs`, and
change any `mod common;` in it to `use crate::common;`.

### `test-layout/isolation`

The environment-mutation allowlist in `crates/xurl-cli/tests/common/env_allowlist.rs` names a test in a file under a
member's `tests/` and outside `tests/isolated/`. A variable that test sets or removes reaches every test that shares its
binary. Move it to the file the message names under `tests/isolated/`, keeping its name, declare that module in
`tests/isolated/main.rs`, and point the entry's `file` there. A test that uses `crate::common` also needs
`#[path = "../common/mod.rs"] mod common;` in that `main.rs` when it declares no `common`, as `xurl-rs`'s does. The rule
leaves out the unit tests under `src`.

### `test-invocation/unknown-target`

A `cargo test` or `cargo nextest run` command names a `--test` target that no package has, or filters `all` or
`isolated` by a module that binary does not declare, so it fails or runs none of the tests it means to. The guard reads
`.github/workflows/`, `scripts/`, `.config/nextest.toml`, the root runbooks, the READMEs, and the `.rs` files under each
member's `src/` and `tests/`; plans, `docs/solutions/`, and changelogs record history and are left out. Use the command
the message names, `-p <package> --test all <module>::` or `--test isolated <module>::`. When no binary declares the
module, name one that the target's `main.rs` declares.

## Releasing

See [`RELEASES.md`](RELEASES.md) for the operational runbook, [`RELEASES-PREFLIGHT.md`](RELEASES-PREFLIGHT.md) for the
pre-cut go/no-go checklist, and [`RELEASES-RATIONALE.md`](RELEASES-RATIONALE.md) for the why behind every rule. The
short version: feature branch → PR to `dev` (squash) → `dev`'s tree overlaid onto `release/v<version>` cut from `main` →
PR to `main` (squash) → `scripts/release/tag-release.sh` pushes the annotated tags in one push → the binary's tag run
dispatches `release.yml` onto `main`, and the library's tag runs `release-lib.yml`.

### Spec-refresh PRs

The spec-drift workflow checks X's published spec hourly and opens or updates one PR to `dev` (head `spec-refresh`),
whose body carries the drift and points at the procedure, the `spec-refresh` skill in `.claude/skills/spec-refresh/` on
`dev`. When a scheduled run changes the PR, the workflow starts the spec-refresh task, a Claude cloud task that follows
that skill unattended: it reconciles the refresh, merges it to `dev`, releases it alone, and stops for Brett on what the
skill reserves for him. To run it by hand, invoke the reconciling agent in a `dev` checkout as "Triage and fix PR #N"
with that skill. The workflow finds the open refresh PR by the phrase "refresh vendored X API spec" in its title, so a
retitled PR keeps that phrase.

A refresh adds a command only where one fits `xr`: the endpoint belongs to a family `xr` has or a domain it serves, uses
a credential `xr` holds, and is a read or an action a user or agent would run from a CLI. An endpoint that acts inside a
live broadcast or call fails the test, as § "Command grammar" says. `xr` supports an API feature
fully, in part, or not at all. Full support is a command for every operation. Partial support is a family where some
operations have commands and others stay raw by decision, as `xr calls` leaves the live-call endpoints. No support is a
feature with no command at all, such as XChat, whose encryption needs keys `xr` does not hold. Raw mode reaches every
endpoint in each case. The reconciling agent builds the commands that fit. For an endpoint that does not, it records an
`endpoint-decisions.json` entry itself only when the endpoint matches an existing entry's deciding factor exactly, by the
skill's precedent rule, copying that entry's status and `revisit_when` and marking the entry
`"by": "agent, on #<N>, per <precedent-id>"`; every other decision it proposes, and a person makes.

`endpoint-decisions.json` records what was decided for every spec operation without a shortcut command: the
operations, the status, the reason, and who decided and when. `raw-only` and `not-supported` mean no command until
`revisit_when` fires (`never`, a GitHub pull request merging, or a crate being published); `planned` names a command
family to build, and its entry goes when the command ships. A refresh PR's body lists the added operations a decision
covers, so none is decided again, and the daily run's summary reports each trigger as fired or holding
(`scripts/endpoint-decisions.sh triggers`). Only a person changes a decision, and a `raw-only` or `not-supported` one
only once its trigger has fired. `jaq '.decisions[] | select(.by | startswith("agent"))' endpoint-decisions.json` lists
the entries an agent recorded; a person approves one by putting their name in its `by`.
`crates/xdk/tests/all/endpoint_decisions.rs` fails for a spec operation with neither a shortcut nor a decision, for an
entry naming an operation the spec lacks, and for a decision covering one that has a shortcut.

Every refresh ships alone, as at least a patch of `xr` and of `xdk-rs` (`RELEASES.md` § Spec-refresh releases), so
each refresh PR's Changelog carries its own bullets. Its `xurl-rs` block takes one `### Changed` bullet that the vendored
spec moved: the upstream revision, and what the refresh changes for an `xr` user, such as the operations raw mode now
reaches, or that nothing a command sends or reads changed. Its `xdk-rs` block takes one `### Changed` bullet that the
public `API_SPEC_*` constants follow the new content. Anything else a user of `xr` or an embedder of `xdk-rs` can
observe, such as a command added, behavior fixed because X changed something, or a type that changed, adds its own
entry under its usual heading in each crate whose surface it touches.

### Rate card job

`.github/workflows/x-rates-drift.yml` runs daily from `main`. It assembles `pricing/x-api-rates.json` from X's pricing
page with `scripts/assemble-x-rates.sh`, and when the card differs it lands it on `main` through a GitHub App made for
this job, then brings `dev` to the same card by an auto-merged pull request from `rates/x-api-rates-dev`. The pull
request to `main` comes from `rates/x-api-rates` and merges only when `scripts/x-rates-gate.sh` passes it.
`guard-release` and `guard-provenance` go red on that pull request, since it is not a release, and the App's bypass
merges past them. While a `release/*` pull request to `main` is open the job opens nothing.

The job needs the `rates` environment, which only `main` deploys to, holding the App's key in the
`RATES_APP_PRIVATE_KEY` secret and its client id in the `RATES_APP_CLIENT_ID` variable. The App has Contents and Pull
requests write and is installed on this repository alone.

A red run's summary says which of these happened:

- The pricing page could not be fetched. `main` keeps its card, and the next daily run tries again.
- The assembler refused the page, naming the table or row it could not read, and `main` keeps its card. Reproduce it on
  a saved copy of <https://docs.x.com/x-api/getting-started/pricing.md> with
  `scripts/assemble-x-rates.sh page.md pricing/x-api-rates.json`, then fix the parser and
  `scripts/tests/fixtures/x-pricing.md`.
- The card failed the schema check in the `assemble` job, so the assembler and `pricing/x-api-rates.schema.json`
  disagree. `main` keeps its card.
- The gate refused the pull request to `main`, naming the condition, and left it open. The next run that finds the card
  differs resets the branch and tries again.
- A row was removed or renamed. The card landed on both branches, and the run names the rows, since anything that looks
  a row up by name has to follow. A renamed row is followed, together, by the endpoint table in
  `crates/xdk/src/api/pricing/rows.rs` that the coverage walk names and the fixture card
  `crates/xdk/tests/fixtures/x-api-rates.json` that the walk reads.

If the pull request to `dev` never opened or never merged, bring `main`'s card to `dev` in a pull request of your own.
The job opens it only while `main`'s card differs from the page, and `scripts/release/drift.sh` refuses to cut a release
while `dev` lacks `main`'s card.

## Known differences from the Go original

See [`KNOWN_DIFFERENCES.md`](KNOWN_DIFFERENCES.md) for intentional deviations from
[`xdevplatform/xurl`](https://github.com/xdevplatform/xurl).

## Documented solutions

On `dev`, `docs/solutions/` is a symlink to `~/dev/solutions-docs/`, a shared, searchable archive of past solutions and
best practices organized by category with YAML frontmatter (`module`, `tags`, `problem_type`). Search with
`qmd query "<topic>" --collection solutions` before implementing or debugging in a documented area; the corpus crosses
repos and already captures known pitfalls.

`CONCEPTS.md`, on `dev` alongside the engineering docs, holds the shared domain vocabulary (entities, named processes,
and status concepts with project-specific meaning), relevant when orienting to the codebase or discussing domain
concepts. Neither the symlink nor `CONCEPTS.md` ships to `main`; `guard-main-docs` blocks both.
