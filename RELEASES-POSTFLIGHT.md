<!-- Canonical version: 2026.12.11 (generic) -->
# Post-release verification: `xurl-rs`

Operational post-flight checklist. Runs **after** the `release/v<version> → main` PR merges and
`scripts/release/tag-release.sh` pushes the tags per [`RELEASES.md` § Tagging and
publishing](./RELEASES.md#tagging-and-publishing). Verifies that the tag-triggered pipeline landed cleanly across
`release.yml` → `homebrew-tap` → `finalize-release.yml`, and that the published artifacts resolve on the public
distribution channels.

Companion to [`RELEASES-PREFLIGHT.md`](./RELEASES-PREFLIGHT.md), which gates the release-branch cut. Both docs follow
the same go/no-go shape: every box is explicit, an unchecked or red item holds the next release (or motivates a hotfix).

## Quick start: run the automated gates

```bash
scripts/release/postflight.sh all
```

The script (`scripts/release/postflight.sh`) is a verbatim copy of the github-repo-setup skill's template and covers the
automatable post-tag gates: `release.yml` end-to-end, homebrew-tap dispatch, `finalize-release.yml` callback, GitHub
Release `make_latest` flip, crates.io publish verification, the library tag on the release commit, and the `main → dev`
backport check. Install-on-fresh-machine smokes (`cargo install`, `brew install`, `cargo binstall`) are documented but
not driven from the script: running them on the local dev machine pollutes its toolchain and doesn't actually exercise
the fresh-machine semantics. Drive those on a throwaway container or a sibling machine.

`--env staging|prod` is optional and defaults to `prod`. xurl-rs is a single-env CLI, so every gate behaves identically
and the flag can be ignored. No `scripts/release/surface-smoke.sh` is vendored (there is no deployed surface to smoke),
so under `all` the `surface-smoke` gate records a skip naming that, and run by name it fails for want of a script.

Sub-commands let you re-run one verification in isolation:

| Sub-command     | What it checks                                                                                                                                                                                                                         | Source of truth                                         |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| `release`       | The tag's pipeline concluded `"success"`: the `release.yml` run titled `Release vX.Y.Z`, which the tag's push dispatches onto `main`, or `release-lib.yml`'s run on an `xdk-rs-v*` tag                                                 | `gh run view`                                           |
| `tap`           | `brettdavies/homebrew-tap`'s `update-formula` run titled `Update xurl-rs to vX.Y.Z` ran SUCCESS; it lands the bump on the tap's `main`. SKIPs on a library tag                                                                         | `gh run list -R brettdavies/homebrew-tap`               |
| `finalize`      | `finalize-release.yml` callback ran in this repo (cross-repo dispatch loop closed). SKIPs on a library tag                                                                                                                             | `gh run list -e repository_dispatch`                    |
| `make-latest`   | GitHub Release `vX.Y.Z` is non-draft, non-prerelease, and `releases/latest` resolves to it. On an `xdk-rs-v*` tag the check inverts: latest must not be it                                                                             | `gh api /releases/latest`                               |
| `crates`        | `crates.io` shows the tag's crate at its version: `xurl-rs` for `vX.Y.Z`, `xdk-rs` for `xdk-rs-vX.Y.Z`                                                                                                                                 | `crates.io` index API                                   |
| `tags`          | `xdk-rs-vX.Y.Z` is on `vX.Y.Z`'s commit whenever the release moved `xdk-rs`'s version                                                                                                                                                  | `git rev-parse`, `cargo metadata`                       |
| `backport`      | the backport's own subject (`chore(release): sync dev after <tag>`) on `dev`'s first-parent history or a merged PR's title; for `xdk-rs-vX.Y.Z`, which the binary's backport carries, `dev` holding `main`'s `crates/xdk/CHANGELOG.md` | `gh pr list --base dev --state merged`, `git rev-parse` |
| `surface-smoke` | skips under `all` and fails by name: xurl-rs vendors no `surface-smoke.sh`                                                                                                                                                             | n/a                                                     |
| `all`           | every above                                                                                                                                                                                                                            | all of the above                                        |

The `tap` and `finalize` gates accept only downstream runs created at or after this tag's `release.yml` run, and SKIP
until that run exists: the tap repo is shared across every CLI, so a name-only match would return another release's runs
while this one is still queued. The `tap` gate also SKIPs when no workflow under `.github/workflows/` calls the
`rust-release.yml` reusable or sends `update-formula` itself: a repo that dispatches nothing to the tap would otherwise
pass on another CLI's formula bump. `release.yml` here calls the reusable, so the gate runs. It matches the tap's run by
its title, which names the formula and version and marks a rehearsal `(dry run)`, so neither a rehearsal nor another
formula's bump counts.

The `release` gate reads the run that releases the tag. The tag push's own run, titled `Dispatch vX.Y.Z`, builds
nothing; the gate skips while only that run exists, so run it again once the `Release vX.Y.Z` run has started. It fails
when the dispatch run failed with no run titled `Release vX.Y.Z` to read, pointing at
[`RELEASES.md` § When the dispatch job fails](./RELEASES.md#when-the-dispatch-job-fails).

Flags:

- `--env staging|prod`: target environment (default: `prod`); ignored here
- `--repo OWNER/REPO`: override the auto-detected nameWithOwner
- `--tap-repo OWNER/REPO`: override the homebrew-tap repo (default: `brettdavies/homebrew-tap`)
- `--tag vX.Y.Z`: override auto-detection (default: `v` plus the CLI crate's version in `crates/xurl-cli/Cargo.toml`,
  which `RELEASE_MANIFEST` in `scripts/release/release.env` names; falls back to the newest `v[0-9]*` tag). Required for
  a library release, whose tag is `xdk-rs-vX.Y.Z`
- `--crate NAME`: override the package the `crates` gate looks up (default: `xurl-rs` for a `v` tag, the package
  `RELEASE_MANIFEST` names; `xdk-rs` for an `xdk-rs-v*` tag, the member whose declared `tag_prefix` it carries)
- `--staging-url URL` / `--prod-url URL`: surface-smoke URLs. Leave them out: naming one tells `all` the repo has a
  surface, and with no `surface-smoke.sh` vendored the run fails

**The tag shape selects the release line.** `vX.Y.Z` is the CLI's and drives `release.yml`; `xdk-rs-vX.Y.Z` is the
library's and drives `release-lib.yml`. Every gate reads the tag and adjusts: `release` queries the right workflow,
`tap` and `finalize` SKIP on a library tag (nothing dispatches, nothing calls back), `make-latest` inverts (latest must
*not* be the library tag, because `make_latest: false` is permanent there), and `crates` looks up the member whose
declared `tag_prefix` the tag carries, failing a member-shaped tag no member declares rather than skipping the publish
check. Pass `--tag xdk-rs-vX.Y.Z` explicitly when verifying a library release, since tag auto-detection reads the CLI's
manifest.

## Checklist

Run once the tags are pushed.

- [ ] **`release.yml` green end-to-end.** The run is the one titled `Release vX.Y.Z`, which `gh run list --workflow
  release.yml --event workflow_dispatch --limit 3` lists. `gh run watch <id> --exit-status` then verify with `gh run
  view <id> --json conclusion --jq .conclusion` because the watcher exit code alone is not authoritative (a completed
  watcher is not a green watcher). Builds the seven cross-compile targets, publishes to crates.io via OIDC Trusted
  Publishing, and dispatches `update-formula` into the homebrew-tap. Run `scripts/release/postflight.sh release` for the
  automated check.
- [ ] **Homebrew-tap dispatch landed.** `gh run list -R brettdavies/homebrew-tap --limit 5` should show a recent `Update
  xurl-rs to v<version>` run SUCCESS. Its `land` job pushes the formula bump to tap `main` as one `chore(xurl-rs): bump
  to v<version>` commit, with no bottle: the formula installs this release's archives. Run
  `scripts/release/postflight.sh tap` for the automated check.
- [ ] **`finalize-release.yml` callback ran.** After the formula lands, the tap dispatches back to this repo and the
  callback flips the GitHub Release `make_latest: true`. Check `gh run list -e repository_dispatch --limit 3`; expect a
  `finalize-release` SUCCESS. Run `scripts/release/postflight.sh finalize` for the automated check.
- [ ] **GitHub Release marked latest.** `gh api repos/brettdavies/xurl-rs/releases/latest --jq .tag_name` returns
  `vX.Y.Z`, not the previous tag. Confirms `finalize-release.yml` actually flipped the flag. Run
  `scripts/release/postflight.sh make-latest` for the automated check.
- [ ] **`crates.io` shows the new version published.** `cargo search xurl-rs` lists the new version. Run
  `scripts/release/postflight.sh crates` for the automated index check.
- [ ] **`cargo install xurl-rs --version <new>`** on a clean environment resolves and runs. Drive on a fresh container
  or a sibling machine so the local `~/.cargo/bin` isn't polluted. Confirms the crates.io publish landed all package
  data and `cargo install` can reconstruct the binary from source.
- [ ] **`brew update && brew install brettdavies/tap/xurl-rs`** on a fresh prefix downloads this release's archive for
  the platform and `xr --version` reports the new tag. Drive on a throwaway prefix
  (`HOMEBREW_PREFIX=/tmp/brew-postflight-X brew ...`). Confirms the homebrew-tap end of the cross-repo dispatch chain
  landed cleanly and the archive matches the checksum the formula pins. The install compiles nothing and pours no
  bottle; the tap verified each archive against this release's attestation before it pinned the checksum, and the
  archive gate below repeats that check from outside CI.
- [ ] **`cargo binstall xurl-rs`** (without `--version`) resolves to the new tag and installs the matching prebuilt
  binary. Confirms the GitHub Release asset layout (binary + completions + licenses, expected archive naming) matches
  binstall's asset-resolution rules. Drive on a clean container.
- [ ] **A release archive verifies against its attestation.** `release.yml` verifies every published file in its
  `verify-attestations` job and withholds the Homebrew dispatch when one fails; this is the same check from outside CI.
  Download one archive of the release and run the commands below. The reusable workflow is the signer, so `--repo` alone
  fails; the `--signer-workflow` flag names it. The verdict is the exit status of `gh attestation verify`: 0 is a pass,
  and a pass prints nothing when stdout is not a terminal. The `--format json` form prints the signer workflow and the
  source commit, which must be the commit the last command prints for the tag. A failure with a green `release.yml`
  means the attestation jobs were skipped: check that `release.yml` still passes `attest: true` and grants
  `attestations: write`.

  ```bash
  gh release download v<X.Y.Z> --repo brettdavies/xurl-rs --pattern 'xurl-rs-x86_64-unknown-linux-gnu.tar.gz'
  gh attestation verify xurl-rs-x86_64-unknown-linux-gnu.tar.gz --repo brettdavies/xurl-rs \
    --signer-workflow brettdavies/.github/.github/workflows/rust-release.yml
  echo "verify exit=$?"
  gh attestation verify xurl-rs-x86_64-unknown-linux-gnu.tar.gz --repo brettdavies/xurl-rs \
    --signer-workflow brettdavies/.github/.github/workflows/rust-release.yml --format json \
    --jq '.[].verificationResult.signature.certificate | "signer=\(.buildSignerURI)\ncommit=\(.sourceRepositoryDigest)"'
  gh api repos/brettdavies/xurl-rs/commits/v<X.Y.Z> --jq .sha
  ```

- [ ] **Last-good identifier recorded.** Before the release goes live, note the three identifiers a rollback needs
  somewhere reachable under incident pressure: the previous crate version on crates.io (`cargo search xurl-rs`), the
  previous GitHub Release tag (`gh api repos/brettdavies/xurl-rs/releases/latest --jq .tag_name`), and the formula bump
  commit on `brettdavies/homebrew-tap` `main` (`git log -1 --format=%H -- Formula/xurl-rs.rb`). Commands are in
  [`RELEASES.md` § Rollback](./RELEASES.md#rollback).
- [ ] **Rollback path confirmed.** If this release is bad, roll back at the surface first (`cargo yank`, re-point
  `releases/latest`, revert the formula bump), then land a `fix` or `revert` through the normal `dev` to `release/*` to
  `main` flow so `main` reconverges with what is live.
- [ ] **Sync `dev` with the release** via the PR `scripts/sync-dev-after-release.sh` opens, merged to `dev`.
  `scripts/sync-dev-after-release.sh v<X.Y.Z>` cuts the branch, writes the released version into
  `crates/xurl-cli/Cargo.toml`, copies each crate's changelog from `main`, adopts the release-prep paths it discovers
  since the previous tag, refreshes every workspace member's `Cargo.lock` entry from the synced manifests, and opens the
  PR; merge it once CI is green. Contested paths, which `dev` also changed, are listed and left out unless named with
  `--only PATH` or taken with `--include-contested`; `--dry-run` previews what it adopts and withholds, with no branch
  ([`RELEASES.md` § After publish](./RELEASES.md#after-publish-sync-dev-with-the-release)). Keeps the next release's
  PREFLIGHT `diff-B` step quiet so a real missed change stands out instead of hiding in expected divergence noise.

  When the release moved `xdk-rs`, the same PR deletes each `required-update` entry in `crates/xdk/Cargo.toml` that the
  new `xdk-rs-v<X.Y.Z>` tag moves the baseline past ([`RELEASES.md` § After
  publish](./RELEASES.md#after-publish-sync-dev-with-the-release)); `scripts/release/preflight.sh api-contract` fails
  while one stands.

  The gate (`scripts/release/postflight.sh backport`) is signal-agnostic about which files moved: it looks for the
  subject the script gives the backport, `chore(release): sync dev after <tag>` (its PR title and squash commit) or
  `chore(release): backport <tag> artifacts to dev` (its commit), first on `dev`'s first-parent history, so a backport
  committed without a PR counts, then among merged PRs to `dev`. A feature PR that only mentions the version does not
  count. The binary's backport carries the library's changelog too, so for an `xdk-rs-vX.Y.Z` tag no backport names,
  the gate passes when `dev`'s `crates/xdk/CHANGELOG.md` equals `main`'s and fails when they differ. Its SKIP and FAIL
  name the sync command to run.

  ```bash
  scripts/sync-dev-after-release.sh v<X.Y.Z>
  ```

- [ ] **(Library release) Verify the `xdk-rs` tag separately, before the CLI's.** Run `scripts/release/postflight.sh
  --tag xdk-rs-v<X.Y.Z> all`. Expect `release-lib.yml` green, `tap` and `finalize` SKIPped, `releases/latest` still
  pointing at the CLI's tag, and the index showing `xdk-rs <X.Y.Z>`. Only then push the CLI tag; its `publish-crate`
  waits for the library's published version on crates.io. Then confirm the downstream surface: the documented `xdk` API
  compiles in a throwaway crate depending on `xdk-rs = "<X.Y.Z>"`, a human-driven check on a throwaway target. A release
  that does not move `xdk-rs` skips this row.

## Related docs

- [`RELEASES-PREFLIGHT.md`](./RELEASES-PREFLIGHT.md): pre-cut go/no-go checklist (runs BEFORE this one).
- [`RELEASES.md`](./RELEASES.md): operational runbook for the full release lifecycle.
- [`RELEASES-RATIONALE.md`](./RELEASES-RATIONALE.md): release-flow rationale.
