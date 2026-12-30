# Concepts

Shared domain vocabulary for this project — entities, named processes, and status concepts with project-specific
meaning. Seeded with core domain vocabulary, then accretes as ce-compound and ce-compound-refresh process learnings;
direct edits are fine. Glossary only, not a spec or catch-all.

## Spec automation

### Vendored spec

The checked-in snapshot of X's OpenAPI document that every spec consumer in the repo reads — build-time code generation,
validation gates, and drift comparison alike. It is stored in canonical form (stable key and set ordering) so that byte
equality means semantic equality; the refresh process is the only place the live upstream document is fetched.

### Spec drift

Divergence between the vendored spec and the live upstream document. Detected by comparing the canonical forms of both
sides; raw-byte comparison is meaningless because upstream serializes set-valued arrays in nondeterministic per-request
order. Drift is informational, never build-blocking: it triggers the refresh process rather than failing anything.

### Drift report

The comparison of the vendored spec against the live upstream document that a refresh PR's body carries, as do the
drift workflow's PR comment and the local pre-push warning. It gives each kind of change its own section: the path
and schema inventories, categorical values, auth methods, and every other field added, removed, or changed in place,
grouped by location. Prose edits are counted rather than listed, so each change appears in exactly one place. No
section's silence stands in for another's: the section for changes in place is built from those changes alone, so it
appears beside an auth change as readily as by itself.

### Refresh PR

The automation-owned pull request that carries a new vendored spec revision toward the integration branch. Its
head branch belongs to the workflow: the branch is regenerated rather than manually maintained, and at most one refresh
PR is open at a time — a human-owned refresh PR takes precedence and the automation stands down.

The body starts workflow-owned (the refresh's drift report and a pointer to the agent runbook, rewritten whenever the
vendored content changes) and becomes agent-owned once the reconciling agent rewrites it to the repository's PR
template; a no-change pass updates only the run reference so agent-authored sections survive. Each refresh PR ships
alone once it merges, as a refresh release.

The workflow recognizes its open refresh PR by a fixed phrase in the title, so a reconciling agent that retitles the PR
for what it adds keeps that phrase. A refresh PR without it is invisible to the next run, which regenerates the head
branch from the integration branch, and that closes the PR.

### Agent runbook

The reconciliation procedure for a refresh PR, kept as a repository skill on the integration branch rather than in the
PR's body, so it is reviewed like code and every refresh reads the same one. It assigns the role explicitly (executing
the reconciliation and releasing it is the deliverable, not a review), orders the steps, and splits decision authority:
spec-mandated changes are implemented, a judgment call that matches a recorded precedent is made and marked as the
agent's, and every other judgment call stops the work with a recommendation and precedent-based reasoning for the
maintainer to decide.

### Reconciling agent

The agent that follows the agent runbook against an open refresh PR to bring the codebase in line with the new vendored
spec: renames the spec mandates, retirements the spec forces, commands for the added endpoints that fit the tool with an
endpoint decision recorded or proposed for each one that does not, derived-artifact regeneration, and the final rewrite
of the PR body to the repository template; then it merges the refresh and releases it. It usually runs unattended,
started by the drift workflow, and holds the refresh PR while it works (agent hold). Invocation phrasing matters: a
review-shaped prompt routes agents into report-only behavior before the runbook is read.

### Agent hold

The claim one run of the reconciling agent keeps on a refresh PR, so the drift workflow neither rewrites the PR nor
starts another run while it works, and two runs never act on one refresh. It lives in a label and in marked comments
from the account the agent acts as; the earliest claim since the last hold ended wins, and a hold with no progress for
four hours is abandoned to the next run. A stop replaces it with a hold for the maintainer, which pauses all refresh work
until cleared.

### Auth-method matrix

The mapping from each endpoint a shortcut command calls to the authentication methods it accepts, derived from the
vendored spec's security declarations at build time. It exists to reject a request client-side when the chosen auth
method cannot succeed, and it fails the build loudly when a shortcut's endpoint disappears from the spec, which makes it
the earliest tripwire that a spec revision broke the command surface. An endpoint outside it, and every raw-mode
request, is permissive: the request goes out under the preferred stored credential, or the one named, and X judges it.

### Endpoint decision

The recorded verdict for spec operations that have no shortcut command: a command family planned for them, or no
command until a stated trigger fires. No command means either that `xr` already serves the need, so a command would add
nothing (raw mode or another command covers it, as with a second path to a resource a command reads, a batch of one, a
niche read, or a stream), or that the capability needs something `xr` does not hold or drive, such as XChat's encryption
keys, a live call's audio socket, or the encoder that takes a broadcast live; raw mode still reaches the endpoint. Each
decision carries a reason, who decided, and when, and every spec operation has a shortcut or a decision. The maintainer
makes them; the reconciling agent records one itself only when an operation matches an existing decision's deciding
factor exactly, and marks it as its own. Only the maintainer changes one.

