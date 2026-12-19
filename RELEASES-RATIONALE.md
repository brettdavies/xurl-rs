<!-- Canonical version: 2026.12.15 (generic) -->
# Releases rationale

Companion to [`RELEASES.md`](./RELEASES.md). RELEASES.md is the runbook (commands, paths, decision tables). This file
holds the WHY behind those rules: branching model, PR conventions, release pipeline, CHANGELOG generation, prose-check
pipeline, branch-protection pitfalls.

Read this when:

- A rule in RELEASES.md doesn't make sense and you're tempted to change it.
- A new contributor asks "why do we do X this way".
- You're adding a new release-flow rule and need to know where it fits the existing model.

## Branching model

### Forever `dev`, ephemeral release branches

`dev` is never deleted, even after a release. The next release cycle reuses the same `dev`. The repo's
`deleteBranchOnMerge: true` setting doesn't touch `dev` as long as `dev` is never the head of a PR. Using a short-lived
`release/*` head is what keeps the setting compatible with a forever integration branch.

The guarded paths (`docs/plans/` and `docs/solutions/` among them; `scripts/release/guarded-paths.sh` prints the whole
set) live on `dev` only. They never reach `main`. `guard-main-docs.yml` blocks them from PRs targeting `main`, and
`guard-release-branch.yml` rejects any PR to main whose head isn't `release/*`.

### Why the release branch is cut from `main`, never from `dev`

Every release squash-merges into `main`, so `dev` and `main` diverge in history even as their content converges: after
the first release they share only an ancient merge-base. Cutting the release branch from `dev` (or merging `dev` into
`main`) forces a 3-way merge across that divergence: `add/add` collisions on files both sides changed, plus
rename/delete pairs git cannot auto-resolve. The conflict pile is an artifact of the lineage, not of the content
shipping.

