<!-- Canonical version: 2026.12.14 (generic) -->
# Pre-release verification: `xurl-rs`

Operational pre-flight checklist. Walk it before step 1 of
[`RELEASES.md` § Releasing dev to main](./RELEASES.md#releasing-dev-to-main), the cut: it gates the `release/v<version>`
branch, not the daily dev integration. The automated gates (`scripts/release/preflight.sh all`) run at step 3, against
the committed release branch, because the mechanics checks read the bumped versions and the release tree; the cut runs
the drift gate itself before it branches. Each box is an explicit go/no-go. If any item is unchecked or red, hold the
release.

CI (fmt, clippy, test, cargo-deny, Windows-compat, package-check) catches mechanical regressions inside this repo. This
checklist covers what CI structurally can't:

- Behavioral drift against the live X (Twitter) API. CI runs unit and integration tests against mocked HTTP, not the
  real endpoints, so API-contract regressions land silently until a user hits them.
- Distribution paths that only exercise on real artifacts (cross-compile binaries, `cargo install` from a clean machine,
  `cargo-binstall` against a published GitHub Release, `brew install` once the Homebrew dispatch finishes).
- Token-store correctness on a fresh machine (the YAML at `~/.xurl/auth.yml` is not exercised by the in-repo tests in
  the same way it is on first run).
- TLS stack correctness on Windows (the rustls + rustls-platform-verifier path differs from the dynamic-linker stack on
  Linux/macOS and CI's `ci / Windows check` only covers compile-time correctness).

## Quick start: run the automated gates

Most of this checklist runs from one script. Build `xr` first, then:

```bash
cargo build --release --bin xr
scripts/release/preflight.sh all          # drift + canon-drift + surface + api-contract + smoke + multi-app + oauth2-interactive + changelog-sections + mechanics
```

After `scripts/release/tag-release.sh` pushes the tags, run
[`scripts/release/postflight.sh --tag <tag> all`](./RELEASES-POSTFLIGHT.md) for each to verify the downstream chain.

The script (`scripts/release/preflight.sh`) is **project-authored** on the github-repo-setup skill's skeleton: the
shared scaffolding (gate helpers, 1Password reads, `shred -u` tempdir cleanup, subcommand dispatch, and the drift,
surface, changelog-sections, and mechanics gates) is the skeleton's; the canon-drift, api-contract, smoke, multi-app,
and oauth2-interactive gates and the seed recipe are this repo's. `all` runs the drift gate first, since nothing else
matters while `main` holds changes `dev` never received, and canon-drift second. It exits non-zero if any gate fails;
the checks a script does not run (a real browser sign-in against X, OAuth2 headless against X, 429 rate-limit) are
skipped with a `⊝` and a pointer to the recipe below. Sub-commands let you re-run one gate group in isolation:

| Sub-command          | What it runs                                                                                                                                                                                                              | Live API?                     |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------- |
| `drift`              | Commits on `main` since the last release whose changes `dev` lacks, `.github/` parity, `Cargo.lock` packages `main` resolves newer (delegated to `scripts/release/drift.sh`)                                              | no                            |
| `canon-drift`        | Every vendored copy against agent-skills' template for it, through agent-skills' `check-canonical-drift.sh` run from a tarball of its `main`; fails on any drifted copy or any canon it could not read                    | no (reads via `gh`)           |
| `surface`            | LAST_TAG resolution, commit/file/breaking-marker counts                                                                                                                                                                   | no                            |
| `api-contract`       | `xr help` command surface diff vs LAST_TAG, `cargo semver-checks` on `xdk-rs` vs its last `xdk-rs-v*` tag, and any `required-update` override that tag has made stale                                                     | no (builds prev tag once)     |
| `smoke`              | OAuth1 whoami, Bearer (env + stored), typed wire vocabulary (one post + one user read), media upload, all three error envelopes                                                                                           | yes                           |
| `multi-app`          | OAuth1/Bearer/OAuth2 isolation, auto-detect, first-signed-in default, idempotence, auth-error envelope                                                                                                                    | yes                           |
| `oauth2-interactive` | The release binary's interactive `xr auth oauth2` under a pty, with a fake browser and a stub for X: decoded, encoded, and refused state, denied consent, an idle connection; compares the previous release's `xr`        | no (stub on loopback)         |
| `changelog-sections` | No PR this release carries leaves its changelog entry to its title for want of a `## Changelog (<crate>)` section (`generate-changelog.py --audit-sections`, for `xurl-rs` and for `xdk-rs` while its release is pending) | no (reads PR bodies via `gh`) |
| `mechanics`          | CLI crate version, lockfile presence, `xr --version` match, CHANGELOG match, toolchain quarantine, advisories, leak check, unguarded docs added to `main`, diff-B vs `origin/dev` (a site: the commit its stamp names)    | no                            |
| `all`                | every above                                                                                                                                                                                                               | yes                           |

Flags:

- `--smoke-home PATH`: run `smoke` and `multi-app` against the store at `PATH/.xurl/auth.yml`, the directory layout `xr`
  keeps at `~/.xurl/auth.yml`, instead of seeding one from 1Password. A PATH with no store at that path, a single-file
  store at `PATH/.xurl` included, exits 2 naming the path it read. It seeds nothing, and exit never shreds PATH.
  `--smoke-home "$HOME"` runs both gates against the production store.
- `--no-cleanup`: keep the home a gate seeded after exit (useful for follow-up `xr` probes). Without it, exit shreds that
  home. The stores and empty homes a gate makes for itself are shredded at exit either way, one that a failed gate,
  SIGINT, or SIGTERM left included. The `api-contract` gate's scratch directory and the worktree of the previous tag in
  it are removed at exit the same way, and leave no entry in `git worktree list`. A home that `--smoke-home` or an
  exported `SMOKE_HOME` names is never shredded, with the flag or without it.
- `--tag TAG`: override LAST_TAG auto-detection (default: the newest `v[0-9]*` tag, so an `xdk-rs-v*` tag never stands
  in for the CLI's)

`PREVIOUS_BIN_PATH` names the `xr` that `oauth2-interactive` compares the release binary with (default: Homebrew's).

**A delegated gate that never finished fails.** `drift` runs `drift.sh` through the skeleton's
`delegate_to_subscript`: a script that is not executable, one killed mid-run, one that exits without writing its
`<pass> <fail> <skip>` result, and one whose result holds no pass and no failure each fail the gate, and each failure
ends on a `fix:` line. `drift.sh` is required wherever `origin/dev` exists; a single-branch repo skips the drift gate.
No `surface-smoke.sh` is vendored, so `all` records a `surface-smoke` skip naming that, and `surface-smoke` by name
fails.

The script seeds an isolated `$SMOKE_HOME` from 1Password (`secrets-dev` vault) and **`shred -u`s** every tempdir that
held credentials on exit (overwrites bytes with three passes before unlinking; falls back to `dd if=/dev/urandom + rm`
if `shred` isn't on `PATH`; refuses to operate outside `/tmp` or `$HOME` as a path-typo guardrail). The detailed recipes
in the gate sections below still document what the script does and serve as the manual fallback when 1Password is
unavailable or you want to iterate on a single gate by hand.

Against a store `--smoke-home` names, the gates edit it in three windows: `smoke` strips the prod app's OAuth2 logins,
then points `default_app` at an app the store lacks, and `multi-app` strips the dev app's OAuth2 login and default user.
Each window copies the store to `auth.yml.bak` beside it, makes one `xr` call, and moves the copy back, so the store
keeps its logins and its `default_app`, or none. A run killed inside a window leaves that copy behind, holding secrets:
move it back over `auth.yml`. What `xr` writes in a call outside a window stays, such as a refreshed OAuth2 token.
Another `xr` command that writes the store during a window loses its write to the move, so run none while the gates
run. Exit shreds the stores and empty homes a gate made and none a caller named, so a store `--smoke-home` names, `$HOME`
itself in any spelling included, is still there after the run.

## Establish the surface

Everything below assumes you know what's changing. Run this first.

Driven by `scripts/release/preflight.sh surface`.

```bash
LAST_TAG=$(git tag --list 'v[0-9]*' --sort=-version:refname | head -n 1)
# The commit that synced the tag back into dev opens dev's window.
SINCE=$(git log origin/dev --format='%H %s' \
  | grep -E -m1 "^[0-9a-f]+ chore\(release\): (sync dev after|backport) ${LAST_TAG//./\\.}( |$)" | cut -d' ' -f1)
git log "$SINCE..origin/dev" --oneline                          # commits going out
# An empty pattern matches every path, so each check that reads GUARDED stops on its `:?` guard when it is empty.
GUARDED="$(scripts/release/guarded-paths.sh)"
: "${GUARDED:?scripts/release/guarded-paths.sh printed no pattern}" && git diff -z "$LAST_TAG" origin/dev --name-only \
  | LC_ALL=C tr '\n\0' '\001\n' | LC_ALL=C grep -Ev "$GUARDED"      # file-level scope: what ships
git diff "$LAST_TAG" origin/dev -- crates/xdk/src/ crates/xurl-cli/src/   # surface area: library, CLI
git log "$SINCE..origin/dev" --grep '^[a-z]\+\(([^)]*)\)\?!:' --oneline   # Conventional-Commits breaking markers, scoped or not
```

Every release squash-merges into `main`, so the tag shares no recent history with `dev`, and a log from the tag counts
`dev`'s whole past. The window opens at the commit that synced the tag back into `dev`, whose subject reads
`chore(release): sync dev after vX.Y.Z`. The file list compares trees, so it reads from the tag directly, minus the
guarded set `dev` carries but never ships. With no commit syncing the tag back, `preflight.sh surface` SKIPs, and the
surface is `origin/main..origin/dev`.

The previous release branch took `dev` before that sync commit merged, so a PR that merged between the cut and the sync
went out in neither release, and the log above does not show it. `generate-changelog.py` reads it: it also reads the PRs
between the sync commit before that one and this one, and leaves out every PR `CHANGELOG.md` already lists. When this
sync commit is the first, it reads the PRs after the newest one the previous section cites instead, and a previous
section that cites no PR, such as hand-written notes, carries nothing over. The generated section is the complete list,
and a breaking PR merged in that gap appears in its `### Breaking changes` rather than in the tally. No section cites a
PR the previous release left out of its notes on purpose either, so it comes back in this section; leave it out the same
way.

`cargo semver-checks` determines the required bump from the code itself, so the `!:` marker records a break rather than
detecting one: a break reaches `dev` whether or not its commit carried the marker. A `!:` commit is a cross-check hint
only: the PRs' changelog sections set the bump ([`RELEASES.md` § Versioning](./RELEASES.md#versioning)). A `!:` commit
whose PR filed no `### Breaking changes` bullet is a question for its author, not a major on its own. Every break the
semver gate reports gets a row in the release's `### Breaking changes` section.

## Checklist

### Branch drift (main ahead of dev)

Driven by `scripts/release/preflight.sh drift` (delegates to `scripts/release/drift.sh`).

Security PRs, hotfixes, and config edits land on `main` first. The release branch is cut from `main` and then takes
`dev`'s changes, so anything `main` holds that `dev` never received is reverted by the release or collides with it, and
Dependabot raises the same fix again.

<!-- canonical:begin drift-gate -->

- [ ] The previous release's own bookkeeping reached `dev` (gate 0).

  Gate 0 checks the version carriers and `CHANGELOG.md` as the release left them. It fails when a backport never ran;
  run `scripts/sync-dev-after-release.sh v<previous>`, merge its PR, and rerun.

- [ ] Every commit on `main` since the last release has its changes on `dev` (gate 1).

  Gate 1 lists each commit that does not, as `differs` or `missing`. Backport them by PR into `dev` first, merge, and
  rerun.

- [ ] Nothing under `.github/` on `main` is missing from `dev` (gate 2).

  `.github/` reaches `main` through the release, so config that has reached `dev` and not `main` is what this release
  delivers, and the gate counts it. The gate fails on the other direction, where `main` holds workflow or ruleset
  config `dev` never received, and names each path as `missing` or `differs`.

- [ ] No lockfile package resolves newer on `main` than on `dev` (gate 3).

  Gate 3 reads `package-lock.json`, `bun.lock`, and `Cargo.lock`. The one benign case is a version still inside the
  local package manager's release-age window when the advisory is already patched at `dev`'s version.

- [ ] `dev`-newer packages are the routine updates this release ships; the gate counts them and does not list them.

<!-- canonical:end drift-gate -->

### Vendored copies against canon

Driven by `scripts/release/preflight.sh canon-drift`.

`drift` compares `main` with `dev`, so a vendored copy that both branches hold at the same old version passes it. This
gate compares each copy with the template agent-skills keeps for it. It reads the current commit of agent-skills `main`
under `gh`'s own login (the repository is private), extracts that commit's tarball into a temporary directory that the
script removes on exit, and runs that tree's `github-repo-setup/scripts/check-canonical-drift.sh --json` on this
repository. The check runs with only `PATH`, `HOME`, and `TMPDIR`, so no token variable reaches it, but it runs as the
caller with the caller's home: it can read what that home holds, `gh`'s stored login included, so the gate trusts
agent-skills `main` as it trusts a checkout of it. The gate prints the canon commit it compared with.

- [ ] Every present copy is in sync, a skeleton, absent, or declared `canonical: repo-owned`.

  A copy that differs from its source fails the gate, which names the file, the stamp the copy carries, and the stamp
  canon carries. Refresh it from its source, or mark the lines the repository keeps: `canonical:repo-begin` and
  `canonical:repo-end` around lines that differ in a `normalized` or `section` entry. A `verbatim` entry compares bytes
  and reads no region, so a file in one that keeps a difference declares `canonical: repo-owned` in its first 10 lines,
  with the reason on the same line. `repo-owned` stops the check from comparing that file at all.

  `.markdownlint-cli2.yaml` and `scripts/generate-completions.sh` declare it: the workspace's markdownlint config
  replaces two canonical ignores, which a copy-side region cannot remove, and the completions script names the
  `xurl-rs` package's bin target and watches `crates/`.

- [ ] The check read every source it needs.

  Four of canon's sources are files in the maintainer's home (the markdownlint config, the editorconfig, the
  gitattributes block, and the PR template), which the check reads from the machine it runs on, not from the tarball.
  A source it cannot find reports `source-missing`, which fails this gate although the check's own exit code does not.
  A canon the gate could not fetch (not logged in to `gh`, no read access, no network), a tarball without the check, and
  a check that cannot run each fail the gate with a `fix:` line.

### Dependabot preflight

Run before the versions are bumped and before the release branch is cut. A release commit that re-resolves `Cargo.lock`
triggers Dependabot's out-of-cycle re-evaluation, so an update still pending at the cut arrives as a PR the moment the
release lands, after the tag it needed to make. Surface what is pending now, so each update merges on `dev` or is
declined first.

- [ ] Trigger the workflow: Actions → "Dependabot Preflight" → "Run workflow" (head = `dev`). The caller is
  `.github/workflows/dependabot-preflight.yml`, a thin caller of the `brettdavies/.github` reusable.
- [ ] Review the `cargo` job's `cargo outdated --workspace --depth 1` report in the run summary; the job runs red while
  any direct dependency has a newer compatible version. For each one, decide: merge an update PR on `dev` now, accept
  the stale version this release, or rule the update out with a `Cargo.toml` constraint.
- [ ] Review the `github-actions` job's pin-drift table. For every drifted action, bump the pinned SHA on `dev` and
  update the trailing `# <version>` comment.
- [ ] (Optional) Have Dependabot open PRs for whatever the preflight surfaced: Insights → Dependency graph → Dependabot
  → "Check for updates". Merge anything that passes CI on `dev`.

### API-contract surface

Driven by `scripts/release/preflight.sh api-contract`.

xurl-rs is a thin client over the live X API. The contract that ships is the union of the shortcut commands (the
`Client` methods in `crates/xdk/src/api/shortcuts.rs`), the raw `xr <URL>` / `xr -X <method> <URL>` path, and the
library re-exports in `crates/xdk/src/lib.rs`.

- [ ] `xr help` lists the same shortcut commands as the previous release plus any net additions / removals. Diff
  `$LAST_TAG`'s `xr help` against `dev`'s and confirm every removed or renamed command has a `### Breaking changes`
  bullet starting "Remove" in the release changelog: a removal or rename is a major (RELEASES.md § Versioning), or a
  minor under the small-break exception with its guide under `docs/migrating/`.
- [ ] `xr schema` (typed response introspection) still emits a parseable JSON shape; downstream agents feature-detect
  from this. Diff the shape against `$LAST_TAG`'s output and surface any field rename / removal as a breaking row.
- [ ] Public library surface (`xdk::*`, the `xdk-rs` package): `cargo semver-checks check-release --package xdk-rs
  --baseline-rev <last xdk-rs-v* tag> --release-type minor` passes. The library baselines on its own tag line, as CI's
  public-API semver job does, because the CLI's `v*` tags would name the wrong crate. It reads rustdoc JSON and applies
  Rust's own semver rules, so it sees `pub` fields, consts, type aliases, and traits across every public module. Confirm
  each reported break has a row in the `xdk-rs` changelog. A break shipping in a minor by decision gets a
  `required-update = "minor"` entry in `crates/xdk/Cargo.toml` under `[package.metadata.cargo-semver-checks.lints]`,
  which reclassifies it rather than silencing it: the gate still names the break. Those entries are scoped to one
  release: the backport after it deletes each entry the new tag moves the baseline past, and this gate fails while one
  stands, because a patch-level probe against the last `xdk-rs-v*` tag no longer names that entry's lint. Before the
  first `xdk-rs-v*` tag the gate skips: there is no baseline.

### Real-world smoke (live X API)

Driven by `scripts/release/preflight.sh smoke`.

The in-repo tests mock the HTTP layer. The four auth paths and the three output formats only exercise end-to-end on the
live API. Pick fresh targets each release.

**Isolated-store recipe (run all smokes without touching real `~/.xurl`):**

```bash
SMOKE_HOME=$(mktemp -d -t xr-smoke-XXXXXX)
alias xrs="XURL_TOKEN_STORE=$SMOKE_HOME/.xurl/auth.yml ./target/release/xr"

# Seed from 1Password (vault: secrets-dev). Items used:
#   "X App - Bird (dev)"            -> oauth2_client_id, oauth2_client_secret, consumer_key, secret_key, credential (Bearer)
#   "X App - Bird (prod)"           -> same shape
#   "X User Tokens - brettdavies"   -> "OAuth1 (bird_dev app).X_API_USER_ACCESS_TOKEN" + _SECRET (single-app OAuth1 user)
#                                   -> "OAuth2 (bird_dev app).X_API_OAUTH2_USER_ACCESS_TOKEN" + REFRESH_TOKEN
#                                   -> "OAuth2 (bird_prod app).X_API_OAUTH2_USER_ACCESS_TOKEN" + REFRESH_TOKEN

# Register two apps (replace stub values with 1P reads via ~/.claude/skills/1password/scripts/read_field.sh).
# Each secret goes through its `-file` flag from a process substitution, so no process's arguments carry it.
xrs auth apps add bird_dev  --client-id "$DEV_CID"  --client-secret-file <(printf '%s' "$DEV_CSEC")
xrs auth apps add bird_prod --client-id "$PROD_CID" --client-secret-file <(printf '%s' "$PROD_CSEC")

# Seed bearer + OAuth1 the same way.
xrs auth app    --bearer-token-file <(printf '%s' "$DEV_BEARER")  --app bird_dev
xrs auth app    --bearer-token-file <(printf '%s' "$PROD_BEARER") --app bird_prod
xrs auth oauth1 --consumer-key "$DEV_CK" --consumer-secret-file <(printf '%s' "$DEV_CS") \
                --access-token-file <(printf '%s' "$DEV_AT") --token-secret-file <(printf '%s' "$DEV_TS") \
                --app bird_dev

# OAuth2 has no CLI sideload flag (PKCE-only). Inject via yq strenv() to avoid argv exposure:
DEV_AT=$(read_field "OAuth2 (bird_dev app).X_API_OAUTH2_USER_ACCESS_TOKEN") \
DEV_RT=$(read_field "OAuth2 (bird_dev app).X_API_OAUTH2_REFRESH_TOKEN") \
EXP=$(date -d '+1 hour' +%s) \
yq -i '.apps.bird_dev.oauth2_tokens.brettdavies = {
  "type":"oauth2",
  "oauth2":{"access_token":strenv(DEV_AT),"refresh_token":strenv(DEV_RT),"expiration_time":(strenv(EXP)|to_number)}
} | .apps.bird_dev.default_user = "brettdavies"' "$SMOKE_HOME/.xurl/auth.yml"
```

**Never `cat` the seeded `$SMOKE_HOME/.xurl/auth.yml`**: it round-trips plaintext OAuth1/Bearer secrets through the
transcript. Use `xr auth status` (redacts) or `yq '... | path'` for shape probes only.

- [ ] **OAuth1 path** (automatable): `xrs whoami --auth oauth1 --app bird_dev --output json | jaq -c
  '{u:.data.username}'` → expect `{"u":"BrettDavies"}` (or whichever account is seeded). Confirms HMAC-SHA1 signing
  didn't regress.
- [ ] **OAuth2 PKCE path against X** (optional; needs a human for the browser approval): `preflight.sh
  oauth2-interactive` drives the sign-in offline on every release, and this recipe is the check that X itself still
  accepts it. The human's only job is opening a URL and pasting the redirect URL back; the agent handles every CLI step.

  ```bash
  FRESH=$(mktemp -d -t xr-pkce-XXXXXX)
  read_field 'X App - Bird (dev)' oauth2_client_secret |
    XURL_TOKEN_STORE=$FRESH/.xurl/auth.yml ./target/release/xr auth apps add bird_dev \
      --client-id "$(read_field 'X App - Bird (dev)' oauth2_client_id)" \
      --client-secret-file -

  # Step 1: agent runs, prints the authorize URL to stdout (URL is public — client_id,
  # state, code_challenge, no secrets).
  XURL_TOKEN_STORE=$FRESH/.xurl/auth.yml ./target/release/xr auth oauth2 --no-browser --step 1 --app bird_dev

  # Human action: open the printed URL in a browser logged in as the target account,
  # click Authorize, copy the full redirect URL from the address bar (browser will show
  # a connection-refused error — that is expected).

  # Step 2: pipe the redirect URL into the agent via stdin. The `?code=…` is one-shot
  # and consumed immediately by the exchange, so stdin redirection keeps it off argv.
  echo '<paste-redirect-url-here>' | XURL_TOKEN_STORE=$FRESH/.xurl/auth.yml ./target/release/xr auth oauth2 \
      --no-browser --step 2 --auth-url - --app bird_dev

  # Verify: tokens issued + auto-default fired.
  XURL_TOKEN_STORE=$FRESH/.xurl/auth.yml ./target/release/xr whoami --auth oauth2 --app bird_dev --output json \
    | jaq -c '{u:.data.username, exit:(.exit_code//0)}'   # expect {"u":"<handle>","exit":0}
  yq '.default_app' "$FRESH/.xurl/auth.yml"                   # expect "bird_dev"

  # Refresh-token rotation gate: force-expire the access token, retry, confirm a fresh
  # access_token + refresh_token + expiration_time get written.
  HANDLE=$(yq '.apps.bird_dev.oauth2_tokens | keys | .[0]' "$FRESH/.xurl/auth.yml")
  yq -i ".apps.bird_dev.oauth2_tokens[\"$HANDLE\"].oauth2.expiration_time = 1" "$FRESH/.xurl/auth.yml"
  XURL_TOKEN_STORE=$FRESH/.xurl/auth.yml ./target/release/xr whoami --auth oauth2 --app bird_dev --output json \
    | jaq -c '{u:.data.username, exit:(.exit_code//0)}'   # expect same {"u":...,"exit":0}
  EXP_NOW=$(date +%s); NEW_EXP=$(yq ".apps.bird_dev.oauth2_tokens[\"$HANDLE\"].oauth2.expiration_time" "$FRESH/.xurl/auth.yml")
  echo "refresh wrote new expiration: $((NEW_EXP - EXP_NOW))s in the future"
  ```

  **Critical gotcha, case-sensitive username key:** step 2 stores the token under the actual handle returned by
  `/2/users/me` (`BrettDavies` with mixed case, NOT the lowercased `brettdavies` you might assume). Probe the real key
  via `yq '.apps.bird_dev.oauth2_tokens | keys | .[0]'` before any yq edit. If you write to the wrong-cased path, yq
  silently CREATES a stub entry while the real tokens stay under the correct key, and xr's auto-refresh then finds the
  stub (or the wrong entry first via `default_user`) and dies with `RefreshTokenError: no access_token in response` or
  falls back to a fresh PKCE attempt with `client_id=` (empty in the URL; the fallback misses the `--app NAME`
  threading). This looks like a bug but is just the case-sensitivity tripwire.

- [ ] **OAuth2 headless** (`--no-browser`) path against X (optional): identical to PKCE above on this machine;
  `--no-browser` auto-engages when stdout isn't a TTY. The two-step ceremony is the same; passing `--no-browser`
  explicitly is the only difference. The recipe above already uses `--no-browser`, so it satisfies both checks in one
  run.
- [ ] **Bearer token (env var, one-shot)** (automatable): with an empty store, run
  `XURL_TOKEN_STORE=$(mktemp -d)/.xurl/auth.yml XURL_BEARER_TOKEN=$(read_field 'X App - Bird (dev)' credential) xr search
  "rust" --max-results 1 --auth app`. Confirms `Auth::get_bearer_token_header` honors the env var without a persisted store
  entry.
- [ ] **Bearer token (stored, two-step)** (automatable): after the seed recipe above,
  `xrs search "rust" --max-results 1 --auth app --app bird_dev --output json | jaq -c '{has_data:(.data|length>0)}'` →
  expect `{"has_data":true}`.
- [ ] **Typed wire vocabulary** (automatable):
  `XURL_TOKEN_STORE=<store> XURL_LIVE_SMOKE=1 cargo test -p xdk-rs --test all live_smoke:: -- --ignored`. Reads one
  media post and one user through the library's typed structs under a `tracing` subscriber on
  `xdk::api::VOCABULARY_TARGET`, and fails listing every `legacy → normalized` pair the library reported, so any key X
  sends in its legacy post vocabulary fails the gate; the keys come from the spec-derived table, not a hand-written
  list. It also fails when a typed metric reads back zero or the post carries no media keys. This is the one gate that
  catches the vendored spec naming a field the wire does not send; the mocked suite validates against that same spec and
  cannot. Blind spot: a lone legacy key of an excluded pair (`tweet_count`, `tweet_id`) is never renamed, so it never
  reports. X sending `tweet_count` alone on user metrics stays silent here while the `post_count` alias fills the field;
  X sending `tweet_count` beside `post_count` does report. When it fails only on reported pairs, typed output already
  reads each one under its current name: add the endpoint and pair to the instance table in
  `docs/solutions/integration-issues/accept-both-spellings-of-a-mid-migration-api-vocabulary.md`, then check the item by
  hand. A typed metric that reads back zero or a post with no media keys still holds the release. Costs one post read
  and one user read. `XURL_APP=<app>` picks the store app, `XURL_LIVE_SMOKE_AUTH=app|oauth1|oauth2` pins the scheme, and
  `XURL_LIVE_SMOKE_POST_ID=<id>` swaps in any other post with media if the default was deleted. The script runs it
  with the `app` scheme on the `bird_dev` app, on the store the gate seeded or was given. The test opens the file
  `XURL_TOKEN_STORE` names and refuses to run when it is unset, rather than fall back to `~/.xurl/auth.yml`.
- [ ] **Media upload** (automatable): `xrs media upload crates/xurl-cli/tests/fixtures/media/smoke-test.jpg --media-type
  image/jpeg --category tweet_image --wait --auth oauth1 --app bird_dev --output json | jaq -c '{media_id:.data.id}'`.
  **Gotcha:** defaults are `video/mp4` + `amplify_video`; for the JPG fixture you MUST pass `--media-type image/jpeg
  --category tweet_image` or X rejects the upload (`xr` reports an HTTP 400 as `invalid-request`). Small images return
  no `processing_info` (set immediately) — `state` is `n/a`, presence of `media_id` is the success signal.
- [ ] **Output formats** (partially automatable): `--output text`, `--output json`, `--output jsonl` for one
  non-streaming endpoint (e.g. `xr search`). **Known behavior:** `json` prints the document indented, `jsonl` prints the
  same document on one line, and `text` prints the indented document when stdout is not a terminal. One line per record
  is what a streaming endpoint adds (`/2/tweets/search/stream`, `/2/tweets/sample/stream`, `/2/tweets/firehose/*`), and
  those require elevated X API access and aren't exercisable on a dev account.
- [ ] **Error paths** (automatable): three envelope shapes plus an upstream propagation. All produce structured JSON
  under `--output json`:
- **`auth-method-mismatch` (exit 2)**: `xrs whoami --auth app --app bird_dev`; Bearer rejected at `/2/users/me`.
  Envelope includes `endpoint`, `rendered_url`, `requested`, `supported`, `available_in_app`, `app`.
- **Empty-intersection mismatch (exit 2)**: temporarily
  `yq -i 'del(.apps.bird_prod.oauth2_tokens)' "$SMOKE_HOME/.xurl/auth.yml"` then `xrs whoami --app bird_prod`; only
  Bearer in store, `/2/users/me` doesn't accept it.
- **Wrong-app envelope (exit 2)**: `yq -i '.default_app = "default"' "$SMOKE_HOME/.xurl/auth.yml"` then
  `xrs search "x" --max-results 1` (auto-detect, no `--app`); empty default app, others have creds; envelope includes
  `other_apps_with_creds`. Restore `default_app = "bird_dev"` after.
- **Upstream 401 propagation (exit 77)**: with stale OAuth2 token, `xrs whoami --auth oauth2 --app bird_dev` returns
  `{"reason":"auth-required","message":"... RefreshTokenError ..."}`, which is xr's mapping, not raw upstream JSON.

  **429 (rate limited)** is hard to trigger reliably without burning quota; skip unless a specific regression suspicion
  motivates it.

**Design observation (not a regression):** when an app has multiple stored methods and the preferred one fails its
refresh (e.g. expired OAuth2), auto-detect does NOT fall back to the next-preferred. Method selection is at
request-construction time; refresh failure is treated as an auth-error for the chosen method. `xrs whoami --app
bird_dev` with stale OAuth2 + valid OAuth1 returns `auth-required` rather than retrying with OAuth1. The intersection IS
rechecked when OAuth2 is absent from the store; the gap is specifically refresh-time failures.

### Multi-app credential routing

Driven by `scripts/release/preflight.sh multi-app`.

Auth methods exist on `Auth` as `--app NAME`-aware reads and writes: every read and write is scoped to the active app,
and the store's no-arg accessors, which fall back to the default app, are not on the `--app NAME` paths. These gates
verify the routing stays correct across OAuth1, OAuth2, and bearer, and that the auto-default UX still fires on the
first signed-in app. Each gate needs at least two registered apps to exercise the cross-app path; the `bird_dev` +
`bird_prod` entries in 1Password are the canonical substitutes for `alpha` / `beta`.

All gates below use the isolated `$SMOKE_HOME` seed recipe from § Real-world smoke. **Never `cat`
`$SMOKE_HOME/.xurl/auth.yml`**; use `xr auth status` for human inspection or
`yq 'keys | .[]' "$SMOKE_HOME/.xurl/auth.yml"` / `yq '.. | path' ...` for structural probes.

- [ ] **OAuth2 `--app NAME` save and read isolation** (sideload-verifiable): the seed recipe injects per-app
  `oauth2_tokens.brettdavies` for both `bird_dev` and `bird_prod`. Verify isolation by inspecting the structure without
  printing values: `yq '.apps | to_entries | map({app: .key, has_oauth2: (.value.oauth2_tokens != null), users:
  (.value.oauth2_tokens // {} | keys)})' "$SMOKE_HOME/.xurl/auth.yml"`. Each app holds its own
  `oauth2_tokens.brettdavies` entry and neither overwrites the other. `preflight.sh oauth2-interactive` drives a sign-in
  that saves a login through the real listener against a stub; a live token from X takes the optional authorize step in
  § Real-world smoke.
- [ ] **OAuth1 `--app NAME` save and read isolation** (automatable): after the seed recipe puts OAuth1 only on
  `bird_dev`, run `xrs whoami --app bird_dev --auth oauth1 --output json | jaq -c '{u:.data.username}'` → expect
  `{"u":"BrettDavies"}`. Then `xrs whoami --app bird_prod --auth oauth1 --output json | jaq -c '{r:.reason,
  m:.message}'` → expect `{"r":"auth-required", "m":"Auth Error: TokenNotFound: OAuth1 token not found"}`. Confirms the
  resolver scopes to the active app rather than silently falling back.
- [ ] **Bearer `--app NAME` save and read isolation** (automatable): both apps have distinct bearers in 1Password. Run
  `xrs search "rust" --max-results 1 --auth app --app bird_dev --output json | jaq -c '{ok:(.data|length>0)}'` and the
  same with `--app bird_prod`. Both should return `{"ok":true}` against their respective dev portal apps. The proof of
  isolation is that the per-app `bearer_token` slot is distinct in the YAML (probe via `yq '.apps | to_entries |
  map({app:.key, has_bearer:(.value.bearer_token != null)})'`).
- [ ] **Auto-detect with `--app NAME`** (automatable): the seed recipe leaves `bird_dev` with OAuth1 + Bearer + stale
  OAuth2, `bird_prod` with Bearer + stale OAuth2. Test the OAuth2-preferred selection by stripping `bird_dev`'s OAuth2:
  `yq -i 'del(.apps.bird_dev.oauth2_tokens) | del(.apps.bird_dev.default_user)' "$SMOKE_HOME/.xurl/auth.yml"`, then
  `xrs whoami --app bird_dev --output json | jaq -c '{u:.data.username,e:(.exit_code//0)}'` → expect
  `{"u":"BrettDavies","e":0}` (auto-detect picked OAuth1 since OAuth2 is now absent). Restore from the backup before
  moving on.
- [ ] **First-registered app becomes the default** (automatable): use a *fresh* tempdir (not `$SMOKE_HOME`).
  `FRESH=$(mktemp -d); XURL_TOKEN_STORE=$FRESH/.xurl/auth.yml xr auth apps add bird_dev --client-id …
  --client-secret-file …`. Confirm `yq '.default_app' "$FRESH/.xurl/auth.yml"` is already `"bird_dev"`: `add_app`
  promotes when the store holds no apps or the standing default carries neither a client id nor a token, and
  registration never materializes a `default` app. Add `bird_prod` and confirm the default is unmoved, then run
  `XURL_TOKEN_STORE=$FRESH/.xurl/auth.yml xr auth oauth1 --app bird_dev …` and confirm the sign-in leaves it at
  `"bird_dev"`. The sign-in handlers promote through `promote_to_default_if_first_credentialed`, which fires only over a
  default with no credentials; `store_tests.rs` covers that path directly for all three.
- [ ] **Promotion idempotence** (automatable): continue from the previous test in the *same* `$FRESH`.
  `XURL_TOKEN_STORE=$FRESH/.xurl/auth.yml xr auth oauth1 --app bird_prod …` (sign in on the OTHER app). Confirm
  `yq '.default_app'` is still `"bird_dev"`, not `"bird_prod"`. The auto-default fires once; a credentialed default is
  not overwritten.
- [ ] Auth-error envelope vs upstream 401: with no token stored for the requested auth path (e.g.,
  `xr search "x" --auth oauth1` against an app that has no OAuth1 entry), the error envelope is `auth-required` with
  `message:` mentioning `TokenNotFound` rather than a wrapped X 401 body. Confirms `ApiClient::send_request` propagates
  auth errors instead of silently sending an unauthenticated request that surfaces as an upstream rejection.

### OAuth2 interactive sign-in (offline)

Driven by `scripts/release/preflight.sh oauth2-interactive`, which runs `scripts/release/oauth2-interactive.py` against
the release binary. It needs no secret, and no request leaves the machine.

`smoke` and `multi-app` seed their stores, and the headless recipe pastes the redirect back on stdin, so this is the one
gate where the shipped binary serves an OAuth2 callback. `xr auth oauth2` takes its interactive branch only when stdout
is a terminal, so the harness runs it under a pty (`script` from util-linux), with a fake `xdg-open` first on `PATH` and
a loopback stub for X that `AUTH_URL`, `TOKEN_URL`, `INFO_URL`, and `API_BASE_URL` all name. The fake browser requests
the authorize URL and follows the stub's redirect to the listener the way a slow browser can: it connects, waits, and
sends the request in two pieces cut inside `state`. Every process gets a scratch store and an environment built from
nothing.

- [ ] **Decoded state** (`decoded`): exit 0, the stub saw `POST /2/oauth2/token` then `GET /2/users/me`, and `xr auth
  status --output json` lists the login.
- [ ] **Percent-encoded state** (`encoded`): every byte of `state` percent-encoded, with the same result.
- [ ] **Refused state** (`refused`): exit 77, and under `--output json` the reason is `auth-required` with
  `next_step.action` `sign-in`. The stub sees no token exchange.
- [ ] **Denied consent** (`denied`, `error=access_denied`): exit 77, and the message names `access_denied`. The stub
  sees no token exchange.
- [ ] **Idle connection** (`idle`): a connection that never sends a byte, opened before the redirect, leaves the sign-in
  finishing in under 5 s.

Each mode also holds what the listener answers the browser: 200 for a sign-in that succeeds, 400 for a refusal.

The gate then runs the previous release's `xr`, Homebrew's unless `PREVIOUS_BIN_PATH` names another, and reports whether
the harness tells the two apart. That line informs and never fails the release. `xr` 4.5.1 fails `encoded`, `refused`,
`denied`, and `idle`, and 4.5.2 is the first release to pass all five, so any two releases from 4.5.2 on agree. To watch
the harness discriminate, name an older binary:

```bash
OLD=$(mktemp -d -t xr-old-XXXXXX)
gh release download v4.5.1 -p 'xurl-rs-x86_64-unknown-linux-gnu.tar.gz' -O - | tar -xz -C "$OLD" --strip-components=1
PREVIOUS_BIN_PATH=$OLD/xr scripts/release/preflight.sh oauth2-interactive
```

Off Linux, or without `script` or `python3`, the gate skips with a one-line reason. It builds nothing. On a failure, run
one mode by hand with `python3 -B -I scripts/release/oauth2-interactive.py target/release/xr --mode encoded`.
`crates/xurl-cli/tests/all/oauth2_interactive_gate_tests.rs` runs this gate against the debug build, so CI exercises it
on every PR that can reach cargo.

### Distribution and install paths

The release builds cross-compiled binaries and the homebrew tap dispatches downstream. None of this runs in `cargo
test`.

- [ ] Last green run of `release.yml` (on this branch or a sibling) cross-compiled all seven targets listed in
  `RELEASES.md` § Tagging and publishing. If the workflow has changed since, dry-run with `cargo build --release
  --target <target>` for each.
- [ ] In a clean container or fresh machine: download a prior release archive (`xurl-rs-<target>.tar.gz` or `.zip` for
  Windows), run `xr --version` and one read-only shortcut. Confirms the archive layout (binary + completions + licenses)
  still works without the project's toolchain.
- [ ] `cargo install xurl-rs --version <new>` from a clean environment resolves and runs once the crates.io publish
  completes (post-tag check, see below).
- [ ] Token-store roundtrip on a fresh machine: `xr auth` produces a `~/.xurl/auth.yml` YAML, subsequent `xr`
      invocations
  authenticate from it without re-prompting, and `xr auth status` correctly identifies multi-app entries.

### Release mechanics sanity

Driven by `scripts/release/preflight.sh mechanics`.

These items duplicate steps in `RELEASES.md` deliberately: easy to skip, expensive to recover from. Confirm explicitly.

- [ ] `crates/xurl-cli/Cargo.toml` `version` bumped to the new tag value (`check-version` in `release.yml` enforces
  this; catch early).
- [ ] `Cargo.lock` regenerated per `RELEASES.md` § Project specifics (`cargo update -p xurl-rs`, plus `-p xdk-rs` when
  the library moves), committed.
- [ ] Rebuild locally, confirm `xr --version` prints the new tag value.
- [ ] No PR this release carries leaves its changelog entry to its title. Swept, not sampled, by
  `scripts/release/preflight.sh changelog-sections`, which runs `generate-changelog.py --audit-sections` for `xurl-rs`
  and, while a library release is pending, for `xdk-rs`. It reads the PRs from `dev`'s history since the previous
  release on the tag line, stacked PRs included, and names every one that never offered the crate's `## Changelog
  (<crate>)` section under a title the fallback would print. A section left empty on purpose passes: the generator reads
  it as nothing for that crate. The audit runs through `scripts/release/changelog.py`, which also names any PR a run of
  spec-refresh releases hid from the section the cut wrote (`--missed`; `RELEASES.md` § Spec-refresh releases), and on a
  release that carries some PRs alone reads only the ones `CHANGELOG_PRS` names.
- [ ] `rust-toolchain.toml` last bumped ≥7 days ago (supply-chain quarantine). If a bump landed inside the window, hold
  or revert it before tagging.
- [ ] No unmerged dependency advisories from `cargo deny check advisories`. The full local pre-push check
  (`scripts/hooks/pre-push`) mirrors CI; run it explicitly before pushing the release branch.
- [ ] The `Release matrix check` run of the newest pull request merged to `dev` that ran the check is green.
  `gh run list --workflow release-matrix-check.yml --event pull_request --limit 10 --json headBranch,conclusion,createdAt`
  lists each run with its branch; read the newest whose branch `gh pr list --base dev --state merged --limit 20` shows
  merged. A run on a branch that has not merged says nothing about the tree `dev` will tag. The tag's build is the
  release's one build of the cross-compiled targets, and nothing builds them for the release branch. No ruleset requires
  the check, because it is path-filtered and a required context that never reports leaves a PR pending, so a dependency
  or toolchain PR can merge with it red. `gh workflow run release-matrix-check.yml --ref release/v<version>` rehearses
  the matrix on the release branch when the release wants one.
- [ ] `scripts/release/cut-release-branch.sh` exited 0, so its check A held: the staged tree equals `origin/dev`'s apart
  from the version carriers and the guarded paths. A cherry-pick release runs the triple diff in `RELEASES.md` §
  Exception: cherry-pick instead, with `HEAD..origin/dev` filtered by the guarded set (not all of `docs/`, since
  `docs/migrating/` ships to `main` and a wholesale exclusion would hide a missed pick there).
- [ ] **Leak check before pushing the release branch.** No guarded path may be added or modified in the diff vs
  `origin/main`. The cut's check B screens the staged tree, and `preflight.sh mechanics` screens the committed branch;
  both resolve the set from `.github/workflows/guard-main-docs.yml` via `scripts/release/guarded-paths.sh`, and both
  filter with `--diff-filter=ACMR`, because a release that removes a guarded doc `main` still carries lists the removal
  too, and that is cleanup, not a leak. If cherry-picks pulled in guarded paths via rename detection, resolve per
  `RELEASES.md` § Cherry-pick conflicts on guarded paths.
- [ ] **Every doc this release adds to `main` is meant to ship.** The leak check screens against the registered set, so
  it cannot flag a category nobody registered yet. The cut's check D and `preflight.sh mechanics` list the additions
  under `docs/` and every added markdown file anywhere; read them. An entry that should not ship gets registered in the
  workflow's `extra_paths` and removed from the branch.
- [ ] `crates/xurl-cli/CHANGELOG.md`, and `crates/xdk/CHANGELOG.md` while a library release is pending, open on a
  versioned section that matches the crate's manifest version, with no `[Unreleased]` placeholder.
- [ ] **Each crate's version is the one its changelog sections call for.** `scripts/release/cut-release-branch.sh`
  prints the version `scripts/generate-changelog.py --bump` computes beside the one it was given, and
  `scripts/generate-changelog.py --bump --crate xdk-rs` does the same for the library
  ([`RELEASES.md` § Versioning](./RELEASES.md#versioning)); a difference is the maintainer's call, made before the
  release commit.
- [ ] **An `xr` release that keeps its major ships a migration guide for its breaking changes.**
  `scripts/release/preflight.sh mechanics` fails a release whose changelog carries `### Breaking changes` when it keeps
  the previous tag's major and has no `docs/migrating/v<version>.md`, or one that is empty or that git does not track.
  `xdk-rs`, still 0.x, needs no guide.

### Workspace library member (when the release moves `xdk-rs`)

`xdk-rs` ships on its own `xdk-rs-v<version>` tag through `release-lib.yml`. Its pipeline is tag-triggered, so nothing
exercises it until the tag exists, which is the wrong moment to find a packaging error.

- [ ] **Library version bumped and `crates/xdk/CHANGELOG.md` cut**, per `RELEASES.md` § Project specifics, together with
  the CLI's declared bound in the root `Cargo.toml`. The changelog beside the manifest is where `rust-ci.yml`'s
  per-crate `Changelog` check looks, and where `release-lib.yml` cuts release notes from.
- [ ] **Rehearse the publish from the release branch**: `cargo publish -p xdk-rs --dry-run` on the committed branch
  packages the crate, builds it from the package, and stops before the upload, which is the step `release-lib.yml`
  publishes with; `cargo package -p xdk-rs --list` shows the file set. The workflow's audit is the `cargo deny` pair the
  release PR's `ci / Security audit` jobs run. When `release-lib.yml`, or the reusable `rust-lib-release.yml` it calls,
  changed since the last `xdk-rs-v*` tag, the workflow needs a run of its own,
  `gh workflow run release-lib.yml --ref release/v<version>`, watched to `success`. A manual dispatch always runs dry
  (the caller derives `dry_run` from `github.event_name`), so it cannot publish and creates no release. These list the
  changes, and print nothing when there are none:

  ```bash
  last=$(git tag -l 'xdk-rs-v*' --sort=-v:refname | head -1)
  since=$(git log -1 --format=%cI "$last")
  git log --oneline "$last..HEAD" -- .github/workflows/release-lib.yml
  gh api "repos/brettdavies/.github/commits?path=.github/workflows/rust-lib-release.yml&since=$since" \
    --jq '.[].commit.message | split("\n")[0]'
  ```

- [ ] **Both tags go out in one push.** `cargo publish -p xurl-rs` resolves `xdk-rs` from crates.io, so the CLI cannot
  publish until the library is on the index at a version its bound accepts. `scripts/release/tag-release.sh` pushes
  `xdk-rs-v<version>` beside `v<version>`, and the CLI's `publish-crate` waits up to ten minutes for the library before
  it publishes, so no tag waits on another's run. Pushing the CLI's tag alone, with the library's version untagged,
  stops that wait as `library-wait-timeout` after the builds, with nothing published.

### Post-tag verification

Moved to [`RELEASES-POSTFLIGHT.md`](./RELEASES-POSTFLIGHT.md) because tagging happens **after** the release-branch cut
and PR-to-main merge, so verification of the tag-triggered pipeline (release.yml → homebrew-tap → finalize-release →
crates.io publish → fresh-machine install smokes) is post-flight, not pre-flight. Run `scripts/release/postflight.sh
--tag <tag> all` for each tag `scripts/release/tag-release.sh` pushed, as its `Next:` block prints.

## Related docs

- [`RELEASES-POSTFLIGHT.md`](./RELEASES-POSTFLIGHT.md): runs AFTER the tag push to verify the downstream pipeline.
- [`RELEASES.md`](./RELEASES.md): operational runbook this checklist gates.
- [`RELEASES-RATIONALE.md`](./RELEASES-RATIONALE.md): release-flow rationale.
- [`AGENTS.md`](./AGENTS.md): project structure, auth paths, output formats.
