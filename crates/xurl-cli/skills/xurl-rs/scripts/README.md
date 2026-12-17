# scripts/

Consumer-side helper scripts that ride along on every `xr skill install <host>`. They live next to the bundled
`SKILL.md` at `~/.claude/skills/xurl-rs/scripts/` (and the equivalent path on Codex / Cursor / Droid / OpenClaw /
Hermes / Copilot / Antigravity / OpenCode) once installed. A config-directory variable such as `CLAUDE_CONFIG_DIR`
moves the bundle; the scripts are always in `scripts/` beside the `SKILL.md` that loaded.

Both scripts auto-detect [`jaq`](https://github.com/01mf02/jaq) (preferred) or `jq`. They are `#!/usr/bin/env bash`,
shellcheck-clean, and meant to be invoked from any working directory.

| Script            | Purpose                                                          | Exit codes                                                                                                   |
| ----------------- | ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| `dry-run-gate.sh` | Enforce `--dry-run` → confirm → live for any `xr` write op.      | 0 live OK · 1 dry-run reject · 2 usage · 3 non-TTY w/o `--yes` · 4 declined · * passthrough                  |
| `paginate.sh`     | Cursor-paginate any list-style verb; stream `.data[]?` as JSONL. | 0 done · 1 stdout error/dry_run document, or a cursor that did not advance · 2 usage · * xr's exit on a page |

Both model the binary's streams: a success is the X API document on stdout (no `status` key), a failure is an error
envelope on stderr with a non-zero exit. Each script captures stderr during its own calls so a refusal names the
`reason`, and passes the verb's exit code through when the verb fails. See
[references/output-envelope.md](../references/output-envelope.md) for the contract they encode.

## `dry-run-gate.sh`

```bash
~/.claude/skills/xurl-rs/scripts/dry-run-gate.sh [--yes] -- xr <write-verb> [args...]
```

What it does:

1. Runs the verb with `--dry-run --output json --quiet`, capturing stderr, and parses the envelope.
2. Refuses unless `status=dry_run`, `would_succeed=true`, `exit_code=0`. A verb with no dry run (a local read such as
   `xr auth status`, which ignores `--dry-run`, answers `status=ok`, and has already run) is rejected with a "run it
   directly" note at exit `2`; a read of the API dry-runs like a write and goes live through the gate. A non-zero
   preflight exit is reported with the envelope's `reason` at exit `1`. A preflight that exits `0` with
   `would_succeed=false` is refused at exit `1` with its `reason=…` and, for an input check, `rule=…` (`empty-body`,
   `alt-text-too-long`, `invalid-media-id`, …), followed by the envelope. A preflight that reports
   `confirmation_required: true` is refused at exit `1` unless `--force` is among the verb's args, before any live call.
3. Echoes the accepted `dry_run` envelope on **stderr** (stdout is reserved for the live response), so redirect stderr
   to a file (`2>preflight.json`) when you want to keep it. On a TTY, prompts `[y/N]`. Off a TTY, requires `--yes` or
   refuses at exit `3`.
4. `exec`s the verb again with `--output json` (no `--dry-run`): the API document lands on stdout, a failure envelope on
   stderr, and the verb's exit code is the gate's.

Do NOT pass `--dry-run`, `--output`, `--json`, or `--jsonl` to the gated verb; the script controls them and refuses any
of them that appears before the verb's own `--`. Text that starts with `-` goes after that `--`
(`-- xr media alt-text <id> -- "-5°C at the start"`): the gate inserts its flags before the separator and does not
inspect what follows it. A verb that reads stdin (`--client-secret-file -`, `--bearer-token-file -`, `--body-file -`)
cannot be gated, since the preflight consumes it: give it a file path, or run it directly after its own `--dry-run`. DO
pass `--force` for `delete`, `auth clear`, `auth apps remove`, and any other command whose dry run reports
`confirmation_required`: the live call refuses without it when it cannot prompt, so the gate refuses first. The gate is
the confirmation step.

The environment counts too. With `XURL_DRY_RUN` set to a true value, the live call would only dry-run, so the gate
refuses at exit `2` before the preflight; unset it to go live. Both scripts pass `--output` themselves and unset
`XURL_JSON` and `XURL_JSONL` for their own calls. `paginate.sh` also unsets `XURL_CURSOR`, `XURL_AFTER`, and
`XURL_PAGE`, so a start cursor comes from `--cursor` alone.

Examples:

```bash
# Interactive (TTY): gate prompts before going live.
~/.claude/skills/xurl-rs/scripts/dry-run-gate.sh -- xr post "Shipping today."

# Headless: caller has already obtained user confirmation.
RESP=$(~/.claude/skills/xurl-rs/scripts/dry-run-gate.sh --yes -- xr reply 1234567890 "Congrats!")
ID=$(printf '%s' "$RESP" | "${JQ_BIN:-jaq}" -r '.data.id')   # jaq or jq

# A verb with its own confirmation gate: --force travels through.
~/.claude/skills/xurl-rs/scripts/dry-run-gate.sh -- xr delete 1234567890 --force
```

## `paginate.sh`

```bash
~/.claude/skills/xurl-rs/scripts/paginate.sh [--max-pages N] [--cursor TOKEN] [--sleep SECS] -- xr <list-verb> [args...]
```

What it does:

1. Calls the verb with `--output json --quiet`, capturing stderr. A non-zero exit ends the loop with the envelope's
   `reason` on stderr and the verb's exit code (`3` for `rate-limited`, `77` for `auth-required`, …). A
   `status: "error"` or `status: "dry_run"` document on stdout ends it at exit `1`. After the first page, either ends
   with the cursor to resume from on stderr.
2. Streams `.data[]?` to stdout as compact JSONL, one record per line. A page is the X API document; the script does not
   expect a `status` key. A page that also carries an `errors` array (X could not return some of what it was asked for)
   still streams its records, and its `errors` go to stderr, since the stream cannot hold them.
3. Reads `meta.next_token`. If empty, exits 0. Otherwise re-runs with `--cursor <token>` until `--max-pages`. A page
   that hands back the very cursor it was fetched with ends the loop at exit `1`: the verb ignores `--cursor`
   (`broadcasts moderators list` does), so every further page would repeat the one already streamed.
4. On `--max-pages` cap, exits 0 and prints the next cursor on stderr so you can resume.
5. However it ends, prints the pages' summed estimated cost on stderr, from the `cost` document each page's run closes
   with. A read bills per page (a page of `search` or `dms` can cost over a dollar), so quote one page's `--dry-run`
   `cost` times the pages to the user before a long read.

Do NOT pass `--cursor`, `--after`, `--page`, `--output`, `--json`, `--jsonl`, or `--dry-run` to the verb; the script
controls them and refuses any of them that appears before the verb's own `--`. Text that starts with `-` goes after that
`--` (`-- xr search -- "-is:retweet rust"`): the script inserts its flags before the separator and does not inspect what
follows it.

Defaults:

- `--max-pages 20`: safety cap to keep runaway queries from burning tweet caps. Every list verb costs one request per
  page: a user-scoped one (`timeline`, `muted`, …) reads the caller's account id from the token store, so 20 pages is 20
  requests, plus one `/2/users/me` the first time a login needs the id.
- `--sleep 0`: no delay between pages. Bump on rate-limit risk.

Examples:

```bash
# 10 pages of search, JSONL on stdout, diagnostics on stderr.
~/.claude/skills/xurl-rs/scripts/paginate.sh --max-pages 10 -- xr search "rustlang" -n 100

# Resume from a known cursor.
~/.claude/skills/xurl-rs/scripts/paginate.sh --cursor "$TOKEN" -- xr timeline -n 100

# Avoid the rate-limit window.
~/.claude/skills/xurl-rs/scripts/paginate.sh --sleep 2 -- xr followers -n 100

# Any verb that pages, such as timeline, mentions, bookmarks, likes, followers, muted, or dms.
~/.claude/skills/xurl-rs/scripts/paginate.sh --max-pages 5 -- xr muted -n 100
```

Not `broadcasts moderators list`: it is a single unpaged `GET`, so run it bare
(`xr broadcasts moderators list --output json | jaq -c '.data[]?'`); the script would stop it at page 2 with the
cursor-did-not-advance message.

## Local invocation (from the bundle directory)

When the bundle is checked out for development (not installed via `xr skill install`), invoke from the bundle root:

```bash
./scripts/dry-run-gate.sh --yes -- xr post "..."
./scripts/paginate.sh -- xr search "..."
```

## Requirements

- `bash`: `#!/usr/bin/env bash`, uses `[[ ]]` regex matching.
- [`jaq`](https://github.com/01mf02/jaq) (preferred) OR `jq`. Each script picks `jaq` when both are installed, falls
  back to `jq` when only `jq` is present, and refuses to run when neither is on `PATH`. The jq expressions used
  (`.status // ""`, `.reason // ""`, `.would_succeed`, `.exit_code`, `.data[]?`, `.meta.next_token // ""`) are standard
  syntax that both binaries parse identically.
- `xr`: the [xurl-rs](https://github.com/brettdavies/xurl-rs) binary.
