# Getting started with the `xurl-rs` skill

This is the human-facing quickstart. The agent-facing entry point is [`SKILL.md`](SKILL.md).

## What this bundle is

A consumer-side skill bundle for `xr`, the Rust port of the Go xurl. The CLI lives at
<https://github.com/brettdavies/xurl-rs> (its reference is `crates/xurl-cli/README.md`; the Rust library beside it is
`xdk-rs`); this bundle teaches your coding agent how to drive it without inventing flags or trampling production state.

When the bundle is installed at `~/.claude/skills/xurl-rs/` (or the equivalent path on Codex / Cursor / Droid /
OpenClaw / Hermes / Copilot / Antigravity / OpenCode), Claude Code automatically reads the description in `SKILL.md`
and pulls the rest of the files in on demand.

## Install

The `xr` binary ships its own bundle-installer:

```bash
xr skill install claude                  # install for Claude Code
xr skill install codex                   # install for Codex
xr skill install --all                   # install across every known host
xr skill install claude --dry-run        # say where it would be written, without writing
```

Hosts and install paths:

| Host          | Install path                        |
| ------------- | ----------------------------------- |
| `antigravity` | `~/.gemini/config/skills/xurl-rs`   |
| `claude`      | `~/.claude/skills/xurl-rs`          |
| `codex`       | `~/.agents/skills/xurl-rs`          |
| `copilot`     | `~/.copilot/skills/xurl-rs`         |
| `cursor`      | `~/.cursor/skills/xurl-rs`          |
| `droid`       | `~/.factory/skills/xurl-rs`         |
| `hermes`      | `~/.hermes/skills/xurl-rs`          |
| `openclaw`    | `~/.openclaw/skills/xurl-rs`        |
| `opencode`    | `~/.config/opencode/skills/xurl-rs` |

A host's own variable moves its row: `CLAUDE_CONFIG_DIR` stands in for `~/.claude`, `COPILOT_HOME` for `~/.copilot`,
`HERMES_HOME` for `~/.hermes`, `OPENCLAW_STATE_DIR` for `~/.openclaw`, and `OPENCODE_CONFIG_DIR` for
`~/.config/opencode`. Otherwise `XURL_SKILL_HOME`, when set, stands in for `~` in every row (useful for a sandbox or a
test that must not touch your real home). Below that, `XDG_CONFIG_HOME` stands in for `~/.config` in the `opencode` row
and `OPENCLAW_HOME` for `~` in the `openclaw` row. A value of any of them that is `~` or starts with `~/` stands for
your home directory. `--dry-run` prints the resolved path, so check it before the first install.

On native Windows, Hermes reads `%LOCALAPPDATA%\hermes`, so set `HERMES_HOME` there. The `antigravity` folder is read by
the Antigravity App, CLI, and IDE, and the App and the CLI load it ahead of a same-named copy in `~/.agents/skills` (the
`codex` row), so an older `antigravity` copy hides a newer `codex` one there. In the CLI, a same-named copy in
`~/.gemini/antigravity-cli/skills` or `~/.gemini/skills` wins over this one. OpenClaw, on its default state directory,
reads `~/.agents/skills` ahead of `~/.openclaw/skills`, so an older `codex` copy hides a newer `openclaw` one; run
`xr skill update --all` after an upgrade so the copies match.

Codex also reads the older `~/.codex/skills/xurl-rs`. When a copy sits there, `xr skill install codex` leaves it and
says so (`legacy_install_dir` under `--output json`), so Codex sees two copies; `xr skill update codex` removes it and
installs at `~/.agents/skills/xurl-rs`.

Update after upgrading `xr`, since an installed copy does not change on its own:

```bash
xr skill update claude                   # replace an unedited copy with this xr's
xr skill update --all                    # refresh hosts with an install (an old ~/.codex copy counts)
```

Uninstall:

```bash
rm -rf ~/.claude/skills/xurl-rs          # or the equivalent host path
```

## Check the install

```bash
xr version --output json | jaq -r '.version'              # compare with metadata.xr-version in SKILL.md
xr --help
xr auth status --output json | jaq -r '.apps[].name'      # the registered apps
```

`metadata.xr-version` in [`SKILL.md`](SKILL.md)'s frontmatter names the release this bundle describes. On a binary of
another version, the binary's own `--help` and envelopes win over this text, and a `reason`, `action`, or key you do not
recognize goes to your default branch. Upgrade an older binary with `brew upgrade xurl-rs`, or from the releases page.
When `xr` is not on `PATH`, install it from <https://github.com/brettdavies/xurl-rs/releases>.

## First session

Once installed, the skill auto-activates the next time you ask Claude Code to do something X-API-flavored. Try:

> Post a draft tweet about my morning run.

Claude will route through `SKILL.md`, open [`templates/post-reply-thread.md`](templates/post-reply-thread.md), require a
`--dry-run` pass first, and ask for your confirmation before going live, because `xr` is configured against production
credentials by design.

To explore manually:

```bash
xr --help                    # full surface
xr examples                  # curated invocation gallery
xr <cmd> --help              # per-command flags + examples
xr schema --list             # every typed response shape
xr version --output json     # {"name":"xr","version":"<semver>","xdk_rs":"<semver>"}
xr auth status               # who's authenticated
```

## What's in this bundle

```text
xurl-rs/
├── SKILL.md                              # consumer entry point (Claude reads this)
├── getting-started.md                    # this file
├── references/
│   ├── escalation.md                     # when stuck: lookup order + iron rules
│   ├── self-introspection.md             # `xr examples`/`schema`/`validate`/`auth status`
│   ├── auth-modes.md                     # OAuth2 PKCE, OAuth1, Bearer, multi-app
│   ├── agent-flags.md                    # output, pagination, dry-run, env-var precedence
│   ├── output-envelope.md                # API document / `ok` / `dry_run` / `error` shapes
│   ├── errors.md                         # `next_step`, the exit-77 recipe, the reason catalog
│   ├── commands.md                       # what `--help` leaves out, family by family
│   └── x-api-essentials.md               # drift-resistant pointers into the X API docs
├── templates/
│   ├── oauth2-setup.md                   # first-time auth (browser + headless)
│   ├── post-reply-thread.md              # compose / capture id / thread
│   ├── search-and-process.md             # `xr search --output json | jaq -c '.data[]'`
│   └── media-upload.md                   # chunked upload, alt text, subtitles, attach to post
└── scripts/
    ├── _common.sh                        # shared by the two scripts
    ├── dry-run-gate.sh                   # --dry-run → confirm → live, for every write op
    ├── paginate.sh                       # cursor loop for any paged verb
    └── README.md                         # the two scripts' contract
```

## X API reference

This bundle is about **using** `xr`. For what the X API itself offers (endpoint shapes, scopes, rate limits), read
<https://docs.x.com/> (append `.md` to any docs URL for agent-friendly markdown);
[`references/x-api-essentials.md`](references/x-api-essentials.md) lists the entry points.

## Reporting issues

File everything (CLI bugs, skill-bundle bugs, template requests) at the `xurl-rs` repo:

➡️ **<https://github.com/brettdavies/xurl-rs/issues/new/choose>**

When the issue is specifically about this bundle, **prefix the title with `[skill]`** so it can be triaged correctly.
