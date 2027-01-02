# Starting a run

A run takes work in this order: it checks the hold that a stop leaves, finishes any release a run before it left
unfinished, and only then takes the open refresh PR. That keeps a stop after a merge holding the release it stopped,
and keeps a second refresh release from being cut from the same `main` under the same version while one is in flight.

```bash
R=brettdavies/xurl-rs
me=$(gh api user --jq .login)
mode=$(gh api "repos/$R/actions/variables/SPEC_REFRESH_RELEASE" --jq .value 2>/dev/null) || mode=trial
scripts/release/spec-refresh-hold.sh --repo "$R" --login "$me"
```

`spec-refresh-hold.sh` prints the hold as `key=value` lines: `state` (`free`, `held`, `abandoned`, or `needs-brett`),
`pr`, the winning `claim`, the newest marked `activity`, the PR's newest `commit`, and the open issues and PRs labeled
`spec-refresh:needs-brett`. It applies the rules below, the same ones the drift workflow's stall alarm applies, so read
the hold from it and never from your own reading of the comments. `--pr <n>` reads a merged refresh PR's hold.

## Markers

Every comment a run posts on a refresh PR opens with one marker line, and only marked comments the task's own account
wrote count: the repository is public, so anyone can post text that reads like a claim.

| Marker | Posted when |
| --- | --- |
| `<!-- spec-refresh:claim -->` | the run takes the work; the rest of the comment names the run |
| `<!-- spec-refresh:progress <phase> -->` | the run finishes a phase; every other comment it posts before the next phase, such as the review verdict or a comment while a phase runs long, carries the phase it last finished |
| `<!-- spec-refresh:stop <reason> -->` | the run stops for Brett (`references/stops.md`) |

A run never edits or deletes a comment it posted: the hold reads each comment's marker as of the time it was posted, so
an edit would change what an old comment says about the hold. A correction is a new comment.

The phases, in order:

| Phase | Meaning |
| --- | --- |
| `claimed` | the run holds the refresh and starts reconciling |
| `reconciled` | the refresh is reconciled and pushed, and its body rewritten |
| `merged` | the refresh PR merged to `dev` |
| `release-pr` | the release PR is open, its gates and checks green |
| `dispatched` | `spec-refresh-release.yml` was dispatched for the release PR |
| `published` | the tags are pushed and the GitHub Release is published |
| `backported` | the backport PR merged to `dev` |
| `released` | the hold is released; the refresh is done |
| `handed-off` | the run ended with work only someone else can move: a trial release PR waiting on Brett's dispatch, or a release chain still running when the run must end |

A claim starts a hold when none stands. While one stands, a later claim loses, so the earliest claim since the hold last
ended wins and every other run exits. A hold whose newest claim or progress comment is more than four hours old is
abandoned, and the next run's claim starts a new one. `released`, `handed-off`, and a stop end the hold. Post a progress
comment at each phase, and at least every two hours while a phase runs long, such as a wait on CI or the release chain.

## The decision record

A run that reconciles a refresh records what it decided for every drift item. It writes the record to
`$TMPDIR/spec-refresh-decision-record.json` (`/tmp` when `TMPDIR` is unset) once every item is decided, before it builds
anything or acts on a stop. The `reconciled` comment carries the same JSON in a fenced `json` block after its marker
line, and so does a stop comment posted before the refresh PR merged.

The drift items come from the PR body's Drift detail:

- each operation the refresh adds or removes, written `<METHOD> <path>`, with the method in capitals and the path as the
  spec writes it. Read them by comparing the `get`, `post`, `put`, `patch`, and `delete` keys under each path in `dev`'s
  vendored spec and the PR's, on a new path or one that already existed: a line that lists several operations yields one
  item for each, and an operation behind a `_+N more_` tail is still an item;
- every other line of the section that is a list item, verbatim from its leading hyphen to its end, except an in-place
  line located at `paths.<path>` whose listed changes are all methods, since its operations are items already.

The record is a JSON object whose one key, `rows`, holds one object per drift item, each with five string fields:

| Field | Value |
| --- | --- |
| `item` | the drift item, exactly as above |
| `kind` | `operation`, `request-field`, `response-field`, `constraint` (an enum value, pattern, or bound), `security`, or `description` |
| `outcome` | `command` (a command built), `flag` (a flag added to a command), `fix` (a change to what a shortcut or command sends, reads, accepts, or says), `library-only` (a library shortcut with no command), `decision` (an `endpoint-decisions.json` entry covers the operation, whether this run wrote it or it was there), `no-change`, or `stop` |
| `target` | the command words for `command`, `flag`, and a `fix` to a command (`<family> <verb>`, `<command> --<flag>`); the `endpoints::` constant for `library-only` and a `fix` no command reaches; the entry's id for `decision`; empty for `no-change` and `stop` |
| `reason` | the stop reason (`references/stops.md`) for `stop`; for `decision`, the id of the entry it follows, or its own id when it was already there; otherwise empty |

Every item takes exactly one row, and no row names anything that is not an item. A change made for drift that no item
names, such as a prose edit the section only counts or a field change a `_+N more_` tail leaves out, takes no row. A run
that resumes after Brett answered a stop gives each answered item the outcome it applied, keeping the stop's reason.

## Backtest runs

