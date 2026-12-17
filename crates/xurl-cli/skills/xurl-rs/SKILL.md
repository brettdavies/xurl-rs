---
name: xurl-rs
description: Drive the X (Twitter) API from the command line with `xr`, the xurl-rs CLI. Use when the work reads or changes anything on X, such as a post, thread, reply, quote, or delete; a search; a timeline, mentions, or a user; a like, repost, bookmark, follow, mute, or block; DMs; lists, communities, news, Spaces, or trends; broadcasts, calls, webhooks, or the filtered stream; Articles or Community Notes; media, alt text, or video subtitles; API usage; X OAuth setup, a raw `/2/...` request, or validating an X payload. Triggers on "post to X", "tweet", "Twitter", "X API", "X CLI", "xurl", "xr".
license: MIT OR Apache-2.0
metadata:
  xr-version: "4.11.0"
---

# xurl-rs (`xr`)

The result is the X task the user asked for, done with `xr`, and a report of what `xr` answered. **Done:** each question
is answered from `xr`'s output, each confirmed write succeeded or its error reached the user, and nothing else changed
on X.

`xr` covers shortcut commands, raw mode for any `/2/...` path, three auth modes, media upload, and streaming. The
binary is the source of truth; this skill routes you to it and adds the rules it cannot state.

When `xr --version` differs from `metadata.xr-version` above, run `xr skill update <host>` before relying on a detail
here.

## Boundaries

The credentials `xr` holds are **real**: every command that creates, changes, or removes something hits production.
Reads and local probes (`--help`, `examples`, `schema`, `validate`, `auth status`, `version`, `usage`) need no
confirmation, though a read bills per page: before a long one, tell the user one page's `--dry-run` `cost` times the
pages. Never run a live write until both hold:

1. The same command with `--dry-run --output json`, which sends nothing, answered `would_succeed: true` and
   `exit_code: 0`. A preflight that fails a check still exits `0`, so read those fields.
2. The user confirmed its scope. `--force` and `dry-run-gate.sh --yes` stand in for a prompt, never for the user.

Put text in single quotes (`'it'\''s'`): in double quotes the shell rewrites `$` and backticks before `xr` sees them.

Add `--no-interactive`, so a failure is an envelope, never a prompt. A command whose dry run reports
`confirmation_required: true` needs `--force` on the live call; `block`, `mute`, and the media verbs take no `--force`.

