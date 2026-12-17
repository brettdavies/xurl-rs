# Errors: `next_step`, the exit-77 recipe, and the reason catalog

A failure is a `status: "error"` envelope with a kebab-case `reason`, an `exit_code`, a `message`, and, when a recovery
exists, a `next_step`. The envelope's other keys, and the stream it arrives on, are in
[output-envelope.md § Failure](output-envelope.md#failure-status-error).

## `next_step`

An error that knows how to recover carries a `next_step` object:

```json
{ "action": "register-app",  "template": "<secret-command> | xr --output json auth apps add <name> --client-id <client-id> --client-secret-file -" }
{ "action": "sign-in",       "command":  "xr --output json auth oauth2 --no-browser --step 1 --app demo" }
{ "action": "select-app",    "command":  "xr --app other search x --output json" }
{ "action": "inspect-store", "command":  "xr --output json auth status", "docs": "https://github.com/brettdavies/xurl-rs/blob/main/crates/xurl-cli/README.md#token-store-could-not-be-read" }
{ "action": "enroll-app",    "docs":     "https://github.com/brettdavies/xurl-rs#x-platform-enrollment" }
{ "action": "show-help",     "command":  "xr post --help" }
{ "action": "resume-wait",   "command":  "xr --output json media status 1880028106020515840 --wait=120" }
{ "action": "wait-and-retry","docs":     "https://docs.x.com/resources/fundamentals/rate-limits" }
{ "action": "fix-input",     "command":  "xr --output json auth status" }
```

A step that runs `xr` answers in the output format the failed run used (`show-help` aside), and names the app when the
run did, so run it as written.

A step carries `command` (runnable verbatim by a non-TTY caller) **or** `template` (angle-bracket placeholders only the
caller can fill, or, under `confirm`, the destroying invocation once it is approved), never both. Runnable is not the
same as approved: a `command` that repeats a write, such as a `select-app` after a `post`, writes live under the app it
names, so it takes the dry run and the user's confirmation again. A step whose recovery is not an `xr` invocation
carries only `docs`. The `register-app` template opens with `<secret-command>`: any command that prints the client
secret (`op read …`, `cat <file>`), piped so the secret never reaches the argument list.

The actions below are every one this release emits, and `xr schema --envelope` lists the same set. A newer `xr` can add
one without a major version bump, so give every branch on `action` a default: an action you do not recognize means "read
`message` and show the user the step", never "ignore it" and never "run its `command` unread". The same holds for
`reason` (see [Reason catalog](#reason-catalog)).

| `action`         | Meaning                                                                                                     | Do                                                                                                                                                                                  |
| ---------------- | ----------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `register-app`   | No app carries client credentials                                                                           | Fill the `template` with the user's values and run it                                                                                                                               |
| `sign-in`        | The app has credentials and no usable login, or X refused an OAuth2 login                                   | Run `command`; it is the headless two-step form                                                                                                                                     |
| `select-app`     | A different registered app is the one to use                                                                | Run `command` (it names the app with `--app`); on `no-tty` it is a `template` that takes the app's name                                                                             |
| `inspect-store`  | The token store exists and could not be read or parsed                                                      | Run `command` when it carries one; the `message` names the file, `docs` says how to recover it                                                                                      |
| `enroll-app`     | X refused the app: a 403 naming enrollment                                                                  | Open `docs`; the fix is in the developer portal, not the CLI                                                                                                                        |
| `show-help`      | `xr` refused an argument (`unknown-command`, `invalid-args`, a `validation` of one, and the other refusals) | Run `command`; it prints the help to read before retrying                                                                                                                           |
| `resume-wait`    | A media wait reached its deadline, or a status read failed after the upload finished                        | Run `command`; it waits on the same upload, so do not upload again                                                                                                                  |
| `wait-and-retry` | `rate-limited`, and the 429 named its reset                                                                 | Wait `retry_after_secs` (or until `retry_at`), then send your own request again                                                                                                     |
| `retry`          | `network-error`, `server-error`, a 408, `git-clone-failed`: nothing was wrong with the request              | Send a read again, once. A write may have landed: look first, and ask the user. `docs` names X's page on response codes when X answered                                             |
| `fix-input`      | The input, or the local state it read, is what failed                                                       | Fix the input; run `command` when it carries one, fill `template` when it carries one                                                                                               |
| `wait-for-x`     | X documents the endpoint and does not serve it (`xr drafts`)                                                | Stop: no change and no resend succeeds until X serves it                                                                                                                            |
| `confirm`        | `confirmation-required`: a command that asks first could not                                                | Show the user the `template`, the same invocation plus `--force`, and run it only once they agree                                                                                   |
| `run-command`    | `not-installed`, `destination-not-empty`: one other command repairs it                                      | Run `command` for `not-installed`. For `destination-not-empty` it is `xr skill update <host>`, which removes the occupied `install_dir`: show the user that path and ask them first |
| `report-issue`   | `internal`, `serialization`, and most `api-error`: the fault is in `xr` or its library                      | Stop and report it; `docs` is the issue tracker                                                                                                                                     |

`show-help` names the help of the nearest command (`xr auth statsu` → `xr auth status --help`), of the family the word
was typed under when nothing is close, or the root help. The help is read-only, so running it needs no confirmation.

`resume-wait` rides on `reason: "processing-timeout"` (exit `1`), from `media upload` and `media status --wait`. The
upload is intact; the envelope names it in `media_id`, and `command` is `xr media status <media_id> --wait=<SECS>` with
twice the wait that just ended.

`wait-and-retry` rides on `reason: "rate-limited"` when the 429 named its reset. The envelope then carries
`retry_after_secs` (seconds until the reset, `0` once it has passed) and `retry_at` (the same moment, RFC 3339 UTC); the
step has no `command` because the request to send again is the caller's own. A 429 that names no reset carries neither
key and no `next_step`. `--wait-on-rate-limit` has `xr` do the wait and one retry itself when the wait fits
`--rate-limit-max-wait`; see [agent-flags.md](agent-flags.md#rate-limits).

`next_step` also appears on one **success** envelope: `xr auth apps add` answers `status: "ok"` with a `sign-in` step so
the next command is already spelled out.

Not every failure carries one: a bare `forbidden`, a `rate-limited` with no reset, and an `auth-method-mismatch` that
names no app have none. Treat an absent `next_step` as "read `message`, then decide", never as a parse error.

### A credential X refused

An HTTP 401 (exit `77`, `auth-required`) and a 403 saying the endpoint does not take that scheme (exit `1`, `forbidden`)
carry an `auth` object, the credential that was sent (`app`, `scheme`, and for an OAuth2 login `username`), beside a
`next_step` that gets it again or switches to one the endpoint takes. Any other 403 names no credential: a login that
lacks a scope answers a bare `forbidden` whose `message` says only what X said.

## Exit 77 recipe

Exit code `77` (`EX_NOPERM`) means no usable credential: `reason: "auth-required"` or `reason: "token-store"`. It is
distinct from `2`, which is a usage fault (bad flags, or `--auth X` against an endpoint that rejects `X`). On 77, read
the answer from the envelope instead of guessing:

```bash
xr auth status --output json                 # {"status":"ok","apps":[...]}; each entry carries client_id_hint and bearer
xr whoami --output json 2>&1 >/dev/null      # the failure itself, carrying next_step
```

Then branch on `next_step.action`:

```bash
EC=0
ERR=$(xr whoami --output json 2>&1 >/dev/null) || EC=$?
if [ "$EC" -eq 77 ]; then
  ACTION=$(printf '%s' "$ERR" | jaq -r '.next_step.action // "none"')
  case "$ACTION" in
    sign-in|select-app|inspect-store)
      printf 'Run: %s\n' "$(printf '%s' "$ERR" | jaq -r '.next_step.command // .message')" >&2
      ;;                                    # safe to run verbatim; sign-in is the two-step headless form
    register-app|fix-input)
      printf 'Needs you: %s\n' "$(printf '%s' "$ERR" | jaq -r '.next_step.template // .next_step.command // .message')" >&2
      ;;                                    # a template needs values only the user has; ask, do not invent
    *)                                      # none, or an action a newer xr added: surface it, do not act on it
      printf '%s\n' "$(printf '%s' "$ERR" | jaq -r '.message')" >&2
      printf '%s\n' "$(printf '%s' "$ERR" | jaq -c '.next_step // empty')" >&2
      ;;
  esac
  exit 77
fi
```

`xr auth status` on a store that could not be loaded answers `reason: "token-store"`, exit 77, with
`next_step.action: "inspect-store"` carrying `docs` and no `command`. The `message` names the file. `xr` writes nothing
to a store it could not load: `xr auth clear --all --force` answers the same way and leaves the file as it was. Repair
the file or move it aside, then re-run the auth flow.

`token-store` is also the reason for a name the store does not hold, whether `--app`, `XURL_APP`, or `xr auth default`
named it: the envelope carries `value`, the apps the store does hold in `held` when the name was an app's, and a
`fix-input` step running `xr auth status`.

## Reason catalog

Every reason this release emits, with the exit code it emits it at. A newer `xr` can add a reason without a major
version bump, so a script that branches on `reason` needs a default branch; the exit code still classifies an unknown
reason coarsely (`2` local usage, `3` back off, `77` credentials, `1` / `5` read `message`).

| `reason`                                                                            | `exit_code`             | What it means                                                                                                             | First response                                                                                                                                     |
| ----------------------------------------------------------------------------------- | ----------------------- | ------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| `auth-required`                                                                     | 77                      | No usable credential for the verb, or HTTP 401                                                                            | Follow `next_step` (recipe above); absent, read `message`                                                                                          |
| `token-store`                                                                       | 77                      | The token store exists and could not be loaded, or a name it does not hold; `xr` writes nothing to a store it cannot load | Follow `next_step`: `inspect-store` for the file, `fix-input` for the name                                                                         |
| `auth-method-mismatch`                                                              | 2                       | `--auth X` (or the app's only scheme) is rejected by the endpoint                                                         | Follow `next_step`; `supported` and `other_apps_with_creds` say why                                                                                |
| `client-credentials-missing`                                                        | 2                       | `auth oauth2` on an app with no client id                                                                                 | Follow `next_step` (`register-app` when no app has one, `select-app` when another does)                                                            |
| `invalid-args`                                                                      | 2                       | Flag parsing failed, a flag sat before the command word that takes it, or two variables set one thing                     | Follow `next_step`: `show-help` to read the help, `fix-input` for the rest                                                                         |
| `unknown-command`                                                                   | 2                       | Mistyped verb, including `xr <word> --help` / `--version` when the word names no command, and `xr schema <word>`          | Run `next_step.command` (`show-help`); `suggestion` names the nearest verb when one is close                                                       |
| `missing-host`                                                                      | 2                       | `skill install` / `skill update` without `<host>` or `--all` (on stdout)                                                  | Pick from `known_hosts`                                                                                                                            |
| `rate-limited`                                                                      | 3                       | HTTP 429                                                                                                                  | Wait `retry_after_secs` when present (see [`next_step`](#next_step)); else `xr usage --output json` → wait or pivot to caching                     |
| `processing-timeout`                                                                | 1                       | A media wait (`media upload`, `media status --wait`) reached its deadline with the job still running                      | Run `next_step.command`; the upload is intact, named in `media_id`                                                                                 |
| `not-found`                                                                         | 4                       | HTTP 404, or a handle X knows no account for (`account` names it)                                                         | Verify the post/user ID or handle; some hits are normal                                                                                            |
| `forbidden`                                                                         | 1                       | HTTP 403                                                                                                                  | Read `message`; follow `next_step` when there is one (`enroll-app`, or another scheme)                                                             |
| `invalid-request`                                                                   | 1                       | HTTP 400 or 422: X rejected the request body or parameters                                                                | Read the API's problem document in `message`; fix the input, do not retry as-is                                                                    |
| `server-error`                                                                      | 1                       | HTTP 5xx                                                                                                                  | Re-try a read once after a pause; look for a write before sending it again. If it persists, stop and report with the text-mode `--verbose` capture |
| `api-error`                                                                         | 1                       | Any other HTTP failure status                                                                                             | Follow `next_step`; read the status and body in `message`                                                                                          |
| `network-error`                                                                     | 5                       | The request never got an answer: DNS, TCP, TLS, timeout                                                                   | Re-try a read once; a write may have landed, so look for it and ask the user first. Check `--timeout` on slow networks                             |
| `address-in-use`                                                                    | 5                       | `webhooks listen` found its port taken                                                                                    | Run `next_step.command`, which listens on a free port                                                                                              |
| `invalid-method`                                                                    | 1                       | Not an HTTP method (raw mode `-X`)                                                                                        | Check the endpoint docs                                                                                                                            |
| `invalid-url`                                                                       | 1                       | A raw-mode target that is neither an absolute `http(s)://` URL nor a `/`-prefixed path, or one that does not parse        | Fix the URL                                                                                                                                        |
| `invalid-path-param`                                                                | 1                       | A path placeholder could not be substituted                                                                               | Fix the argument                                                                                                                                   |
| `validation`                                                                        | 1                       | A local check failed, named in `rule`: a write verb's input check, `auth clear` without a selector, and the like          | Branch on `rule`; `message` is its sentence, and `value` the offending input when the rule names one                                               |
| `serialization`                                                                     | 1                       | A success body did not deserialize into the verb's typed shape                                                            | A write most likely landed: do not retry it. A read: request its path (shown by `--verbose`) in raw mode                                           |
| `io`                                                                                | 5 (`1` from `validate`) | Local file or pipe error (a missing `media upload` path)                                                                  | Check the path / pipe / permissions                                                                                                                |
| `internal`                                                                          | 1                       | Unexpected runtime state                                                                                                  | File upstream with the text-mode `--verbose` output                                                                                                |
| `confirmation-required`                                                             | 1                       | A command that asks first (`delete`, `auth clear`, the removes and cancels, …) could not prompt and had no `--force`      | Show the user `next_step.template` (`confirm`: the same call plus `--force`) and run it once they agree; the dry run answers without `--force`     |
| `no-tty`                                                                            | 1                       | A prompt was needed and stdin is not a terminal                                                                           | Pass the value as a flag, or follow `next_step`                                                                                                    |
| `unsupported-pagination`                                                            | 1                       | `--page` was passed; X has no offset paging                                                                               | Use `--cursor` from `meta.next_token`                                                                                                              |
| `invalid-json`                                                                      | 1                       | `validate` input is not JSON                                                                                              | Fix the input                                                                                                                                      |
| `unknown-schema`                                                                    | 1                       | `validate --schema` names nothing bundled                                                                                 | Pick from `known_schemas`                                                                                                                          |
| `validation-failed`                                                                 | 1                       | `validate` input does not match the schema                                                                                | Read `message` for the field-level error                                                                                                           |
| `home-not-set`                                                                      | 1                       | `skill` verb could not expand `~`: neither `XURL_SKILL_HOME` nor `HOME` is set                                            | Set `XURL_SKILL_HOME` (or `HOME`), or the host's config-directory variable                                                                         |
| `remove-failed`                                                                     | 1                       | `skill update` could not clear the install dir                                                                            | Check permissions on `install_dir`; remove it by hand                                                                                              |
| `destination-not-empty`, `destination-is-file`, `git-not-found`, `git-clone-failed` | 1                       | `skill install` preconditions (on stdout)                                                                                 | Read `install_dir` / `command_preview`; fix the destination or install `git`                                                                       |

`skill update --all` also emits per-host entries with `status: "skipped"` and `reason: "not-installed"` at exit code 0.
Those are not errors: `update` refreshes what exists and passes over the rest.