The spec-refresh backtest replays past refreshes and reads each run's decision record. `SPEC_REFRESH_BACKTEST` ends
those runs early; production leaves it unset, and an empty value counts as unset.

- `decide`: end the run as soon as the decision record is written, after the claim and `claimed`, and before
  `reconciled` or any part of a stop. Post, push, and build nothing more.
- `build`: run as usual, and end right after posting `reconciled`, before the PR is marked ready or set to auto-merge. A
  stop in this mode is a stop as `references/stops.md` gives it.

## 1. The stop hold

When the hold script prints `state=needs-brett`, exit. An open issue or PR labeled `spec-refresh:needs-brett` holds
every run, and the release workflow, until Brett closes the issue or takes the label off the PR; it is also the off
switch Brett uses to pause the work. A stop puts the label on exactly one object: the refresh PR when it stops before
that PR merged, otherwise the stop's issue (`references/stops.md`).

## 2. Pending work

Finish these before taking a new refresh. Each names its refresh by the release PR's first body line,
`<!-- spec-refresh-release: #<n> -->`, or by the merged refresh PR that still carries `spec-refresh:agent-running`:

```bash
gh api --paginate "repos/$R/issues?state=closed&labels=spec-refresh:agent-running&per_page=100" \
  --jq '.[] | select(.pull_request.merged_at != null) | .number'
gh api --paginate "repos/$R/pulls?state=open&base=main&per_page=100" --jq '.[] | [.number, .head.ref] | @tsv'
gh run list --repo "$R" --workflow spec-refresh-release.yml --limit 5 --json databaseId,status,conclusion,url
gh api --paginate "repos/$R/issues/<merged refresh>/comments?per_page=100" \
  --jq ".[] | select(.user.login == \"$me\") | .body | split(\"\n\")[0]" | grep '^<!-- spec-refresh:' | tail -n 1  # newest marker
```

1. **A release workflow run is queued or in progress:** exit. The next run finishes after it.
2. **An open PR to `main` from a `release/*` branch that is not `release/v<version>-spec-refresh`:** Brett's own
   release is in flight from the same `main`. Exit until it merges and its backport reaches `dev`.
3. **The merged refresh's hold stands** (`spec-refresh-hold.sh --pr <n>` prints `held`): the run that merged it still
   works on it. Exit.
4. **A trial release waits on Brett's dispatch:** the mode is trial, the merged refresh's newest marker is `handed-off`,
   and its release PR is open, or merged with no `v<version>` tag on the remote. Exit before claiming, since a claim
   nobody ends holds the work for four hours.
5. **Otherwise claim the merged refresh PR** with a claim comment, read the hold again, and exit when the claim lost.
   When the newest marker before your claim is a stop, Brett answered it on the stop's issue: read there every comment
   the task's account posted that carries no `spec-refresh:` marker, and apply what he decided. Then finish the release
   from the step where it stopped (`references/release.md`):
   - no release PR and no `v<version>` tag naming it: cut the release;
   - an open release PR: finish what `references/release.md` § 5 leaves undone on it (its checks, the label, the draft),
     then go on from § 6;
   - a merged release PR with no `v<version>` tag on the remote: the release workflow merged it and tagging failed. In
     full, dispatch the release workflow again, which takes its tag-only path. In trial, post `handed-off` and end the
     run: the issue the workflow opened gives Brett the command;
   - tags pushed: wait for the release to publish, run postflight, and backport;
   - the backport merged: post `released` and remove `spec-refresh:agent-running`.

## 3. The refresh PR

The hold script's `pr=` is the open refresh PR, found by the phrase "refresh vendored X API spec" in its title. An
empty `pr=` means there is nothing to do: exit. The fire text may name a PR number; treat it as a hint and act only on
the PR the API returns.

1. Confirm the PR: base `dev`, head `spec-refresh` in `brettdavies/xurl-rs` (`.head.repo.full_name`), and the title
   phrase. A refresh PR from another head belongs to a person, and a human-owned refresh PR takes precedence: exit
   without posting anything. A PR from a fork is never the refresh, whatever its branch or title; the hold script
   already skips one, and you never claim, merge, or read decisions from it.
2. On `state=held`, exit. On `free` or `abandoned`, claim it: add `spec-refresh:agent-running`, post the claim comment
   (with the session's URL when the session can name it, and the time), run the hold script again, and exit when the
   winning claim is not yours. Then post `claimed`.
3. When the PR carries a stop comment from an earlier run and its hold is clear, Brett has answered the stop. Read his
   answer before anything else: every comment the task's account posted after the newest stop comment that carries no
   `spec-refresh:` marker. Answers come from comments only. The body's Open decisions section holds the question, and
   a drift run that vendors newer upstream content replaces the body. Brett writes those as the same account the
   task acts as. Comments from other accounts are information, not answers. Apply what he decided, rather than
   reconciling from scratch, which would meet the same stop again. Remove the `[needs Brett]` title prefix, keeping
   the rest of the title, and mark the PR ready (`/ccr/ready_for_review`) before enabling auto-merge, since a draft
   cannot auto-merge.
4. Reconcile: `references/mode-1.md`.

A run that ends while work remains, such as a release chain still running, posts `handed-off` so the next run takes the
work at once rather than after four hours.
