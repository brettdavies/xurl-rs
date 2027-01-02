# Stops

A stop hands the refresh to Brett: the run leaves everything where Brett can see it, holds every later spec-refresh run
until he clears it, and ends. It merges nothing after the stop. The reasons form a closed set; each stop's marker and
issue title carry one.

## The stop conditions

| Reason | Condition | Why |
| --- | --- | --- |
| `new-family` | An added operation needs a new command family | A family is a design Brett makes |
| `missing-credential` | An operation needs a scope, credential, or client flow `xr` lacks | Only Brett can get a scope or a client flow from X |
| `live-session` | An operation starts a broadcast or a call, acts inside a live one, or changes who is on air (inviting or removing a co-host, putting a speaker on air), even when it reads as creating a resource or as roster admin; a host's standing chat settings are admin | `AGENTS.md` § "Command grammar" |
| `decision-needed` | A decision outside the precedent rule (`references/mode-2.md` § Agent-written decisions), an added operation that would stay a library shortcut with no command, a decision that would change, or a trigger that fired | Brett decides every endpoint without a precedent |
| `unforced-contract-change` | A change renames, retypes, or removes an `xr` contract surface or an `xdk-rs` public item that X did not force | `RELEASES.md` § Versioning |
| `break-without-replacement` | X forces an `xdk-rs` break and no replacement API exists | With a replacement, the run ships the break as a minor of `xdk-rs` |
| `rename-old-still-arrives` | X renames a field while the old one still arrives | `RELEASES.md` § "X API changes" reads both spellings |
| `outside-surfaces` | A fix touches files outside the refresh's surfaces, or a dependency (`Cargo.lock`) | A scope grant or a dependency is Brett's call |
| `live-check-needed` | Only a check of X's live behavior would decide the change | The X API is pay-per-use |
| `live-sign-in` | A live sign-in is needed to confirm a scope | It needs Brett at a browser |
| `allowed-divergence` | A typed response seems to need an `ALLOWED_DIVERGENCES` entry | That list has never held one |
| `retired-shortcut` | A shortcut's path left the spec and X names no new one | Retiring a command is a contract change |
| `spec-unconfirmed` | `refresh-x-openapi.sh` fails twice, or a dispatched drift run fails | The spec cannot be confirmed |
| `merge-conflict` | Merging `origin/dev` into `spec-refresh` conflicts | A vendor-only head never conflicts on code, so the branch holds something it should not |
| `pre-push-failed` | `scripts/hooks/pre-push` fails | Never `--no-verify` |
| `check-failed` | A required check fails twice, or once for a cause the change made | CI is the gate of record |
| `review-unresolved` | A P0 or P1 review finding survives one fix round | One review round, a second only for P0 or P1 |
| `cherry-pick-conflict` | The refresh's squash commit does not apply to `main` beyond the vendored files and guarded paths | The refresh waits for Brett's next normal release |
| `release-gate-failed` | `drift.sh`, the triple-diff, or an offline preflight gate fails | Brett's rule for unattended releases |
| `version-mismatch` | `--bump` computes a version the bump rules do not give | `references/release.md` § 2 |
| `release-workflow-failed` | `spec-refresh-release.yml` refused or failed | The workflow has already commented and opened an issue |
| `tag-chain-red` | A link of the release chain fails after the tags are pushed | Postflight's gates |
| `backport-failed` | The backport cannot open or merge | `dev` must carry the release before the next one |
| `skill-missing` | The task's clone has no `.claude/skills/spec-refresh/SKILL.md` | The task's prompt stops on it rather than improvising |

The decision guide's stop "an `xdk-rs` break X forced" stands only without a replacement API, and its "a decision
outside the precedent rule" does not cover a decision that matches a precedent: the run makes those.

## What a stop does

Before the refresh PR merged, decide every drift item before acting on any stop, so the record holds a row for each
(`references/run-start.md` § The decision record). A stopped item takes `stop` and its reason. An item the stop leaves
undecided, such as every item when the spec cannot be confirmed, takes `stop` and the same reason. Write the record,
then act on the stop.

Write one message, used for the comment and the issue, that gives in order:

1. **The reason and the values behind it:** the reason code, what the run read or ran, and the error or finding.
2. **What the run left done**, so Brett knows what not to redo: merged to `dev` at a commit, release branch pushed,
   release PR open, tags pushed, release published, backport PR open.
3. **The question and the recommendation**, grounded in the precedent the run followed.
4. **The next step:** how to answer, which is a reply comment on the refresh PR, or on the issue once that PR has
   merged (a later drift run can rewrite the PR body, so an answer written there can be lost); how to clear the hold;
   and how to start the next run at once (the task's run-now control at claude.ai/code/routines, or the fire command in
   `references/task-setup.md`) rather than wait for the six-hourly schedule. Exactly one object carries the hold, and
   the message names it: before the refresh PR merged, remove `spec-refresh:needs-brett` from the PR, and closing the
   issue alone changes nothing; after, close the issue.

Then, **before the refresh PR merged:**

1. Add the question and recommendation under the PR body's Open decisions section.
2. Turn the PR into a draft (`/ccr/convert_to_draft`), and cancel its auto-merge if one is pending.
3. Swap `spec-refresh:agent-running` for `spec-refresh:needs-brett` on the PR.
4. Post the message as a comment opening with `<!-- spec-refresh:stop <reason> -->`, with the decision record after it.
5. Prefix the PR's title with `[needs Brett]`, keeping the rest: the drift workflow finds the PR by its title phrase.
6. Open an issue titled `spec-refresh stop: <reason> (#<refresh PR>)`, assigned to `brettdavies`, with the same
   message and without `spec-refresh:needs-brett`: the PR's label is the hold, and the issue is the notice.

**After the refresh PR merged**, a closed PR is no longer read, so the issue carries the hold:

1. Post the message, opening with the stop marker, on the merged refresh PR and on the open release PR, if any, and
   prefix both titles with `[needs Brett]`.
2. Leave the release branch, the release PR, and any pushed tags as they are.
3. Open the issue as above, labeled `spec-refresh:needs-brett`. For `release-workflow-failed`, the workflow opened it
   already: name it in the comments rather than open another.

The task acts as Brett's account, and GitHub sends no notification for a user's own activity, so the `[needs Brett]`
title is how a stop reaches him: it shows in his pull request list.

## After Brett clears it

The run that takes the work next reads his answer first, on the refresh PR or, after that PR merged, on the stop's issue
(`references/run-start.md` §§ 2 and 3), applies it, removes the `[needs Brett]` prefix from every title it added it to,
closes the stop's issue if it is still open, and finishes the pending work.
