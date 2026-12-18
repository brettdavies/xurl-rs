# Template: post, reply, thread

Copy this template, fill the placeholders, and execute in order. Every step is gated by `--dry-run` first because `xr`
is configured against production X credentials and every write op hits real state.

## Pre-flight

```bash
xr auth status --output json                 # .apps[]: confirm the default app lists an oauth2_users entry
xr whoami --output json                      # confirm the active user is who you think
```

`whoami` succeeds with the API document `{"data":{"id":…,"username":…,"name":…}}` on stdout (no `status` key; that is
the normal success shape for API-backed verbs). If it exits `77` (`reason: "auth-required"`), its envelope on stderr
carries a `next_step` naming the fix; follow it via [templates/oauth2-setup.md](oauth2-setup.md) first.

## Preferred path: `scripts/dry-run-gate.sh`

The bundle ships a deterministic gate that runs the dry-run preflight, asserts `would_succeed=true && exit_code=0`,
prompts for confirmation (or honors `--yes` for headless callers), then `exec`s the live call. Use it for every write op
below:

```bash
# Interactive (TTY): gate prompts before going live.
~/.claude/skills/xurl-rs/scripts/dry-run-gate.sh -- xr post '<TEXT>'

# Headless: caller has already obtained user confirmation.
RESP=$(~/.claude/skills/xurl-rs/scripts/dry-run-gate.sh --yes -- xr post '<TEXT>')
ID=$(printf '%s' "$RESP" | jaq -r '.data.id')   # or jq
```

The script lives at `~/.claude/skills/xurl-rs/scripts/dry-run-gate.sh` after `xr skill install claude` (or the
equivalent path on Codex / Cursor / Droid / OpenClaw / Hermes / Copilot / Antigravity / OpenCode). From the bundle
directory, invoke `./scripts/dry-run-gate.sh`. See [scripts/README.md](../scripts/README.md) for the full contract.

The rest of this template documents the manual path, useful when you need to inspect the dry-run envelope before
deciding, or when you want a different output format on the live call.

## Single post (manual path)

### 1. Dry-run

```bash
xr post '<TEXT>' --dry-run --output json
```

Expect a `status: "dry_run"`, `would_succeed: true`, `exit_code: 0` envelope on stdout, with the inputs it validated
beside them (`command`, `body`, `media_ids`; `post_id` for `reply` / `quote`). If `would_succeed` is `false`, `reason`
says why: `validation` with `rule: "empty-body"` for empty text, or `auth-required` / `auth-method-mismatch` with the
`next_step` the live call would name when no stored credential fits. The dry run checks the stored credential (named in
`auth`) but not whether X still accepts it, so the pre-flight `whoami` above still matters. Fix and re-run the dry-run
before going live.

### 2. Live

Once the user has confirmed. This is the one live call, so capture what it answers: running `xr post` again to read the
ID would post again. The answer is the API document (`{"data":{"id":"…","text":"…"}}`, no `status` key), with the new
post ID at `data.id`:

```bash
RESP=$(xr post '<TEXT>' --output json)
printf '%s\n' "$RESP" >&2   # the whole answer, in case it holds no ID
POST_ID=$(printf '%s' "$RESP" | jaq -r '.data.id // empty')
: "${POST_ID:?no post ID in the answer: look before you post again}"
echo "Posted: $POST_ID"
```

Verify the schema is what you expect:

```bash
xr schema post --output json | jaq '.properties'
```

## Reply

```bash
xr reply <PARENT_ID> '<TEXT>' --dry-run --output json
```

Show the user the preview. Run the live call only once they confirm and `would_succeed` is `true`:

```bash
xr reply <PARENT_ID> '<TEXT>' --output json
```

`<PARENT_ID>` accepts a bare integer OR a full post URL (`https://x.com/<user>/status/<id>`); `xr` extracts the ID for
the live request (`reply.in_reply_to_tweet_id`). The dry-run envelope echoes the argument as given, URL included.

## Quote post

```bash
xr quote <SOURCE_ID> '<TEXT>' --dry-run --output json
```

Run the live call only once the user confirms and `would_succeed` is `true`:

```bash
xr quote <SOURCE_ID> '<TEXT>' --output json
```

## Threading loop