### Spec↔types validation gate

The test-suite gate that compares each typed response's declared fields against the corresponding schema in the vendored
spec, failing when the spec renamed or removed a field the hand-written types still declare. Direction is struct→spec
only: new upstream fields never fail the gate, since forward compatibility is handled by the types' unknown-field
capture. Documented divergences from a buggy upstream spec are carried on an explicit allowlist with reasons. It cannot
see the spec itself diverging from what the API sends on the wire; that is the live smoke gate's job.

### Spec bounds gate

The test-suite gate that holds each limit a shortcut validator checks before sending (an item count, a text length, a
maximum value) to the bound the vendored spec states for the request field it guards, so a refresh that moves a bound
fails it in either direction. A bound the spec lowered is a change in behavior, because a call that passed before is now
refused. The gate is also a walk over the library's declared limits: each one records where the spec states it or
carries the reason it mirrors none, so a limit added later cannot sit outside the gate.

### Rate card

X's pay-per-use prices as the repository holds them, in `pricing/x-api-rates.json`: each read and write row under the
name X's pricing page gives it, with its unit and price, and the Owned Reads price with the endpoints it covers. `as_of`
is the date the rows last changed. A daily job lands a changed card on `main` through one narrow gate (one branch, one
file, one schema) and brings `dev` to the same card.

## Credential store and test isolation

### Token store

The per-machine credential file the CLI reads and writes: a set of registered apps, each holding its client credentials
and any OAuth1, per-user OAuth2, or bearer tokens, plus the name of the default app. One store backs a run. The binary
resolves it under the home directory unless the operator names another file through the supported variable; library
callers pass the path explicitly.

Loading an up-to-date store never rewrites it: credentials supplied through the environment are backfilled in memory and
reach disk only on the next explicit save. Only converting a legacy-format file writes during load. Every sibling file
the auth flow needs, such as the pending state of a headless sign-in, derives its path from the store's path.

A missing or blank file is a fresh store with no apps; no placeholder app stands in for them, and an app named `default`
appears only when a sign-in or token save needs one. A file that exists but cannot be read or parsed also loads with no
apps, and every write to it is refused, so a damaged store is reported rather than overwritten.

### Layout move

The one-time move of a single-file token store, a file at the path the store's directory takes (`~/.xurl`), into the
directory layout (`~/.xurl/auth.yml`). The binary makes it on the first command that opens such a store and reports it
in text output; a library constructor opens the store where it sits and moves nothing.

The move is two renames under the single-file store's own locks, the file set aside at `<dir>.migrating` and then
renamed into the new directory, so it waits for a write, a refresh, or a sign-in's code exchange through the old path.
The next call finishes a move a crash stopped between the renames, and carries a headless sign-in's pending state to its
new path, on a file system with hard links without replacing state saved there since. A write through the old path once
the store has moved is refused, naming where the store now is.

### Spawn seam

The single door through which the test suite runs the built binary. It strips every variable the binary reads from the
inherited environment, including other tools' config-directory variables, leaving the home directory and the XDG base
directories alone, and points the token store at a path the child cannot write, unless the test supplies its own
temporary store, so a spawn that never asked for a store fails loudly rather than reaching a shared or real file.

### Store isolation guard

The test-suite gate that fails when any test resolves the real token store or spawns the binary outside the spawn seam.
It scans test sources and inline test modules for the idioms that reach the home directory or spawn raw, attributes each
hit to its test, and permits only tests named on an allowlist with a stated reason; a companion check fails when an
allowlisted test no longer exists. The idiom list is a denylist that grows one idiom at a time, each addition proven red
before it counts.

### Live smoke gate

The release-preflight check that reads one post and one user from the live API, under the token store the caller names,
and fails when a typed metric reads back zero, a post metric lands in the unknown-field bucket, or the library reports
having read a key the API sent in its legacy post vocabulary under its current name. It is the only check that can see
the vendored spec naming a field the API does not send. It never runs under the default suite, and
`crates/xdk/tests/all/live_smoke.rs` refuses without an explicit opt-in because each run spends paid reads: it runs only
when `XURL_LIVE_SMOKE=1` and `XURL_TOKEN_STORE` names the store file, and it never opens `~/.xurl/auth.yml` on its own.
`preflight.sh smoke` hands it the store inside the home the gate seeded from 1Password, or inside the one `--smoke-home`
names. Exit shreds the home the gate seeded, never one `--smoke-home` names. The test is the named exception on the
process-read allowlist of `env_mutation_guard.rs`, because it reads the operator's configuration.

