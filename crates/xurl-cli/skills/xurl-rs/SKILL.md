---
name: xurl-rs
description: Drive the X (Twitter) API from the command line via `xr`, the xurl-rs CLI. Use when the user wants to post or thread, reply, quote, delete, like, repost, bookmark, follow, mute, block, list who they have muted or blocked, send DMs, search recent posts, read a timeline or mentions, look up a user, upload media, add alt text or subtitles to uploaded media, stream filtered tweets, list, add, or remove the moderators of their broadcast chat, hit a raw `/2/...` endpoint, manage OAuth2 / OAuth1 / Bearer auth, register multiple X apps, inspect token state, check API usage or credits, or validate a tweet/user JSON payload against the typed response schema. Triggers on "post to X", "post to Twitter", "tweet from CLI", "X API call", "X CLI", "OAuth2 X", "xurl", "xr command", "search tweets", "send DM", "follow on X", "block on X", "mute on X", "broadcast moderators", "alt text on X", "image description", "video subtitles", "captions on X".
license: MIT OR Apache-2.0
metadata:
  xr-version: "4.11.0"
---

# xurl-rs (`xr`)

`xr` drives the X (Twitter) API from the command line: shortcut verbs, a raw mode for any `/2/...` path, OAuth1 / OAuth2
/ Bearer auth with a multi-app token store, media upload, streaming, and typed JSON responses and errors. The binary
describes itself and is the source of truth. This skill routes you to its helpers and adds the workflow rules it cannot
state.

`metadata.xr-version` in this file's frontmatter names the `xr` this copy describes. When `xr --version` differs, run
`xr skill update <host>` (`--all` for every host) before relying on a detail here.

## Hard guardrail: production credentials

The `xr` binary on the user's machine is configured against **real X API credentials**, not a sandbox. Every command
that creates, changes, or removes something (post, reply, delete, like, follow, block, mute, dm, draft, list and
broadcast changes, media upload, alt text, subtitles, and the rest) hits production state.

Never run a live write until both of these hold:

1. The same command with `--dry-run --output json`, which sends nothing, answered `would_succeed: true` and
   `exit_code: 0`. A preflight that fails a check still exits `0`, so read those fields, not the exit status.
2. The user confirmed its scope. `--force` and `dry-run-gate.sh --yes` stand in for a prompt, never for the user.

Add `--no-interactive`, so a failure arrives as an envelope and never as a prompt. A command whose dry run reports
`confirmation_required: true` needs `--force` on the live call; `block`, `mute`, and the media verbs take no `--force`.
Reads and local probes (`--help`, `examples`, `schema`, `validate`, `auth status`, `version`, `usage`) need no
confirmation.

## Quick start: let the binary teach you

```bash
xr examples                          # curated invocation gallery, every major workflow
xr <command> --help                  # examples and the full flag matrix
xr schema --list                     # every typed response shape, one per command
xr schema --envelope --output json   # the envelope variants and every error key
xr auth status --output json         # {"status":"ok","apps":[...]}; read it through .apps[]
```

## Read the exit code, then the document

Under `--output json`:

- **Success** (exit `0`): stdout is the X API document itself (`data`, plus `meta` / `includes` / `errors` when sent),
  with **no `status` key**; only local verbs (`auth …`, `validate`, `skill …`) add `status: "ok"`. stderr may carry a
  second document with the run's `cost` or `warnings`, so never merge the two streams on a success path.
- **Failure** (non-zero): stderr holds a `status: "error"` envelope with `reason`, `exit_code`, and, when a recovery
  exists, a `next_step`. Exit `2` is a usage or auth-method fault, `3` rate-limited, `4` not found, `5` network or file,
  `77` no usable credential, `1` the rest, a skill that `skill install` or `update` cannot write included.

Branch on the exit code, then `reason`, then `next_step.action`; never guess a credential fix. A `next_step.command` is
safe to run verbatim, with one exception that goes back to the user first: a command that repeats a write, which takes
the dry run and confirmation again. `retry` after a write may repeat one that landed: look first, and ask. A `template`
needs values or a decision only the user has. An `action` or `reason` you do not recognize takes your default branch:
show the user `message` and the step, and run nothing.

```bash
xr whoami --output json 2>&1 >/dev/null      # the failure itself, carrying next_step
```

## Deterministic helpers (`scripts/`)

Prefer the two bundled scripts; they enforce what the prose only asks.

- `scripts/dry-run-gate.sh [--yes] -- xr <write-verb> [args]`: every write but one that reads a secret from stdin.
  Preflight, refusal on `would_succeed: false` or a missing `--force`, confirmation, then the live call. With no TTY, as
  in an agent's shell, it needs `--yes`: pass it once the user has confirmed.
- `scripts/paginate.sh [--max-pages N] -- xr <list-verb>`: every paged read, as JSONL, following `meta.next_token`.

They sit in `scripts/` beside this file: `~/.claude/skills/xurl-rs/scripts/` after `xr skill install claude_code`, the
path the examples write. Loaded from somewhere else, use that directory's `scripts/`. Contract:
[scripts/README.md](scripts/README.md).

## Routing table

- Authenticate: [templates/oauth2-setup.md](templates/oauth2-setup.md)
- Post, reply, thread: the gate, with [templates/post-reply-thread.md](templates/post-reply-thread.md)
- Search and pipe to a tool: the paginator, with [templates/search-and-process.md](templates/search-and-process.md)
- Attach media, describe it (alt text), add subtitles: the gate, with
  [templates/media-upload.md](templates/media-upload.md)
- Block or mute someone, or list who is: `scripts/dry-run-gate.sh -- xr block @user`; `scripts/paginate.sh -- xr muted`
  (or `blocked`)
- Broadcast chat moderators: `scripts/dry-run-gate.sh -- xr broadcasts moderators add @user`; `list` is unpaged, run it
  bare
- Pick an auth mode: [references/auth-modes.md](references/auth-modes.md)
- Output formats, pagination, dry-run, env vars: [references/agent-flags.md](references/agent-flags.md)
- Parse a response: [references/output-envelope.md](references/output-envelope.md)
- An error, exit `77`, or a rate limit: [references/errors.md](references/errors.md)
- X API endpoints, scopes, billing: [references/x-api-essentials.md](references/x-api-essentials.md)
- What `xr` can do: [references/self-introspection.md](references/self-introspection.md)
- Check the install, or `xr` and this skill disagree: [getting-started.md](getting-started.md)
- Stuck: [references/escalation.md](references/escalation.md)

## Iron rules

1. **Never invent X API endpoints, scopes, billing tiers, or rate-limit numbers.** They change. See
   [references/escalation.md](references/escalation.md) for the lookup order.
2. **Never paste credentials into chat, commits, PR bodies, or shell history.** Pipe a secret into the `-file -` flag
   that takes it (`op read 'op://<vault>/<item>/client_secret' | xr auth apps add … --client-secret-file -`) or pass it
   in an env var `xr` reads (`XURL_BEARER_TOKEN`). Never put one in the argument list: `--client-secret "$(op read …)"`
   still lands there.
