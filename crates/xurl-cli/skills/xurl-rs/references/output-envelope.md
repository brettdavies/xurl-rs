# Output contract: API documents, `ok`, `dry_run`, `error`

Under `--output json` (or `XURL_OUTPUT=json` / `XURL_JSON=1`), `xr` answers one of these document kinds. Which one you
got is decided by the **exit code and the stream first**, and by the `status` key second:

| Exit     | Stream | `status` key | What it is                                                                                                    |
| -------- | ------ | ------------ | ------------------------------------------------------------------------------------------------------------- |
| 0        | stdout | **absent**   | An API-backed success: the X API document (`data`, plus `includes` / `meta` / `errors` when sent)             |
| 0        | stdout | **absent**   | `xr version` (`{"name":"xr","version":…}`) and `xr schema` (a list or a schema), local verbs with no `status` |
| 0        | stdout | `"ok"`       | A local verb's success (`auth …`, `validate`, `skill …`): verb-specific keys beside `status`                  |
| 0        | stdout | `"dry_run"`  | The preflight under `--dry-run`: `would_succeed`, `exit_code`, the inputs, a `reason` on a refusal            |
| non-zero | stderr | `"error"`    | A failure: kebab-case `reason`, `exit_code`, `message`, and `next_step` when a recovery exists                |

Two more statuses appear in special cases. `"cancelled"` is a prompt answered no (stderr, exit `1`, with the command's
inputs) or a stream a signal ended (stdout). `"awaiting_callback"` answers `xr auth oauth2 --no-browser` run without
`--step`: it carries the URL to open and the step-two command.

The `skill install` / `skill update` verbs write their error envelope to **stdout** with the non-zero exit. Feature
detect on `status == "error"` there.

An invalid `--output` value (`--output toml`) is an `invalid-args` envelope on stderr, as every flag-parsing failure is:
`message` carries the parser's text and ends with a `Try '… --help'.` line. A miscased `text` (`--output Text`) is the
exception and prints as plain text.

## `cost` and `warnings`

A run that exits `0` and sent a request to X closes **stderr** with one more document, `{"status":"ok","cost":{…}}`, and
one that warned carries `warnings` there too (an array of `{message, target}`; branch on `target`, not the wording).
Stdout stays exactly X's answer. A failed run carries `warnings`, and `cost` when X billed a request first, inside its
error envelope; a dry run carries its quote in `cost` on the envelope itself. `--quiet` removes neither. In text mode
`cost` is one `cost: …` line on stderr, which `--quiet` does silence.

`cost` is an estimate from X's published rates (`XURL_RATES_URL=off` fetches no rate card, and the object then says why
it has no price).

So keep the streams apart. Merging them (`2>&1`) on a success path puts two documents in one variable, and a filter or
`xr validate` then reads both:

```bash
ERR=$(mktemp)
EC=0
RESPONSE=$(xr whoami --output json 2>"$ERR") || EC=$?
# EC != 0: the error envelope is in "$ERR". EC == 0: the answer is in "$RESPONSE".
```

## Verify the variants

```bash
xr schema --envelope --output json        # declares each variant and every error key
```

