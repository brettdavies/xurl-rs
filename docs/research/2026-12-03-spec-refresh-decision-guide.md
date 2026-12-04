# Spec-refresh decision guide

How spec-refresh PRs in `brettdavies/xurl-rs` are triaged, decided, and released, written as rules an unattended agent
follows to reconcile a refresh PR and ship it with no person in the loop. It is the source for the agent runbook that
`scripts/open-spec-refresh-pr.sh` writes into each refresh PR body and for a dedicated skill.

Evidence runs through 2026-12-03, with `dev` at `9db9fe10`. Every rule carries its evidence and one of these labels:

- **[B]**: Brett stated it, in a prime-session turn or an answer to a question the prime asked.
- **[A]**: an agent or the prime proposed it, and Brett accepted it.
- **[D]**: the prime decided it under Brett's standing delegation of 2026-11-26 ("run both unattended i will not be here
  to.answer or approve"), and Brett has not reviewed it.
- **[I]**: my inference from the record; nobody stated it.

The rules do not restate AGENTS.md § "Spec-refresh PRs", § "Adding a command family", or § "Command grammar". They add
to those sections or correct them.

## 1. Summary

- Of the 25 refresh PRs from #124 to #692, 14 changed only the three vendored files, 2 added only an
  `endpoint-decisions.json` entry (#532, #573), and 9 changed code
  (#252, #366, #409, #474, #523, #547, #552, #563, #583). Since 2026-11-21 every refresh has been vendor-only
  (#604, #626, #630, #638, #692).
- A refresh is vendor-only when nothing in either crate reads what changed. The proof is three checks: the generated
  auth matrix, vocabulary, and streaming tables are byte-identical under the old and new spec. No changed name appears
  under `crates/`. Every added operation falls under an existing decision.
- Code was needed for six kinds of drift. An added operation in a family `xr` has. A new request field on an endpoint a
  shortcut sends. A response field X stopped sending. An enum value or input pattern a shortcut checks. A security list
  change on a shortcut's endpoint. A description that `xr` help repeats or that changes what a user would do.
- Brett made or approved every entry in `endpoint-decisions.json`. Agents proposed entries and never decided one alone.
  Section 4 proposes the rule under which an agent may write an entry itself.
- The deciding test across all 20 decisions: `raw-only` when `xr` already serves the need (a second path, a batch of
  one, a niche read, a stream, or output that would leak a credential). `not-supported` when the capability needs
  something `xr` does not hold or drive (XChat keys, a live audio socket, an encoder going live).
- A vendor-only refresh takes one `### Changed` bullet in the `xdk-rs` block, unless an unreleased refresh already
  records the spec moving. What the `xurl-rs` block holds is contested: AGENTS.md says empty (#458, 2026-10-30),
  but #638 (2026-11-26) added a bullet. `tag-release.sh` always tags a new `xr` version, so a release made of one
  vendor-only refresh needs that bullet to compute a version.
- Bumps follow Brett's 2026-11-26 rule, "minors if new command. patch if raw". An `xdk-rs` break moves its middle number
  (#409, #523). An `xr` contract change that X forced was filed as `### Fixed`, never as a break (#409, #523, #547).
- No release has been cut by cherry-pick. 4.9.1 shipped #638 alone because `main` and `dev` were identical before it.
  Releasing one refresh out of a `dev` that holds other unreleased work has no precedent, and the changelog tooling does
  not yet support it (section 7, Q3).
- Agents stopped correctly for:
  - an added operation no decision covered (#532, #573);
  - an `xr` contract call between Breaking and Fixed (#523, #547);
  - a scope X refused (#583);
  - a command inside a live session (#409).

  The one place an agent should have stopped and did not: the first #409 slot pushed with `--no-verify`.
- Four pieces of guidance are stale:
  - runbook step 5 permits live API calls, which Brett's pay-per-use rule forbids;
  - the runbook routes the bump classification and every decision to a person;
  - AGENTS.md's `xurl-rs` changelog rule contradicts #638 and the release tooling;
  - RELEASES.md tells a cherry-pick release to build its changelog from every unreleased `dev` PR.

## 2. Mode 1: vendor-only refresh

The PR diff holds only `crates/xdk/vendor/x-api-openapi.json`, `crates/xdk/vendor/spec-metadata.json`, and
`crates/xdk/vendor/README.md`, and stays that way. The agent decides every step below itself. A stop condition hands the
PR to Mode 2 or to Brett.

1. **Read the PR.** The base is `dev`, the head is `spec-refresh`, and the title carries "refresh vendored X API spec".
   Record the drift detail, the "Endpoint decisions" list, and the PR number. Stop if the head is not `spec-refresh` or
   the title lacks the phrase: a human-owned refresh PR takes precedence (CONCEPTS.md § "Refresh PR").
2. **Re-fetch upstream.** In a throwaway clone, run `scripts/refresh-x-openapi.sh`. It makes the same unauthenticated
   fetch the daily workflow makes, not an API call. Compare `scripts/normalize-x-openapi.sh` output for the fetched file
   and the PR's file.
   - Equal: go on.
   - Different: never vendor by hand, because the workflow owns the branch and signs its commits. Run
     `gh workflow run spec-drift.yml --ref dev`, let it finish, and start again at step 1. It rewrites the body. [I]
     Evidence: #552 found more drift at re-vendor; #539 kept a re-vendor whose only change was the date; the 07:40Z run
     on 2026-11-20 replaced #583's body (slot 583c).
3. **Merge `origin/dev` into `spec-refresh`** with a merge commit. Never rebase, amend, or force-push: the workflow's
   commits are signed. [D] All six briefs since #583; precedent merges 151179f (#583), 58db274 (#604), d6fec66 (#630).
4. **Classify.** Every check must pass, or the refresh goes to Mode 2.
   - Build `crates/xdk` once from `dev`'s spec and once from the PR's spec. Compare `$OUT_DIR/auth_matrix.rs`,
     `vocabulary.rs`, and `streaming.rs`: they are byte-identical. Precedent: #604, #626, #638.
   - Search `crates/` (`rg -F`) for each changed path, schema, property, parameter, and enum value the drift detail
     names: nothing matches outside the vendored files. Precedent: #692, #539, #638.
   - For each changed description, check that no help text, README line, or rule sentence repeats it. A description
     whose new text changes what a user would decide is code (#552 block and unblock).
   - Each added operation falls under a decision in "Endpoint decisions", and `endpoint_decisions.rs` passes.
     Precedent: #638 (xchat), #604 (activity).
   - `cargo nextest run --workspace --no-fail-fast` and `cargo test --doc --workspace` pass.
   - `scripts/generate-response-schemas.sh` and `scripts/generate-completions.sh` leave the tree unchanged.
5. **Decide the Changelog** by section 5. In short: one `xdk-rs` `### Changed` bullet unless a `dev` PR since the last
   `xdk-rs-v*` tag records the spec moving; for `xurl-rs`, see section 7, Q1.
6. **Rewrite the body** to `.github/pull_request_template.md`, starting at `## Summary`, and keep the title phrase.
   - For each change in the drift detail, a "Reviewed, no change needed" bullet saying what would read it and why
     nothing does. The model is #539's or #604's body.
   - Open decisions: `- None.`
   - Reviews: none, because the PR changes no code, and the body says so (#604, #626, #630, #638, #692).
   - Save the final body to `.context/pr<N>-body-final.md` in the prime checkout. A workflow run that vendors newer
     content replaces it, and the PR's edit history is the only other copy (slot 583c, 2026-11-20).
7. **Push, mark ready, and merge.** Push through the pre-push gate (never `--no-verify`). Watch CI and the
   `Changelog bump` run the body edit requeues, then mark the PR ready.
   - Merge to `dev` by squash once every check is `SUCCESS` or a path-scoped `SKIPPED`.
   - Merge before the next 09:00Z run when possible. A run with new content rewrites the body; a run without new content
     leaves an agent-owned body alone (`open-spec-refresh-pr.sh`). [D] The prime merged #604, #626, #630, #638,
     and #692.
8. **Release** by section 6's procedure for "only the refresh". Mode 1 differs only in two places. No review runs. A
   release branch where only the three vendored files conflict is resolved by taking the refresh's side of those three
   files (`git checkout <squash-sha> -- crates/xdk/vendor/`), then running every gate. [I] These are whole-file
   artifacts, and the gates catch a `main` that cannot take the newer spec.

**Stop conditions in Mode 1** (each sends the PR to Mode 2, or stops and alerts):

- A classify check in step 4 fails: go to Mode 2.
- `refresh-x-openapi.sh` fails twice, or the workflow run fails: stop and alert. The spec cannot be confirmed.
- The merge of `origin/dev` conflicts: stop and alert. A vendor-only head never conflicts on code, so a conflict means
  the branch holds something it should not. [I]
- A required check fails for a reason that is not flaky, or fails twice: stop and alert.

## 3. Mode 2: refresh that needs code

The steps add to Mode 1's steps 1 to 3 and replace steps 4 to 8.

1. **Steps 1 to 3 of Mode 1.**
2. **Map every change to what reads it**, with the step 4 checks. List each one as "builds", "fixes", "documents", or
   "no change needed". A slot that sent this map to the prime before building drew no corrections (#563 sent the clip
   flag design first; #573 sent its no-command recommendation first). [A]
3. **Judge each added operation** by section 4's rubric. Build each one that fits through every surface in AGENTS.md §
   "Adding a command family". For one that does not, write or propose the decision as section 4's rule says.
4. **Reconcile X's changes to existing surfaces.** Run them in this order:
   - **Renames and removals of what a shortcut sends** (an enum value, a parameter, a pattern): change the request so
     the call X now accepts goes out. File it under `### Fixed` in each crate whose behavior changed. Precedent: #547
     sent `###` lines as `header-two` and filed it as Fixed in both crates, proposed under its Open decisions and merged
     as written. #552 widened two validators, Fixed in both crates.
   - **A response field X stopped sending:** remove it from the typed response, which is an `xdk-rs`
     `### Breaking changes` bullet with before and after code. The `xr` output change is `### Fixed`. Precedent: #523
     removed `StreamSource::stream_key` (Brett: "Yes: sources stream-key", "Minor, rides 4.6.0") [A]. #409 moved the
     stream-source types to the field names X renamed them to (`rtmp_region` to `region`) the same way, Breaking in
     `xdk-rs` and Fixed in `xr`. RELEASES.md § "X API changes" says to read both spellings and deprecate. That applies
     only while X still sends the old name; in #409 and #523 X sent only the new shape, and no refresh has met the other
     case. [I]
   - **An added response field:** leave it out unless a command shows it. It lands in the type's unknown-field capture.
     Precedent: #474 `User.receives_your_chat`, where Brett said "Leave it out" [B]. The reason: `User` is not
     `#[non_exhaustive]`, so adding a field breaks `xdk-rs` (agent reasoning, accepted).
   - **A bound X raised or lowered:** move the constant and let `spec_bounds` hold it. Precedent: #474 raised
     `POST_MEDIA_MAX` from 4 to 20, filed as Fixed; #481 added the bounds walk.
   - **A security list change on a shortcut's endpoint:** change the row in `accepted_auth.rs` and the `--auth` help. It
     is `### Added` (#583 `search-users` bearer).
   - **Operations X re-publishes away:** if code built for an added operation loses that operation in a later re-publish
     before merge, remove the code. Precedent: #409's profile and settings commands, removed after X's re-publish
     dropped them [A].
5. **Auth matrix and shortcut templates.** A build panic names a `SHORTCUT_TEMPLATES` row whose path left the spec.
   Repoint the row and the shortcut to the path X names now. If X names none, treat the shortcut as retired and stop
   (step 10). The matrix only covers paths a template names (`emit_auth_matrix`, confirmed on #626), so a security
   change on a path with no template changes nothing in `xr`.
6. **`ALLOWED_DIVERGENCES`** in `crates/xdk/tests/all/spec_types_validation.rs` is empty and has never held an entry. Do
   not add one. A typed field the spec renamed or removed is reconciled in the type, as #523 did. A case where X sends a
   field its spec does not declare is a stop (section 7, Q6). [I]
7. **Regenerate** schemas and completions, run `cargo fmt`, and re-bless only the golden fixtures a surface in AGENTS.md
   says moved.
8. **Docs.** Update `crates/xurl-cli/README.md`, which every code-changing refresh since #547 edited, plus help text,
   `examples.rs`, and `KNOWN_DIFFERENCES.md` when a scope or behavior differs from Go `xurl` (#583's `media.library`
   lines). Runbook step 7 names only the root `README.md` and `AGENTS.md`.
9. **Reviews.**
   - One `/compound-engineering:ce-code-review` round as its own Opus process from a throwaway clone of the pushed head,
     with the token store at a scratch path and the API, token, and authorize URLs at a closed port.
   - Add `/devex-review` when a command, flag, help text, or envelope changed.
   - Fix every finding in scope. Post each verdict as a PR comment.
   - Precedent: #583 rounds 1 and 2 (code review "Ready with fixes" and "ready to merge"; devex 7/10 and then 8/10). [D]
     The brief standard since #583.
10. **Stop before building** in any case of section 6. Stopping leaves the PR open on `dev` as a draft, with the
    question and a recommendation under Open decisions, and the agent alerts Brett.
11. **Body, push, ready, and merge to `dev`:** Mode 1 steps 6 and 7. Changelog by section 5.
12. **Release only the refresh, by cherry-pick** (Brett's instruction for this guide, 2026-12-03 [B]):
    1. Run `scripts/release/drift.sh`, fetch, and cut `release/v<version>-spec-refresh` from `origin/main`.
    2. Run `git cherry-pick <squash-sha>` for the refresh's squash commit on `dev`, and nothing else.
    3. Bump the version carriers (RELEASES.md § "Project specifics"), regenerate completions, and write both crates'
       changelog sections (section 7, Q3 on the tool).
    4. Run the triple-diff in RELEASES.md § "Exception: cherry-pick".
    5. Run the offline preflight gates by name (section 6), `scripts/hooks/pre-push`, `cargo semver-checks` against the
       last `xdk-rs` tag, and the package check.
    6. Open the PR to `main` as a draft titled `release: v<version>`. Fill the template the way #639's body does. Check
       every shipped doc that changed. Mark it ready when CI is green.
    7. Merge it, run `scripts/release/tag-release.sh --dry-run` and then `tag-release.sh`, and watch the tag chain to
       quiet: `Dispatch`, `release.yml`, `Release library`, the tap update, and `finalize-release`.
    8. Run `scripts/release/postflight.sh all --tag v<version>` and `--crate xdk-rs --tag xdk-rs-v<version>`, then
       `scripts/sync-dev-after-release.sh v<version>`.

    **Ship if the pick applies cleanly and every gate passes.** If not, run `git cherry-pick --abort`, delete the local
    release branch, stop, and alert Brett. The refresh stays on `dev` for the next normal release. [B]

    Conflicts are likely in these files [I]:
    - `crates/xdk/vendor/*` when `main` lags `dev` by an earlier refresh;
    - `endpoint-decisions.json` when an earlier unreleased refresh added an entry;
    - `crates/xurl-cli/src/cli/output/validation.rs` (#583's only merge conflict);
    - `crates/xdk/src/api/shortcuts.rs`, `crates/xurl-cli/src/cli/mod.rs`, and the golden fixtures, which most
      code-changing refreshes touch;
    - any file `dev` has split or moved since the last release, such as `crates/xdk/src/api/response/types.rs`, which
      became `types/<domain>.rs` in #675 and is not yet on `main`.

## 4. Endpoint judgment

### Rubric

| Endpoint (operations)                                                | Decision                                                     | Deciding factor                                                                                               | What would change it                                             | Source                                                              |
| -------------------------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- | ------------------------------------------------------------------- |
| `GET /2/sources/{id}/stream_key`                                     | command `broadcasts sources stream-key`                      | read in an existing family, same credentials; one field of a resource is its own verb, as `sources region` is | none                                                             | #523, Brett "Yes: sources stream-key" 2026-11-06 [A]                |
| `clip` object on `POST /2/tweets`                                    | flags `--clip`, `--clip-start`, `--clip-end` on `xr post`    | new request fields tune an endpoint a command sends; a flag never selects an endpoint                         | none                                                             | #563, design sent to prime first [A]                                |
| `GET /2/trends/locations`                                            | command `trends locations`                                   | read in an existing family, feeds `trends place`                                                              | none                                                             | #583 [A]                                                            |
| `PUT /2/broadcasts/{id}`                                             | command `broadcasts update`, without `--category`            | admin change to a resource; the category list is raw-only                                                     | a change to `broadcasts-live-categories`                         | #583, Brett "Leave it out" 2026-11-20 [B]                           |
| `/2/posts/drafts` (list, create, delete)                             | family `xr drafts`                                           | sibling operations of one namespace no command word reaches                                                   | none                                                             | #583 [A]                                                            |
| `GET /2/users/search` gains Bearer                                   | accepted-auth row changes                                    | security list of a shortcut's endpoint                                                                        | none                                                             | #583 [A]                                                            |
| `/2/media/library/**`, `/2/media/amplify/**` (8)                     | `planned` (`media-library`)                                  | X's authorize page refused `media.library.read` and `.write` for `xr`'s app, so no command could sign in      | X granting the scopes                                            | Brett "Split #583" 2026-11-21 [B]                                   |
| `/2/chat/**`                                                         | `not-supported` (`xchat`)                                    | end-to-end encryption needs keys and signatures `chat-xdk-core` handles                                       | `chat-xdk-core` published                                        | Brett "Keep out" 2026-10-23, on #340 [B]; applied on #638, #692 [D] |
| live call join and start                                             | `not-supported` (`calls-live`)                               | single-use token for a PCM16 audio WebSocket `xr` does not drive                                              | `xdevplatform/docs#479` merged                                   | Brett "Scheduling only" 2026-10-26, on #366 [B]                     |
| `/2/activity/**`                                                     | `raw-only` (`activity`)                                      | raw mode covers subscriptions and streams the feed                                                            | never                                                            | Brett "keep it out" 2026-10-05 [B]                                  |
| 14 stream operations                                                 | `raw-only` (`streams`)                                       | `xr -s <path>` streams every declared stream                                                                  | never                                                            | #370 sweep, Brett "14 raw-only" 2026-10-26 [B]                      |
| full-archive search and counts                                       | `raw-only`                                                   | a flag on `xr search` would select an endpoint                                                                | never                                                            | #370 sweep [B]                                                      |
| reposts as objects, minor user reads, legacy DM media, ticket buyers | `raw-only`                                                   | niche reads; raw mode writes the body                                                                         | never                                                            | #370 sweep [B]                                                      |
| bots, compliance, connections, developer account                     | `raw-only` (`app-administration`)                            | a command would print minted bearer tokens into transcripts                                                   | never                                                            | Brett "all 19 raw-only" 2026-10-26 [B]                              |
| `GET /2/openapi.json`                                                | `raw-only`                                                   | the workflow fetches it                                                                                       | never                                                            | #370 sweep [B]                                                      |
| `GET /2/users/{id}`, `/2/spaces/{id}`, `/2/media/{key}`              | `raw-only`                                                   | a batch of one: the batch command takes 1 to 100 ids                                                          | never                                                            | command-families plan OQ1, Brett "Batch only" 2026-10-27 [B]        |
| `/2/users/{id}/broadcasts`, `/2/users/{id}/sources`                  | `raw-only`                                                   | a second, deprecated path to what `xr broadcasts` reads; X ends it 2027-01-01                                 | the refresh that drops them retires the entry (Brett 2026-11-21) | Brett "Both raw-only" 2026-10-30, on #409 [B]                       |
| two-step go-live                                                     | `not-supported` (`broadcasts-go-live`)                       | going live belongs to the app that drives the encoder                                                         | never                                                            | Brett 2026-10-30, on #409 [B]                                       |
| `POST /2/broadcasts`                                                 | `not-supported` (`broadcasts-go-live-one-call`)              | live at once; acts inside a live session                                                                      | never                                                            | Brett "New not-supported entry" 2026-11-06, on #532 [B]             |
| `GET /2/broadcasts/categories`                                       | `raw-only`                                                   | the list only feeds the go-live call `xr` leaves out                                                          | a command that sends a category                                  | Brett "Approve; slot commits it" 2026-11-12, on #573 [B]            |
| `broadcasts end`; chat send, remove, mute, unmute                    | built, then dropped before release; only chat `history` kept | acts inside a live broadcast                                                                                  | never                                                            | Brett 2026-10-30 "Drop it before release", "Keep only history" [B]  |

### How `revisit_when` was chosen

- `never` for every `raw-only` entry: `xr` already serves the need, and nothing outside `xr` changes that. [B] in each
  entry.
- An external trigger for a `not-supported` entry whose blocker sits outside `xr`: a crate's publication (`xchat`) or an
  upstream docs PR (`calls-live`, which X marks in development). `never` when the blocker is the command grammar itself
  (the two go-live entries). [B]
- `planned` has no trigger. Brett used it once, for operations `xr` wants but cannot sign in for (`media-library`).
  During the #370 sweep, operations a planned family would build were left out of the file and built later. [B]

### Rule for agent-written decisions (proposed)

An unattended agent writes an `endpoint-decisions.json` entry itself only when all of these hold. Otherwise it stops.

1. The operation matches an existing entry's deciding factor exactly, or extends that entry's own scope:
   - a path under an entry's glob;
   - a second path to what a command reads;
   - a batch of one;
   - a stream;
   - a go-live, end, or chat action in a live session;
   - an XChat operation.
2. The status and `revisit_when` are copied from that precedent entry.
3. The operation is not one that a command in an existing family could serve as a plain read or admin action. Those are
   built, not decided.
4. Adding to an existing entry's `operations` beats a new entry when the precedent entry's reason already covers the
   path. Precedent: `user-broadcasts` lists both of its paths in one entry.

Format: `"by": "agent, on #<N>, per <precedent-id>"`, with `decided` the merge date and `reason` written in the entry's
present-tense style, naming the precedent's factor. The PR body lists each agent-written entry under a
`### Agent decisions` heading inside Summary, so Brett can find them.

The agent always stops, and never writes an entry, for:

- an operation that needs a scope, credential, or sign-in flow `xr` lacks (the `media-library` case);
- a new command family;
- a `not-supported` entry with an external trigger;
- a change to an existing entry or a fired trigger;
- any operation in a domain with no entry and no command.

How Brett audits: `jaq '.decisions[] | select(.by | startswith("agent"))' endpoint-decisions.json` lists every
agent-written entry. Changing one to `"by": "Brett, …"` approves it. The `endpoint_decisions.rs` test needs no change.
Rationale [I]: every precedent above follows one fixed factor, and every entry an agent proposed was decided as
recommended (#409 "Both raw-only (Recommended)", #532, #573). Brett overrode agents twice, both times on a command
already built, toward less: #409's live-session commands and #583's `--category`. That is why a command that fits is
built, and a new family still stops.

## 5. Changelog and bump rules

### Per crate

| Heading            | `xurl-rs` held                                                                                                 | `xdk-rs` held                                                                                            |
| ------------------ | -------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `Breaking changes` | nothing: X's breaks were filed as Fixed (#409, #523 [A]; #547 as proposed)                                     | a public type or return type X forced to change, with before and after code (#409, #523) [A]             |
| `Added`            | a command, flag, validation rule, `validate --schema` name, accepted scheme (#523, #563, #583) [A]             | the shortcut, its types, and validators behind it (#563, #583)                                           |
| `Changed`          | contested (section 7, Q1): the spec move when operations are only raw-reachable (#124 to #340, #409, #638)     | the spec move and the `API_SPEC_*` constants it carries (#532, #539, #547, #552, #563, #583, #638, #692) |
| `Fixed`            | a command X's change made wrong: validators (#552), a sent enum value (#547), a field X stopped sending (#523) | the same in the library (#547, #552)                                                                     |
| `Documentation`    | help that now repeats a spec fact a user acts on (#552 block and unblock, #523 source-id examples)             | rarely used                                                                                              |

### When a block stays empty

- The `xdk-rs` block stays empty when a `dev` PR merged since the last `xdk-rs-v*` tag already records the spec moving.
  Precedent: #604, #626, #630 after #583. [D] This is the AGENTS.md rule.
- The `xurl-rs` block stays empty when nothing in `xr` changed, per AGENTS.md
  (#458, #532, #539, #573, #604, #626, #630, #692). #638 broke this rule (section 7, Q1).
- A decision-only refresh (#532, #573) is vendor-only for the Changelog.

### Picking the bump

The highest heading sets the bump: `generate-changelog.py --bump` computes it, and `cut-release-branch.sh` prints it
beside the given version.

- **`xr` takes a minor when a refresh adds a command or flag, and a patch otherwise.** Brett: "minors if new command.
  patch if raw" (2026-11-26) [B]; "Keep the minor" for #563 (2026-11-12) [B].
- **An `xdk-rs` break moves `xdk-rs`'s middle number,** and `xr` takes whatever its own block says. Precedent: #409
  (`xdk-rs` 0.4.0, `xr` 4.5.0, Brett "Minor anyway (4.5.0)") and #523 (`xdk-rs` 0.5.0, `xr` 4.6.0, "Minor, rides 4.6.0")
  [B].
- **`xr` moves on every release.** `tag-release.sh` tags `v<version>` from the CLI package and refuses a tag that
  exists, and every `xdk-rs-v*` tag from 0.3.0 to 0.9.1 pairs with a `v4.*` tag. `xdk-rs` moves only when its manifest
  version changes (4.4.1 and 4.7.1 shipped without an `xdk-rs` tag). [I] From the tags and the script.

### Worked examples

| Refresh                                       | `xurl-rs` block            | `xdk-rs` block                  | Release                            |
| --------------------------------------------- | -------------------------- | ------------------------------- | ---------------------------------- |
| #692: XChat schema fields, under `xchat`      | empty                      | `Changed`: spec, `API_SPEC_*`   | rides 4.9.2 with other PRs         |
| #638: five XChat operations added             | `Changed`: spec, raw reach | `Changed`                       | 4.9.1 and 0.9.1, both patch, alone |
| #604: activity schemas, after #583            | empty                      | empty (#583 already records it) | rode 4.9.0                         |
| #547: `header-three` removed                  | `Fixed`                    | `Changed` and `Fixed`           | patch: 4.6.2 and 0.5.2             |
| #563: clip object added                       | `Added`                    | `Added` and `Changed`           | minor: 4.7.0 and 0.7.0             |
| #523: `stream_key` moved to its own operation | `Added`, `Fixed`, `Docs`   | `Breaking changes` and `Added`  | minor: 4.6.0 and 0.5.0             |

## 6. Stop and alert conditions

Each stop leaves the PR open as a draft with the question and a recommendation under Open decisions. It writes the state
to `.context/` in the prime checkout and alerts Brett. The agent merges nothing after a stop.

| Condition                                                                                                                 | Source                                                                                                                       |
| ------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| An added operation needs a new command family                                                                             | #638 and #692 briefs [D]; #583 built `drafts` under a prime brief while Brett was reachable                                  |
| An operation needs a scope, credential, or client flow `xr` lacks                                                         | #583 scopes refused, Brett "can we fix the scope?" then "Split #583" [B]                                                     |
| A command would act inside a live broadcast or call                                                                       | Brett 2026-10-30 [B]; AGENTS.md § "Command grammar"                                                                          |
| A decision is needed outside section 4's rule, a decision would change, or a trigger fired                                | every decision is Brett's [B]; runbook § "Decision authority"                                                                |
| A change renames, retypes, or removes an existing `xr` contract surface, or an `xdk-rs` public item, that X did not force | #638 brief [D]; RELEASES.md § Versioning                                                                                     |
| X forces an `xdk-rs` break                                                                                                | #523 stopped to ask; Brett ruled [B]. Unattended, the minor is known, so stop only when the break has no replacement API [I] |
| A rename X makes while the old field still arrives (RELEASES.md's read-both-spellings case)                               | no precedent [I]                                                                                                             |
| A fix would touch files outside the refresh's surfaces, or a dependency (`Cargo.lock`)                                    | #552 needed a scope grant for `icu_properties` [A]                                                                           |
| A check of X's live behavior would decide the change                                                                      | Brett: the X API is pay-per-use, restated in every triage brief [B]; #583 left `--ends-at` past-time behavior unchecked      |
| A live sign-in is needed to confirm a scope                                                                               | #583 review residual risk; Brett "I'll sign in once first" 2026-11-20 [B]                                                    |
| The pre-push gate fails; never `--no-verify`                                                                              | the first #409 slot pushed with it; every brief since forbids it [B]                                                         |
| A required check fails twice, or a review returns P0 or P1 that one fix round does not clear                              | slot rules: one review round, a second only for P0/P1 [B]                                                                    |
| The cherry-pick does not apply cleanly, or any release gate fails                                                         | Brett's instruction for this guide [B]                                                                                       |
| The computed version differs from the one section 5 gives                                                                 | 4.9.1 brief [D]                                                                                                              |
| `tag-release.sh` refuses with `runners-busy` beyond the orphan case, or any link in the tag chain goes red                | 4.9.1 brief [D]; CLAUDE.md § "CI after push"                                                                                 |
| `canon-drift`, `drift`, or `changelog-sections` fails                                                                     | 4.9.1 brief [D]                                                                                                              |

Never automated, by Brett's own words:

- No X API request, live smoke, or `multi-app` gate. The X API is pay-per-use. [B]
- No dev `xr` without a scratch `XURL_TOKEN_STORE`, and no read or write of `~/.xurl`. [B]
- No entry in `endpoint-decisions.json` outside section 4's rule. [B] "Only a person adds or changes".
- No command inside a live session. [B]
- No merge to `main` is normal. Brett merges `main`. He delegated it once, for 4.9.1 [B], and this guide's goal extends
  that delegation to refresh-only releases.
- Gates skipped on every refresh release: `smoke` and `multi-app` (live), and the OAuth2 sign-in, prior-archive install,
  and fresh-machine store round trip (need a person). All other preflight gates run by name: `drift`, `canon-drift`,
  `surface`, `api-contract`, `oauth2-interactive`, `changelog-sections`, `mechanics`. Never run `preflight.sh all`,
  which sends live requests. Precedent: #639 and #708 bodies [D].

## 7. Contradictions, stale references, and gaps

**Q1. Does a vendor-only refresh get an `xurl-rs` `### Changed` bullet?** AGENTS.md (#458, 2026-10-30) says no. #638
(2026-11-26, newer) added one on the prime's call, citing #252 and #340. #692 (2026-12-02, newest) followed AGENTS.md.
Releasing a vendor-only refresh alone needs an `xr` version, and an empty block gives `--bump` nothing to compute.
*Recommendation:* add the bullet only when the refresh adds or moves an operation `xr` reaches in raw mode, as #638's
did, and leave it out for schema and prose edits. Change AGENTS.md and runbook step 8 to say so.

**Q2. Should a vendor-only refresh with no observable change be released alone at all?** #692 rode 4.9.2 with other
work, and #638 shipped alone because `dev` equaled `main`. *Recommendation:* release alone only when the refresh adds or
moves an operation. Otherwise merge to `dev` and let the next release carry it, which also removes Q1's version problem.

**Q3. How is a release that carries one PR out of several unreleased ones given its changelog?**

- RELEASES.md § "Exception: cherry-pick" says to run `generate-changelog.py --from-dev-prs`, which reads every
  unreleased `dev` PR.
- Without that flag, git-cliff reads the release branch's commits, which would carry only the picked PR.
- Neither path has been run for this case, and whether the next overlay release's window drops the PR already shipped is
  unverified.

*Recommendation:* before the first unattended refresh release, dry-run both paths on a scratch branch and fix the tool
or RELEASES.md. Until then, the agent stops when the generated section names any PR other than the refresh.

**Q4. Runbook step 5 permits read-only live API calls.** This conflicts with Brett's pay-per-use rule, and every triage
brief in the record overrides it. *Recommendation:* delete step 5.

**Q5. Who writes endpoint decisions?** The runbook, AGENTS.md, and CONCEPTS.md say only a person adds or changes one. In
practice the prime or a slot committed the entry after Brett answered (#409, #532, #573, #583). *Recommendation:* adopt
section 4's rule, and change the three documents to say a person decides and an agent may record a decision that matches
a precedent.

**Q6. `ALLOWED_DIVERGENCES` has never held an entry, and the runbook routes entries to a person.** *Recommendation:*
keep it human-only and treat a needed entry as a stop. No refresh has needed one.

**Q7. RELEASES.md § "X API changes" says to read both spellings and deprecate before removing.** Practice filed X's
renames and removals as `xr` Fixed and, where a public type changed, `xdk-rs` Breaking (#409, #523, #547), because X
sent only the new shape. *Recommendation:* add a line that a field or value X stopped sending is a Fixed in `xr` and,
when a public type changes, a Breaking change in `xdk-rs`. Keep read-both-spellings for a rename while the old name
still arrives.

**Q8. The runbook's "Decision authority" sends the version-bump classification to Open decisions.** Brett's 2026-11-26
rule decides it. *Recommendation:* replace that bullet with section 5's rule.

**Q9. Runbook step 7 names `README.md` and `AGENTS.md`.** Every code-changing refresh since #547 edited
`crates/xurl-cli/README.md`. *Recommendation:* name it. Step 1 says `cargo test`; the repo runs
`cargo nextest run --workspace` and `cargo test --doc --workspace`.

**Q10. The `spec-drift.yml` header says "a human reviews and merges the refresh PR",** and CONCEPTS.md § "Agent runbook"
says judgment calls go "for a human to resolve". Both contradict the unattended goal. *Recommendation:* update both when
the runbook changes.

**Q11. CONCEPTS.md § "Endpoint decision" names a file and lists status values,** which the glossary's own rules
disallow. Slot 630 flagged this on 2026-11-25. *Recommendation:* move the file name and statuses to AGENTS.md, which
already holds them.

**Q12. Can the release tail run in a cloud session?** The Claude cloud proxy refuses tag pushes and GraphQL, so
`tag-release.sh` and `gh pr edit` fail there. *Recommendation:* run the unattended agent where tags can be pushed (a
local session), or have a workflow push the tags.

**Q13. Must the refresh merge before the next 09:00Z run?** A run that vendors newer content rewrites the body and
restarts reconciliation; #409 lost its Open decisions and #583 its rewritten body this way. *Recommendation:* the agent
merges in the same run it finishes, and keeps `.context/pr<N>-body-final.md` for restore.

**Q14. An earlier stale path,** `crates/xdk/src/api/response/types.rs`, became `types/<domain>.rs` in #675. The runbook
already names the directory, and AGENTS.md's paths all resolve (`recipe_guard`). *Recommendation:* none for the repo;
solution docs citing the old path are out of this guide's scope.

## 8. Evidence index

**Brett's words** (the prime checkout's Claude Code session transcripts):

- **2026-10-05:** activity family, "keep it out".
- **2026-10-23:** #340 build-out, XChat "Keep out".
- **2026-10-26:** #366 Calls "Scheduling only"; the per-domain sweep that became #370.
- **2026-10-27:** OQ1 "Batch only".
- **2026-10-29:** "Minor anyway (4.5.0)".
- **2026-10-30:**
  - #409 "Both raw-only", go-live "not-supported";
  - the live-session question, "Drop it before release", "Keep only history";
  - "ask prime what to do, don't wait on a human user".
- **2026-11-01:** #466 "patch update (api only)"; #467 "Skip it, next release carries it".
- **2026-11-03:** #474 "Leave it out".
- **2026-11-06:** #523 "Yes: sources stream-key", "Minor, rides 4.6.0"; #532 "New not-supported entry".
- **2026-11-11:** "Ship with xdk-rs at 0.6.0".
- **2026-11-12:** "Keep the minor"; #573 "Approve; slot commits it", "Wait for #573".
- **2026-11-20:** #583 "Leave it out" (`--category`); "I'll sign in once first".
- **2026-11-21:** "can we fix the scope?", "Split #583", "Record the sunset now".
- **2026-11-26:** "minors if new command. patch if raw ... run both unattended".

**Slot reports** (the session transcripts of the xurl-rs agent slots):

- triage of #409 (two slots), #456, #466, #474, #523, #532, #539, #547, #552, #563, #573;
- #583 (three slots: build, drafts, split);
- #604, #626, #630, #638, #692;
- the 4.9.1 release slot (`eefaf08c`, 2026-11-26).

**Refresh PRs:**

| Kind          | PRs                                                                                                                              |
| ------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| Vendor-only   | #124, #127, #166, #219, #258, #327, #456, #466, #539, #604, #626, #630, #638, #692                                               |
| Decision-only | #532, #573                                                                                                                       |
| Code          | #252, #366, #409, #474, #523, #547, #552, #563, #583                                                                             |
| Process       | #340 (feature), #370 (decisions file), #433 (fit test), #458 (Changelog rule), #467 (in-place change report), #481 (bounds walk) |

**Releases:**

| Release          | Main commit, PR  | Refreshes carried      |
| ---------------- | ---------------- | ---------------------- |
| 4.5.0 and 0.4.0  | `103d50f7`, #461 | #409, #456, #458       |
| 4.6.0 and 0.5.0  | `d02faa50`, #535 | #523, #532             |
| 4.6.2 and 0.5.2  | `0613e609`, #548 | #546, #547             |
| 4.6.3 and 0.6.0  | `cbb292a3`, #567 | #552                   |
| 4.7.0 and 0.7.0  | `1d6532e8`, #574 | #563, #573             |
| 4.9.0 and 0.9.0  | `80d8ab1d`, #622 | #583, #604, #626, #630 |
| 4.9.1 and 0.9.1  | `84ff7fe4`, #639 | #638 only; 9 files     |
| 4.9.2 and 0.10.0 | pending as #708  | #692                   |

**Repo files:**

- `endpoint-decisions.json`, `crates/xdk/tests/all/endpoint_decisions.rs`, `scripts/endpoint-decisions.sh`;
- `scripts/open-spec-refresh-pr.sh`, `.github/workflows/spec-drift.yml`, `scripts/refresh-x-openapi.sh`,
  `scripts/normalize-x-openapi.sh`;
- `crates/xdk/tests/all/spec_types_validation.rs` (`ALLOWED_DIVERGENCES`), `crates/xdk/build.rs` (`emit_auth_matrix`);
- `RELEASES.md` § Versioning, § X API changes, § Exception: cherry-pick;
- `scripts/release/tag-release.sh`, `scripts/release/cut-release-branch.sh`, `scripts/generate-changelog.py`;
- `CONCEPTS.md` § Refresh PR, § Agent runbook, § Reconciling agent, § Endpoint decision;
- `docs/plans/2026-10-26-1619-feat-command-families-plan.md` (OQ1).
