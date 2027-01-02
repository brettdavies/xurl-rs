# Releasing one refresh

Every merged refresh ships alone, as at least a patch of `xr`, by cherry-picking its squash commit onto a branch cut
from `main`, since `dev` holds other unreleased work this release must not ship. This is `RELEASES.md` § "Exception:
cherry-pick" with the reason under § "Spec-refresh releases". Ship when the pick applies and every gate passes;
otherwise stop, and the refresh waits on `dev` for Brett's next normal release. Never rewrite a refresh to make it
apply to `main`.

```bash
R=brettdavies/xurl-rs
n=<the refresh PR>
sha=$(gh api "repos/$R/pulls/$n" --jq .merge_commit_sha)
```

## 1. Before cutting

- No open PR to `main` from a `release/*` branch of this repository but this refresh's own
  (`references/run-start.md` § Pending work). A PR from a fork does not count, whatever its branch name.
- `scripts/release/drift.sh` passes: `main` carries nothing `dev` never received, and the last release's backport has
  reached `dev`. A failure there is a stop (`release-gate-failed`).

## 2. Cut, pick, and version

```bash
git fetch origin --tags
git switch --detach origin/main
git cherry-pick "$sha"
```

- **Only vendored files conflict** (`crates/xdk/vendor/*`, when `main` lags `dev` by an earlier refresh): take the
  refresh's side, `git checkout "$sha" -- crates/xdk/vendor/`, and `git cherry-pick --continue --no-edit`. The gates
  decide whether `main` can take the newer spec.
- **Guarded paths conflict** (`docs/plans/` and the other paths `guard-main-docs` keeps off `main`): resolve them as
  `RELEASES.md` § "Cherry-pick conflicts on guarded paths" says.
- **Anything else conflicts:** `git cherry-pick --abort` and stop (`cherry-pick-conflict`). Likely files: an earlier
  unreleased refresh's `endpoint-decisions.json` entry, `crates/xdk/src/api/shortcuts.rs`,
  `crates/xurl-cli/src/cli/mod.rs`, the golden fixtures, and any file `dev` split or moved since the last release.

Then read the versions the picked PR's changelog blocks call for:

```bash
scripts/release/changelog.py --bump --crate xurl-rs --pr "$n"
scripts/release/changelog.py --bump --crate xdk-rs --pr "$n"
```

They must agree with these rules, or stop (`version-mismatch`): `xr` takes a minor when the refresh adds a command or
flag and a patch otherwise; `xdk-rs` takes a patch for its `API_SPEC_*` bullet, and moves its middle number for a break
X forced. With `--pr`, `--bump` reads `rust-version` from this branch, so a raise elsewhere on `dev` does not move it.

```bash
git switch -c "release/v$version-spec-refresh"
```

## 3. Version carriers and changelogs

Follow `RELEASES.md` § "Version carriers" steps 1 to 4 for both crates: the CLI's version, the library's version and the
workspace's bound on it, `cargo update -p xurl-rs -p xdk-rs`, and `scripts/generate-completions.sh`. Then write both
sections from the refresh alone:

```bash
scripts/release/changelog.py --from-dev-prs --crate xurl-rs --tag "v$version" --pr "$n"
scripts/release/changelog.py --from-dev-prs --crate xdk-rs --tag "xdk-rs-v$lib" --pr "$n"
```

Each new section cites #`$n` and no other PR; a section that cites another is a stop (`release-gate-failed`). Commit the
carriers, the lockfile, the completions, and both changelogs as one commit, `release: v<version>`.

## 4. Verify

Build the binary the gates read, then run the triple-diff of `RELEASES.md` § "Exception: cherry-pick" and the offline
gates by name:

```bash
cargo build --release --bin xr
export CHANGELOG_PRS="$n"
for gate in drift surface api-contract oauth2-interactive changelog-sections mechanics; do
  scripts/release/preflight.sh "$gate" || break
done
cargo publish -p xdk-rs --dry-run
scripts/hooks/pre-push
```

Check B of the triple-diff lists the files of every unreleased `dev` PR this release leaves behind. Those are the next
normal release's work; the picked PR's own files must not appear in it. Any failing gate is a stop
(`release-gate-failed`). Never run `preflight.sh all`, `smoke`, or `multi-app`, which send requests to X.

Gates a cloud session skips, and why:

- `smoke`, `multi-app`, the OAuth2 sign-in against X, installing a prior archive on a clean machine, and a token-store
  round trip on a fresh machine: each sends requests to X or needs a person.
- `oauth2-interactive`'s comparison with the previous release: it reads a Homebrew `xr`, which the session lacks, and
  skips that half unless `PREVIOUS_BIN_PATH` names one. The gate itself runs.
- The pre-push hook's Windows cross-clippy step, when the environment has no Windows target; CI's Windows check runs it.

## 5. The release PR

Push the branch and open the PR to `main` as a draft, titled `release: v<version>`. Its body's first line names the
refresh, `<!-- spec-refresh-release: #<n> -->`: the release workflow reads it, refuses a PR whose marker names no
refresh merged into `dev` from `spec-refresh`, and compares content. It refuses any change the refresh did not merge
into `dev` beyond the version lines of the carriers, the changelogs, and the completion scripts, and any change under
`.github/`, `scripts/`, or `.cargo/` or to the toolchain file even when the refresh made it (`RELEASES.md` §
`unexpected-files`). When the refresh changed one of those paths, stop (`release-gate-failed`) rather than open a PR the
workflow refuses.