A thread is a chain: each reply targets the previous post's ID, so a thread that stops part way leaves its first posts
live. Check every post first, then post them one at a time. `scripts/dry-run-gate.sh --yes` gates each link, and the
script prints each answer as it goes, so a stop leaves the last live ID to resume from. Put each text in single quotes
(`'it'\''s'`): in double quotes the shell rewrites `$` and backticks, and the thread posts what it left.

```bash
#!/usr/bin/env bash
# thread.sh check | post
set -euo pipefail

GATE=~/.claude/skills/xurl-rs/scripts/dry-run-gate.sh
JQ=${JQ:-jaq}   # or jq
command -v "$JQ" >/dev/null || { printf '%s not found: install it before posting\n' "$JQ" >&2; exit 2; }

THREAD=(
  '<POST 1 TEXT>'
  '<POST 2 TEXT>'
  '<POST 3 TEXT>'
)

# To resume, set RESUME_DONE to the number of posts already live and RESUME_PARENT to the last one's ID.
DONE=${RESUME_DONE:-0}
PARENT=${RESUME_PARENT:-}
if [ "$DONE" -gt 0 ] && [ -z "$PARENT" ]; then
  printf 'RESUME_DONE needs RESUME_PARENT, the ID of post %s\n' "$DONE" >&2
  exit 2
fi

for i in "${!THREAD[@]}"; do
  if [ "$i" -lt "$DONE" ]; then continue; fi
  case "${1:?check or post}" in
    check)   # nothing is sent; a reply to an ID that does not exist yet is checked against a placeholder
      if [ -z "$PARENT" ] && [ "$i" -eq 0 ]; then ARGS=(post "${THREAD[$i]}")
      else ARGS=(reply "${PARENT:-1}" "${THREAD[$i]}"); fi
      PREVIEW=$(xr "${ARGS[@]}" --dry-run --output json)
      printf '%s' "$PREVIEW" | "$JQ" -e '.would_succeed' >/dev/null \
        || { printf 'post %s would fail: stop\n' "$((i + 1))" >&2; exit 1; }
      printf 'post %s of %s will say: %s\n' "$((i + 1))" "${#THREAD[@]}" "$(printf '%s' "$PREVIEW" | "$JQ" -r '.body')"
      ;;
    post)    # only after the user confirms what check printed
      if [ -z "$PARENT" ]; then RESP=$("$GATE" --yes -- xr post "${THREAD[$i]}")
      else RESP=$("$GATE" --yes -- xr reply "$PARENT" "${THREAD[$i]}"); fi
      printf '%s\n' "$RESP" >&2   # the whole answer, in case it holds no ID
      PARENT=$(printf '%s' "$RESP" | "$JQ" -r '.data.id // empty')
      [ -n "$PARENT" ] || { printf 'no post ID in that answer: stop and look\n' >&2; exit 1; }
      printf 'Posted %s of %s: %s\n' "$((i + 1))" "${#THREAD[@]}" "$PARENT"
      ;;
  esac
done
```

Run `check`, show the user what each post will say, and run `post` only once they confirm it. A stop part way (an
expired login, a rate limit) leaves the posts already printed live: resume with `RESUME_DONE` and `RESUME_PARENT` from
the last `Posted` line, never from the top, which would post the first posts again. After a `server-error`,
`network-error`, or timeout the failing post may have landed anyway: read the account's latest posts first
(`xr user-posts <USERNAME> -n 5 --output json`). If its text is there, count it done and resume from its ID.

Notes:

- **The dry run does not check length.** X refuses an over-long post at the live call, which is how a thread stops part
  way; count each post against the account's limit before `post`.
- **Always pause for user confirmation between `check` and `post`.** A thread sends N writes; a wrong thread is N times
  harder to clean up than a wrong single post.
- **Don't try to post a thread in a tight loop without inspecting rate limits.** Check `xr usage --output json` (it takes
  an app bearer token) first if you're posting more than a couple in quick succession.
- The dry-run envelope does NOT return a real post ID (none exists yet). The preview is
  `{"status":"dry_run", "would_succeed":true,"exit_code":0,"command":"post","body":"…","media_ids":[]}`; the variant is
  declared in `xr schema --envelope --output json`.

## Attaching media

Upload media first, capture the IDs, then attach via `--media-id` (repeatable):

