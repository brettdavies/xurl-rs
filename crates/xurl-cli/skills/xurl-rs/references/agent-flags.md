# Agent flags: output, pagination, dry-run, env-var precedence

This file enumerates the global flags every `xr` command honors. The per-command flags are documented by
`xr <cmd> --help`.

## Output format

```bash
xr <cmd> --output <text|json|jsonl|ndjson|yaml|csv|tsv>
xr <cmd> --json                         # shorthand for --output json
xr <cmd> --jsonl                        # shorthand for --output jsonl
XURL_OUTPUT=json xr <cmd>               # env var equivalent
XURL_JSON=1 xr <cmd>                    # env var equivalent to --json
```

A typed `--output`, `--json`, or `--jsonl` beats all three variables, and of several typed the last wins. See
[Env-var precedence](#env-var-precedence).

| Format   | What it emits                                                                                |
| -------- | -------------------------------------------------------------------------------------------- |
| `text`   | Human-readable, colored, default; the pretty JSON document when stdout is a pipe             |
| `json`   | The document, pretty-printed (compact with `--raw`)                                          |
| `jsonl`  | The same document, compact on one line                                                       |
| `ndjson` | Identical to `jsonl`                                                                         |
| `yaml`   | YAML serialization of the JSON shape; `yml` is an alias                                      |
| `csv`    | Comma-separated, best-effort flattening of the top level; nested values are JSON-stringified |
| `tsv`    | Tab-separated, same flattening                                                               |

**No format splits a list response into one line per post or user.** `xr search … --output jsonl` prints the whole
`{"data":[…],"meta":{…}}` document on one line, so `--output jsonl | jaq '.id'` answers `null`. Per-record lines come
from a filter on the document (`scripts/paginate.sh` does this across pages):

```bash
xr search "rustlang" -n 100 --output json | jaq -c '.data[]?'
```

A streaming endpoint (`xr /2/tweets/search/stream --auth app`) is where one line is one record: every chunk the stream
delivers is printed as its own line under any structured format, and text mode adds `Connecting…` / `End of stream`
banners around them. `xr` streams every path the X API spec it vendors marks as streaming (the search and sample
streams, `/2/likes/firehose/stream`, the compliance streams, `/2/activity/stream`, …) without `-s`; `-s` / `--stream`
forces streaming on any other path.

Formats outside this enum (e.g. `toml`, `xml`) are rejected at flag parsing: a JSON `invalid-args` envelope on stderr
listing the possible values, exit `2`, whether the value came from `--output` or `XURL_OUTPUT`. A miscased `text`
(`--output Text`) keeps the plain-text error.

### `--raw`

```bash
xr <cmd> --raw                          # strip ANSI in text mode; compact JSON otherwise
XURL_RAW=1 xr <cmd>
```

Use `--raw` when piping `--output json` to another tool that doesn't want pretty-printing. It compacts the error
envelope on stderr too, a flag-parsing failure under a subcommand (`xr post --output json --raw`) included, so a log
that wants one line per document gets one either way.

### Color control

```bash
xr <cmd> --color <auto|always|never>
XURL_COLOR=never xr <cmd>
NO_COLOR=1 xr <cmd>                     # always wins, per https://no-color.org
```

When stdout is not a TTY, color auto-strips even with `--color auto` (the default).

### TTY behavior

When stdout is not a TTY: color stripped and human-only banners suppressed. A confirmation prompt follows stdin, not
stdout: `xr delete 1 | cat` on a terminal still asks. Add `--no-interactive` (or `XURL_NO_INTERACTIVE=1`) so a command
that would ask fails with an envelope instead.

## Quiet, verbose, and tracing

```bash
xr <cmd> --quiet                        # XURL_QUIET=1; suppress non-essential output; errors still hit stderr
xr <cmd> --verbose                      # XURL_VERBOSE=1; log request and response details
xr <cmd> --trace                        # add X-B3-Flags trace header (per-request only, no env var)
```

`--quiet` plus `--output json` is the canonical agent pattern: structured success, structured error, no banner noise.

`--verbose` prints the request line, the response status, and the response headers (including `x-rate-limit-*`) on
stderr **in text mode only**, plus one `info:` line per legacy post-vocabulary key a typed verb renamed
(`info: X sent retweet_count; read as repost_count (number)`). It does not print the response body. Under any structured
`--output`, and under `--quiet`, all of it is suppressed, so stderr holds only the error envelope or the
[`cost` and `warnings` document](output-envelope.md#cost-and-warnings).

To see the body exactly as X sent it, take the path from the `> GET` line and request it in raw mode, which prints the
body without the typed verb's renames or filled-in fields:

```bash
xr whoami --verbose 2>wire.log >/dev/null        # wire.log: the "> GET <url>" line, the status, the headers
xr '/2/users/me?user.fields=created_at' --output json   # the body as sent
```

## Interactivity

```bash
xr <cmd> --no-interactive               # XURL_NO_INTERACTIVE=1; fail instead of prompt
xr <cmd> --no-pager                     # documented no-op; safe to pass unconditionally
```

`xr` never invokes `$PAGER`; `--no-pager` is advertised so agents can always pass it without the binary rejecting it.
The `--no-interactive` flag matters when running unattended; without it, `xr` may prompt for missing input on a TTY. A
command that asks for confirmation (`delete`, `auth clear`, `auth apps remove`, and the others whose `--help` lists
`--force`) answers `reason: "confirmation-required"`, exit `1`, when it cannot prompt (no TTY, or `--no-interactive`)
and `--force` is absent, with a `confirm` step whose `template` is the same invocation plus `--force`; pass `--force`
after the user has confirmed. Its `--dry-run` answers without `--force` and reports `confirmation_required: true`. Every
other write verb, `block`, `mute`, `unfollow`, `dm`, and the media verbs included, takes no `--force`; passing it
answers `invalid-args`, exit `2`. The binary does not ask the user about them, so the skill's boundary does: each takes
the dry run and the user's confirmation before the live call.

## Timeouts

```bash
xr <cmd> --timeout 60                   # XURL_TIMEOUT=60; seconds, default 30
```

Raise it for slow networks. It bounds a request, not a stream: a stream runs until X closes it or the process is
signalled, so bound one with `timeout <secs> xr …`.

## Rate limits

```bash
xr <cmd> --wait-on-rate-limit                             # XURL_WAIT_ON_RATE_LIMIT=1; wait out a 429, retry once
xr <cmd> --wait-on-rate-limit --rate-limit-max-wait 300   # XURL_RATE_LIMIT_MAX_WAIT=300; longest wait, in seconds
```

Without the flag a 429 fails at once: `reason: "rate-limited"`, exit `3`. With it, when the response names its reset and
the wait fits `--rate-limit-max-wait` (`xr --help` states the default), `xr` waits for the reset and sends the request
once more, printing nothing while it waits. A reset further off than the maximum, or a 429 that names no reset, fails at
once exactly as it does without the flag.

Either way the failure says when to come back. A 429 that named its reset carries `retry_after_secs` and `retry_at`
beside a `wait-and-retry` `next_step`; one that did not carries none of the three. Read them rather than guessing a
wait: see [errors.md](errors.md#next_step).

## Dry-run

```bash
xr <write-verb> --dry-run --output json
XURL_DRY_RUN=1 xr <write-verb> --output json    # every command dry-runs while this is set to a true value
```

**Honored by every command that sends a request or changes stored state**: writes, API reads, raw requests, and the
`auth` commands that edit the token store answer the preflight, send nothing, and change nothing. A local read
(`auth status`, `version`) ignores the flag and runs.

Output shape:

- `--output text` → a summary, on a terminal or a pipe: that nothing was sent, whether the real run would succeed (and
  when not, its exit code and why, with the step), then the inputs and whether the run would stop for confirmation.
- `--output json` / `--output jsonl` → canonical `status: "dry_run"` envelope with `would_succeed`, `exit_code`, and a
  verb-specific payload (command name, body preview, target IDs). When an input fails a check (`post ""`, alt text over
  1000 characters, a media id that is not digits, a language code that is not two letters), the preflight still exits
  `0` and answers `would_succeed: false` with `reason: "validation"` and a `rule` naming the check.

The dry run checks what the real run checks before it sends: the inputs; the credential, named in `auth` (the `app`, the
`scheme`, and for an OAuth2 login the `username` and `token_expired`), with `would_succeed: false` and
`reason: "auth-required"` or `"auth-method-mismatch"` at the real run's exit code when none fits; and the file
`media upload` would read (`reason: "io"`, exit code `5`, for a missing one). A command that asks for confirmation
reports `confirmation_required: true` in place of refusing. See
[output-envelope.md § Write-op preflight](output-envelope.md#write-op-preflight-status-dry_run). The envelope's `cost`
quotes the most the requests could bill.

## Pagination

X uses cursor-based pagination. Every list-style command returns a `meta.next_token` field; the next page is fetched by
re-running with `--cursor <token>`.

```bash
xr <list-cmd> --cursor <next_token>     # XURL_CURSOR=<token>
xr <list-cmd> --after <next_token>      # alias for --cursor (familiar from gh / kubectl)
xr <list-cmd> --page <n>                # NOT supported by X; returns reason: "unsupported-pagination"
```

`--cursor` reaches every command whose endpoint pages, such as `search`, `timeline`, `mentions`, `bookmarks`, `likes`,
`following`, `followers`, `muted`, `blocked`, and `dms`; a command that takes `-n/--max-results` in its `--help` takes
`--limit` too. Other commands and raw requests ignore both.

Every user-scoped list verb costs one request a page, as `search` and `dms` do: `timeline`, `mentions`, `bookmarks`,
`likes`, `muted`, and `blocked` read the caller's account id from the token store, and `following` and `followers` read
`/2/users/me/following` and `/2/users/me/followers` directly. `xr` stores the id at sign-in, on `xr whoami`, and on the
first command that needs it, which is the one run that also asks `/2/users/me`. Budget `--max-pages` against a
rate-limit window accordingly.

`broadcasts moderators list` is not a paged verb: it sends one `GET /2/broadcasts/chat/moderators` with no `max_results`
and no `pagination_token`, whatever `--limit` or `--cursor` say (its `--help` lists the global flags, whose text names
the paged commands and says every other command ignores them), and it has no `-n` at all (`invalid-args`, exit `2`). Run
it directly, not through `scripts/paginate.sh`, which stops it at page 2 with a repeated-cursor message if the API ever
returns a `next_token`.

### `--limit` and `-n/--max-results`

```bash
xr <list-cmd> --limit 50                # XURL_LIMIT=50; global, clamped to 1..=100
xr <list-cmd> -n 50                     # per-command, takes precedence when both set
```

Use `--limit` as a default cap across a script; override per call with `-n`. The default page size is 10 for the
commands above. The range is `1..=100` unless the command's `-n` help says otherwise: `search` and `quotes` floor at 10
(`xr search … -n 3` sends `max_results=10`), and `mentions`, `likes`, and `user-posts` at 5, X's minimums. Ask for fewer
than 10 search results by filtering the page, not by lowering `-n`.

`--limit`, `-n`, and `--cursor` / `--after` apply to the typed list verbs only. Raw mode (`xr /2/...`) sends the URL as
written and ignores all three, without an error; put `max_results` and `pagination_token` in the URL instead
(`xr '/2/tweets/search/recent?query=rust&max_results=50&pagination_token=<token>'`).

## Multi-app override

```bash
xr --app my-app <cmd>                   # XURL_APP=my-app
```

A name the token store does not hold is refused before any request, at exit `77` with `reason: "token-store"` and the
apps it does hold in `held`.

See [auth-modes.md](auth-modes.md) for multi-app management.

## Stdin

Commands that accept JSON input (currently `xr validate`) read from stdin when no file argument is given or `-` is
passed:

```bash
cat post.json | xr validate --schema post --output json
cat post.json | xr validate - --schema post --output json
xr validate ./post.json --schema post --output json
```

A secret goes in on stdin too. Each credential flag has a `-file` twin that reads a path, or stdin when the path is `-`:
`--client-secret-file` (`auth apps add`, `auth apps update`), `--bearer-token-file` (`auth app`), and
`--consumer-secret-file`, `--access-token-file`, `--token-secret-file` (`auth oauth1`). One trailing newline is dropped,
and only one flag per command can take `-`.

```bash
op read 'op://<vault>/<item>/client_secret' | xr auth apps add my-app --client-id "$ID" --client-secret-file -
```

## Env-var precedence

A typed flag wins over its env var. The precedence rules `xr` documents:

- `NO_COLOR=1` always wins over `--color` / `XURL_COLOR`.
- `--output`, `--json`, and `--jsonl` are one setting: any of them typed beats `XURL_OUTPUT`, `XURL_JSON`, and
  `XURL_JSONL`, and of several typed the last wins. `--cursor` and `--after` beat `XURL_CURSOR` and `XURL_AFTER` the
  same way.
- With none typed, two variables that name a value for one setting are refused (`invalid-args`, exit `2`), and so is a
  variable beside a typed flag it conflicts with (`XURL_PAGE` with `--cursor`).
- `XURL_JSON=0`, `XURL_JSONL=0`, and an empty variable count as unset.
- For every other flag, the explicit CLI flag wins; the env var is the fallback.
- Booleans accept `1`, `true`, `yes`, `on` as truthy and `0`, `false`, `no`, `off`, empty as falsey.

Every env var and the flag it stands for is listed under `ENVIRONMENT VARIABLES` at the bottom of `xr --help`; the
skill-destination variables are in
[self-introspection.md](self-introspection.md#xr-skill-install-host-and-xr-skill-update-host).

## Exit codes

| Code | Meaning                                                                                                          |
| ---- | ---------------------------------------------------------------------------------------------------------------- |
| 0    | success                                                                                                          |
| 1    | general error: every local failure, plus every API refusal other than 401 / 404 / 429                            |
| 2    | invalid arguments (a clap usage message or an `invalid-args` envelope), unknown command, or auth-method mismatch |
| 3    | rate-limited (HTTP 429)                                                                                          |
| 4    | not found (HTTP 404)                                                                                             |
| 5    | `network-error` (the request never got an answer) and file-access `io` (a missing `media upload` path)           |
| 77   | authentication required (`auth-required`, `token-store`; an HTTP 401 lands here too)                             |

The API refusals on exit `1` are `forbidden` (403), `invalid-request` (400 / 422), `server-error` (5xx), and `api-error`
(any other status).

When `--output json` is set, the same information is carried in the error envelope's `reason` field. Prefer the
envelope's `reason` over the exit code for branching in scripts, since it is finer-grained; keep a default branch for a
reason a newer `xr` adds. The reason → exit-code matrix and the exit-77 recipe are in [errors.md](errors.md).

## Canonical agent invocation

The shape that catches the most failure modes with the fewest flags:

```bash
xr <cmd> [args] \
  --output json \
  --no-interactive \
  --no-pager \
  --quiet
```

- `--output json`: structured success and error.
- `--no-interactive`: failures arrive as envelopes, not prompts.
- `--no-pager`: harmless, future-proof.
- `--quiet`: suppress human-only banners on stderr.

For writes, prepend `--dry-run` first, parse the dry-run envelope, then re-run without it.