- **Keep credentials out of chat, commits, and shell history**, both those you pass and those `xr` prints (a stream key,
  a call's join link). Pipe a secret into the `-file -` flag that takes it
  (`op read 'op://<vault>/<item>/client_secret' | xr auth apps add … --client-secret-file -`) or pass it in an env var
  `xr` reads (`XURL_BEARER_TOKEN`). Never put one in the argument list: `--client-secret "$(op read …)"` lands there.
- **Never invent** X API endpoints, scopes, billing tiers, or rate limits; they change.
  [references/escalation.md](references/escalation.md) has the lookup order.

## Read the exit code, then the document

Under `--output json`:

- **Success** (exit `0`): stdout is the X API document itself (`data`, plus `meta` / `includes` / `errors` when sent),
  with **no `status` key**; only local verbs (`auth …`, `validate`, `skill …`) add `status: "ok"`. stderr may carry a
  second document with the run's `cost` or `warnings`, so never merge the two streams on a success path.
- **Failure** (non-zero): stderr holds a `status: "error"` envelope (the `skill` verbs write it to stdout) with `reason`,
  `exit_code`, and, when a recovery exists, a `next_step`. Exit `2` is a usage or auth-method fault, `3` rate-limited,
  `4` not found, `5` network or file, `77` no usable credential, `1` the rest, a skill that `skill install` or `update`
  cannot write included.

Branch on the exit code, then `reason`, then `next_step.action`; never guess a credential fix. A `next_step.command` is
safe to run verbatim, except one that repeats a write, which takes the dry run and confirmation again. `retry` after a
write may repeat one that landed: look first, and ask. A `template` needs values or a decision only the user has. An
`action` or `reason` you do not recognize takes your default branch: show the user `message` and the step, run nothing.

```bash
xr whoami --output json 2>&1 >/dev/null      # the failure itself, carrying next_step
```

## Commands

`xr <command> --help` gives flags and examples, `xr examples` a gallery, `xr schema --list` the response shapes.
[references/commands.md](references/commands.md) holds what help does not say, by family.

- Posts: `xr post`, `xr reply`, `xr quote`, `xr delete`, `xr hide`, `xr unhide`, `xr drafts`
- Read and find: `xr read`, `xr posts`, `xr thread`, `xr search`, `xr search-counts`, `xr search-users`, `xr user`,
  `xr users`, `xr user-posts`, `xr whoami`, `xr timeline`, `xr mentions`, `xr analytics`
- Reactions: `xr like`, `xr unlike`, `xr likes`, `xr likers`, `xr repost`, `xr unrepost`, `xr reposters`, `xr quotes`,
  `xr bookmark`, `xr unbookmark`, `xr bookmarks`, `xr bookmark-folders`
- People: `xr follow`, `xr unfollow`, `xr following`, `xr followers`, `xr mute`, `xr unmute`, `xr muted`, `xr block`,
  `xr unblock`, `xr blocked`
- Messages: `xr dm`, `xr dms`, `xr conversations`, `xr dm-events`, `xr dm-block`, `xr dm-unblock`
- Groups and topics: `xr lists`, `xr communities`, `xr news`, `xr spaces`, `xr trends`
- Publishing and live: `xr media`, `xr articles`, `xr notes`, `xr broadcasts`, `xr calls`
- Developer: `xr auth`, `xr webhooks`, `xr stream`, `xr usage`, `xr schema`, `xr validate`, `xr skill`, `xr version`,
  `xr completions`

## Routes by task

- Authenticate: [templates/oauth2-setup.md](templates/oauth2-setup.md); pick a mode:
  [references/auth-modes.md](references/auth-modes.md)
- Post, reply, thread: the gate, with [templates/post-reply-thread.md](templates/post-reply-thread.md)
- Search and pipe to a tool: the paginator, with [templates/search-and-process.md](templates/search-and-process.md)
- Attach media, alt text, subtitles: the gate, with [templates/media-upload.md](templates/media-upload.md)
- Block or mute, or list who is: `scripts/dry-run-gate.sh -- xr block @user`; `scripts/paginate.sh -- xr muted -n 100` (or
  `blocked`)
- Broadcast chat moderators: `scripts/dry-run-gate.sh -- xr broadcasts moderators add @user`; `list` is one page, run it
  bare
- Output formats, paging, dry runs, env vars: [references/agent-flags.md](references/agent-flags.md)
- Parse a response: [references/output-envelope.md](references/output-envelope.md)
- An error, exit `77`, or a rate limit: [references/errors.md](references/errors.md)
- X API endpoints, scopes, billing: [references/x-api-essentials.md](references/x-api-essentials.md)
- What `xr` can do: [references/self-introspection.md](references/self-introspection.md)
- Check the install, or `xr` and this skill disagree: [getting-started.md](getting-started.md)
- Stuck: [references/escalation.md](references/escalation.md)

## Deterministic helpers (`scripts/`)

Prefer the two bundled scripts; they enforce what the prose only asks.

- `scripts/dry-run-gate.sh [--yes] -- xr <write-verb> [args]`: every write but one that reads stdin.
  Preflight, refusal on `would_succeed: false` or a missing `--force`, confirmation, then the live call. With no TTY, as
  in an agent's shell, it needs `--yes`: pass it once the user has confirmed.
- `scripts/paginate.sh [--max-pages N] -- xr <list-verb>`: every paged read, as JSONL, following `meta.next_token`.
  After `--max-pages` (20) it stops at exit `0` and says so on stderr: that list is incomplete.

They sit beside this file: `~/.claude/skills/xurl-rs/scripts/` after `xr skill install claude_code`. Loaded from
somewhere else, use that directory's `scripts/`. Contract: [scripts/README.md](scripts/README.md).