The schema's `ok` variant describes the local verbs. API-backed successes do not carry `status`, so
`xr validate --schema envelope` rejects them (`validation-failed`, "missing required string field `status`"); validate
those against the verb's own schema instead (`xr validate --schema posts`, `--schema user`, …). See
[Validating documents](#validating-documents).

## The four kinds

### API-backed success: the X API document, no `status`

```json
{
  "data": { "id": "42", "name": "Alice", "username": "alice" }
}
```

Every command that calls the X API, raw mode included, prints the X API document: `data` (an object for lookups and
writes, an array for list verbs), and `includes`, `meta` (`next_token`, `result_count`), `errors` (partial failures
beside valid data) when present. Typed verbs deserialize the body into the shape `xr schema <verb>` declares before
printing, so a body the type cannot hold is a `serialization` error, not a partial document.

Typed output is that shape, not the bytes X sent, in two ways that matter when reading fields:

- **Post vocabulary.** X still answers some endpoints with its pre-rename field names. Typed verbs print the name the
  spec uses and keep X's value: `edit_history_tweet_ids` reads as `edit_history_post_ids`,
  `public_metrics.retweet_count` as `repost_count`. Read the current names in typed output (the rename table comes from
  the vendored spec; a legacy spelling that is also a current name elsewhere in the spec is left as sent). Raw mode
  (`xr /2/...`) prints exactly what X sent, legacy names included. Text-mode `--verbose` prints one line per renamed key
  on stderr (`info: X sent edit_history_tweet_ids; read as edit_history_post_ids (array, length 1)`); structured output
  and `--quiet` suppress it.
- **Counters are filled.** Inside `public_metrics`, every counter the typed shape declares is printed, so one X did not
  send reads as `0`; optional fields X omitted elsewhere (`created_at`, `author_id`, …) stay absent. When "absent" and
  "zero" must differ for a counter, fetch the resource in raw mode (`xr /2/tweets/<id>`).

Some writes answer a confirmation object rather than the resource: `dm` prints
`{"data":{"dm_conversation_id": "…","dm_event_id":"…"}}` (the schema `dm` validates exactly that);
`broadcasts moderators add` / `remove` print `{"data":{"moderator_user_ids":["…"]}}`, the moderator set after the change
(schema `moderators`); `media alt-text` prints `{"data":{"id":"…","associated_metadata":{…}}}`, the metadata X now holds
for the media (schema `alt-text`); `media subtitles add` prints
`{"data":{"id":"…","media_category":"AmplifyVideo","associated_subtitles":{…}}}` (schema `subtitles`); and
`media subtitles remove` prints `{"data":{"deleted":true}}` (schema `delete`). `broadcasts moderators list` is a plain
user list (`{"data":[{id, username, name, …}]}`, schema `users`).

The record shapes are the API's; read the per-verb schema rather than hand-coding field paths:

```bash
xr schema post --output json | jaq '.properties'
```

### Local success: `status: "ok"`

```json
{ "status": "ok", "apps": [] }
```

Verbs that never touch the API answer `status: "ok"` with their own keys beside it:

| Verb                                                                                            | Top-level keys beside `status`                                             |
| ----------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| `auth status`, `auth apps list`                                                                 | `apps` (array; see below)                                                  |
| `auth apps add`                                                                                 | `message`, `default`, `next_step`                                          |
| `auth apps update`, `auth apps remove`, `auth default`, `auth clear`, `auth app --bearer-token` | `message`                                                                  |
| `auth oauth2 --no-browser --step 1`                                                             | `auth_url`, `instructions`                                                 |
| `auth apps redirect-uri get`                                                                    | `app`, `effective_redirect_uri`, `effective_source`, `stored_redirect_uri` |
| `validate`                                                                                      | `schema`, `valid`                                                          |
| `skill install <host>`, `skill update <host>`                                                   | the per-host install record (`legacy_install_dir` when an old copy exists) |
| `skill install --all`, `skill update --all`                                                     | `action`, `installations`, `exit_code`                                     |

`auth default <app> <user>` answers one document whose `message` names the app and the user, and saves both or neither:
a user the app does not hold, or an app that is not registered, fails with `reason: "token-store"`, nothing on stdout,
and the defaults as they were.

`xr version` is local but carries no `status`: under `--output json` it prints
`{"name":"xr","version":"<semver>", "xdk_rs":"<semver>"}` (the CLI version beside the `xdk-rs` library it links),
`--output yaml` the same keys, and text mode the line `xr <semver>`, or `xr <semver> (xdk-rs <semver>)` with
`--verbose`. `xr --version` is the plain clap line. Read `.version`; `xr validate --schema envelope` rejects the
document for the missing `status`.

**`auth status` and `auth apps list` wrap the array**: the shape is `{"status":"ok","apps":[...]}`, never a bare
top-level array. Every jq path into it starts at `.apps[]`:

```bash
xr auth status --output json | jaq -r '.apps[].name'
xr auth status --output json | jaq -r '.apps[] | select(.default) | .name'
xr auth apps list --output json | jaq -c '.apps[] | {name, client_id_hint, oauth2_users, bearer}'
```

An empty store still answers `{"status":"ok","apps":[]}`, so a loop over `.apps[]` needs no zero-app special case.

### Write-op preflight: `status: "dry_run"`

```json
{
  "status": "dry_run",
  "would_succeed": true,
  "exit_code": 0,
  "command": "post",
  "body": "…",
  "media_ids": [],
  "auth": { "app": "my-app", "scheme": "oauth2", "username": "alice", "token_expired": false },
  "cost": { "basis": "quote", "…": "…" },
  "response_schema": "xr schema post"
}
```

Mandatory fields:

- `would_succeed` (boolean): true when the real run would pass every check it makes before sending.
- `exit_code` (integer): the exit code the verb would have returned on actual execution.

The inputs the verb validated sit beside them: `command` (the verb name; `media-upload`, `media-alt-text`,
`media-subtitles-add`, `media-subtitles-remove` for the media verbs, `broadcasts-moderators-add` /
`broadcasts-moderators-remove` for the moderator verbs), `body`, `media_ids`, `post_id`, `target_username`, `file`,
`media_type`, `category`, `media_id`, `text`, `video_id`, `subtitles_id`, `language`, `name`. Check
`would_succeed: true` AND `exit_code: 0` before re-running without `--dry-run`.

A preflight whose inputs fail a check is still a `dry_run` envelope on stdout at **exit `0`**: `would_succeed: false`,
the `exit_code` the live call would return (`1`), `reason: "validation"`, a `rule` naming the check, the rule's sentence
in `message`, `value` with the offending input when the rule names one, and the `next_step` the live call's error names.
The rules below are the ones this bundle's verbs hit most; the set is open, so give a branch on `rule` a default that
reads `message` and the `next_step`:

| `rule`                  | Verbs                                                                     | Check                                                                                |
| ----------------------- | ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| `empty-body`            | `post`, `reply`, `quote`, `dm`                                            | The text is empty (whitespace alone passes)                                          |
| `invalid-post-id`       | `reply`, `quote`, `delete`, `read`, `like`, and the other post verbs      | Neither digits nor a post URL                                                        |
| `alt-text-too-long`     | `media alt-text`                                                          | More than 1000 characters (characters, not bytes)                                    |
| `empty-alt-text`        | `media alt-text`                                                          | The text is empty or only whitespace                                                 |
| `invalid-media-id`      | `media alt-text`, `media subtitles …`                                     | A media, video, or subtitles id that is not 1 to 19 digits                           |
| `invalid-language-code` | `media subtitles add` / `remove`                                          | `--language` is not two letters, either case (`en`, not `eng`)                       |
| `invalid-username`      | `block`, `follow`, `mute`, `dm`, and the other verbs that take an account | A handle that is not 1 to 15 letters, digits, or underscores (a leading `@` is fine) |
| `empty-username`        | the same verbs                                                            | The handle is empty                                                                  |

The live call refuses the same input before any request as an error envelope: `reason: "validation"`, exit `1`, `rule`
naming the check, and its sentence as the `message` (`"rule": "alt-text-too-long"`,
`"message": "Alt text is at most 1000 characters."`). Branch on `rule`, never on the sentence. A refused preflight exits
`0`, so read `would_succeed` and `exit_code` in the envelope, never the process exit code, to learn whether the live
call would pass.

The dry run checks what the live call checks before it sends anything:

- The credential: `auth` names the stored credential the request would go out under (`app`, `scheme`, and for an OAuth2
  login `username` and `token_expired`). With none that fits, `would_succeed` is `false` with `reason: "auth-required"`
  (`exit_code` `77`) or `"auth-method-mismatch"` (`2`) and the `next_step` the live call names.
- The file: `xr media upload ./missing.png --dry-run` answers `would_succeed: false`, `reason: "io"`, `exit_code` `5`.
- The confirmation: `delete`, `auth clear`, `auth apps remove`, and the other commands that ask first answer without
  `--force` and report `confirmation_required: true`; the live call then needs `--force` when it cannot prompt
  (`--no-interactive` does not stand in for it). The key is absent when the live call would refuse before asking, as
  with no usable credential. No other write verb takes `--force`; `xr block @x --force` and
  `xr broadcasts moderators add @x --force` are `invalid-args`.
- It echoes arguments as given: `xr reply <status URL> … --dry-run` reports the URL as `post_id`, and
  `xr block @handle --dry-run` reports `target_username: "@handle"`; the live request carries the extracted id and looks
  every handle of the command up in one `GET /2/users/by?usernames=…`. An argument made only of digits is a numeric user
  id, sent with no lookup (`xr block 1234`); prefix an all-digit handle with `@`.

Every command that sends a request or changes stored state answers it, reads and raw requests included; nothing is sent
and nothing stored changes. A local read (`auth status`, `version`) ignores `--dry-run` and runs.

### Failure: `status: "error"`

```json
{
  "status": "error",
  "reason": "auth-required",
  "exit_code": 77,
  "message": "Auth Error: NoAuthMethod: no authentication method available",
  "next_step": {
    "action": "register-app",
    "template": "<secret-command> | xr --output json auth apps add <name> --client-id <client-id> --client-secret-file -"
  }
}
```

Mandatory fields:

- `reason` (string, kebab-case): typed kind from the set the release emits ([catalog](errors.md#reason-catalog)); keep a
  default branch.
- `exit_code` (integer): the process exit code; the two always agree.

Optional fields, each **omitted entirely (not `null`) when absent**, so feature-detect by key presence:

- `message` (string): human-readable detail. On an HTTP failure it carries the API's problem document as a string.
- `next_step` (object): what to do next, when a recovery step exists. See [errors.md](errors.md#next_step).
- The offending value when there is one: `value`, `command` (the mistyped verb, or the verb a confirmation gate
  blocked), `rule`, `schema`, `host`, `post_id`, `name`, `app`, `media_id` (the upload a `processing-timeout` left
  intact).
- When to try again, on a `rate-limited` whose 429 named its reset: `retry_after_secs` (integer) and `retry_at` (RFC
  3339 UTC).
- Enumerations that bound the fix: `suggestion` (nearest real command), `known_schemas`, `known_hosts`, `supported`
  (auth schemes the endpoint accepts), `available_in_app`, `other_apps_with_creds`, `held` (the apps the store holds).
- `auth`: the credential X refused.
- Request context on auth-matrix failures: `endpoint`, `method`, `rendered_url`, `requested`.

Every key the runtime can emit is declared in `xr schema --envelope --output json` under the `error` variant.

## Pattern-match in scripts

Branch on the exit code, then on `status`. A statusless document at exit 0 is the API's answer. A refused preflight
exits 0 too, so a dry run's verdict is `would_succeed`; the nonzero branch catches a usage error here and the error
envelope of a live call:

```bash
ERR=$(mktemp)
EC=0
RESPONSE=$(xr post "hi" --dry-run --output json 2>"$ERR") || EC=$?

if [ "$EC" -ne 0 ]; then
  REASON=$(jaq -r '.reason // "usage"' "$ERR")      # "usage" = clap text, not an envelope
  case "$REASON" in
    rate-limited) sleep "$(jaq -r '.retry_after_secs // 60' "$ERR")" ;;
    auth-required)
      printf 'Re-auth needed: %s\n' "$(jaq -r '.next_step.command // .next_step.template // .message' "$ERR")" >&2
      exit 77 ;;
    *) printf 'Failed (%s): %s\n' "$REASON" "$(cat "$ERR")" >&2; exit "$EC" ;;
  esac
fi

case "$(printf '%s' "$RESPONSE" | jaq -r '.status // "api"')" in
  dry_run)
    WOULD=$(printf '%s' "$RESPONSE" | jaq -r '.would_succeed')
    EXIT=$(printf '%s' "$RESPONSE" | jaq -r '.exit_code')
    if [ "$WOULD" != "true" ] || [ "$EXIT" != "0" ]; then
      printf '%s' "$RESPONSE" | jaq -r '"Refused (\(.reason)\(if .rule then ", " + .rule else "" end)): \(.message // "")"' >&2
      exit 1
    fi
    # The preflight passed. The live call is the same command without --dry-run, once the user confirms it;
    # a command that reports confirmation_required also needs --force when it cannot prompt.
    FORCE=$(printf '%s' "$RESPONSE" | jaq -r 'if .confirmation_required then "--force" else "" end')
    ;;
  ok)   ;;   # a local verb; read its keys
  api)  ;;   # an API document; read .data (should not happen for a --dry-run preflight)
  error) exit 1 ;;   # only the skill verbs put this on stdout
esac
```

`scripts/dry-run-gate.sh` runs this preflight for a write and refuses `confirmation_required` unless `--force` is among
the verb's args; `scripts/paginate.sh` applies the exit-code-then-`status` branching to each page. Prefer them over
re-deriving it.

## Exit-code → envelope mapping

`xr` always sets both `exit_code` in the envelope AND the process exit code. They agree. Use the envelope's `reason` for
branching (finer-grained, easier to match; keep a default branch) and the exit code for coarse retry policy: back off on
`3`, give up on `2` (the cause is local), recover credentials on `77`.

| `exit_code` | `reason`(s)                                                                                                                                                                                                                                                                                                                  |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0           | success (an API document, `status: ok`, a successful dry-run, or a `skipped` host under `skill update --all`)                                                                                                                                                                                                                |
| 1           | every local or generic failure: `validation`, `serialization`, `internal`, the `validate` and `skill` verb-local reasons, `confirmation-required`, `no-tty`, `unsupported-pagination`, `processing-timeout`; and every HTTP refusal that is not 401 / 404 / 429: `forbidden`, `invalid-request`, `server-error`, `api-error` |
| 2           | `invalid-args`, `unknown-command`, `auth-method-mismatch`, `client-credentials-missing`, `missing-host`                                                                                                                                                                                                                      |
| 3           | `rate-limited`                                                                                                                                                                                                                                                                                                               |
| 4           | `not-found`                                                                                                                                                                                                                                                                                                                  |
| 5           | `network-error` (the request never got an answer), `address-in-use`, and `io` on file-access failures (`media upload`); `validate` reports its own `io` at `1`                                                                                                                                                               |
| 77          | `auth-required`, `token-store`                                                                                                                                                                                                                                                                                               |

Exit `5` is shared by `network-error` and file-access `io`, and exit `1` by every non-401/404/429 API refusal and every
local failure, so a retry policy keyed on the exit code alone cannot tell "the server said no" from "the file is
missing". Branch on `reason`.

## Validating documents

`xr validate --schema <name>` checks a captured document against the bundled schema. Pick the schema by document kind,
and pipe one stream at a time:

```bash
xr whoami --output json | xr validate --schema user --output json       # API-backed success: the verb's schema
xr search "x" --output json | xr validate --schema posts --output json  # list verbs: the plural schema
xr post "hi" --dry-run --output json | xr validate --schema envelope --output json   # dry_run: the envelope
xr /2/missing --output json 2>&1 | xr validate --schema envelope --output json       # error: the envelope
```

Each answers `{"status":"ok","schema":"<name>","valid":true}` on a match. `--schema envelope` accepts the `error`,
`dry_run`, and local `ok` variants and rejects an API-backed success (no `status`), so a pipeline that validates
"whatever came back" needs the exit code first: non-zero → `envelope`, zero → the verb's schema. `xr validate --help`
lists the accepted names; anything else answers `unknown-schema` with the list in `known_schemas`.

Several names do not map one-to-one onto a verb: `dm` validates the send confirmation `xr dm` prints, with its
`dm_conversation_id` and `dm_event_id`; `dm-event` a single event from a `dms` page; `moderators` the
`moderator_user_ids` document that `broadcasts moderators add` / `remove` return; `alt-text` the `media alt-text`
answer; and `subtitles` the `media subtitles add` answer. The `broadcasts moderators list` page validates as `users`,
and the `media subtitles remove` answer as `delete`. `media upload` and `media status` have no schema.

Useful in CI when capturing live responses for regression fixtures, since it confirms the bundled schema still describes
the wire shape after an `xr` upgrade.

## What about text mode?

Under `--output text` (the default) an error prints a human-readable `Error: …` line on stderr, followed by the same
recovery hint the envelope carries as `next_step` rendered as a `Run: …` sentence, and `xr` exits non-zero. A success
prints a formatted view on a TTY and the pretty-printed JSON document when stdout is a pipe. A `--dry-run` preflight
prints a summary: that nothing was sent, whether the real run would succeed, and the inputs. **Do not parse text mode
for automation.** Opt in to `--output json` and read the contract above.