```bash
GATE=~/.claude/skills/xurl-rs/scripts/dry-run-gate.sh   # --yes: the user has confirmed the uploads
RESP=$("$GATE" --yes -- xr media upload ./a.png --media-type image/png --category tweet_image)
printf '%s\n' "$RESP" >&2
MEDIA_ID_A=$(printf '%s' "$RESP" | jaq -r '.data.id // empty')
: "${MEDIA_ID_A:?the first upload gave no media id: read its answer before uploading again}"
RESP=$("$GATE" --yes -- xr media upload ./b.png --media-type image/png --category tweet_image)
printf '%s\n' "$RESP" >&2
MEDIA_ID_B=$(printf '%s' "$RESP" | jaq -r '.data.id // empty')
: "${MEDIA_ID_B:?the second upload gave no media id: read its answer before uploading again}"

xr post '<TEXT>' --media-id "$MEDIA_ID_A" --media-id "$MEDIA_ID_B" --dry-run --output json
```

An empty id passes the dry run, so the line above it stops the block first. Run the live call only once the user
confirms and `would_succeed` is `true`:

```bash
xr post '<TEXT>' --media-id "$MEDIA_ID_A" --media-id "$MEDIA_ID_B" --output json
```

Describe each image or video for screen readers between the upload and the post
(`xr media alt-text <id> '<description>'`, through the gate). See [media-upload.md](media-upload.md) for the full upload
state machine and the alt-text rules.

## Delete (when you must)

Destructive. Always confirm scope with the user before running, even on a dry-run. Run the live call through the gate
(it prompts on TTY, refuses without `--yes` off TTY):

```bash
~/.claude/skills/xurl-rs/scripts/dry-run-gate.sh -- xr delete <POST_ID> --force
```

`--force` is the binary's own confirmation flag: `xr delete` prompts on a TTY and answers
`reason: "confirmation-required"`, exit `1`, when it cannot. Its dry run answers without `--force` and reports
`confirmation_required: true`. The gate is the confirmation step, so pass `--force` through it; without it the gate
refuses after the preflight, before any live call.

Manual path:

```bash
xr delete <POST_ID> --dry-run --output json             # confirmation_required: true; no --force needed here
```

Run the live call only once the user confirms:

```bash
xr delete <POST_ID> --force --output json
```

Deleted posts cannot be restored from the X side.

## Parse errors

If a live call returns `status: "error"`:

- `reason: "rate-limited"` (exit `3`) → wait `retry_after_secs` when the envelope carries it, else see
  `xr usage --output json`, which needs an app bearer token.
- `reason: "auth-required"` (exit `77`) → the envelope carries `next_step`. Run its `command`, except that a `select-app`
  command repeats the failed write under another app, so it takes the dry run and the user's confirmation again; or
  fill its `template` with the user's values, per [templates/oauth2-setup.md](oauth2-setup.md).
- `reason: "auth-method-mismatch"` (exit `2`) → only a Bearer is staged, or `--auth` names a scheme the endpoint
  rejects; `supported` lists what it accepts.
- `reason: "confirmation-required"` (exit `1`) → the verb could not prompt; `next_step` is `confirm`, a `template` of
  the same call plus `--force`: run it only after the user confirms.
- `reason: "invalid-args"` (exit `2`) → re-read `xr post --help` (or `xr reply --help`), fix the call.
- `reason: "invalid-request"` (exit `1`) → X rejected the post itself (HTTP 400 / 422: too long, a duplicate, a bad
  `--media-id`); `message` carries X's problem document. Fix the input; the same call will not pass on retry.
- `reason: "forbidden"` (exit `1`) → X refused the write (HTTP 403). With `next_step.action: "enroll-app"`, open its
  `docs`; without a `next_step`, the token lacks a scope or the tier lacks the endpoint, and re-running does not help.
- `reason: "server-error"` (exit `1`, HTTP 5xx) or `"network-error"` (exit `5`, no answer came back) → the post may
  exist anyway. Look first (`xr user-posts <your handle>`; `xr dms` for a DM), and send again only once the user says
  to. Check `--timeout` on a slow network.
- `reason: "serialization"` (exit `1`) → X answered with a success body the typed shape could not hold, so the post most
  likely exists. Do not re-run the write; tell the user, and read the post back in raw mode once its id is known
  (`xr /2/tweets/<id> --output json` prints the body as sent) to compare against `xr schema post --output json`.

Full reason → action map: [references/errors.md](../references/errors.md).