After that line comes the template, filled the way #639's body is: the Summary names the versions and what the refresh
changes; both Changelog sections say "See `<crate>/CHANGELOG.md`."; Testing lists the gates that ran and the ones
skipped above. Record the last-good identifiers `RELEASES-POSTFLIGHT.md` asks for, so a rollback under `RELEASES.md` §
Rollback has its `PREV` at hand:

```bash
curl -fsS -A 'Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)' \
  https://crates.io/api/v1/crates/xurl-rs | jq -r .crate.max_stable_version           # previous crate version
gh api "repos/$R/releases/latest" --jq .tag_name                                        # previous GitHub Release
gh api "repos/brettdavies/homebrew-tap/commits?path=Formula/xurl-rs.rb&per_page=1" --jq '.[0].sha'   # formula commit
```

crates.io answers curl's default User-Agent with 403.

Scrub the body and both new changelog sections as `RELEASES.md` § Prose scrubbing says, with unslop's `scripts/score.py`
from the `agent-skills` checkout, and Vale pointed at the `.vale.ini` on the `agentnative-spec` checkout's `dev` branch,
which its default branch lacks. Fetch its rule packs first:

```bash
git -C <agentnative-spec> fetch origin dev && git -C <agentnative-spec> switch --detach FETCH_HEAD
vale --config <agentnative-spec>/.vale.ini sync
```

LanguageTool skips when it is unreachable. Fix a changelog finding in the refresh PR's body and regenerate, never in the
file.

Add the `spec-refresh-release` label. When every required check for `main` passes on the head, mark the PR ready and
post `release-pr` on the refresh PR. A check that fails is retried once for a cause outside the release; otherwise stop
(`check-failed`).

## 6. Trial or full

Read `SPEC_REFRESH_RELEASE` (`references/github.md` § Workflows). Unset or `trial` means trial.

**Trial.** Do not dispatch. Open an issue assigned to Brett, without `spec-refresh:needs-brett`, titled
`spec-refresh release ready: v<version> (#<release PR>)`. Its body names the release PR and the refresh, gives the one
command that finishes the release,

```bash
gh workflow run spec-refresh-release.yml --ref main -f pr=<release PR> -f manual=true
```

and says the next run backports the release once it publishes, so there is nothing else to run. Post `handed-off` on the
refresh PR and end the run. The next run waits while the release PR is open and finishes from § 7 once its tags exist.

**Full.** Run `spec-refresh-hold.sh` again. On `state=needs-brett`, Brett paused the work while this run was under way:
dispatch nothing, post `handed-off`, and end the run. Otherwise dispatch `spec-refresh-release.yml` for the release PR
(`references/github.md` § Workflows) and post `dispatched`. Watch its run. It merges the PR, tags, and starts the
release chain, or it refuses or fails: then it has commented on the release PR and opened an issue labeled
`spec-refresh:needs-brett`, and the run stops (`release-workflow-failed`), naming that issue rather than opening
another. A refusal with the code `needs-brett` opens no issue, since a hold is already open: post `handed-off` and end
the run. A tagging step that meets busy runners tries three times, five minutes apart, so it can wait about ten minutes.

## 7. Publish

Tags pushed start `release.yml` and `release-lib.yml`, the tap's `update-formula`, and `finalize-release`, which flips
the release to latest. Wait for each, then run postflight with the REST front, every gate but `backport`:

```bash
for gate in release tap finalize make-latest crates tags; do
  PATH="$PWD/scripts/release/rest-gh:$PATH" scripts/release/postflight.sh --tag "v$version" "$gate"
done
PATH="$PWD/scripts/release/rest-gh:$PATH" scripts/release/postflight.sh --crate xdk-rs --tag "xdk-rs-v$lib" release
```

A red link is a stop (`tag-chain-red`). Postflight skips a link that has not started or finished yet. A skipped link
waits while the link before it runs: the tag push for `release.yml` and `release-lib.yml`, `release.yml` for the tap's
`update-formula` and `crates`, and `update-formula` for `finalize` and `make-latest`. It is red when its workflow is not
active (`gh api "repos/$R/actions/workflows/release.yml" --jq .state`, and the same for `release-lib.yml`), or when it
still skips 30 minutes after the link before it finished. When `finalize` and `make-latest` pass, post `published`. A
run that must end before the chain finishes posts `handed-off`; the next run resumes here.

## 8. Backport and release the hold

```bash
PATH="$PWD/scripts/release/rest-gh:$PATH" scripts/sync-dev-after-release.sh "v$version"
```

It opens `chore(release): sync dev after v<version>` to `dev`. Mark it ready if it is a draft, enable auto-merge, and
wait for it to merge; a failure there, including contested paths the script will not adopt alone, is a stop
(`backport-failed`). Then:

1. `PATH="$PWD/scripts/release/rest-gh:$PATH" scripts/release/postflight.sh --tag "v$version" backport` passes.
2. Post `backported`, then `released`, on the refresh PR, and remove its `spec-refresh:agent-running` label.

The backport's subject is the boundary the changelog generator reads, so the next release's window opens after it.