Always cut the release branch from `origin/main` and bring `dev`'s content onto it as a forward diff, never by
reconciling histories. The default is the whole-tree overlay (`dev`'s tree asserted onto the base with `git read-tree -u
--reset`, then the guarded set stripped): `main` ships `dev`'s tree minus a small, known exclusion set, so asserting
that end-state directly is simpler and safer than hand-resolving a merge. The overlay commit carries no per-PR history,
so the changelog is built from the PRs merged into `dev` since the previous release (`generate-changelog.py
--from-dev-prs`) rather than from the branch's commits; the result is the same per-PR section a cherry-picked branch
would yield. Cherry-picking the dev squash-commits is kept only as an exception for a repo with a stated reason it
cannot overlay, at the cost of guarded-path conflict handling.

Either way, the release must start from a `main` that `dev` fully contains. Security PRs, hotfixes, and config edits
land on `main` first, and both constructions take `dev`'s content for the files they touch, so anything `main` holds
that `dev` never received is reverted by the release. `scripts/release/drift.sh` lists that set and the cut waits until
it is empty.

### Why a script builds the release branch

The overlay and its checks are where a hand-typed command goes wrong quietly. `git checkout origin/dev -- .` writes
`dev`'s paths but leaves every file `main` carries and `dev` deleted, so those have to be read off a diff and removed,
and that diff and the added-docs listing both need `--no-renames`: with rename detection on, a deleted file pairs with
any similar addition, reports as `R`, and drops out of a filter on `D` or `A`. `scripts/release/cut-release-branch.sh`
asserts the tree with `git read-tree -u --reset`, which carries the deletions with no diff to read, and runs its checks
as code that the `github-repo-setup` template's bats suite covers. The version bumps stay with the operator: the
library's next version is a judgment read from the PRs' changelog blocks, not an input the script can take.

### Version branch naming

Branch naming `release/v<version>` or `release/v<version>-<slug>` (e.g. `release/v1.0.5-ci-migration`,
`release/v1.2.0-library-ergonomics`) makes release branches sortable and unambiguous when multiple cuts are in flight.
The `v<version>` prefix is required: `generate-changelog.py` extracts the version from the branch name. Slug is
kebab-case, short, descriptive.

## PR body conventions

### No explainer prose in the body

Every section of a PR body is user-facing substance only: the **net diff**, what is changing for the consumer that was
not already there, not the commit history or intermediate state that produced it. Workflow mechanics (cherry-pick,
regenerate, pre-push gate, CI behavior) are documented in RELEASES.md and `.github/`, NOT in the PR body. Triple-diff
output, leak-check narration, patch-id cherry-check counts, pre-push gate results, CI check status, exclusion rationale,
and other verification artifacts stay local; anomalies get fixed before push, not audit-trailed in the body.

The PR body is read by humans reviewing what shipped. Workflow mechanics and tool-fix provenance are noise from that
perspective; they belong in this file, the script outputs, and the commit history respectively.

### Why `feat`/`fix` are preferred over `chore`

`cliff.toml` drops commits whose subject starts with `chore`, `style`, `test`, `ci`, or `build`, unless the subject
carries `!` or the body carries `BREAKING CHANGE:`, which route to the Breaking group first. Mistyping a user-facing
change as `chore` silently strips it from release notes. Prefer `feat` / `fix` when the change has any user-observable
effect (config defaults, env vars, default behaviors, new shortcut commands, OAuth flow changes).

Security advisory bumps in particular use `fix(deps):`, never `chore(deps):`, so they appear in the changelog. A bumped
dependency that closes a CVE is user-visible value, not internal tooling.

### Why required-when-empty sub-headers

`Related Issues/Stories` has four labels (`Story:` / `Issue:` / `Architecture:` / `Related PRs:`). `Files Modified` has
four sub-headers (`Modified` / `Created` / `Renamed` / `Deleted`). All four must appear in every PR, even when empty:
write `- None.` or `n/a` rather than deleting the label. Reason: scanners and humans both rely on a known section shape.
Conditionally-absent sections force every reader to mentally check "did the author skip this or does it not apply?"

### Why no AI attribution

`Co-Authored-By: Claude ...`, robot emoji / "Generated with Claude Code" trailers, or any similar AI-attribution trailer
is banned from commit messages and PR bodies. Commits and PRs stand on their own technical content. Attribution trailers
are noise and they age poorly as tools shift.

### Why no hard line wraps

Author each paragraph and each bullet as one logical line, however long. GitHub soft-wraps for display. Hard wraps
within prose produce visible mid-sentence breaks in some renderers and interfere with the prose-check pipeline: Vale's
line-anchored output reports findings against split lines, and LanguageTool's input handling can choke on certain
control-char interactions.

### Why release-PR bodies repeat changelog entries from upstream PRs

The release PR carries the same changelog bullets as the feature PRs it ships. The repetition is intentional and
harmless: the release PR merges into `main`, so `--from-dev-prs`, which reads `dev`'s history, never sees it, and
`cliff.toml` skips the `release:` squash commit on the git-cliff path, so it is never counted twice.

### Why internal-tooling commits don't appear in `## Changelog`

`chore(cliff): ...`, `chore(ci): ...`, and similar internal-tooling commits don't appear in the PR body's `##
Changelog`. They are not user-facing. They belong in commit history and in the Files Modified section of the PR body,
not in the source-of-truth release notes.

## Versioning

### Why the contract is the machine surface, not the source

SemVer's first rule is that software using it "MUST declare a public API". A CLI's public API is what a caller types and
what a program reads back, not its source. [clig.dev](https://clig.dev/#future-proofing) lists "Subcommands, arguments,
flags, configuration files, environment variables" as interfaces a CLI commits to, and says "Changing output for humans
is usually OK" as long as scripts are steered to `--plain` or `--json`. That is this repository's split between text and
structured output: text is for a person and may improve release to release, while the JSON envelope's `reason`,
`exit_code`, and `next_step` are what an agent branches on.

### Why a patch carries nothing new

SemVer reserves a patch for "only backward compatible bug fixes", and states: "A bug fix is defined as an internal
change that fixes incorrect behavior." It makes the minor mandatory for "new, backward compatible functionality" and for
anything "marked as deprecated". A new command, field, or `reason` is new functionality whatever its size, so it cannot
ride in a patch.

### Why restoring the documented contract is a patch

A fix can change an exit code or a JSON key and still be a patch, because the value it replaces was the incorrect
behavior: exit `0` for a mistyped command, or a legacy key name the published schema does not declare. HashiCorp's
[provider versioning guidance](https://developer.hashicorp.com/terraform/plugin/best-practices/versioning), written for
tools that wrap a remote API, lists "Fixing attributes to match behavior with the remote API" as a patch. SemVer's FAQ
leaves the harder case to judgment: when a large audience depends on the incorrect behavior, a major can be the kinder
release even though the fix is strictly a patch.

### Why X's churn lands as minors

X changes its API often, mostly additively, and without version numbers. HashiCorp draws the same line for providers:
adding a new resource or data source, aliasing an existing one, and marking an attribute as deprecated are minors, while
renaming or removing an attribute is a major. Reading both spellings of a renamed field keeps an upstream rename from
becoming a break for `xr`'s callers, so majors stay reserved for this project's own deliberate breaks. As clig.dev puts
it, "if you're putting out a major version bump every month, it's meaningless."

### Why a break with a small blast radius can ship in a minor

SemVer requires a major for every backward-incompatible change. `xr` keeps that as the default and leaves one case to
the maintainer's judgment: a break few callers can reach ships in a minor. SemVer's FAQ already weighs a version by
its effect on users: a fix that changes behavior a large audience depends on can ship as a major. The same weighing
runs the other way here. Majors stay reserved for breaks that reach many callers, which keeps the major number
meaningful, the point of the clig.dev line above. The release agent asks the maintainer at the cut, and the migration
guide is the condition: a caller who hits such a break finds its replacement under `docs/migrating/`, as after a
major. Preflight's mechanics gate fails such a release when that guide is missing, empty, or not tracked by git.

### Why a closed set can grow in a minor

`reason` and `next_step.action` are closed so an agent can branch on them without parsing prose. Growth stays backward
compatible only when a consumer treats an unrecognized value as its default branch, which is the same contract
`#[non_exhaustive]` gives a Rust enum. Removing or renaming a member breaks a consumer that matched on it, so that
remains a major.

### Why `xdk-rs` moves the middle number for a break or an addition before 1.0

Cargo's [SemVer guide](https://doc.rust-lang.org/cargo/reference/semver.html) treats `0.y.z` changes to `y` as major and
changes to `z` as minor, and its default requirements treat versions as compatible when "their left-most non-zero
major/minor/patch component is the same". A dependent on `^0.4.0` therefore takes `0.4.1` automatically and never
`0.5.0`, so a break must move `y`. An addition moves `y` too, which is stricter than Cargo requires: a `^0.y` dependent
then receives only fixes until it opts in to new API, the promise a patch makes after 1.0. A fix moves `z`.

### Why the changelog sections set the version

A SemVer release's bump comes from the headings its PRs filed, not from commit markers or a judgment made at the cut:
the author of a change knows best whether it adds, fixes, or breaks a contract surface, and the heading records that
answer where review sees it. Two gates catch a mis-filed break: `cargo semver-checks` for the library's API, and the
preflight's command-surface and `xr schema` diffs against the last tag for the CLI. An addition filed under a patch
section is the mistake review misses most easily, because nothing in the diff reads as wrong. So the `Changelog bump`
check compares each PR's generated surface against its base and fails the PR while the section is still cheap to fix,
instead of leaving the question to whoever cuts the release: an addition with no minor-or-higher section, a removal
without a `Breaking changes` bullet that starts with "Remove", or a heading outside the six. A schema that only catches
up to output the binary already prints and its docs already describe is the one addition that may go under `Fixed`; a
new command, flag, or flag value still needs a minor section, since the completions grow only when the binary does. A
`Fixed` removal would ship as a patch, and the "Remove" prefix keeps an unrelated `Breaking changes` bullet from
covering one. The generator files an unknown `###` heading as a patch and does not read a deeper or indented one as a
heading, so a removal under any of them would ship without its major. `generate-changelog.py --bump` reads the same
sections the release notes are built from, so the version and the notes cannot disagree. A `!:` commit stays a
cross-check: a PR can break the contract with no marker, and a marker can sit on a change outside the contract. The
rules, the pre-1.0 shift, the MSRV rule, and the small-break exception are in [`RELEASES.md` §
Versioning](./RELEASES.md#versioning).

## Triple-diff verification

`cut-release-branch.sh` screens the staged release tree twice before the commit (A: release→dev for paths outside the
guarded set and the version carriers, B: no guarded path added or modified in release→main) and enumerates what the
release adds (D). The cherry-pick exception runs three diffs (A: main→release, B: release→dev for paths outside the
guarded set, C: dev→main) plus a patch-id cherry check. This is belt-and-suspenders because missed cherry-picks have
shipped to `main` on this and sibling repos before, and the file-level diff in B alone doesn't catch the patch-id
false-negative class.

B excludes only the guarded set, not all of `docs/`. `docs/migrating/` ships to `main`, so a wholesale `docs/` exclusion
hides a missed migration-guide pick.

### Why the guarded set resolves from the workflow

`guard-main-docs` is what CI enforces on a PR to `main`: the reusable workflow's hardcoded base list plus this repo's
`extra_paths`. Every hand-kept copy of that union (runbook, checklist, preflight script) drifted from it, and a copy
that omits a guarded path reports a real leak as clean while CI turns red after the push.
`scripts/release/guarded-paths.sh` reads `extra_paths` out of the caller workflow and adds the base list, so registering
a path in the workflow is the only edit a new guarded path needs. The base list is the one copy that still needs a
manual edit when the reusable changes, because it lives in another repo. Entries are globs with one rule set shared by
the reusable and the script (`**/` any depth, `*` and `?` within a segment, trailing slash guards the subtree), so
`**/.agent/` guards that directory wherever it appears and the two never disagree about what is guarded.

### Why the release enumerates what it adds

The leak check screens the diff against the registered set, so it says nothing about a category nobody registered. A new
engineering directory or a stray note under `docs/` passes the local check and `guard-main-docs` alike. Check D lists
every `docs/` file and every markdown file the release adds to `main` outside the guarded set and puts them in front of
a human; each one needs a reason to ship, or it gets registered in `extra_paths` and dropped from the branch. Root-level
markdown is in scope because an agent-facing glossary at the repo root is exactly the kind of addition a `docs/`-only
listing misses.

### Why patch-id cherry-check output is noisy

In a squash-merge workflow, `git cherry HEAD origin/dev` produces many `+` lines that need human triage. They do NOT
auto-block the release. Expected sources of false positives:

1. **Historical commits squash-merged in prior releases.** The squash commit on main has a different patch-id than the
   dev commits it consolidates, so old commits show as `+` forever. Anything older than the previous release tag is
   almost always this.
2. **Cherry-picks where conflict resolution stripped guarded paths** (`docs/plans/`, `docs/brainstorms/`, etc.) or
   otherwise altered the tree. Same source-code intent, different patch-id.
3. **Intentionally skipped commits** (docs-only commits, release-prep backports, revert-and-redo prep steps).

A real miss looks like: a recent feat/fix/chore commit on dev whose *file content* is not yet on main. To triage a `+`
line:

```bash
git show <sha> --stat                       # what did it touch?
git diff origin/main..HEAD -- <those-files> # already on release?
```

If every touched file is guarded OR the content is already on main via a prior squash, it's a false positive (no
action). Otherwise cherry-pick the commit and re-run the triple-diff.

## CHANGELOG generation

### Generated, never hand-written

`scripts/generate-changelog.py` (vendored from the `github-repo-setup` skill, with the repo-local `cliff.toml`) is the
only sanctioned way to update `CHANGELOG.md`. On an overlay-built release branch it runs as `--from-dev-prs`: the PRs
merged into `dev` since the previous release are the entries, and each PR's body supplies its
`## Changelog (<crate>)` subsections under the six headings of [`RELEASES.md` § Versioning](./RELEASES.md#versioning)
(`Breaking changes`, `Added`, `Changed`, `Deprecated`, `Fixed`, `Documentation`), with author and PR-link attribution.
A heading outside the six still renders, after them. On a cherry-picked branch it runs `git-cliff` first to prepend a
versioned entry from the branch's commits, then expands the same way.

If a PR's body offers no section for a crate at all, its title becomes a bullet under the group `cliff.toml` gives the
same commit (`type!:` under Breaking changes, `feat` under Added, `fix` under Fixed, `docs` under Documentation,
anything else under Changed), except for `chore`, `ci`, `build`, `style`, and `test` PRs, which stay out unless they
carry a section of their own, and the `release:` PR, which is bookkeeping. A body that carries a crate's `## Changelog
(<crate>)` heading and leaves it empty is the PR template's way of saying the PR ships nothing user-facing for that
crate, and the fallback respects that whatever the title: internal work also lands as `fix(ci)`, `fix(hooks)`, or
`fix(release)`, which the skip list does not cover. `preflight.sh changelog-sections` names every PR whose entry would
fall back to its title. To fix a wrong CHANGELOG entry, fix the input: edit the squash-merged PR body, then re-run the
script. Do **not** edit a changelog directly.

On a PR to `main`, the `ci / Changelog` required check fails when a published crate's manifest changed and the changelog
beside it did not: `crates/xurl-cli/CHANGELOG.md` for the CLI, `crates/xdk/CHANGELOG.md` for the library. `preflight.sh
mechanics` checks that each changelog a release writes opens on the crate's version with no `[Unreleased]` placeholder.
`release.yml` and `release-lib.yml` cut each GitHub Release body from the section of that crate's changelog whose
heading names the tag's version, and fall back to generated notes, with a warning, when there is none.

### Why `cliff.toml` skips chore/style/test/ci/build

These commit types do not produce user-facing content, so neither generation path emits a bullet for one on the strength
of its subject alone. What differs is the handling when such a PR *does* carry `## Changelog` content, and the two paths
differ in a way that decides how much the title matters:

- **`--from-dev-prs`.** The generator enumerates merged PRs and reads each body directly. A body with `## Changelog`
  content is extracted whatever the title says, so a `test:` or `chore:` PR carrying real bullets still lands in the
  section. The skip list applies only to the no-body fallback, where the title would otherwise become a bullet on its
  own.
- **`git-cliff` (the cherry-pick path).** The commit parsers drop these types from the skeleton before any PR body is
  fetched, so the PR number never enters the section, the expansion pass never reaches it, and its bullets are silently
  lost.

So on a cherry-picked branch a mistyped subject loses content: cross-check the generated section against `gh pr view
<num> --json body`, correct the title (e.g. `chore` → `feat`), re-amend the cherry-pick subject, and re-run. On a
`--from-dev-prs` branch the title costs only the fallback bullet, so the check worth making there is narrower: a PR with
an *empty* `## Changelog` and a skipped type that nonetheless shipped something user-facing. Either way the fix is to
the input, never to `CHANGELOG.md`.

## Release pipeline

### Why the interactive sign-in is driven offline

`xr auth oauth2` serves a callback only when stdout is a terminal and a browser opener succeeds, so no scripted run of
the binary reaches that path by accident. The library's tests reach the listener, but not the shipped binary, its locked
dependencies, or the opener it calls. A person signing in through a browser reaches all of it, and a check that depends
on someone doing that goes unrun exactly when nobody does.

The only human step on that path is a browser following a redirect. A fake `xdg-open`, a pty, and a stub provider
synthesize it with no credential and no call to X, so `preflight.sh oauth2-interactive` runs on every release, and CI
runs the same gate against the debug build. What it cannot show is that X itself still accepts the flow, which stays
an optional human check in `RELEASES-PREFLIGHT.md`.

### Annotated tags + Trusted Publishing

Always use annotated tags (`-a -m`). Bare `git tag <name>` silently fails with `fatal: no tag message?` on machines
where `tag.gpgsign=true` is set globally (a brettdavies dotfile default). See
[solutions: git tag fails with tag.gpgsign, use annotated tags](https://github.com/brettdavies/solutions-docs/blob/main/best-practices/git-tag-fails-with-tag-gpgsign-use-annotated-tags-2026-04-13.md).

Subsequent releases use the OIDC Trusted Publishing flow built into `release.yml`: no static token in CI. The initial
publish (`v1.0.3` for this repo) required a regular crates.io API token because Trusted Publishing needs the crate to
exist first; that token has since been removed.

Each crate's Trusted Publishing configuration on crates.io names this repository and the workflow file, not a ref, so
the `release.yml` run dispatched onto `main` exchanges its OIDC token as a run on the tag would. A `release.yml`
dispatched onto a scratch branch, whose only steps were the token exchange and its revoke, received a token, and nothing
published.

### Why the release runs on `main`, dispatched from its tag

GitHub Actions scopes each cache to the ref that saved it, and a run restores from its own ref and the default branch. A
run on a tag saves into the tag's scope, which no later run reads, so a release run on its tag cannot restore the build
its predecessor saved. A run on `main` saves into `main`'s scope, and the next release's run on `main` restores it. The
`brettdavies/cache-scope-probe` repository showed both halves: a run dispatched onto `main` restored the previous
release's cache, and a run on a tag restored none of the cache an earlier tag's run saved.

So the tag push builds nothing. Its run, titled `Dispatch v<version>`, dispatches `release.yml` onto `main` with the tag
as an input, and the dispatched run, titled `Release v<version>`, does the work. The tag stays the release's trigger and
its name: the reusable reads the tag from its `tag` input and never from the ref, which names `main` in the dispatched
run. A dispatched run builds `main`'s head rather than the tag, so the reusable refuses to run unless the tag's commit
is the run's. A `main` that moved between the tag push and the dispatched checkout stops the run before anything builds,
and the recovery dispatches onto the tag's own ref, which builds the tag and saves no cache a later release restores.

The attestations name `refs/heads/main` as their source ref and `workflow_dispatch` as their trigger. Their source
commit is the tagged commit, which that check holds equal to the run's, and their signer is still `rust-release.yml`.
`gh attestation verify --signer-workflow`, which the release's own check and the tap's bump run, checks the signer and
not the source ref, so neither check changes.

The release's caches have to survive the weeks between releases. GitHub evicts the least recently used cache once a
repository holds 10 GB, and expires one unread for seven days. CI's warm runs on `dev` and `main` therefore delete their
caches for superseded manifests and lockfiles once every job has finished, and the weekly matrix check on `main` reads
the release's caches under the release's own keys (§ Cross-compile target matrix).

CI's own caches stay small for the same reason. The Linux jobs `ci.yml` defines restore one entry, `ci-linux`, which only
its `warm-linux` job saves, so a branch holds six CI entries of about 1.7 GB, and a pull request that moves a cache key
saves about 1.2 GB. Every workspace manifest is part of the key, so editing any `Cargo.toml` field but a version moves
the keys as a `Cargo.lock` change does. Between toolchain changes the repository is fullest at `warm-main` after a
release, when `main` holds two sets of CI caches and two sets of release builds until the prune runs, about 7.6 GB with
`dev`'s set counted. A change to the toolchain pin, or to the Rust the runner image installs, moves every key's
toolchain hash, which the prune does not group across, so each old set stays until it has gone unread for seven days. A
release inside those seven days takes the total to about 9.3 GB, and GitHub evicts the old sets first, as the least
recently read.

### Why the release has the account's runners to itself

Every repository the account owns draws on one concurrent-job limit, and a release's build rows that queue behind
another repository's jobs finish late by however long those take. `scripts/release/tag-release.sh` lists the queued and
in-progress runs in every repository the account owns and has not archived. An in-progress run holds the cut, as does a
queued run under 24 hours old or one that has a job; a queued run 24 hours old or more with no job never holds a runner,
so the script prints it as skipped and goes on. `--force` pushes anyway.

CI runs on a push to `dev`, not on a push to `main`, so the release PR's merge starts no CI run beside the release's
own. `main`'s CI caches still need filling, since every pull request falls back to the default branch's caches.
`finalize-release.yml`'s `warm-main` job dispatches CI on `main` once the release is marked latest, when the release no
longer needs the runners, and that run's prune drops `main`'s caches for older manifests and lockfiles, the
previous release's build caches among them.

### Why `make_latest: false` then `finalize-release`

The GitHub Release is created visible-but-not-latest (`make_latest: false`): visible, so `cargo-binstall` and the
release's asset URLs resolve while the tap works; not latest, so `/releases/latest` does not point at a version Homebrew
cannot install yet. After the homebrew-tap workflow verifies the archives, tests the formula bump on four platforms, and
lands it, it dispatches `finalize-release` back to this repo, which idempotently flips `make_latest: true`. End result:
crate on crates.io, GitHub Release marked latest, Homebrew formula updated, all atomically advertised.

### Why `xdk-rs` ships on its own tag

The two could in principle ride one tag and one pipeline. They do not, for three reasons that all point the same way.
**Versions diverge.** A library's public API moves on its own schedule; forcing it to share the binary's version number
either inflates the library's semver or freezes the binary's. **`cargo publish` is per-package anyway.** Publishing
resolves each package against the registry rather than the working tree, so the two publishes are already sequential and
independently failable; one pipeline would only hide that. **A failed half is cheaper to retry alone.** Re-running a
combined pipeline after the library published and the binary did not means re-publishing an already-published version,
which crates.io refuses.

The library's tag is namespaced `<crate>-v<version>` so it cannot match the binary caller's `v[0-9]+.[0-9]+.[0-9]+`
filter. Each tag then starts exactly one pipeline, which is what keeps the two lines from racing each other for the same
crate, even when both tags go out in one push.

Its GitHub Release keeps `make_latest: false` permanently, for a reason unrelated to the Homebrew window above: a
visitor resolving `/releases/latest` is looking for a binary to download, and a library release carries no archive.
Nothing finalizes it. The postflight `make-latest` gate inverts accordingly on a library tag, failing if latest ever
resolves to one.

Order is a hard dependency: the library publishes first, and the binary's `publish-crate` waits up to ten minutes for
each workspace member it depends on to reach crates.io at the declared bound before it publishes, then stops as
`library-wait-timeout`. The wait sits in the publish job rather than at the start of the run, so the binary's builds,
its longest phase, run while the library publishes, and both tags can go out together. Without that wait, a binary tag
pushed right after its library's would fail on index lag, as a resolver error naming no cause.

### Why a member's changelog window starts at the binary's backport

Each member keeps its own changelog, cut with `generate-changelog.py --crate <member>` from the
`[package.metadata.changelog]` table beside its manifest: the PR-body heading that addresses it (default `Changelog
(<member>)`), its tag line (default `<member>-v`), its changelog path, and the paths it counts as its own. A PR belongs
to a member when it touched one of those paths or carries the member's own block, and an empty block says the member is
unaffected.

The window is what needs care. `--from-dev-prs` reads the PRs merged into `dev` after the previous release's backport
commit, found by its subject. That subject names only the binary's tag, and a member's tag sits on `main`, which shares
no recent history with `dev`, so neither the member's tag nor a backport named for it marks where its last release
ended. The generator finds the binary tag on the same commit as the member's previous tag and starts at that tag's
backport. A member released on its own commit starts at its own backport, or its tag when it has none, and a member's
first release starts at the repository's previous backport rather than at the beginning of history.

### Why backport `main` → `dev` after publish

Once `finalize-release.yml` has flipped the GitHub Release to `published`, the release-bookkeeping files on `main`
(`Cargo.toml` version, `Cargo.lock`, `CHANGELOG.md`) need to reach `dev` so future builds from `dev` report the released
version and so the next dev work starts from the released baseline.

The backport is a PR opened by `scripts/sync-dev-after-release.sh`, never a merge of `main` into `dev` and never a
direct push. The squash-merged branches share no recent history, so a merge conflicts on every file both sides touched,
and a direct push to `dev` bypasses its required status checks. The script writes the released version into the binary
crate's `Cargo.toml`, copies each crate's changelog from `main`, adopts the other paths the release branch edited,
refreshes every workspace member's `Cargo.lock` entry, and opens the PR. The lock is refreshed rather than copied from
`main`: a release can move the library beside the binary, so more than one member's entry changes, and copying `main`'s
lock would revert dependency updates `dev` merged after the release. The script refuses to commit a lock that `cargo
metadata --locked` rejects. The postflight backport gate treats that merged PR as the durable signal that the backport
ran. What lives only on `dev` by design (`CONCEPTS.md`, the engineering docs) is never part of the copy, so the backport
cannot remove it.

The other paths are discovered rather than listed. A release branch is edited for reasons nobody predicts (a doc fix, a
reverted payload, a deleted config), each such edit is made against `main`'s base, and a fixed list misses it silently
until the next release's overlay restores `dev`'s copy over it. Discovery is bounded by the previous release tag, the
last point the branches agreed: a path where `main` has the tag's copy, or one `dev` ever had, is dev-only and never
adopted. Of the rest, one where `dev` still has the tag's copy is release-prep and adopted, and one `dev` changed too is
contested and withheld unless the operator names it, so widening the copy cannot revert `dev`'s unreleased work.

Asking whether `dev` ever had `main`'s copy tells what the cut carried apart from what the release branch edited,
without knowing which `dev` commit the release was cut from, which nothing records. It cannot tell apart an edit that
puts a path back to the tag's copy or to any copy `dev` had, however old, such as a reverted payload. That reads as
dev-only and reaches `dev` only through a `dev` PR, because overwriting `dev` by mistake costs more than carrying one
edit back by hand.

### Rollback

Rollback happens at the surface users consume (crates.io, the GitHub Release, the Homebrew formula), not in git. Yanking
a version, re-pointing `releases/latest`, or reverting a formula bump is fast and reversible; rewriting `main` is
neither, and the release flow exists so that `main` only ever moves forward through a PR. After the rollback, the fix or
revert lands through `dev`, a release branch, and `main` like any other change, so the branch reconverges with what is
live. Recording the last-good identifiers before the release is what makes the rollback a single command under incident
pressure.

### Cross-compile target matrix

Seven targets are standard for brettdavies Rust CLIs: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`,
`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `x86_64-apple-darwin`, `aarch64-apple-darwin`,
`x86_64-pc-windows-msvc`. xurl-rs is a network CLI against a hosted API (X / Twitter); the binaries are consumed by
interactive shell users on the three desktop platforms and on Linux CI runners, including Alpine and other glibc-free
hosts, which the musl rows serve. `release.yml` passes `linux_musl_required: true`, so a musl build failure blocks the
release.

A release compiles the seven rows once, in the run dispatched onto `main`. `release-matrix-check.yml` builds the same
rows on a pull request to `dev` that changes a manifest, `Cargo.lock`, or the toolchain pin, since those are the changes
that break a cross-compiled row, so a broken row surfaces on the change that broke it. It does not run for a release:
the release pull request and the backport of its version bump change no dependency, and a build there would be thrown
away minutes before the release builds the same tree. `gh workflow run release-matrix-check.yml --ref
release/v<version>` runs the matrix on a release branch when a release wants a rehearsal. The workflow calls
`rust-release-matrix-check.yml` in `brettdavies/.github`, where the matrix sits beside the release workflow's and a lint
check holds the two equal, so this repository keeps no target list of its own.

A weekly scheduled run on `main` builds the rows too, under the release build's cache keys. A retired runner label or a
target the toolchain stopped building fails that run, and GitHub emails the failure, rather than failing the next
release. Its reads also keep the release's caches from expiring between releases, and a run that finds them gone
rebuilds them. Only a run on `main` saves its caches, so a pull request's run fills no cache that a release never reads.

Four of the archives are also what Homebrew installs. `Formula/xurl-rs.rb` in `brettdavies/homebrew-tap` names
`xurl-rs-aarch64-apple-darwin.tar.gz`, `xurl-rs-x86_64-apple-darwin.tar.gz`,
`xurl-rs-aarch64-unknown-linux-musl.tar.gz`, and `xurl-rs-x86_64-unknown-linux-musl.tar.gz`, and installs the `xr` at
the top of each archive's single directory. The musl builds are the Linux ones because they are static and run against
any glibc, Homebrew's included. An archive name, the place of `xr` inside it, and those four targets are therefore a
contract with the formula: change one and the tap's bump for the next release fails, so the formula changes in the same
step. The formula also needs `attest: true` and `linux_musl_required: true` on `release.yml`, because the tap pins only
an archive that verifies against its attestation, and a soft-failed musl row publishes no archive to pin.

The Windows row uses `x86_64-pc-windows-msvc` (MSVC ABI) rather than GNU because the X API uses TLS with a vendored
rustls and rustls-platform-verifier; the MSVC ABI is the path of least resistance for that stack on Windows. CI also
runs a separate `ci / Windows check` job on every PR (not just at release) so MSVC build failures surface immediately,
not at tag time.

### Known CI transient: cargo-deny Docker Hub timeout

The `EmbarkStudios/cargo-deny-action` container image is pulled from Docker Hub at job start. Docker Hub timeouts
periodically cause this step to fail before any real work runs. Recovery: `gh run rerun <id> --failed`. Don't treat the
first red as a real advisory failure until the second attempt also fails.

## Prose scrubbing scope

Three release-flow artifacts live outside any automated prose check and need a manual scrub before they ship:

- **PR bodies.** `gh pr create` and `gh pr edit` send body text directly to GitHub; no automated prose check has reach
  there.
- **`CHANGELOG.md`.** A generated artifact built from upstream PR bodies; it inherits whatever prose those PR bodies
  carry, so scrubbing happens at generation time on the release branch.
- **Release-PR bodies.** The `release/v<version>` PR to `main` carries contributor-authored wrap-up text composed after
  `CHANGELOG.md` has been generated, and the same out-of-repo gap applies.

The canonical Vale + LanguageTool rule packs and orchestrator behavior live in the agentnative-spec repo at
`docs/architecture/voice-enforcement.md` (local checkout at `~/dev/agentnative-spec`). This repo does not vendor a local
copy of those packs; point Vale at the spec checkout via `--config`.

Scrub-before-submit (author in `/tmp/`, scrub there, submit via `--body-file`) avoids the round-trip of "submit, scrub,
edit, scrub again". Every fix lands locally and the public PR sees only clean text. The auto-format hook skips `/tmp/`
paths so the body keeps its authored shape and no soft-wrapping is injected.

For a `CHANGELOG.md` finding, fix the upstream PR body (which `generate-changelog.py` re-fetches every run) and
regenerate. Hand-editing `CHANGELOG.md` directly produces drift the next regeneration overwrites.

## Branch protection

### Status-check context strings

The `required_status_checks[].context` strings in `protect-main.json` MUST match exactly what GitHub publishes for each
check:

- **Inline job** (with `name:` field): published as just `<job-name>` (no workflow-name prefix).
- **Reusable-workflow caller** (`uses: .../foo.yml@ref`): published as `<caller-job-id> / <reusable-job-id-or-name>`.

Mixing these produces a stuck-but-green PR: all actual checks report green, but the ruleset waits forever on a context
that will never appear. Confirm the real contexts after a first CI run with:

```bash
gh api repos/brettdavies/xurl-rs/commits/<sha>/check-runs --jq '.check_runs[].name'
```

### Why rulesets live in-repo

Committing the JSON alongside code means ruleset changes land via the same review process as workflow changes. A
`chore(ci): tighten protect-main` change goes through dev → release/* → main like anything else.

## Related docs

- [`RELEASES.md`](./RELEASES.md): operational runbook (commands, paths, decision tables).
- [`RELEASES-PREFLIGHT.md`](./RELEASES-PREFLIGHT.md): pre-cut checklist gating the release-branch cut.
- [`README.md`](README.md): the router between the library and the CLI.
- [`.github/pull_request_template.md`](.github/pull_request_template.md): PR body structure with changelog sections.
