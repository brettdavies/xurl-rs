# Self-introspection: let the binary teach you

`xr` is designed for agents. It ships five read-only commands that describe its own surface, schemas, and runtime state.
Reach for them before reading anything else. They are always safe to run: none makes an API call, and only `auth status`
reads anything of the user's (the local token store).

## The five helpers

### 1. `xr examples`: curated invocation gallery

```bash
xr examples
```

Plain-text gallery organized by use case, from authentication through media, schemas, and tooling. Each command appears
with two or three canonical invocations (text mode, then `--output json`, sometimes piped to `jaq`). This is the fastest
way to learn the shape of any workflow.

One caveat: an `--output jsonl` line in the gallery (`following`, `likes`, `muted`, `blocked`) or in the `muted` and
`blocked` help examples prints the whole document on one line, not one line per post or user. The per-record form is the
filter the gallery's `bookmarks` line and the list commands' help show: `--output json | jaq -r '.data[]?.id'` (see
[agent-flags.md § Output format](agent-flags.md#output-format)).

### 2. `xr <command> --help`: per-command flag matrix and examples

```bash
xr post --help
xr search --help
xr media upload --help
```

Every command's `--help` includes:

- The exact positional argument shape.
- The full flag matrix (per-command flags + global agent flags).
- Env-var equivalents (`[env: XURL_OUTPUT=]`) on every flag that has one.
- Three to five curated examples at the bottom.

When in doubt about whether a flag exists, run `--help` rather than guessing.

`--help` on a word that names no command does not fall back to the root help: `xr whoam --help` (and `-h`, `--version`,
`-V`) exits `2` with `reason: "unknown-command"`, a `suggestion` when a real command is close, and a `show-help`
`next_step` whose `command` is the help to run instead (`xr whoami --help`; the family's help, such as `xr auth --help`,
when nothing is close). `xr help --help` prints the `help` command's own page.

### 3. `xr schema`: typed response shapes

```bash
xr schema --list                            # one row per command: its words and its Rust type
xr schema post --output json                # the schema of the `post` response's data
xr schema broadcasts moderators add --output json   # a command of several words, named in its words
xr schema post --full --output json         # the complete schema, wrapper and every $def
xr schema post --path public_metrics        # one node at a dot path into the data
xr schema --common --output json            # the wrapper every API document shares (data, meta, includes, errors)
xr schema --envelope --output json          # the agent-native envelope (oneOf ok/dry_run/error)
xr schema --all --output json               # every command's default view in one document
```

A command is named in its own words (`xr schema broadcasts moderators add`), as `--list` prints them. The default output
is a JSON Schema 2020-12 document for the command's `data`, every reference resolved, labelled with `command`,
`data_cardinality`, `data_type`, and `common_schema`; `--full` prints the complete schema. Feed it into a typed-codegen
tool, drop it into a planning artifact, or diff it against an expected shape. A hyphen-joined name
(`xr schema broadcasts-moderators-add`) is refused at exit `2` with `reason: "invalid-args"` and a `fix-input` step
whose `command` is the words form.

`--list` is a two-column text table; under `--output json` it is one record per command with `command`, `type`, and
`file`, and it has no `envelope` row:

```bash
xr schema --list --output json | jaq -r '.[].command'   # analytics, articles draft, … whoami
```

Not every command has a typed response. `xr schema validate` (and any other command `--list` omits, `media upload` and
`skill install` among them) answers `reason: "validation"`, `rule: "no-typed-response"`, exit `1`, with the message
`schema not available for '<command>': it has no typed response.` A word that names no command answers
`reason: "unknown-command"`, exit `2`, with a `show-help` step, as the top-level parser does.

The `--envelope` document is the one to read for the error contract: its `error` variant declares every key the runtime
can emit, including `next_step`, and its `reason` and `action` descriptions list every value the release emits and say a
newer release can add one. Its `ok` variant describes the local verbs only; API-backed successes carry no `status` key.
See [output-envelope.md](output-envelope.md).

### 4. `xr validate`: schema check arbitrary JSON

```bash
xr read 1234567890 --output json | xr validate --schema post --output json
xr whoami --output json | xr validate --schema user --output json
xr search "x" --output json | xr validate --schema posts --output json
xr whoami --output json 2>&1 >/dev/null | xr validate --schema envelope --output json   # an error envelope
xr validate ./captured.json --schema envelope --output json
```

Reads JSON from a file argument or stdin (`-` or omitted argument both mean stdin). Emits
`{"status":"ok","schema": "<name>","valid":true}` when the input deserializes into the requested typed response, or a
`validation-failed` envelope with the field-level error. Use this to confirm a response shape after parsing it through a
pipeline, or to gate a script that expects a specific schema.

`--schema` takes the names `xr validate --help` lists; anything else answers `reason: "unknown-schema"` with the
accepted names in `known_schemas`. Without `--schema`, it auto-detects from the top-level shape. `dm` is the send
confirmation (`dm_conversation_id`, `dm_event_id`), `dm-event` one event from a `dms` page, and `moderators` the
`moderator_user_ids` document from `broadcasts moderators add` / `remove`; the moderators list page validates as
`users`. `alt-text` is the `media alt-text` answer (`id`, `associated_metadata`), `subtitles` the `media subtitles add`
answer (`id`, `media_category`, `associated_subtitles`), and `media subtitles remove` answers
`{"data":{"deleted":true}}`, which validates as `delete`.

Pick the schema by what came back: an API-backed success (`whoami`, `search`, `post`, …) validates against the verb's
schema; `envelope` accepts the `error`, `dry_run`, and local `ok` documents and **rejects** an API success, since that
document has no `status` key.

### 5. `xr auth status`: current token-store state

```bash
xr auth status --output json
xr auth status --output json | jaq -r '.apps[] | select(.default) | .name'
```

No API calls. Reads `~/.xurl/auth.yml` (or the file `XURL_TOKEN_STORE` names) and answers
`{"status":"ok","apps":[...]}`: one entry per registered app with `name`, `client_id_hint`, `default`, `oauth2_users`
(names only), `oauth2_accounts` (each login's `user_id`, `username`, and `display_name` as the store holds them),
`oauth1` / `bearer` presence booleans, `bearer_source`, and the effective `redirect_uri` with its source. Read it
through `.apps[]`; an empty store answers `"apps": []`. Use it before any verb that needs a specific auth mode to
confirm the right credential is staged. Full field list and the exit-77 recovery recipe: [auth-modes.md](auth-modes.md).

## Adjacent helpers worth knowing

### `xr usage --output json` and `xr usage credits --output json`

Both call the X API. `usage` returns the project's post-cap usage with the daily breakdown and takes only an app bearer
token (`--auth app`); `usage credits` returns the credits-based usage for pay-per-use projects and also takes an
OAuth2 login. Useful when chasing a `reason: "rate-limited"` envelope. Each counts against the app-level cap, so don't
poll them from a tight loop.

### `xr version`

Text mode prints `xr <semver>`, or `xr <semver> (xdk-rs <semver>)` with `--verbose`, naming the `xdk-rs` library the
binary links. Under `--output json` it prints `{"name":"xr","version":"<semver>","xdk_rs":"<semver>"}` (YAML under
`--output yaml`), with no `status` key. `xr --version` is the plain clap line. No API calls. Use it to compare the
binary with `metadata.xr-version` in `SKILL.md`'s frontmatter.

```bash
xr version --output json | jaq -r '.version'
```

### `xr completions <shell>`

Emits a shell-completion script (bash / zsh / fish / elvish / powershell). Useful for users; not directly relevant to
agent work.

### `xr skill install <host>` and `xr skill update <host>`

Skill management. Both verbs write the skill that `xr` carries, so neither needs `git` or reaches the network. `install`
fills a directory that is missing or empty and refuses one that holds anything. `update` replaces an unedited copy (one
`xr` installed with no file changed or added since, Finder's `.DS_Store` aside, or an unedited clone of the repository
an earlier `xr` installed from) and refuses anything else with `destination-not-empty`, naming it in `refused_dir`. An
installed copy holds the skill's files and `.xr-skill.json`, the record of what `xr` wrote. Both honor `--dry-run`,
which reports `install_dir` and writes nothing. Hosts: `antigravity`, `claude`, `codex`, `copilot`, `cursor`, `droid`,
`hermes`, `openclaw`, `opencode`. Any other word, a name an earlier `xr` took included, is refused as an unknown host.

The destinations are `~/.gemini/antigravity-cli/skills/xurl-rs` (`antigravity`), `~/.claude/skills/xurl-rs`
(`claude`), `~/.agents/skills/xurl-rs` (`codex`), `~/.copilot/skills/xurl-rs` (`copilot`), `~/.cursor/skills/xurl-rs`
(`cursor`), `~/.factory/skills/xurl-rs` (`droid`), `~/.hermes/skills/xurl-rs` (`hermes`), `~/.openclaw/skills/xurl-rs`
(`openclaw`), and `~/.config/opencode/skills/xurl-rs` (`opencode`). Four rules resolve the leading part, first match
wins, and an empty value counts as unset:

1. The host's own config-directory variable replaces its prefix: `CLAUDE_CONFIG_DIR` for `~/.claude`, `COPILOT_HOME`
   for `~/.copilot`, `HERMES_HOME` for `~/.hermes`, `OPENCLAW_STATE_DIR` for `~/.openclaw`, `OPENCODE_CONFIG_DIR` for
   `~/.config/opencode`. `antigravity`, `codex`, `cursor`, and `droid` have none.
2. `XURL_SKILL_HOME` stands in for `~`. Use it to install into a sandbox without changing `HOME`.
3. `XDG_CONFIG_HOME` stands in for `~/.config`, for `opencode` only, and `OPENCLAW_HOME` for `~`, for `openclaw` only.
4. `HOME` stands in for `~`. When no rule applies, the verb answers `reason: "home-not-set"`.

A value in rules 1 to 3 that is `~` or starts with `~/` stands for `HOME` as well, so with `HOME` unset it answers
`home-not-set` too.

On native Windows, Hermes reads `%LOCALAPPDATA%\hermes`, so set `HERMES_HOME` there. The `antigravity` folder reaches
the Antigravity CLI and not the Antigravity App.

Codex still reads the deprecated `~/.codex/skills/xurl-rs` (under `XURL_SKILL_HOME` when set, else `HOME`). When a copy
sits there, the `codex` record carries `legacy_install_dir` naming it: `install` leaves it in place (text mode adds a
`note:` line saying `xr skill update codex` removes it), and `update` removes it and installs at the new path.
`update --all` counts such a copy as an installation, so it moves it rather than skipping `codex`.

`--all` answers one aggregated envelope for either verb:

```json
{
  "action": "skill-update",
  "status": "ok",
  "installations": [
    { "host": "claude", "status": "ok",      "exit_code": 0, "install_dir": "…", "destination_status": "non-empty-dir", "action": "skill-update" },
    { "host": "codex",  "status": "skipped", "exit_code": 0, "reason": "not-installed", "install_dir": "…", "destination_status": "absent", "action": "skill-update" }
  ],
  "exit_code": 0
}
```

- `install --all` installs to every known host; `update --all` refreshes only hosts that already have an installation
  and reports the rest as `status: "skipped"`, `reason: "not-installed"`, exit code `0`.
- Scripts read the per-host records from `.installations[]`; the top-level `exit_code` is the worst one observed.
- A single-host call answers the per-host record alone, with the same fields.
- A skill that cannot be written answers `reason: "io"`, exit `1`, with the path in `message`. A swap or a removal
  that fails during `update` answers `remove-failed`, exit `1`. `install` into an occupied path answers
  `destination-not-empty` or `destination-is-file`.

```bash
xr skill update --all --output json | jaq -r '.installations[] | "\(.host): \(.status) \(.reason // "")"'
```

## Workflow: verify before parsing

When you receive an `xr` response and intend to parse it, the safe pattern is exit code first, then the schema that
matches what that exit code implies:

```bash
ERR=$(mktemp)
EC=0
RESPONSE=$(xr whoami --output json 2>"$ERR") || EC=$?
if [ "$EC" -ne 0 ]; then
  SCHEMA=envelope               # failure: the error envelope arrived on stderr
  RESPONSE=$(cat "$ERR")
else
  SCHEMA=user                   # success: the API document; pick the verb's schema
fi
printf '%s' "$RESPONSE" | xr validate --schema "$SCHEMA" --output json --quiet >/dev/null || {
  echo "Unexpected response shape" >&2
  printf '%s\n' "$RESPONSE" >&2
  exit 1
}
```

The two streams stay apart because a success can leave a `cost` or `warnings` document on stderr beside the answer on
stdout (see [output-envelope.md § `cost` and `warnings`](output-envelope.md#cost-and-warnings)). Two reads, one
validate, one parse, at the cost of one extra round trip through the binary. Worth it for any automation that branches
on the response.

## What NOT to do

- **Don't reach for hand-written knowledge of `xr`'s flags** when `xr <cmd> --help` is one shell call away. The binary
  is the source of truth; this skill is the routing layer.
- **Don't memoize schema output**. Re-run `xr schema <name>` when you need the shape; the bundled schemas travel with
  the binary version, so the answer is always synchronized with what's actually installed.
- **Don't parse the text output of `xr` for automation**. Always pass `--output json` (or `XURL_OUTPUT=json`) and
  consume the structured envelope. Text mode is for humans; it can change without breaking a contract.