## Sign-in

### Interactive sign-in

The OAuth2 sign-in that opens the provider's authorize page in a browser and receives the redirect on a loopback
callback listener the CLI binds at the app's registered redirect address. It runs only when output goes to a terminal
and the caller has not asked for the headless form.

The listener opens the browser only once it is bound, and serves one redirect: a request for another path is answered
not-found and the wait goes on, while a request on the callback path ends the sign-in, completing it when the state
matches and a code is present and refusing it otherwise. The refusal is shown in the browser.

### Headless sign-in

The two-step OAuth2 sign-in for a host where no browser can reach a local listener: the first step prints the authorize
URL and records the flow's pending state beside the token store, and the second takes the redirect URL the operator
pastes back, checks it against that pending state, and exchanges the code. No listener is bound. The CLI switches to it
on its own when output is not a terminal.

*Avoid:* remote flow, copy-paste flow

## Command surface

### Raw mode

The curl-style path `xr [OPTIONS] <URL>`: the root command's positional is an absolute `http(s)://` URL or a
`/`-prefixed path that is prefixed with the API base URL. Raw mode bypasses the auth-method matrix and sends the request
as given. Any other bare positional is either a mistyped shortcut, reported as an unknown command, or a URL validation
error.

### Thread

The conversation a post belongs to, as a reply tree: the root, then its replies depth first, each with its depth, and
beside the tree the orphans, the replies whose parent X did not return. `xr thread` builds one from post lookups and
pages of recent search, so it reaches back 7 days, and the page cap or a failed request can cut it short; its `meta`
says which.

### Command family

A noun that owns several operations and groups them as subcommands, such as `xr bookmark-folders`, `xr calls`, or
`xr broadcasts`: a tooling noun, or an API namespace with sibling endpoints. A standalone read or action in the core
domain gets a top-level word instead. Adding one touches the surfaces AGENTS.md § "Adding a command family" lists, each
guarded by a walk.

### Live session

A broadcast or call while it is running. No `xr` command acts inside one: going live, ending it, changing who is on air
(inviting or removing a co-host, putting a speaker on air), and taking part in its chat or audio belong to the app that
drives the session, while commands manage the resources around it and read what it leaves behind. The library keeps its
calls for those endpoints for a program that drives a session, and raw mode reaches them.

### Dry-run envelope

The answer any command gives under `--dry-run`, on stdout at exit 0 with nothing sent to X and no stored credential
changed: `status: dry_run`, whether the real run would succeed, the exit code it would end on, and the command's inputs.
A command that would send a request also names the credential it would go out under, read offline: an expired token is
reported rather than refreshed, and whether X still accepts the credential is not checked. When the real run would fail,
`reason` names why; a command that would stop to ask for confirmation says so rather than asking. The first command to
open an old-format store upgrades it once, a dry run included.

### Error envelope

The structured error object every machine-readable output mode emits on stderr: `status`, a typed kebab-case `reason`
from a closed vocabulary, `exit_code`, and an optional `message`, plus per-error fields such as `next_step`, `command`,
and `suggestion`, and `warnings` when the library warned before the run failed. Agents branch on `reason` and
`exit_code`; the text-mode rendering of the same error may add hints that never appear in the envelope.

### Errors-only answer

A 200 from X that carries `errors` and no `data`: X refusing the request itself rather than failing it with an error
status. `xr` reads it by the problem type of its first error, as not found, forbidden, or an invalid request, never as a
success and never as its own fault. A lookup by handle that finds no account for any handle it named reads as not found
naming the first such handle, the same answer a lookup that finds only some of its handles gives.

### Retired word

A command word a command family no longer takes because it was renamed: typed anyway, it refuses as an unknown command
whose suggestion names the word that replaced it, never the sibling nearest by spelling, and it never runs as an alias.
A command dropped with no replacement is not a retired word; it refuses as any unknown command does.

### Walk

A test that reads a live declaration, such as the command tree, a registry, or the declared endpoints, and fails naming
each entry a required surface lacks, so that adding to the declaration without the matching surface fails a test
rather than a review. A walk checks against the declaration itself, never against a list written into the test.

### Known difference

A deliberate divergence of `xr` from the Go original it ports, stated against Go `xurl` 1.3.4 and verified by running
both binaries rather than by reading either one's documentation. Each is written up with what the original does, what
`xr` does, and why. A command or flag the original spells differently is a known difference too, so a reader migrating a
Go invocation finds its `xr` form among them.

### Cost estimate

What a run's requests bill under X's pay-per-use pricing, as `xr` reports it: each request's pricing rows and amounts,
and their total. After requests are sent it is counted from what X returned; on a dry run it is a quote, the most they
could cost. It is an upper bound across runs, since X bills a resource once a day and a run knows only its own requests.
The amounts come from the **rate card**, a JSON file of X's published rates on `main`.

