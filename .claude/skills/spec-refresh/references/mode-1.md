# Mode 1: a vendor-only refresh

A refresh is vendor-only when its diff holds only `crates/xdk/vendor/x-api-openapi.json`,
`crates/xdk/vendor/spec-metadata.json`, and `crates/xdk/vendor/README.md`, and nothing in either crate reads what
changed. The run decides every step itself;
a failed classification check moves the refresh to `references/mode-2.md`, and a stop condition ends the run
(`references/stops.md`).

## 1. Read the PR

Record the PR number, the "Drift detail" section, and the "Endpoint decisions" list from its body. The body's first line
is `<!-- spec-drift-runbook -->` while the drift workflow owns it.

## 2. Re-fetch upstream

X may have moved again since the workflow vendored. In a throwaway clone of `dev`, run `scripts/refresh-x-openapi.sh`,
which makes the same unauthenticated fetch the workflow makes, and compare the normalized specs:

```bash
cmp <(scripts/normalize-x-openapi.sh <fetched>) <(scripts/normalize-x-openapi.sh <the PR's crates/xdk/vendor/x-api-openapi.json>)
```

- **Equal:** go on.
- **Different:** never vendor by hand: the workflow owns the branch and signs its commits. Dispatch it on `dev`
  (`references/github.md` § Workflows), wait for that run to finish, and start again at step 1, since it rewrote the
  body. A dispatched run ignores the hold and starts no new task run.
- **The fetch fails twice, or the dispatched run fails:** stop with `spec-unconfirmed`.

## 3. Bring in `dev`

Merge `origin/dev` into `spec-refresh` with a merge commit. Never rebase, amend, or force-push: the workflow's commits
are signed. A conflict means the branch holds something a vendor-only head never should: stop with `merge-conflict`.

## 4. Classify

Every check must pass, or the refresh goes to Mode 2 at its § 1. When every check passes, each added operation takes
`decision` with the id of the entry that covers it, and every other drift item takes `no-change`: write the decision
record (`references/run-start.md` § The decision record).

- Build `crates/xdk` once with `dev`'s spec and once with the PR's, and compare `$OUT_DIR/auth_matrix.rs`,
  `vocabulary.rs`, and `streaming.rs` (find `OUT_DIR` under `target/debug/build/xdk-rs-*/out/`): byte-identical.
- Search `crates/` (`rg -F`) for each path, schema, property, parameter, and enum value the drift detail names as
  changed: nothing matches outside `crates/xdk/vendor/`.
- For each changed description, no help text, README line, or validation sentence repeats it. A description whose new
  text changes what a user would decide is code.
- Each added operation falls under a decision the body's "Endpoint decisions" list names, and
  `cargo nextest run -p xdk-rs --test all endpoint_decisions::` passes.
- `cargo nextest run --workspace --no-fail-fast` and `cargo test --doc --workspace` pass.
- `scripts/generate-response-schemas.sh` and `scripts/generate-completions.sh` leave the tree unchanged.

## 5. The changelog

Every refresh ships alone, so each takes its own bullets:

- `## Changelog (xurl-rs)` takes one `### Changed` bullet that the vendored spec moved: the upstream revision and date,
  and what the refresh changes for an `xr` user, such as the operations raw mode now reaches or that moved, or that
  nothing a command sends or reads changed. The bullet gives `--bump` an entry, so `xr` moves.
- `## Changelog (xdk-rs)` takes one `### Changed` bullet that `API_SPEC_SHA256` and `API_SPEC_DATE` follow the new
  content, with `API_SPEC_VERSION` when `info.version` moved.

Model the wording on the Changelog blocks in the squash message of the newest earlier vendor-only refresh in `git log`.
A vendor-only refresh is a patch of both crates.

## 6. The body

Rewrite the body to `.github/pull_request_template.md`, from its first line, `## Summary`, and keep the title phrase
"refresh vendored X API spec": the drift workflow finds the PR by it.

- Summary: the upstream revision, and for each change in the drift detail a "Reviewed, no change needed" bullet saying
  what would read it and why nothing does. The squash message of the newest earlier vendor-only refresh in
  `git log` is the model.
- The two Changelog blocks from step 5. Delete the empty `###` headings.
- Open decisions: `- None.` Reviews: none, because the PR changes no code; say so.

Scrub the body as `RELEASES.md` § Prose scrubbing says before saving it: its Changelog blocks become the changelogs.

## 7. Push, ready, and merge

1. Run `scripts/hooks/pre-push`, then push. A failed hook is a stop (`pre-push-failed`); never `--no-verify`.
2. Watch the required checks for `dev` (`references/github.md` § Checks). A check that fails is retried once when it
   failed for a reason outside the refresh, such as a runner that lost its connection; a second failure, or any failure
   the refresh caused, is a stop (`check-failed`).
3. Post `reconciled` with the decision record, then run `spec-refresh-hold.sh` again. On `state=needs-brett`, Brett
   paused the work while this run was under way: merge nothing, post `handed-off`, and end the run. Otherwise mark the
   PR ready and enable auto-merge. When it merges, post `merged`.

Merge in the same run that reconciled: a drift run that vendors newer content rewrites the body, and the hold keeps the
scheduled runs off the PR only while the run holds it.

## 8. Release

`references/release.md`. A release branch where only the vendored files conflict takes the refresh's side of them, and
the gates decide.