## Skill install

### Skill host

A coding-agent tool whose user skills directory `xr` can write its agent-facing skill bundle into. Where a host
documents a variable that relocates its configuration directory, `xr` honors it; a host that documents none resolves its
skill destination from the home directory or the stand-in the operator names for it.

### Skill destination

The directory the skill bundle lands in for one skill host. It resolves, highest first, from the host's own
configuration-directory variable, the skill home (a directory the operator names to stand in for the home directory in
skill destinations only), a standard base-directory variable the host follows, and the home directory; an empty value
counts as unset.

The skill home outranks base-directory variables because it replaces the whole home while they describe parts of the
real one, which keeps a sandboxed install inside its sandbox on machines that set those variables globally. A host can
also have a legacy location it still reads but `xr` no longer installs to: an update removes an unedited copy found
there and installs at the destination, and an install reports the copy and leaves it in place.

### Install record

The `.xr-skill.json` file `xr` writes into an installed copy of the skill: the version of the `xr` that wrote it and the
SHA-256 of each file. An update replaces a copy only when its files match the record, so it never deletes a file someone
changed or added after the install.

## Published surface

### Public API gate

The release check that compares the crate's public Rust surface against the last released tag and fails when the version
bump a change requires exceeds the one being claimed.

It reasons over the language's own compatibility model rather than a textual diff, and it sees only the kinds of break
it has a lint for. A removed public field or a changed variant shape is visible to it whichever module declares the
item; a changed return type or a removed hand-written trait impl passes it unseen, and the changelog's breaking-change
entry is then the only record of the break. Distinct from the command surface check, which covers what the binary
exposes rather than what downstream crates compile against. The baseline is the last released tag rather than the
integration branch, because a type introduced and reshaped between releases was never something a consumer could depend
on.

### Accepted break

A breaking change to the published library surface that the project chooses to ship below a major version, recorded so
the Public API gate reclassifies it instead of refusing the release.

The record is keyed by the kind of break, and a note beside it names the item it was taken for. It is scoped to one
release: once that release moves the baseline past the change, the break it was taken for no longer registers, yet the
record stands and would reclassify the next break of the same kind, so the release's backport removes it. Recording a
break is not silencing it. The gate still names the item and still refuses any release below the recorded level.

## Webhooks

### Checkpoint

The file `xr webhooks listen --checkpoint <path>` keeps: the arrival time of the oldest event some forward target has
not finished, where finished means delivered or reported `forward-failed`, or of the newest event when nothing is
pending. `xr webhooks replay --from-checkpoint <path>` reads it to ask X again for what a stop missed, so a hard stop
with a backlog replays the backlog.

## Mutation testing

### Filler mutant

The one mutant a filtered mutation run takes from each crate it does not otherwise mutate, so the run's baseline tests
every package: cargo-mutants 27.1.0 runs the baseline over only the packages that hold the run's mutants. Nothing
judges a filler's outcome, and the matrix script ignores the files a run lists as fillers.

### Safety entry

An `exclude_re` entry in `.cargo/mutants.toml` that keeps a mutant out of a run for the hazard of running it, not for
what it changes: with the mutant applied, a test reads or writes the real token store, or sends its request to X's
production host. It names the mutant's file and function and matches any line and column, so an edit that moves the
code leaves it matching. A mutant that cannot compile, or that recurses until the stack overflows before any request,
needs none.

## Release flow

### Refresh release

A release that carries one merged refresh PR and nothing else from the integration branch, cut from the production
branch by cherry-picking the refresh's squash commit, so a spec change reaches users within hours while other
unreleased work waits for the next full release. Its tags are marked as a refresh release, which keeps the next full
release's window open far enough back to list every integration-branch PR the refresh releases left behind, and its
backport closes it like any other release.

### Backport

The pull request that carries a release's bookkeeping from `main` back to the integration branch once the release has
published: version numbers, the lockfile's workspace-member versions, each crate's new changelog section, and any other
file the release branch edited. When the release moved the library, it also removes each accepted break the new tag
made stale. It lets the next release start from the released baseline instead of reverting what the last one shipped.

A backport is always a pull request, never a merge of `main` into the integration branch or a direct push. It adopts a
file from `main` on its own only when the integration branch has not touched it since the previous release (a
release-prep path); a file both branches changed (a contested path) is reported and taken only when named. A file whose
copy on `main` the integration branch already had (a dev-only path) is reported and never taken, even when named. The
lockfile is refreshed from the synced manifests rather than copied from `main`, because `main`'s copy would undo
dependency updates the integration branch merged after the release.
