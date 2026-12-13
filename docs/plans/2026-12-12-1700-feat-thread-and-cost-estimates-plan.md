---
title: Thread Reconstruction and Cost Estimates - Plan
type: feat
date: 2026-12-12
artifact_contract: ce-unified-plan/v1
product_contract_source: ce-plan-bootstrap
execution: code
---

# Thread Reconstruction and Cost Estimates - Plan

**Target repo:** brettdavies/xurl-rs. **Base:** `dev`. Facts are checked against `dev` at `7d4a5bf7`, the vendored X API
spec 2.175, and X's pricing page as fetched on 2026-12-12.

---

## Goal Capsule

- **Objective:** a person or an agent running `xr` can read a whole X conversation as a reply tree with one command, and
  sees what each request is estimated to cost under X's pay-per-use pricing, before it is sent and after it returns.
- **Means:** an `xr thread` command over recent search (KTD2), and per-request estimates priced from a rate card that a
  daily job assembles from X's pricing page and lands on the repository's `main` branch, where `xr` fetches it (KTD7).
- **Authority:** the Requirements below win on behavior, the KTDs on mechanism, and a unit overrides neither.
  `AGENTS.md` § "Where a change goes", § "Command grammar", § "Output formats", and § "Adding a command family" bind
  every unit. Brett decides any change to scope.
- **Stop conditions:** stop and report to xurl-rs-prime when a unit would rename, retype, or remove an existing envelope
  key or public library item; when X's pricing page no longer carries the tables the assembler reads; or when a unit
  would need a live X request.
- **Execution profile:** five PRs on `dev` (PR1 to PR5 under Implementation Units) in three lanes, built by agent slots:
  PR1 alone; PR2, PR3, and PR5 as one stack; PR4 alone, which PR5 waits on (eng review: Worktree parallelization).
- **Who finishes:** slots build and review each PR. xurl-rs-prime merges reviewed green `dev` PRs and applies the two
  ruleset changes once Brett creates the rate card App (KTD7). Brett decides when a release ships.

---

## Product Contract

### Summary

Add `xr thread <post>`, which rebuilds the conversation a post belongs to, from its root, as an ordered reply tree, and
asks X only for what the tree needs. Give every request `xr` sends an estimated cost: a line in text output, a `cost`
object in structured output, and a quote on `--dry-run`. Prices come from a rate card that a daily CI job assembles from
X's pricing page and commits to `dev` alone. `xr` fetches that copy and caches it for 8 hours.

### Problem Frame

X's API bills each read by the resource returned and each write by the request, and the only spend figures X exposes
arrive after the fact through the Developer Console and `/2/usage/*`. An agent driving `xr` in JSON mode has no way to
know what a command costs, and a person learns it only by watching the console. A command that pages, or that asks X to
include related objects, can cost several times what its output shows, and nothing in `xr` says so.

X has no endpoint that returns a conversation. Rebuilding one takes a lookup of the post, a search of its conversation
in pages, and a tree assembled from each reply's link to its parent. Done carelessly, the work pays for objects the
output discards: an implementation that asks for author and parent objects on every page can bill up to seven times what
the posts alone cost, and one rooted at the input reply drops the root, the ancestors, and the sibling branches it
already paid for. `docs/brainstorms/2026-12-11-thread-reconstruction-and-cost-estimates-inputs.md` records those gaps.

### Key Decisions

- **Rate card on `main` through a narrow gate, fetched at runtime.** The daily job lands the rate card on `main` by a
  pull request from one fixed branch that changes only the rate card file, which must pass the rate card's schema, then
  brings `dev` to the same card; `xr` reads the `main` copy through an 8-hour cache. (session-settled: user-directed —
  chosen over the `dev`-only card, with the hole into `main` held to one branch name and one file that matches a schema.
  The backport risk, an older `dev` copy carried in a release overwriting a newer one on `main`, is met by the `dev`
  pull request and the release drift gate, KTD7.) Governs R12, R13.
- **No author objects by default.** A thread asks X for no author objects unless `--authors` is given. (session-settled:
  user-approved — chosen over author names by default: a page of 100 posts stays near the $0.50 the posts cost.) Governs
  R3.
- **Whole conversation for a reply input.** Given a reply, `xr thread` returns the conversation from its root with the
  given post marked. (session-settled: user-approved — chosen over the reply's subtree alone: the root, ancestors, and
  sibling branches arrive in the paid search pages anyway.) Governs R1, R2.
- **Recent search only.** Replies come from the last 7 days. (session-settled: user-approved — chosen over full-archive
  search, which needs a higher X access tier.) Governs R6.

### Requirements

**Thread reconstruction**

- R1. `xr thread <post>` takes a post id or post URL, refused with `invalid-post-id` before any request when it is
  neither, and returns the conversation that post belongs to.
- R2. The output is the conversation's reply tree rooted at the conversation's root post, in depth-first order with each
  post's depth, children oldest first, and names the post the caller gave.
- R3. Each request asks X only for the fields and expansions the tree needs; `--authors` adds the authors' ids,
  usernames, and names.
- R4. The command pages the conversation's search results up to a page cap the caller can set, and reports how many
  pages it fetched, whether paging ended or the cap stopped it, and the page token to continue from when the cap stopped
  it.
- R5. A reply the lookups or search return whose parent is not among the posts they return is listed among the
  conversation's orphans with its parent's id, never dropped.
- R6. The output states that replies come from the last 7 days, and says so as a notice when the root post is older than
  7×24 hours.
- R7. A response that carries posts beside partial errors keeps the posts and passes the errors on; the command fails
  only when the given post cannot be read.

**Cost estimates**

- R8. Every request `xr` sends to X's API, from a shortcut command or raw mode, gets an estimate, and a run that sends
  several reports each request and the total.
- R9. Text output prints the run's estimate as one line on stderr, silent under `--quiet`; every structured format
  carries it as a `cost` object in the document that closes stderr, and in the error envelope when billed requests
  preceded the failure.
- R10. A dry run quotes the cost before sending: exact for a write, and the most the request could cost for a read.
- R11. An estimate names its basis: a request whose endpoint matches no pricing row is reported as unpriced rather than
  $0, and when no rate card is available the `cost` object says why.

**Rate card**

- R12. A daily job assembles the rate card from X's pricing page and, when it changes, lands it on `main` by a pull
  request from one fixed branch that changes only the rate card and passes its schema, then brings `dev` to the same
  card.
- R13. `xr` fetches the `main` copy of the rate card, caches it for 8 hours, never fails a command over pricing, and
  reads only the cache under `--dry-run`.

### Acceptance Examples

- AE1. Covers R2, R5. **Given** a conversation whose root is a post P, a reply A to P, a reply B to A from 3 days ago,
  and a reply C whose parent is older than the search window, **when** `xr thread <B>` runs, **then** the tree is P, A
  at depth 1, B at depth 2 marked as the given post, and C appears among the orphans naming its parent's id.
- AE2. Covers R8, R9. **Given** `xr --output json post "see example.com"`, **when** X answers 201, **then** stdout is
  X's response unchanged and stderr closes with one document carrying `status: ok` and a `cost` whose row is
  `Post: Create (with URL)` at $0.200.
- AE3. Covers R11, R13. **Given** no cached rate card and the rate card URL unreachable, **when**
  `xr --output json whoami` runs, **then** the command succeeds and `cost` carries no total and names the reason the
  rate card is unavailable.
- AE4. Covers R10. **Given** a fresh cached rate card, **when** `xr --dry-run --output json thread <id> --max-pages 2`
  runs, **then** nothing is sent and the dry-run envelope's `cost` quotes the most the run could cost.

### Success Criteria

- An agent can branch on `cost` in the structured output of any command that sends a request, without parsing text.
- A rate change on X's pricing page reaches every `xr` within a day plus the 8-hour cache, with no release.
- `xr thread` on a conversation whose posts, the root included, fit one search page of 100 sends three requests at most
  (the given post, the root, one search page) and, without `--authors`, asks X for no user objects.

### Scope Boundaries

- No spend ledger, running total across runs, or budget limit: `xr usage` already reads X's own figures from
  `/2/usage/tweets` and `/2/usage/credits`.
- No response cache and no offline archive of conversations.
- No full-archive search for threads (R6).
- No estimate for streams (`-s`) or for `xr webhooks listen`: X bills a stream per post delivered and a webhook per
  event, and neither run ends with a closing document to carry a total.
- Considered and not built: walking up a missing ancestor chain by post lookups, to reconnect orphans. Orphans are
  listed instead (R5); evidence that orphans are common in real threads would change the call.
- Considered and not built: a bypass on `main` for the GitHub Actions integration, which would let every workflow with
  `contents: write` merge into `main`; the dedicated App holds the hole to the one job (KTD7).
- Considered and not built: tracking X's 24-hour deduplication across runs. Estimates count each distinct resource once
  per run and are an upper bound across runs (KTD10); only X's own usage figures know what was already billed that day.

#### Deferred to Follow-Up Work

- Pricing rows X lists that no `xr` command reaches today (for example `Counts: All` and `Trends`) stay unmapped until a
  command reaches them; raw mode reports their requests as unpriced.
- The skill bundle in `brettdavies/xurl-rs-skill` gains `xr thread` and the `cost` object in a PR to that repository
  once PR5 merges (Brett), outside this plan's five PRs.

### Sources

- `docs/brainstorms/2026-12-11-thread-reconstruction-and-cost-estimates-inputs.md`: the behavior, gaps, and open
  questions this plan answers.
- X's pricing page, <https://docs.x.com/x-api/getting-started/pricing>, served as markdown at the same path with `.md`:
  12 read rows, 16 write rows, Owned Reads with its 12 endpoints, and the rule that "All resources are deduplicated
  within a 24-hour UTC day window".
- X's post-management docs: self-serve apps may reply only when the original author summoned the replying account, so
  every reply a self-serve app sends is a summoned post.
- One live probe on 2026-12-12, `GET /2/tweets/search/recent` with `post.fields=conversation_id,created_at` and no
  expansions, 10 posts: each post carried `conversation_id`, `created_at`, `edit_history_post_ids`, `id`, and `text`,
  and no parent link. The vendored spec's `post.fields` enum lists neither `author_id` nor a parent link; both come only
  through `expansions` (`author_id`, `referenced_posts`).
- `crates/xdk/src/api/shortcuts.rs`: `read_post`, `read_posts`, and `search_posts` with `post_read_fields()`;
  `crates/xdk/src/api/media_upload.rs` for a library operation that sends several requests behind one `send()`.

---

## Planning Contract

### Key Technical Decisions

- KTD1. **One plan for both features.** (session-settled: user-directed — chosen over planning thread reconstruction
  first or cost estimates first: a thread page's cost depends on what it asks X to include.)
- KTD2. **A thread is one library operation that pages internally.** `Client::thread` returns a builder in the shape of
  `MediaUpload` (`crates/xdk/src/api/media_upload.rs`) whose `send()` reads the given post, reads the root when the
  given post is a reply (its `conversation_id` names the root), then pages `SEARCH_POSTS` with
  `query=conversation_id:<root>`, `max_results=100`, and `sort_order=recency`. Rationale: a tree cannot be assembled
  across separate runs, so this is the one command that pages within a run, bounded by `--max-pages` (default 5). Clap's
  range check refuses a value outside 1..25 with `invalid-args`, as it does a command's own counts such as `trends -n`;
  only the global `--limit` clamps. The command honors the global `--cursor` as the first page token and reports
  `next_token` when the cap stops it, so the help-claims guard's page-token check holds. Under `sort_order=recency`
  pages run newest first and a reply is always newer than its parent, so a run the cap stops lacks the oldest replies,
  those nearest the root, and lists as orphans the replies whose parents are older than its last page; a run resumed
  with `--cursor` fetches those older replies, which attach to the root, and lacks the newer ones the earlier run
  printed. A request after the given post's that fails ends the reading, not the run (R7): `meta` then has `complete`
  false, `stopped_by` naming the failure, `reset_at` when a 429 names its reset, and as `next_token` the page left
  unread. No `-n`: a page is always 100 posts, the size that costs the fewest requests per post.
- KTD3. **Thread fields.** Every thread request asks for `post.fields=conversation_id,created_at` and
  `expansions=referenced_posts`, the only route to a reply's parent link (Sources: the probe). `--authors` adds
  `author_id` to `expansions` and `user.fields=username,name`. Conflict with the no-author-objects decision: the
  vendored spec offers `author_id` only through the billed expansion, so the default carries no author ids either, and
  ids and names arrive together under `--authors` (Open Questions).
- KTD4. **Tree assembly.** The tree is built from the posts the lookups and search pages return as `data`. A post's
  parent is its `referenced_posts` entry of type `replied_to`. Children sort by `created_at`, oldest first, then by id.
  The tree is walked depth-first from the root, each post carrying `depth`; posts unreachable from the root form orphan
  subtrees, each rooted at a post whose parent is not among them. An orphan carries its parent's id and, when X returned
  the parent as an included object (`includes.posts`), the parent post itself, so a parent the run paid for is never
  dropped. Every post the run returns appears exactly once, in the tree or among the orphans, since the data is X's and
  untrusted: posts are deduplicated by id across the lookups and pages, the walk ignores the root's own parent link, a
  given post with no `conversation_id` is its own root, and posts no walk reaches (a cycle, a post naming itself as
  parent) head an orphan subtree from the oldest post of each such group. (eng review: the invariant R5 needs.) The
  assembly is a pure function over the returned posts, tested without the mock. The typed response `Thread` (deriving
  `JsonSchema`) lives in a new `crates/xdk/src/api/response/types/threads.rs` and holds the ordered posts, the orphans,
  `includes` when `--authors` asked for them, any partial `errors`, and a `meta` with the conversation id, the root id,
  the given post's id, the post count, the pages fetched, whether paging completed, the next page token, and whether the
  root is older than the search window.
- KTD5. **The rate card is a JSON file at `pricing/x-api-rates.json` on `main` and `dev`, with its schema beside it.**
  It records its source URL, a format version, `as_of` (the UTC date its rows last changed), every read and write row as
  X names it with its unit and its price as a decimal string, and the Owned Reads price with its endpoint list. The
  assembler keeps `as_of` when the rows match the previous card, so the same page always yields the same bytes and the
  daily job opens pull requests only when a row changes. `pricing/x-api-rates.schema.json`, a JSON Schema of format
  version 1 that allows no other key, is what the gate (KTD7) and the assembler's tests validate a card against, with
  `check-jsonschema` at the version `.github/tool-versions` pins. The library parses prices into integer micro-dollars
  and refuses an unknown format version, an oversized file, or a malformed row, reporting the rate card unavailable.
- KTD6. **Assembly is a script the daily job runs.** `scripts/assemble-x-rates.sh` reads the pricing page's markdown
  tables under "Read operations", "Write operations", and "Owned Reads" and writes the rate card. It exits non-zero,
  writing nothing, when a table is missing or a price does not parse, so a page redesign leaves the last good card in
  place and fails the job visibly.
- KTD7. **The daily job lands the card on `main` through a narrow gate, then on `dev`.** A new workflow,
  `.github/workflows/x-rates-drift.yml`, runs daily from `main`, the default branch, and on `workflow_dispatch`. It
  fetches the page, runs the assembler against `main`'s card, names rows added, removed, or repriced in the job summary,
  and when a row changed acts as a GitHub App made for this job alone: installed on xurl-rs only, with contents and
  pull-request write, its token minted per run by `actions/create-github-app-token` (SHA-pinned) from a key held as a
  secret of a `rates` environment that only `main` may deploy to.
  1. The job resets branch `rates/x-api-rates` to `main`'s head and commits the card there through the GraphQL
     `createCommitOnBranch` mutation, which GitHub signs, so `main`'s `required_signatures` rule holds with no key in
     the job. A new ruleset, `.github/rulesets/protect-rates.json`, restricts creating, updating, and deleting
     `rates/x-api-rates` and `rates/x-api-rates-dev` to the App, with RepositoryRole 5 kept for recovery.
  2. It opens or updates the pull request from that branch to `main` and runs `scripts/x-rates-gate.sh` on it. The gate
     passes only when the head branch is `rates/x-api-rates` in this repository, the author is the App, the pull request
     changes exactly `pricing/x-api-rates.json`, the file is under 256 KiB, and it is byte for byte the card that passed
     `pricing/x-api-rates.schema.json` as `main` holds it, so the pull request cannot change the schema it is held to.
     The schema check runs in a job of its own with no `rates` environment, key, or write token, since
     `check-jsonschema` brings dependencies nobody pins; the job that holds the App's token installs nothing.
  3. On a pass the App squash-merges with `gh pr merge --squash --admin --match-head-commit <sha>`, the sha the gate
     read, so a push after the gate cannot ride the merge. `.github/rulesets/protect-main.json` lists the App as a
     bypass actor with `bypass_mode: pull_request`: it merges past the review and the required checks, and cannot push
     to `main`. On a refusal the job fails, leaves the pull request open, and names the condition that failed.
  4. The same card goes to `dev` from `rates/x-api-rates-dev`, by a pull request the App opens with auto-merge on. `dev`
     asks no approval, so the merge waits on `dev`'s required checks and needs no bypass. Its body fills the
     repository's PR template as a `chore` with an empty Changelog.
  5. While a pull request from `release/*` to `main` is open, the job opens nothing and says so in its summary, since a
     merge to `main` would put that release branch behind under the strict checks policy; the next daily run retries.
  6. Between the two merges `main` holds a card `dev` lacks, and `scripts/release/drift.sh` refuses to cut a release
     until `dev` carries it, so a release never carries an older card onto `main`. A run that removes or renames a row
     lands the card and then fails, so the red run names the rows the endpoint table (KTD9) must follow. Governs the
     rate card Key Decision.
- KTD8. **Fetch and cache belong to the library.** A loader in `xdk` fetches
  `https://raw.githubusercontent.com/brettdavies/xurl-rs/main/pricing/x-api-rates.json`, writes it with its fetch time
  to a cache path its caller names, and refreshes it once it is 8 hours old. `xr` names `x-api-rates.json` in the token
  store's directory, since `XURL_TOKEN_STORE` is the binary's alone. The cache is written through `write_atomically`
  (`crates/xdk/src/store/atomic.rs`), the store's own temp-file-and-rename writer, and a failed write leaves the fetched
  card in use for the run. Nothing in the library fetches on its own: `xr` calls the loader once per run, so an embedder
  that never calls it sends nothing new. A failed refresh keeps the stale card and reports its age. A failed fetch is
  recorded in the cache file with its time and cause, and the loader sends no fetch for an hour after one: in that hour
  a stale card serves with `rates.stale`, or `cost.unavailable` reports `fetch-failed` naming the recorded cause, so a
  network that drops packets to the rates host costs one timeout an hour, not one per command. (eng review: settles the
  failed-fetch Open Question with its option A, kept in the one cache file.) The cache also records the URL it was
  filled from, and a card or a failure from another URL is not reused. The loader takes the URL as an argument:
  `xr` reads `XURL_RATES_URL` in `crates/xurl-cli/src/cli/env.rs`, beside `XURL_TOKEN_STORE`, and passes it on.
  `XURL_RATES_URL=off` turns fetching off, and an empty value is unset, as README § "Flag and variable precedence" holds
  for every variable. Only the process path (`run_with_store_path`) applies the default URL to an unset variable; an
  in-process run takes its rates URL from `RunHooks` (`crates/xurl-cli/src/cli/runner.rs`), whose default is off, so a
  run built from data in a test reaches no production host. `RunHooks` is in the `xr` crate, which the semver gate does
  not check (`.github/workflows/ci.yml`, the `semver` job). (eng review: `run_with_overrides` builds
  `FlagEnv::default()` and `RunHooks::default()`, so without this seam an unset URL there means the production one.)
  `EnvOverrides` therefore gains no field: its fields are public and it is not `#[non_exhaustive]`, so a new field would
  fail the `release-type: minor` semver gate. The fetch allows 5 seconds in all, follows no redirect (as
  `crates/xdk/src/auth/token_endpoint.rs` builds its client), stops reading past 256 KiB and reports the card invalid (a
  running count over the body as it arrives, per
  `docs/solutions/best-practices/rust-bounded-http-reads-with-take-2026-04-20.md`), sends a `User-Agent` naming `xr` and
  the repository and nothing else, and a dry run reads only the cache (R13). `xdk` exports the default URL as a public
  constant, which `xr` uses when `XURL_RATES_URL` is unset, so an embedder passes it without copying the string. A cache
  write that fails emits one WARN event per run at target `xdk::pricing` naming the path, which `xr` carries like any
  other warning (`AGENTS.md` § "Output formats"), since every later run fetches again until the path takes a write.
  (devex review: the constant and the warning follow STAR and the warnings route the repo already has.)
- KTD9. **Pricing rows map to endpoints in one table in `xdk`.** Each `SHORTCUT_TEMPLATES` endpoint, keyed by method and
  spec path template, names its pricing row exactly as X's page names it, or `unpriced` when X lists no row for it. A
  raw request is matched to a template by the auth matrix's matcher (`crates/xdk/src/api/auth_matrix.rs`). A walk in
  `crates/xdk/tests/all/pricing_coverage.rs` fails, with a `Cause:` line, for a declared endpoint the table does not
  classify and for a row name the fixture rate card does not hold, so a new command family adds its pricing row.
  `AGENTS.md` § "Adding a command family" gains that surface. The matcher returns schemes, not the template it chose
  (`supported_auth_for_request`, `crates/xdk/src/api/auth_matrix.rs`), so its template choice moves into one function
  that returns the best-fitting template, which both the auth lookup and the pricing table call; two templates that tie
  with different rows leave the request `no-row`. A raw URL is matched on its path only when its origin is the client's
  base URL, and a request to any other host is `no-row`. The walk also fails for an Owned Reads endpoint in the fixture
  card that names no declared template, since the assembler writes X's endpoint notation as spec templates and a
  mismatch would bill every owned read at the higher row unnoticed. (eng review.)
- KTD10. **An estimate is computed from the request and the response, in two steps.** The client first records each
  request's billable units: the pricing row and how many resources or requests it bills. Prices apply afterwards, when
  the caller multiplies the units by a loaded rate card, so recording units sends nothing and needs no card. A read
  counts the distinct resources the response returns: `data` at the endpoint's row, `includes.users` at `User: Read`,
  and `includes.posts` at `Posts: Read`, each id once per row per run, since X bills a resource once per UTC day and a
  post and a user can share an id. A read X answered whose body never arrives bills what its quote would. A read of an
  Owned Reads endpoint whose `{id}` is the credential's stored `user_id` takes the owned row. A write records one unit
  of the row its request names: `POST /2/tweets` takes the with-URL row when its text holds a URL X would shorten, else
  the summoned row when its body has a `reply` key, else the plain row. A request X answers outside 2xx records no
  units. The estimate is an upper bound across runs, and says so. A credential whose `user_id` the store lacks never
  takes the owned row, which errs high. A quote counts each expansion at its most: `referenced_posts` adds 2 posts per
  post returned (a reply that also quotes) and `author_id` adds 1 user per post returned, so a thread page of 100 quotes
  at 300 posts, plus 100 users under `--authors` (Assumptions about X billing). (eng review: a quote must be
  deterministic to test, R10.)
- KTD11. **The client records the run's billable units.** A `Client` handed a log records into it the units of every
  request it sends, so commands that send several requests (lookups before an action, media upload, a thread) report
  each request without per-command code. A client handed none records nothing: an embedder that wants estimates hands
  one in (`ClientBuilder::request_log`, or `Auth::with_request_log` for a store-backed client), so only a caller that
  asked for a log keeps one. (code review: decided by xurl-rs-prime.) A `take` method drains the log and returns the
  entries since the last drain, and the count of each distinct resource once per run (KTD10) holds within one drain:
  `xr` drains once at the end of a run, and a long-lived embedder that drains per job counts per job, so its log never
  grows without bound. The public types the library builds for this work (the rate card, a request's units, the
  estimate, the reason a card is unavailable, and `Thread`) carry `#[non_exhaustive]`, as the types in
  `crates/xdk/src/webhooks/` and `crates/xdk/src/error.rs` do, so a later field or reason is a minor change (the
  `EnvOverrides` lesson in KTD8). (devex review: embedder surface.) The log is a cloneable handle a client takes when it
  is built, as clones of one `Client` already share its state through `Arc<Inner>`
  (`crates/xdk/src/api/request/mod.rs`); `xr` builds a new client at each of its 37 `make_client` calls
  (`crates/xurl-cli/src/cli/commands/mod.rs`) and its runner holds none, so the runner makes one log per run and
  `make_client` hands it to every client. The transport records each request it answers through `send_request` and
  `send_multipart_request`, and records nothing for `stream_request`, which the estimate leaves out (Scope Boundaries).
  The `/2/users/me` lookups `crates/xdk/src/auth/oauth2.rs` sends with its own HTTP client, at sign-in and at a refresh
  of a login that lacks its id, record into the same log, so R8 holds for them. (eng review.)
- KTD12. **`xr` carries `cost` in the stderr closing document, not in stdout.** Stdout stays X's response, which raw
  mode, `--raw`, and `jaq` pipelines depend on, and X owns the response's `meta`. The closing document,
  `{"status":"ok",...}`, is written whenever a run sent a request to X, not only when a warning fired; the error
  envelope and the dry-run envelope gain `cost` the same way. The `cancelled` document a declined prompt writes carries
  none, since every confirmation gate (`crates/xurl-cli/src/cli/commands/sending.rs`, `accounts.rs`) stands before the
  run's first request. Every key is additive, and `schema/output.schema.json` declares it. Amounts are decimal strings
  in US dollars. `cost` attaches where warnings do: `OutputConfig` holds the run's log, and each document that closes
  stderr (`write_kept_warnings`, `emit_error_envelope_as`, the dry-run envelope) takes `cost` from one method that
  drains the log and loads the card at most once per run, before the warnings are taken, since a load can raise one.
  (eng review: one owner, as `keeps_warning` is for warnings.) A dry run's quote comes from the requests themselves:
  `Call`, `MediaUpload`, and the thread builder each quote their requests without sending, the thread builder also
  answers the credential preflight as `media_upload_preflight` does for media, and `DryRun::answer`
  (`crates/xurl-cli/src/cli/commands/sending.rs`) takes one quote beside each credential, so no dry-run path can leave
  it out.
- KTD13. **One `cost` shape for every document, and one text line.** (devex review: R9 and R11 name what `cost` carries
  but not its keys; written so an agent branches on fields and never on prose. `/plan-eng-review` may rename a key
  before PR3, not after.) The closing document, the error envelope, and the dry-run envelope carry the same object:
  - `basis`: `estimate` after requests were sent, counted from what X returned and an upper bound across runs (KTD10);
    `quote` in a dry run, the most the run could cost (R10).
  - `currency`: `USD`. Every amount is a decimal string with the fewest decimals that are exact and at least three, such
    as `"0.200"`.
  - `total`: the sum of the priced requests, absent when no rate card is loaded.
  - `requests`: one entry per request in the order sent, each with `method`, `endpoint` (the spec path template, or the
    request's path without its query when no template fits), and `lines`, one per pricing row the request bills, each
    `{row, unit, count, amount}`, with `amount` absent when no card is loaded. `lines` is empty for a request X answered
    outside 2xx, which X does not bill (Assumptions about X billing). A request no row prices carries `unpriced` in
    place of `lines`: `no-row` when the endpoint table maps its endpoint to no row or no template fits it, and
    `row-not-in-card` when the table names a row the loaded card lacks, which a newer `xr` clears.
  - `rates`, present when a card is loaded: `as_of`, `source`, `age_secs`, and `stale: true` when a refresh failed and
    an older card served.
  - `unavailable`, present when no card is loaded: `reason` from the closed set `fetching-off`, `fetch-failed`,
    `card-invalid`, and `not-cached` (a dry run with no cached card); `message`, naming the underlying cause, such as
    the fetch error or the refused field; and `docs`, the `#cost-estimates` anchor of `crates/xurl-cli/README.md` in the
    form `crates/xurl-cli/src/cli/hints.rs` already links. The set gains members only in a minor, as `reason` does.

  Text output prints one line on stderr through `OutputConfig::info`, which `--quiet` and every structured format
  silence, worded as `cost: ~$0.025 for 2 requests (est., X rates as of 2026-12-12)`. An unpriced request adds
  `, 1 unpriced`, a stale card adds `, rates 2 days old`, and with no card the line reads
  `cost: not priced, 2 requests (rate card unavailable: <message>)`, except under `fetching-off`, where text prints no
  line: the caller turned pricing off, and the structured `cost` still says why (eng review). The dry-run text summary
  (`crates/xurl-cli/src/cli/output/dry_run.rs`) gains `Would cost at most ~$7.530 for 7 requests.`, the quote of a
  5-page thread: 5 pages of 300 posts and 2 lookups of 3, 1,506 posts at $0.005 (KTD10). Text wording is not
  contract (README § "Stability"); the structured keys are, and `xr schema --envelope` shows them.

### High-Level Technical Design

How a price reaches a run:

```mermaid
flowchart TB
  P[X pricing page .md] -->|daily job, assembler, gate, App merge| R[pricing/x-api-rates.json on main]
  R -->|same card, auto-merged pull request| D[dev copy, which the release drift gate checks]
  R -->|HTTPS fetch by xr, 8 h cache| C[cache in the token store's directory]
  C --> L[xdk rate card]
  T[endpoint to row table in xdk] --> U[client log of billable units]
  Q[each request and response] --> U
  U --> E[estimate: units times prices]
  L --> E
  E --> X[xr: cost line on stderr, or cost in the closing document]
```

How `xr thread` spends its requests:

```mermaid
flowchart TB
  I[read the given post] --> D{is it a reply?}
  D -->|no| S[root = given post]
  D -->|yes| F[read the root by conversation_id]
  F --> S
  S --> Pg[search conversation_id:root, 100 per page]
  Pg --> N{next_token and pages under cap?}
  N -->|yes| Pg
  N -->|no| B[build the tree from replied_to links]
  B --> O[ordered tree, orphans, meta]
```

### Assumptions about X billing

- A response outside 2xx is not billed.
- `includes.media`, polls, and places are not billed, since the pricing page lists no row for them.
- Owned Reads pricing applies when the path's `{id}` is the signed-in user; the page also requires that user to own the
  developer app, which `xr` cannot see.
- "Post: Create (with URL)" means a post whose text holds a link X shortens; the pricing page does not define it.
- A post references at most 2 others (a reply that also quotes), and `author_id` adds 1 user per post, which bounds a
  quote (KTD10).

### Risks

| Risk                                                                                                                                                 | Mitigation                                                                                                                                                                                                                                                      |
| ---------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The stderr closing document now appears on every run that sends a request, and a caller that treated an empty stderr as success may read it as noise | The document is the format's existing one (`AGENTS.md` § "Output formats"); `/devex-review` on PR3 checks the change; the README and `AGENTS.md` state when it is written                                                                                       |
| X redesigns the pricing page                                                                                                                         | The assembler fails without writing (KTD6) and the job goes red; the last good card stays in use                                                                                                                                                                |
| The App's bypass lets its token merge any pull request into `main`                                                                                   | Its key is a secret of the `rates` environment, which only `main` deploys to; the bypass works only through a pull request; the gate and `--match-head-commit` hold each merge to the one file; `/cso` on PR1 reviews the App's permissions and the gate (KTD7) |
| The `dev` pull request fails a required check and never merges                                                                                       | `scripts/release/drift.sh` refuses the next release cut while `main`'s card is missing from `dev`, and the job summary links the open pull request (KTD7)                                                                                                       |
| X renames or removes a pricing row                                                                                                                   | The card commits and the job fails naming the row; estimates report the endpoint unpriced until the table follows (KTD7, KTD9)                                                                                                                                  |
| The fetched card is untrusted input                                                                                                                  | Size cap, strict format, version check (KTD5); prices only change displayed numbers                                                                                                                                                                             |
| URL detection differs from X's                                                                                                                       | The with-URL rate is over 13 times the plain one and 20 times the summoned one, so the detector errs toward the URL row (Open Questions)                                                                                                                        |

### System-Wide Impact

- **New network egress from `xr`:** one HTTPS GET to `raw.githubusercontent.com` at most every 8 hours. The README
  states it, and `XURL_RATES_URL=off` turns it off.
- **`main` between releases:** rate card merges land on `main` outside the release flow, each a GitHub-signed squash
  commit from the App, and `RELEASES.md` says so beside the drift gate that holds a cut until `dev` has the card.
- **Test isolation:** from PR3 on, the CLI's spawn helpers (`common::xr()` and its siblings) set `XURL_RATES_URL=off`,
  in-process runs default to off through `RunHooks` (KTD8), and `crates/xurl-cli/tests/all/offline_guard.rs` treats the
  variable as an endpoint variable that may be `off` or a loopback address. Off rather than the closed port keeps every
  golden fixture's `cost` at `fetching-off`, where a refused connection would put an OS-specific error in `message`, and
  costs no connection attempt per run. A test of `fetch-failed` points one run at `http://127.0.0.1:1` and asserts the
  reason, not the message. The library's loader tests pass their mock's URL to the loader. (eng review.)
- **Help:** `xr --help` lists `XURL_RATES_URL` from PR3 on, since `crates/xurl-cli/tests/all/agentic_tests.rs` fails for
  a variable either crate reads that the help leaves out.
- **Golden fixtures:** dry-run envelopes and the structured success documents gain `cost`, so those fixtures move in
  PR3, the change the surface names.
- **`AGENTS.md`:** § "Output formats" (the `cost` key and when the closing document is written), § "Where a change goes"
  (the new variable, and `xdk::pricing` in rule 2's list of the library's `tracing` targets), § "Adding a command
  family" (the pricing row).

---

## Implementation Units

xurl-rs ships plan work as a stack of PRs, one stack per slot, and `AGENTS.md` § "Where a change goes" makes an `xr`
command a separate change from the library work it exposes. The groups below follow both rules.

### PR1: Rate card pipeline

Waits on: nothing in code, and nothing waits on it: it is its own branch off `dev`. Its merge waits on Brett creating
the rate card App, whose id goes in `protect-main.json` and `protect-rates.json` (KTD7), which stalls no other PR. The
workflow runs from `main`, so its first run follows the release that carries it. A release that carries PR3 also carries
PR1, whose first card reaches `main` with it; before then every fetch answers 404 and reports `fetch-failed`.

### U1. Rate card assembler, first card, and schema

- **Goal:** turn X's pricing page into the rate card, and give the card the schema the gate holds it to.
- **Requirements:** R12. KTD5, KTD6, KTD7.
- **Dependencies:** none.
- **Files:** `scripts/assemble-x-rates.sh`, `scripts/tests/assemble-x-rates.bats`,
  `scripts/tests/fixtures/x-pricing.md`, `pricing/x-api-rates.json`, `pricing/x-api-rates.schema.json`,
  `.github/tool-versions` (`check-jsonschema`), `.github/workflows/ci.yml` and `scripts/hooks/pre-push` (the
  `Release scripts` job and its pre-push mirror run `bats scripts/tests` beside `bats scripts/release/tests`, the mirror
  only when a push changes `scripts/assemble-x-rates.sh` or `scripts/tests/`, as step 18 does for `scripts/release/`).
- **Approach:**
  1. Parse the three tables by their headings; read each price as a decimal string and each unit as `resource` or
     `request`.
  2. Write the card with the source URL, format version 1, and `as_of`, kept from the previous card when the rows match.
  3. Commit the first card, assembled from the live page.
  4. Write `pricing/x-api-rates.schema.json` for format version 1, and pin `check-jsonschema` in
     `.github/tool-versions`.
  5. The script takes `<pricing-page.md> <card.json>`, reads the card already at the output path for `as_of`, and prints
     its usage under `--help`, so a maintainer runs the job's step by hand against a saved page. Each failure is one
     line on stderr that names the heading or row and the fix, such as `assemble-x-rates: no "Write operations" table in
     page.md: the page layout changed; update the parser and scripts/tests/fixtures/x-pricing.md`, and exits 1. (devex
     review: maintainer flow.) An optional `--as-of <YYYY-MM-DD>` stands in for the run's UTC date, which the job never
     passes and the bats suite always does, so the date scenario is deterministic. (eng review.)
- **Patterns to follow:** `scripts/diff-x-openapi-spec.sh` for a script the drift job calls;
  `scripts/release/tests/*.bats` for bats layout.
- **Test scenarios:**
  - The fixture page yields 12 read rows, 16 write rows, and the 12 Owned Reads endpoints at $0.001.
  - A page missing the "Write operations" table exits non-zero and writes nothing.
  - A row whose price cell is not a dollar amount exits non-zero and names the row.
  - Two runs over the same page produce byte-identical cards.
  - A page with one price changed writes that price and sets `as_of` to the date `--as-of` gives.
  - The Owned Reads endpoints are written as spec path templates (`/2/users/{id}/bookmarks`).
  - The card the fixture page yields validates against the schema; a card with an unknown key, or a price that is not a
    decimal string, does not.
- **Verification:** the bats suite passes in CI, and the committed card matches the live page.

### U2. Daily job, the gate, and the two pull requests

- **Goal:** keep the card current on `main` and `dev` without a person, through the narrow gate KTD7 sets.
- **Requirements:** R12. KTD5, KTD7.
- **Dependencies:** U1.
- **Files:** `.github/workflows/x-rates-drift.yml`, `scripts/x-rates-gate.sh`, `scripts/tests/x-rates-gate.bats`,
  `scripts/tests/fixtures/` (saved pull request JSON), `.github/rulesets/protect-main.json`,
  `.github/rulesets/protect-rates.json`, `RELEASES.md`, `AGENTS.md`, `CONCEPTS.md`.
- **Approach:**
  1. Schedule daily and on `workflow_dispatch`; fetch `https://docs.x.com/x-api/getting-started/pricing.md` with retry;
     mint the App's token in a job bound to the `rates` environment, after a job with no environment has assembled the
     card and checked it against the schema.
  2. Run the assembler against `main`'s card; when it differs and no `release/*` pull request to `main` is open, commit
     the card and open the two pull requests KTD7 lists, gating and merging the one to `main` first.
  3. `scripts/x-rates-gate.sh <pr.json> <card> <validated-card> <app-slug>` reads the output of
     `gh pr view --json author,files,headRefName,headRefOid,headRepository` from a file, so the bats suite drives it
     from fixtures, and takes the App's slug from the token step, the one author it passes; it prints the `headRefOid`
     it checked on a pass, which the merge passes to `--match-head-commit`, and each refusal is one line naming the
     condition, with exit 1.
  4. Write the row diff and both pull request links to the job summary; fail the job when the fetch, the assembler, or
     the gate fails, and after the merge when a row was removed or renamed.
  5. Add the App to `protect-main.json` as a bypass actor (`actor_type: Integration`, the App's id,
     `bypass_mode: pull_request`), and write `protect-rates.json`; xurl-rs-prime applies both with `gh api -X PUT` once
     Brett has created the App.
  6. Add to `RELEASES.md` that `main` takes rate card merges between releases and that the drift gate holds a cut until
     `dev` has the card.
  7. Add a `### Rate card job` runbook to `AGENTS.md` beside § "Spec-refresh PRs": what each red run means (the fetch
     failed; the assembler refused the page and left the last card in place; the gate refused the pull request and named
     the condition; a row was removed or renamed and the card landed), the assembler command that reproduces a run from
     a saved page, and, for a renamed row, the endpoint table in `crates/xdk/src/api/pricing/rows.rs` that the coverage
     walk names and the fixture card `crates/xdk/tests/fixtures/x-api-rates.json` that the walk reads, which follow the
     renamed row together. Add `Rate card` to `CONCEPTS.md` under § "Spec automation". (devex review: a scheduled job's
     red run reaches a person only through its summary, so the summary names the runbook.)
- **Patterns to follow:** `.github/workflows/spec-drift.yml` (retry fetch, concurrency key, SHA-pinned actions, report
  steps).
- **Test scenarios** (`scripts/tests/x-rates-gate.bats`, from saved pull request JSON):
  - A pull request from `rates/x-api-rates` in this repository, by the App, changing only a valid card passes and prints
    its `headRefOid`.
  - Each of these is refused, naming its condition: another head branch name; a head in a fork; another author; a second
    changed file; the card renamed or deleted; a card over 256 KiB; a head card that differs from the validated one.
  - The card the gate compares with is the one the workflow checked against `main`'s schema, not one read from the head.
- **Verification:** `actionlint` and the bats suite pass. After the release that carries PR1, with both rulesets
  applied, a dispatched run with the card unchanged opens nothing, and the first run that finds a changed row shows in
  its summary one verified squash commit on `main` and the auto-merged pull request on `dev`.

### PR2: Pricing in the library

Waits on: nothing; the base of the PR2, PR3, PR5 stack. Until PR1's card is on `main`, the loader reports the card
unavailable. (eng review: PR1 left the stack.)

### U3. Rate card types, loader, and cache

- **Goal:** give `xdk` a parsed rate card it fetches and caches when its caller asks.
- **Requirements:** R11, R13. KTD5, KTD8.
- **Dependencies:** none in code.
- **Files:** `crates/xdk/src/api/pricing/mod.rs`, `crates/xdk/src/api/pricing/card.rs`,
  `crates/xdk/src/api/pricing/loader.rs`, `crates/xdk/tests/fixtures/x-api-rates.json`,
  `crates/xdk/tests/all/pricing_loader_tests.rs`.
- **Approach:**
  1. Parse the card into micro-dollar prices keyed by row name; reject unknown format versions, files over the size cap,
     and malformed rows.
  2. Load: a fresh cache is used as is; a stale or absent cache is refreshed; a failed refresh falls back to a stale
     cache, else reports unavailable with a reason.
  3. Expose a cache-only load for dry runs, and the default URL as a public constant (KTD8).
  4. Record a failed fetch in the cache file and send none for an hour after it (KTD8).
- **Patterns to follow:** `crates/xdk/src/store/layout.rs` for paths in the store's directory.
- **Test scenarios:**
  - A cache written 7 hours ago is used and no request reaches the mock.
  - A cache written 9 hours ago is refreshed from the mock and rewritten.
  - A refresh answering 500 keeps the 9-hour-old card and reports it stale.
  - No cache and a closed port report unavailable, naming the fetch failure.
  - A load given no URL sends nothing and reports fetching turned off.
  - Format version 2 and a 10 MB body are each refused as unavailable; the 10 MB body is refused once 256 KiB has
    arrived, before the rest is read.
  - A fetch that fails is recorded; a second load 30 minutes later sends nothing and reports `fetch-failed` with the
    recorded cause; one 61 minutes later fetches again.
  - A redirect from the rates URL is not followed, and the load reports `fetch-failed`.
  - The cache-only load never sends a request.
  - A cache path in a directory that cannot be written still yields the fetched card for the run, and emits one WARN
    event at target `xdk::pricing` naming the path.
- **Verification:** the loader tests pass offline, and the semver gate shows only additions to `xdk-rs`.

### U4. Estimator, endpoint table, and client log

- **Goal:** record what every request a `Client` sends bills, and price it with a loaded card.
- **Requirements:** R8, R10, R11. KTD9, KTD10, KTD11.
- **Dependencies:** U3.
- **Files:** `crates/xdk/src/api/pricing/rows.rs`, `crates/xdk/src/api/pricing/estimate.rs`,
  `crates/xdk/src/api/request/call.rs`, `crates/xdk/src/api/request/transport.rs`, `crates/xdk/src/api/media_upload.rs`,
  `crates/xdk/tests/all/pricing_coverage.rs`, `crates/xdk/tests/all/pricing_estimate_tests.rs`, `AGENTS.md`.
- **Approach:**
  1. Classify every declared endpoint; move the template choice out of `supported_auth_for_request` into one function
     that returns the template, and match raw paths through it (KTD9).
  2. Make the log a handle a client takes when built, recording nothing without one; record in `send_request` and
     `send_multipart_request`, not in `stream_request`; record the `/2/users/me` lookups in
     `crates/xdk/src/auth/oauth2.rs` (KTD11).
  3. Count units for reads from the response, for writes from the request, and for quotes from the request alone (a
     read's quote is its page size, or one resource for a single lookup, plus each expansion at its most, KTD10); give
     `Call` and `MediaUpload` a quote method that sends nothing.
  4. Record each request's units in the client's log; expose the log, and a function that prices units with a card.
  5. Add the pricing-row bullet to `AGENTS.md` § "Adding a command family".
- **Execution note:** write the coverage walk first and let it list every unclassified endpoint.
- **Test scenarios:**
  - A search page of 100 posts with 100 `includes.users` (40 distinct), priced with the fixture card, estimates $0.50 +
    $0.40.
  - Recording units sends no request to the rates URL.
  - A post that appears in `data` and in `includes.posts` counts once.
  - A read of `/2/users/{id}/bookmarks` with the stored user's id takes $0.001 per post; with another id it takes the
    post rate.
  - `POST /2/tweets` with `https://a.example`, with `example.com`, with a `reply` key and no URL, and with neither,
    takes the with-URL, with-URL, summoned, and plain rows.
  - A raw `DELETE /2/users/{id}/likes/{tweet_id}` matches its template and takes `Interaction: Delete`.
  - A raw request to a path no template fits is unpriced, and so is one to a host other than the client's base URL.
  - Two templates that fit a raw path equally and name different rows leave it `no-row`; the auth lookup's answer for
    the same path is unchanged.
  - A read of `/2/users/{id}/bookmarks` under a credential whose store entry has no `user_id` takes the post rate.
  - A refresh that sends `/2/users/me` records that lookup in the log beside the request it preceded.
  - A `stream_request` records nothing.
  - Two clients built with one log handle write to the same log, and one `take` drains both.
  - A `Call` for a search of 100 with `referenced_posts` quotes 300 posts and sends nothing.
  - A 403 answer records no units.
  - A media upload's four phases each record an entry.
  - The walk fails naming an endpoint removed from the table.
- **Verification:** both new test files pass, and the walk names no unclassified endpoint.

### PR3: Estimates in `xr` output

Waits on: PR2, stacked on it. A separate PR per `AGENTS.md` § "Where a change goes", which makes the `xr` surface a
separate change from the library work.

### U5. `cost` line, `cost` key, and dry-run quotes

- **Goal:** show every run's estimate to people and agents.
- **Requirements:** R8, R9, R10, R11. KTD12, KTD13.
- **Dependencies:** U4.
- **Files:** `crates/xurl-cli/src/cli/output/mod.rs`, `crates/xurl-cli/src/cli/output/dry_run.rs`,
  `crates/xurl-cli/src/cli/output/cost.rs`, `crates/xurl-cli/src/cli/envelope.rs`, `crates/xurl-cli/src/cli/env.rs`,
  `crates/xurl-cli/src/cli/mod.rs` (the `xr --help` line), `crates/xurl-cli/src/cli/runner.rs` (the run's log and
  `RunHooks`), `crates/xurl-cli/src/cli/commands/mod.rs` (`make_client`), `crates/xurl-cli/src/cli/commands/sending.rs`
  (`DryRun::answer`), `crates/xurl-cli/tests/all/dry_run_guard.rs`, `schema/output.schema.json`,
  `crates/xurl-cli/tests/common/`, `crates/xurl-cli/tests/all/offline_guard.rs`,
  `crates/xurl-cli/tests/all/cost_output_tests.rs`, the dry-run and success golden fixtures,
  `crates/xurl-cli/README.md`, `AGENTS.md`, `CONCEPTS.md`, and a guide under `docs/migrating/` for the release that
  ships it (README § "Stability"). The release is a minor (Brett): PR3's changelog entry for the closing document goes
  under `### Added`, and the guide restates when stderr carries a document.
- **Approach:**
  1. Make one log per run in the runner and hand it to `make_client`; `OutputConfig` drains it into the one text line,
     or into `cost` on the closing document, error envelope, or dry-run envelope (KTD12).
  2. Write the closing document whenever the log is non-empty.
  3. Load the card from the token store's directory only once the run has recorded a request's units, or for a dry run's
     quote, cache-only under `--dry-run`, so a command that never reaches X (`xr schema`, `xr auth status`, help)
     fetches nothing.
  4. Read `XURL_RATES_URL` in `env.rs` for the process path and from `RunHooks` in process, default off, list it in
     `xr --help`, and set it to `off` in the spawn helpers (KTD8, System-Wide Impact).
  5. Extend `dry_run_guard.rs`, which already runs every command for real and under `--dry-run` against the mock, so it
     fails for a real run whose `cost.requests` count differs from the requests the mock received, and for a dry run
     with no `cost.requests` entry, so R8 and R10 hold for every command rather than the few named below.
  6. Document the key, the line, the variable, and the egress in a `### Cost Estimates` section of
     `crates/xurl-cli/README.md` under § "Agent-Native Features", whose anchor every `unavailable.docs` names (KTD13):
     the `cost` object with one JSON example, the text line, that an estimate is an upper bound, the host, cadence,
     cache path, and `User-Agent` of the fetch, and the switch that turns it off. Restate § "Machine-Readable Output"
     for when the closing document is written, and add `Cost estimate` to `CONCEPTS.md` under § "Command surface".
- **Patterns to follow:** `OutputConfig::write_kept_warnings` and `keeps_warning` for the closing document; `ErrorBody`
  for envelope keys; `crates/xurl-cli/src/cli/output/dry_run.rs` for the dry-run envelope.
- **Test scenarios:**
  - Covers AE2. A `post` with a URL under `--output json` leaves stdout as X's body and closes stderr with `cost` at
    $0.200.
  - Covers AE3. `whoami` with no card succeeds and `cost` names the reason.
  - A `follow` given a handle, from a store holding the caller's id, reports two requests (the handle lookup and the
    follow) and their total.
  - A run failing on its second request carries `cost` for the first in the error envelope.
  - Text output prints one `cost:` line; `--quiet` prints none; under `XURL_RATES_URL=off` text prints none.
  - Each `unavailable.reason` (`fetching-off`, `fetch-failed`, `card-invalid`, `not-cached`) appears on the run that
    causes it, with a `message` naming the cause and `docs` naming the README anchor.
  - A stale card serves with `rates.stale` true and its age; a card lacking a row the table names reports that request
    `unpriced: row-not-in-card`.
  - A dry run of `post` quotes $0.015 with the card cached and sends nothing.
  - A dry run with no cache quotes nothing, says the card is unavailable, and sends nothing to the rates URL.
  - `-s` streaming prints no `cost`.
  - `xr schema --list` and `xr auth status` send nothing to the rates URL.
  - `XURL_RATES_URL=off` sends nothing to any rates URL, and `cost` says fetching is off.
  - The resolver in `env.rs` maps unset and empty to the default URL, `off` to off, and any other value to itself, as a
    unit test: a spawned run with the variable empty would fetch from `raw.githubusercontent.com`.
  - An in-process run given no rates URL reports `fetching-off`.
  - `schema/output.schema.json` validates every new document.
- **Verification:** the suite passes, the moved golden fixtures change only by `cost`, and `/devex-review` runs on the
  PR.

### PR4: Thread in the library

Waits on: nothing in code or in merge order; its own branch off `dev`, built beside the stack. A separate PR per
`AGENTS.md` § "Where a change goes". (eng review.)

### U6. `Client::thread`, the `Thread` type, and tree assembly

- **Goal:** rebuild a conversation in `xdk`.
- **Requirements:** R2, R3, R4, R5, R6, R7. KTD2, KTD3, KTD4.
- **Dependencies:** none in code.
- **Files:** `crates/xdk/src/api/thread.rs`, `crates/xdk/src/api/response/types/threads.rs`,
  `crates/xdk/src/api/shortcuts.rs`, `crates/xdk/src/testing/mod.rs`,
  `crates/xdk/tests/fixtures/openapi/example_responses.json`, `crates/xdk/tests/all/thread_tests.rs`.
- **Approach:**
  1. The builder takes the post, `max_pages`, `authors`, and a starting page token.
  2. `send()` reads the given post and the root, pages search, and assembles the tree (KTD4). Every request carries the
     thread's own fields (KTD3), not `post_read_fields()`, which asks for three expansions and `user.fields`.
  3. Add the mock routes the thread's requests reach and fixtures with `referenced_posts` links.
  4. Give the builder a quote of its requests at the cap and the credential preflight its first request takes, both
     sending nothing (KTD12).
- **Patterns to follow:** `MediaUpload` for a multi-request builder; `read_posts` for errors beside data.
- **Test scenarios:**
  - Covers AE1. The given reply sits at depth 2 under the root, and the reply whose parent came back only in
    `includes.posts` heads an orphan subtree carrying that parent's id and post.
  - A root input sends two requests for a one-page conversation: the read and the search.
  - Children of one parent come out oldest first; equal times order by id.
  - Three pages with `max_pages` 2 report two pages fetched, not complete, and the third page's token.
  - A starting page token reaches the first search request.
  - Without `authors`, no request carries `author_id` or `user.fields`; with it, `includes.users` reaches the output.
  - A search page with `data` and an `errors` entry keeps the posts and the error.
  - A given post X answers not found fails with the not-found error and sends no search.
  - A given reply whose root X answers not found still succeeds: the search pages' posts come back, the root's error
    rides in `errors`, and the root's direct replies head orphan subtrees naming the root's id.
  - A root created 8 days before the clock is flagged older than the window; one 6 days 23 hours old is not.
  - A post whose `created_at` does not parse leaves the window flag absent rather than guessing.
  - Two posts naming each other as parent, and a post naming itself, each come out once, heading an orphan subtree.
  - The given post, returned by its lookup and again on a search page, appears once.
  - The quote at `max_pages` 2 is 2 search pages of 300 posts and 2 lookups of 3 posts, and sends nothing.
- **Verification:** the thread tests pass, and the semver gate shows only additions to `xdk-rs`.

### PR5: `xr thread`

Waits on: PR3, stacked on it, and PR4 merged. A separate PR per `AGENTS.md` § "Where a change goes".

### U7. The command and its family surfaces

- **Goal:** expose the thread to `xr` users and agents.
- **Requirements:** R1 to R7, R10. KTD2, KTD3.
- **Dependencies:** U5, U6.
- **Files:** `crates/xurl-cli/src/cli/mod.rs`, `crates/xurl-cli/src/cli/commands/reads.rs`,
  `crates/xurl-cli/src/cli/commands/mod.rs`, `crates/xurl-cli/src/cli/accepted_auth.rs`,
  `crates/xurl-cli/src/cli/commands/schema/mod.rs`, `crates/xurl-cli/src/cli/commands/validate.rs`,
  `crates/xurl-cli/src/cli/commands/examples.rs`, `crates/xurl-cli/src/cli/output/` (the text tree), `schema/`,
  `completions/`, `.anc.toml`, `crates/xurl-cli/tests/golden/help-thread.golden`,
  `crates/xurl-cli/tests/all/cli_tests/reads.rs`, `crates/xurl-cli/README.md`, `CONCEPTS.md`.
- **Approach:**
  1. Add `thread <post>` with `--max-pages` and `--authors`, checking the post with `valid_post_id` first. Each flag's
     help names what it costs: `--max-pages` reads "Search pages to fetch, 100 posts each, each post billed [default: 5]
     [1..25]", and `--authors` "Add each author's id, username, and name; X bills each distinct author once". The
     `after_help` example takes a post URL, as a person copies it from a browser, and says replies come from the last 7
     days.
  2. Route it in the reads group; print the tree as indented text, or the `Thread` document in a structured format. The
     text tree is the one text layout that is not colorized JSON, so it is specified here (devex review): one line per
     post on stdout, two spaces per depth level, `>` in the first column for the given post, then the id, `created_at`,
     `@username` under `--authors`, and the text on one line, with newlines shown as `\n` and every other control
     character escaped as the JSON rendering escapes it, since post text is untrusted
     (`docs/solutions/best-practices/sanitize-untrusted-text-before-terminal-display-2026-04-20.md`). Orphan subtrees
     follow under `Orphans (parent not returned):`, each headed by `parent <id>`. A last line counts the posts and pages
     and says replies come from the last 7 days.
  3. The run reports through `OutputConfig::warning`, a `warning:` line in text and an entry in `warnings` in a
     structured format, when the cap stopped paging (naming both ways on: rerun with a larger `--max-pages`, up to 25,
     for the whole tree; or `--cursor <token>` to continue with the older replies, which leaves out the newer ones this
     run printed, KTD2), when a failed request stopped the read (naming `meta.stopped_by`, the reset time when
     `reset_at` is set, and `--cursor <token>` when `next_token` is set), when the root is older than the search window
     (R6), and once per entry in `errors` (R7), so a person reading the tree sees what it lacks. The `meta` fields
     (KTD4) stay the keys an agent branches on.
  4. Fill each family surface the recipe in `AGENTS.md` names, each walk confirming it. Add `xr thread <post-url>` to §
     "Reading" of `crates/xurl-cli/README.md` and `Thread` to `CONCEPTS.md` under § "Command surface".
  5. A dry run names the credential through the same preflight the real run uses, as `dry_run_guard.rs` demands, and
     quotes the reads it could send at the cap.
- **Patterns to follow:** `search` in `crates/xurl-cli/src/cli/commands/reads.rs`; the family recipe.
- **Test scenarios:**
  - Covers AE4. `--dry-run thread <id> --max-pages 2` sends nothing and quotes 2 search pages plus 2 lookups at their
    maxima: 606 posts, $3.030 with the fixture card (KTD10).
  - `thread abc` refuses with `invalid-post-id` before any request.
  - A post URL resolves to its id.
  - `--max-pages 0` and `--max-pages 26` refuse with `invalid-args` at exit 2 before any request.
  - Text output indents each reply by its depth and marks the given post.
  - A post whose text holds `\x1b[31m` and a newline prints both escaped on one line.
  - Three pages with `--max-pages 2` print the cap warning naming `--max-pages` and `--cursor`.
  - A 429 on the second search page exits 0, prints the partial tree, and warns once naming the cursor.
  - `--output json thread` validates against `xr schema thread --full`.
  - The thread's `cost` reports one entry per request.
- **Verification:** every family walk passes, `help-thread.golden` exists, completions and schemas are fresh, and
  `/devex-review` runs on the PR and times the journey the DX review below sets: from a store holding a credential to
  the tree on stdout, against the mock.

---

## Verification Contract

| Gate                       | Command or check                                                                             | Applies to |
| -------------------------- | -------------------------------------------------------------------------------------------- | ---------- |
| Unit and integration tests | `cargo nextest run --workspace --no-fail-fast`                                               | PR2 to PR5 |
| Doc tests                  | `cargo test --doc --workspace`                                                               | PR2, PR4   |
| Local CI mirror            | `scripts/hooks/pre-push`                                                                     | every PR   |
| Assembler and gate         | `bats scripts/tests`                                                                         | PR1        |
| Workflows                  | `actionlint`                                                                                 | PR1        |
| Schemas and completions    | `scripts/generate-response-schemas.sh`, `scripts/generate-completions.sh`, then a clean tree | PR3, PR5   |
| Public API                 | the semver gate shows additions only in `xdk-rs`                                             | PR2, PR4   |
| Agent-native audit         | CI's `Agent-native audit` at or above its floor                                              | PR5        |

No unit sends a request to X. A manual run of a development `xr` sets `XURL_TOKEN_STORE` to a scratch path and points
`API_BASE_URL`, `TOKEN_URL`, `AUTH_URL`, and `XURL_RATES_URL` at `http://127.0.0.1:1`.

## Definition of Done

- Every requirement R1 to R13 has a passing test or a named check above.
- After the release that carries PR1, its job has run once from `workflow_dispatch` with both rulesets applied, and
  `pricing/x-api-rates.json` on `main` and on `dev` matches X's page.
- Every family walk and guard passes on PR5, and no golden fixture moved for a reason other than `cost` or the new
  command.
- `AGENTS.md`, `crates/xurl-cli/README.md`, and `CONCEPTS.md` describe the `cost` key, the rate card, `XURL_RATES_URL`,
  and `xr thread` as they ship.
- Each PR carries its review verdicts as PR comments: `ce-code-review` on all five, `/devex-review` on PR3 and PR5,
  `/cso` on PR1 (the App, its bypass on `main`, and the gate) and PR2 (network fetch of untrusted data).
- No abandoned-attempt code, scratch files, or unused helpers remain in any PR's diff.

---

## Developer Experience Review

`/plan-devex-review` round 1, run with no one to answer its questions: each choice below is settled from the code,
`AGENTS.md`, `crates/xurl-cli/README.md`, or `docs/solutions/`, and a choice only Brett can make is under Open
Questions. Mode: DX POLISH, since the plan extends a shipped CLI and its session-settled decisions stand. Product type:
a CLI tool, with a library surface (`xdk-rs`) and a maintainer workflow (the daily job). No web research and no outside
voice ran, since this review sends no network request and dispatches no subagent.

### Developer persona

```text
TARGET DEVELOPER PERSONA
Who:       an AI coding agent driving xr in JSON mode from a host's shell, with a stored credential
Context:   asked to read a conversation or act on X, spending the user's money on each request
Tolerance: reads every error literally, cannot ask, retries on what the envelope says, pays per token for every line
Expects:   one command per task, stable keys to branch on, a next_step on every refusal, stdout holding only the answer
Also:      a person reading text output; an embedder of xdk-rs; the maintainer who owns the daily job
```

Evidence: `AGENTS.md` § "Output formats" writes the structured formats for agents and text for people; the Problem Frame
names an agent in JSON mode first.

### Developer perspective

Predicted from the plan, not observed: no unit is built yet. "The user pastes `https://x.com/<user>/status/<id>` and
asks what the replies say. `xr --help` lists `thread` among the reads, and its help takes a URL, so I run
`xr --output json thread <url>`. Stdout is one `Thread` document: posts in order with `depth`, the given post named in
`meta`, and `complete: true`. Stderr closes with one document, and I read `cost.total` to tell the user the read cost
about half a dollar. On a long conversation `complete` is false and a warning names two ways on; a resumed `--cursor`
run would list replies as orphans, so I rerun with a larger `--max-pages`. Where the rates host is blocked,
`cost.unavailable.reason` is `fetch-failed`, and I say the estimate is missing instead of reporting $0. Those last two
steps rest on KTD13, which names the keys inside `cost`, and on U5, which restates when stderr carries a document; the
plan at `5ef331d5` had neither, and the confusion report below runs against it."

### Competitive benchmark

No research ran (no network requests in this review); the peers are from in-distribution knowledge and unverified.

| Tool                    | Start to result                                     | Time and evidence type              | DX choice                                                        | Source                      |
| ----------------------- | --------------------------------------------------- | ----------------------------------- | ---------------------------------------------------------------- | --------------------------- |
| `xr thread` (this plan) | a store holding a credential to the tree on stdout  | under 1 min, estimated: one command | one command; the tree with depth, orphans listed, cost on stderr | this plan                   |
| twarc2 `conversation`   | a configured bearer token to a conversation's posts | unknown, not measured               | returns search results; assembling the tree is the caller's work | in-distribution, unverified |
| infracost               | a configured project to a cost diff before apply    | unknown, not measured               | a quote before the change, beside the plan it prices             | in-distribution, unverified |
| LLM HTTP APIs           | one request to a `usage` object on its response     | not comparable: no setup boundary   | counts per response; the caller multiplies by a price list       | in-distribution             |

Target (settled by this review): Champion, under 2 minutes for the agent persona from a store holding a credential to
the tree on stdout. Feasible: the journey is one command, and installing and signing in are outside this plan.

### Magical moment

A person pastes a post URL from the browser into `xr thread` and sees the whole conversation as an indented tree with
their post marked `>`, and under it `cost: ~$0.510 for 3 requests (est., X rates as of 2026-12-12)`. The agent's
equivalent is the `Thread` document and `cost.total`. Vehicle (chosen over a README walkthrough, since an agent reads
`--help` before any README): the `after_help` example and the README § "Reading" line, both taking a URL (U7).

### Journey map

| Stage          | The developer does                                       | Friction found                                                                | Status                                      |
| -------------- | -------------------------------------------------------- | ----------------------------------------------------------------------------- | ------------------------------------------- |
| 1. Discover    | `xr --help`, `xr examples`, the README, the skill bundle | the skill bundle is in another repository                                     | deferred (Open Questions)                   |
| 2. Install     | an existing `xr`; no new step                            | none                                                                          | ok                                          |
| 3. Hello world | `xr thread <post-url>`                                   | help named no URL example and no flag cost                                    | fixed (U7)                                  |
| 4. Real usage  | `--max-pages`, `--authors`, `cost` in JSON               | `cost` had no keys; the cap and partial errors were invisible in text         | fixed (KTD13, U7)                           |
| 5. Debug       | read `cost.unavailable`, a red rate card job             | no closed reason set or docs anchor; no runbook; assembler errors unspecified | fixed (KTD13, U1, U2)                       |
| 6. Upgrade     | a minor or major `xr`; an `xdk-rs` minor                 | a documented stderr promise changes; new library types could not grow         | fixed in part (KTD11, U5); version to Brett |

### First-time developer confusion report

```text
FIRST-TIME DEVELOPER REPORT
Persona: the agent above. Attempting: xr thread on a pasted URL, against the plan at `5ef331d5`.
T+0:00  xr thread --help. Flags listed; nothing says --authors bills each author.        -> fixed: help names the cost (U7)
T+0:10  xr --output json thread <url>. Stdout is the Thread; stderr is not empty.
        README says an empty stderr means no warning; is something wrong?                 -> open: release type (Open Questions); README restated (U5)
T+0:15  cost has some shape; the plan names no keys. Parses message.                     -> fixed: KTD13
T+0:30  A long thread: complete false. --cursor resumes but orphans replies.             -> fixed: the cap warning names both ways on (U7)
T+1:00  Rates host blocked: "rate card unavailable", no code to branch on.                -> fixed: unavailable.reason and docs (KTD13)
T+1:30  Done, with the estimate missing stated, not reported as $0.
```

### What already exists

- `valid_post_id` and `post_id_guard.rs` for `invalid-post-id` before any request.
- `OutputConfig::info` (silent under `--quiet` and structured formats), `OutputConfig::warning`, and `keeps_warning`,
  which put a warning in text or in `warnings`.
- The closing document `{"status":"ok",...}`, `ErrorBody`, and the dry-run envelope with its text summary in
  `crates/xurl-cli/src/cli/output/dry_run.rs`.
- README anchors as `docs` links in `crates/xurl-cli/src/cli/hints.rs`, and `xr schema --envelope` for
  `schema/output.schema.json`.
- `help_claims_guard.rs` for the page-token check, and the family recipe's walks.
- `.github/workflows/spec-drift.yml` and § "Spec-refresh PRs" in `AGENTS.md`, the pattern for a scheduled job and its
  runbook.
- `docs/migrating/`, which holds guides for minors as well as majors.
- `docs/solutions/best-practices/sanitize-untrusted-text-before-terminal-display-2026-04-20.md`.

### Not in scope

- A command that loads or shows the rate card without a billed request: no unit names a verb for it, so a dry run with
  no cache reports `not-cached` instead.
- A flag that silences the closing document or the `cost` line in a structured format: `--quiet` silences the text line,
  and no unit names a flag.
- One text line per request: the line gives the run's total, and `cost.requests` carries each request.
- Measuring time to first result with telemetry: `xr` sends none, so `/devex-review` on PR5 times the journey instead.

### Implementation tasks

- [ ] **T1 (P1, human: ~2h / CC: ~15min)**: `xurl-cli` output: build the `cost` object and text line as KTD13 sets them.
  Surfaced by Pass 3 (no keys, no closed reason set). Files: `crates/xurl-cli/src/cli/output/cost.rs`,
  `crates/xurl-cli/src/cli/envelope.rs`, `schema/output.schema.json`. Verify: U5's scenarios.
- [ ] **T2 (P1, human: ~1h / CC: ~10min)**: docs: README § "Cost Estimates", the restated § "Machine-Readable Output",
  and a `docs/migrating/` guide. Surfaced by Passes 4 and 5. Verify: every `unavailable.docs` resolves to the anchor.
- [ ] **T3 (P2, human: ~2h / CC: ~15min)**: `xr thread` text tree, help, and warnings as U7 sets them. Surfaced by
  Passes 1 and 3. Files: `crates/xurl-cli/src/cli/output/`, `crates/xurl-cli/src/cli/mod.rs`. Verify: U7's scenarios.
- [ ] **T4 (P2, human: ~1h / CC: ~10min)**: `xdk` default URL constant, the cache-write warning, the log's `take`, and
  `#[non_exhaustive]` on new types (KTD8, KTD11). Surfaced by Passes 2 and 5. Verify: U3's scenario and the semver gate.
- [ ] **T5 (P2, human: ~1h / CC: ~10min)**: assembler usage and error lines, and the `### Rate card job` runbook (U1,
  U2). Surfaced by Pass 3. Verify: U1's bats scenarios name the heading or row.
- [ ] **T6 (P3)**: settle the five devex Open Questions before the PR each one touches (PR1 for the renamed row, PR2 for
  the failed-fetch cache, PR3 for the variable and the release type, after PR5 for the skill bundle).

## DX Review Scorecard

```text
+====================================================================+
|              DX PLAN REVIEW: SCORECARD                              |
+====================================================================+
| Dimension            | Score  | Before | Trend  |
|----------------------|--------|--------|--------|
| Getting Started      |  9/10  |  7/10  |  up    |
| API/CLI/SDK          |  8/10  |  6/10  |  up    |
| Error Messages       |  8/10  |  5/10  |  up    |
| Documentation        |  8/10  |  6/10  |  up    |
| Upgrade Path         |  7/10  |  4/10  |  up    |
| Dev Environment      |  7/10  |  7/10  |  same  |
| Community            |  7/10  |  6/10  |  up    |
| DX Measurement       |  7/10  |  5/10  |  up    |
+--------------------------------------------------------------------+
| TTHW                 | <1 min | <1 min | same (estimated)           |
| Competitive Rank     | Champion                                     |
| Magical Moment       | designed via after_help and README example   |
| Product Type         | CLI tool, with a library and a CI job        |
| Mode                 | POLISH                                       |
| Overall DX           |  8/10  |  6/10  |  up    |
+====================================================================+
| DX PRINCIPLE COVERAGE                                               |
| Zero Friction        | covered                                      |
| Learn by Doing       | covered (help example, dry-run quote)        |
| Fight Uncertainty    | covered (KTD13 reasons and docs)             |
| Opinionated + Escape | covered; the off value is open               |
| Code in Context      | covered (README JSON example)                |
| Magical Moments      | covered                                      |
| Agents Are Users     | covered                                      |
+====================================================================+
```

Scores before rate the plan at `5ef331d5`; scores after rate it with this review's changes, and the open questions keep
Upgrade Path, Dev Environment, and Community at 7. No dimension is below 6, and the time to first result is under the
Champion bound.

Error path matrix (agent-ready-v1), after this review:

| Path                                      | Class      | what | fix  | recovery | code | context | trace | redaction | channel | Cap  |
| ----------------------------------------- | ---------- | ---- | ---- | -------- | ---- | ------- | ----- | --------- | ------- | ---- |
| `thread abc`                              | usage      | pass | pass | N/A      | pass | N/A     | N/A   | pass      | pass    | none |
| `--max-pages 26`                          | usage      | pass | pass | N/A      | pass | N/A     | N/A   | pass      | pass    | none |
| rate card unavailable (the run succeeds)  | dependency | pass | pass | pass     | pass | pass    | N/A   | pass      | pass    | none |
| second request fails after a billed first | partial    | pass | pass | pass     | pass | pass    | N/A   | pass      | pass    | none |
| assembler refuses the page (CI)           | unexpected | pass | pass | pass     | fail | pass    | pass  | pass      | pass    | none |

Before this review the rate-card path failed code and context (no closed reason set, no cause), a CAP6. The assembler's
line names the heading and fix but carries no stable code; the job's red status and the runbook stand in for one, which
this review accepts for a maintainer script. The two usage paths reuse `invalid-post-id` and clap's `invalid-args`, both
with a step. A dry run and `--verbose` exist; the blast radius of every new path is one stderr document or line.

Unresolved decisions from this review: the five devex items under Open Questions.

## Engineering Review

`/plan-eng-review` round 1, run with no one to answer its questions: each finding below is settled from the code, the
vendored spec, `AGENTS.md`, `crates/xurl-cli/README.md`, or `docs/solutions/`, and folded into the KTD or unit it names;
a choice only Brett can make is under Open Questions. The session-settled decisions and R1 to R13 and AE1 to AE4 stand
unchanged. No outside voice, web research, or network request ran, and no subagent was dispatched. Every receipt is a
static read of this clone at `b9bdc63f`, whose code matches `7d4a5bf7`.

### Scope challenge

- **What exists:** `Client` state shared across clones through `Arc<Inner>` (`crates/xdk/src/api/request/mod.rs`), with
  `last_rate_limit` as the precedent for per-client recorded state; `RequestTarget::Template` carrying the spec path a
  request was built from; the template matcher inside `supported_auth_for_request`
  (`crates/xdk/src/api/auth_matrix.rs`); `write_atomically` (`crates/xdk/src/store/atomic.rs`); `media_upload_preflight`
  for a multi-request dry run; the release guard's discovery of `extra_paths`, which `scripts/sync-dev-after-release.sh`
  also excludes from its sync, so `pricing/` survives a release on `dev`.
- **Complexity:** about 45 changed files and 4 new library modules (`pricing/card`, `pricing/loader`,
  `pricing/estimate`, the thread builder) [estimated: counted from the units' Files lines]. The gate trips; the
  arrangement question settles from `AGENTS.md` § "Where a change goes", which makes each library change and the `xr`
  change that exposes it separate PRs, so no smaller arrangement keeps the feature set. Result: scope accepted as-is.
- **Already done:** none. `git log origin/dev --since=2026-12-11` over `crates`, `scripts`, and `.github` shows nothing,
  and no `pricing/` directory or thread builder exists.
- **S1** [INFORMATIONAL] (confidence: 8/10) PR1 line "Merging waits on Brett approving the `dev` ruleset bypass" with
  PR2 "Waits on: PR1": an external approval sat at the base of a five-PR stack, and U6 has "Dependencies: none in code".
  Disposition: accepted; PR1 and PR4 leave the stack (Execution profile, the PR "Waits on" lines).

### Premises

| Premise                                                               | Receipt                                                         | Verdict    |
| --------------------------------------------------------------------- | --------------------------------------------------------------- | ---------- |
| The vendored spec is 2.175                                            | `crates/xdk/vendor/x-api-openapi.json` `.info.version`          | true       |
| `post.fields` lists neither `author_id` nor a parent link             | `components.parameters.PostFieldsParameter` enum                | true       |
| `expansions` offers `author_id` and `referenced_posts`                | `components.parameters.PostExpansionsParameter` enum            | true       |
| Recent search takes 10 to 100 per page and `sort_order=recency`       | `/2/tweets/search/recent` parameters                            | true       |
| `post_read_fields()` asks three expansions and `user.fields`          | `crates/xdk/src/api/shortcuts.rs:1877`                          | true       |
| `MediaUpload` is a builder whose `send()` sends several requests      | `crates/xdk/src/api/media_upload.rs:54`, `:154`                 | true       |
| `EnvOverrides` has public fields and no `#[non_exhaustive]`           | `crates/xdk/src/config/mod.rs:113`                              | true       |
| The semver gate checks `xdk-rs` alone                                 | `.github/workflows/ci.yml:406`                                  | true       |
| The release guard reads `extra_paths`; the release cut uses it        | `scripts/release/guarded-paths.sh`; `cut-release-branch.sh:291` | true       |
| `dev` takes changes only by PR, signed, bypassed by one role          | `.github/rulesets/protect-dev.json`                             | true       |
| `OutputConfig::info` is silent under `--quiet` and structured formats | `crates/xurl-cli/src/cli/output/mod.rs:596`                     | true       |
| `trends -n` refuses out of range through clap                         | `crates/xurl-cli/src/cli/families/trends.rs:65`                 | true       |
| `xr usage` reads `/2/usage/tweets` and `/2/usage/credits`             | `crates/xdk/build.rs:256`                                       | true       |
| The help walk fails for an unlisted variable                          | `crates/xurl-cli/tests/all/agentic_tests.rs:348`                | true       |
| README promises an empty stderr when no warning fired                 | `crates/xurl-cli/README.md:809`                                 | true       |
| X's prices and row counts as the plan quotes them                     | X's pricing page, not fetched in this review                    | unverified |
| The 2026-12-12 probe's fields                                         | a live request, not repeated                                    | unverified |
| GitHub signs a contents-API commit made with the workflow token       | GitHub behavior, not checked                                    | unverified |
| A post references at most 2 others                                    | X behavior, not checked                                         | unverified |

`unverified=4`.

### 1. Architecture

Two shapes. For the thread, shape A (the plan) is `Client::thread(post)` returning a builder whose `send()` hides the
field policy (KTD3), the root read, paging, and assembly; shape B exports a pure
`Thread::assemble(posts, includes, given, root)` and leaves the page loop to `xr`. A is picked: B puts KTD3's field list
and the loop in the binary, a second home for one policy, and the binary's paging helpers serve one-request lists. A
keeps B's pure function inside (KTD4). For the units log, shape A (the plan) records at the transport; shape B has each
command report its requests. A is picked: one recording point against 37 client sites. Red flags screened: split
ownership of the log (A1), two matchers for one template choice (Q1), a dry run that reports credentials and would
report quotes by a second route (A4), and two hand-kept lists, the endpoint table against `SHORTCUT_TEMPLATES` (held by
the coverage walk, the repo's convention) and the fixture card against the committed card (Q5).

- **A1** [CRITICAL] (confidence: 9/10) `crates/xurl-cli/src/cli/commands/mod.rs:79`:
  `Client::new_with_user_agent(cfg, auth, USER_AGENT)` runs at 37 call sites and the runner holds no client, so "`xr`
  drains once at the end of a run" had no owner, and a log per client would lose every request but the last client's.
  Disposition: accepted; the log is a handle the runner makes and `make_client` passes on, and `OutputConfig` drains it
  where it takes warnings (KTD11, KTD12, U4, U5).
- **A2** [CRITICAL] (confidence: 9/10) `crates/xurl-cli/src/cli/runner.rs`, `run_with_hooks`:
  `flags: &FlagEnv::default()` and `&RunHooks::default()`. With `EnvOverrides` closed to a new field, an in-process run
  had no slot for the rates URL, and an unset URL meaning the production one would send every in-process test that
  reaches the mock on to `raw.githubusercontent.com`, past `offline_guard.rs`, whose in-process seam is `EnvOverrides`.
  Disposition: accepted; only the process path applies the default, `RunHooks` carries it in process with off as its
  default (KTD8, System-Wide Impact, U5).
- **A3** [INFORMATIONAL] (confidence: 8/10) `crates/xdk/src/auth/mod.rs:372`:
  `get_oauth2_header(&mut self, http: &reqwest::Client, ...)`; the sign-in and refresh `/2/users/me` lookups in
  `crates/xdk/src/auth/oauth2.rs` go out on that client, not through `send_request`, so a transport-only log misses
  billed reads R8 covers. Disposition: accepted (KTD11, U4).
- **A4** [INFORMATIONAL] (confidence: 8/10) `crates/xurl-cli/src/cli/commands/sending.rs:190`:
  `DryRun::answer(self, out, stdout, credentials: impl IntoIterator<Item = Credential>)` receives no request, so R10's
  quote had no route into 11 `DryRun::new` sites and the helpers that build credentials. Disposition: accepted; each
  request's quote rides beside its credential (KTD12, U4, U5, U6).
- Distribution: no new artifact; the rate card ships through `dev` and never `main` (KTD7), verified above.

### 2. Code quality

- **Q1** [INFORMATIONAL] (confidence: 9/10) `crates/xdk/src/api/auth_matrix.rs:184`:
  `pub fn supported_auth_for_request(method: &str, path: &str) -> Option<Vec<WireScheme>>` returns schemes and
  intersects ties, so KTD9's "matched by the auth matrix's matcher" could not yield a template; a copy would be a second
  matcher. Disposition: accepted; one function returns the template, ties with different rows are `no-row`, a foreign
  host is `no-row` (KTD9, U4).
- **Q2** [INFORMATIONAL] (confidence: 8/10) KTD2 and U7 said a resumed run "lists replies whose parents were on earlier
  pages as orphans"; under `sort_order=recency` earlier pages hold newer posts and a parent is older than its reply, so
  the cap cuts the replies nearest the root. Disposition: accepted; wording fixed (KTD2, U7).
- **Q3** [INFORMATIONAL] (confidence: 9/10) U5's "A `like` given a handle": `crates/xurl-cli/src/cli/mod.rs:1352`
  declares `Like { post_id: String, ... }`. Disposition: accepted; the scenario is `follow` given a handle (U5).
- **Q4** [INFORMATIONAL] (confidence: 7/10) `AGENTS.md` § "Where a change goes", rule 2, lists the library's `tracing`
  targets, and KTD8 adds `xdk::pricing`. Disposition: accepted (System-Wide Impact).
- **Q5** [INFORMATIONAL] (confidence: 6/10) the coverage walk reads `crates/xdk/tests/fixtures/x-api-rates.json` while
  the job commits `pricing/x-api-rates.json`; a renamed row leaves the walk green until the fixture follows. Reading the
  committed card instead would turn every open PR red on the day X renames a row. Disposition: accepted; the runbook
  names both (U2).
- **Q6** [INFORMATIONAL] (confidence: 8/10) KTD13's example "Would cost at most ~$2.510 for 7 requests" counts 100 posts
  a page, but KTD3 asks `expansions=referenced_posts` on every request, whose posts KTD10 bills. Disposition: accepted;
  the example reads $7.530 with its arithmetic (KTD10, KTD13).
- Withdrawn: a first pass had the `cancelled` document carry `cost`; both gates,
  `crates/xurl-cli/src/cli/commands/sending.rs:346` and `crates/xurl-cli/src/cli/commands/accounts.rs:364`, stand before
  any request, so KTD12 says it carries none.

### 3. Tests

Framework: Rust, `cargo nextest` with the `all` and `isolated` binaries, bats for scripts; the guards and walks
`AGENTS.md` names hold the family surfaces, and new test files need a `mod` line, which `test-layout/undeclared-module`
enforces.

```text
CODE PATHS                                              USER FLOWS
[+] scripts/assemble-x-rates.sh (U1)                    [+] xr thread <url>
  ├── [★★★ PLANNED] tables, refusals, determinism         ├── [★★★ PLANNED] tree, marked post, depth (U7, AE1)
  ├── [★★  PLANNED] as_of via --as-of (T5)                ├── [★★  PLANNED] cap warning, both ways on (U7)
  └── [★★  PLANNED] owned endpoints as templates (T6)     ├── [★★  PLANNED] escaped control characters (U7)
[+] xdk pricing loader (U3)                             │   └── [★★  PLANNED] invalid id, out-of-range pages (U7)
  ├── [★★★ PLANNED] fresh, stale, refresh, 500, off       [+] any command under --output json
  ├── [★★  PLANNED] 1 h hold after a failed fetch (P1)    ├── [★★★ PLANNED] cost on success and error (U5)
  ├── [★★  PLANNED] cap stops the read; no redirect       ├── [★★  PLANNED] every command's cost count (T4, walk)
  └── [★★  PLANNED] unwritable cache path warns once      └── [★★  PLANNED] each unavailable.reason (U5)
[+] xdk estimate, table, log (U4)                       [+] --dry-run
  ├── [★★★ PLANNED] reads, owned, writes, non-2xx         ├── [★★  PLANNED] quote with a cached card (U5)
  ├── [★★  PLANNED] matcher ties, foreign host (Q1)       ├── [★★  PLANNED] no cache: not-cached, nothing sent
  ├── [★★  PLANNED] oauth2 lookup, stream, shared log     └── [★★  PLANNED] every command's quote (T4, walk)
  └── [★★  PLANNED] quote bounds (T7)                   [+] rates fetch in tests
[+] xdk thread (U6)                                       ├── [★★  PLANNED] resolver unit test (T2)
  ├── [★★★ PLANNED] tree, orphans, paging, errors         └── [★★  PLANNED] in-process default off (A2)
  ├── [★★  PLANNED] cycle, self-parent, duplicate (T1)
  └── [★★  PLANNED] quote and preflight at the cap
```

Legend: ★★★ behavior, edges, and errors; ★★ the behavior and its one edge; PLANNED is a proposal, since no unit is
built. Every row had a planned test before this review except those marked with a finding ID.

- **T1** [CRITICAL] (confidence: 7/10) KTD4 rooted orphan subtrees "at a post whose parent is not among them"; two posts
  naming each other, or one naming itself, have parents among them and no walk reaches them, so they vanish, against R5,
  from data X returns and `xr` cannot trust. Disposition: accepted (KTD4, U6).
- **T2** [INFORMATIONAL] (confidence: 8/10) U5's "an empty value fetches from the default URL" from a spawned run
  reaches `raw.githubusercontent.com`; `crates/xurl-cli/tests/all/offline_guard.rs` forbids a spawned `xr` an endpoint
  outside the loopback. Disposition: accepted; a unit test of the resolver (U5).
- **T3** [INFORMATIONAL] (confidence: 8/10) helpers at the closed port would write an OS-specific connection error into
  the `cost.unavailable.message` of the success fixtures. Disposition: accepted; helpers use `off` (System-Wide Impact).
- **T4** [INFORMATIONAL] (confidence: 7/10) R8 and R10 name every request and every dry run, and U5 tested four
  commands. Disposition: accepted; `dry_run_guard.rs`, which already runs every command both ways against the mock,
  checks the count and the quote (U5).
- **T5** [INFORMATIONAL] (confidence: 8/10) U1's "sets `as_of` to the run's UTC date" had no way to fix the date in
  bats. Disposition: accepted; `--as-of` (U1).
- **T6** [INFORMATIONAL] (confidence: 6/10) the Owned Reads endpoints arrive in X's notation, and a mismatch with spec
  templates would never take the owned row, silently. Disposition: accepted (KTD9, U1).
- **T7** [INFORMATIONAL] (confidence: 8/10) U4's "plus the expansions' worst case" named no bound, so AE4 and U7's quote
  test had no expected value. Disposition: accepted; KTD10 sets the bound, and U6, U7 assert $3.030 for two pages.

Value cards, one per new test this review adds:

- Value: protects=every returned post appears once (R5); fails_when=the orphan pass keys only on a missing parent;
  why_new=no planned test had a cycle; seam=none; no_claim=X's real link shapes (fixtures only)
- Value: protects=no spawned or in-process test fetches from a real host; fails_when=the default URL applies outside the
  process path; why_new=offline_guard's in-process seam is EnvOverrides; seam=none; no_claim=none beyond protects
- Value: protects=every command's cost count equals the requests sent; fails_when=a helper bypasses the shared log;
  why_new=per-command tests cover four commands; seam=none; no_claim=X's billing (mock only)
- Value: protects=a failed fetch costs one timeout an hour; fails_when=the failure record is dropped or ignored;
  why_new=U3 tested a single failed load; seam=none; no_claim=real network timing (closed port and mock)
- Value: protects=one template per raw path for auth and pricing; fails_when=pricing copies the matcher and drifts;
  why_new=no test held a tie; seam=none; no_claim=none beyond protects

### 4. Performance

- **P1** [INFORMATIONAL] (confidence: 8/10) KTD8 gave "a short timeout and a size cap" with no values, and a failed
  fetch wrote nothing, so a network that drops packets to the rates host made every command wait out the timeout.
  Disposition: accepted; 5 s in all, 256 KiB read with a running count, no redirect, and a one-hour hold after a failed
  fetch kept in the cache file (KTD8, U3), settling the Open Question this review owned.
- No other finding: a thread holds at most 2,500 posts [estimated: 25 pages of 100] and their ids for deduplication; the
  log grows with the requests of one run, and `take` bounds it for an embedder.

### Failure modes

| New path            | Realistic failure                             | Test (unit)       | Handling                               | Seen by the user            |
| ------------------- | --------------------------------------------- | ----------------- | -------------------------------------- | --------------------------- |
| rates fetch         | packets dropped by a firewall                 | 1 h hold (U3)     | stale card or fetch-failed             | `cost.unavailable` and text |
| rates cache write   | store directory read-only                     | WARN once (U3)    | card kept for the run                  | a warning                   |
| card parse          | X page redesign reaches the card              | refusals (U1, U3) | job red, last card kept                | `card-invalid`              |
| raw request pricing | path fits no template or two                  | Q1 tests (U4)     | `no-row`                               | `unpriced`                  |
| thread assembly     | cycle or duplicate in X's data                | T1 tests (U6)     | orphan subtree                         | listed under orphans        |
| thread paging       | cap stops a long conversation                 | cap test (U6, U7) | `next_token`, warning                  | warning naming both ways on |
| log across clients  | a helper builds its own client                | count walk (U5)   | shared handle                          | a cost count that is right  |
| daily job push      | a merge to `dev` lands between read and write | none (config)     | contents API refuses; next day retries | a red run                   |

Critical gaps before this review: 3 (A2, A3, T1), each silent with no planned test; each now has handling and a test.

### What already exists, and not in scope

- Reused: `write_atomically`, the template choice inside `supported_auth_for_request`, `media_upload_preflight` as the
  shape of the thread's preflight, `keeps_warning` as the shape of the cost drain, `dry_run_guard.rs` as the walk.
- Not in scope: a GitHub App for the daily job's push (Open Questions, option B); reading the committed card in the
  coverage walk (Q5); per-request text lines (devex review).

### Worktree parallelization

| Step         | Modules touched                                                                      | Depends on |
| ------------ | ------------------------------------------------------------------------------------ | ---------- |
| PR1 (U1, U2) | `scripts/`, `.github/`, `pricing/`, `AGENTS.md`                                      | none       |
| PR2 (U3, U4) | `crates/xdk/src/api/pricing/`, `crates/xdk/src/api/request/`, `crates/xdk/src/auth/` | none       |
| PR3 (U5)     | `crates/xurl-cli/src/cli/`, `schema/`, goldens, docs                                 | PR2        |
| PR4 (U6)     | `crates/xdk/src/api/`, `crates/xdk/src/testing/`                                     | none       |
| PR5 (U7)     | `crates/xurl-cli/src/cli/`, `schema/`, `completions/`                                | PR3, PR4   |

Lane A: PR1. Lane B: PR2, then PR3, then PR5. Lane C: PR4. Launch A, B, and C; PR5 starts once PR4 merges. Conflict: PR2
and PR4 both touch `crates/xdk/src/api/` (`mod.rs` exports, `shortcuts.rs`), and PR3 and PR5 both touch
`crates/xurl-cli/src/cli/output/`; PR4's slot rebases on `dev` after PR2 merges.

### Implementation tasks

- [ ] **T1 (P1, human: ~3h / CC: ~20min)**: xdk and xurl-cli: one log per run, shared by every client, drained by
  `OutputConfig`. Surfaced by A1. Files: `crates/xdk/src/api/request/`, `crates/xurl-cli/src/cli/runner.rs`,
  `crates/xurl-cli/src/cli/commands/mod.rs`, `crates/xurl-cli/src/cli/output/mod.rs`. Verify: the U5 count walk.
- [ ] **T2 (P1, human: ~1h / CC: ~10min)**: xurl-cli: rates URL resolver and `RunHooks` seam, helpers at `off`. Surfaced
  by A2, T2, T3. Verify: the resolver unit test and `offline_guard.rs`.
- [ ] **T3 (P1, human: ~2h / CC: ~15min)**: xdk: tree invariant over cycles and duplicates. Surfaced by T1. Verify: U6.
- [ ] **T4 (P2, human: ~2h / CC: ~15min)**: xdk: quote methods on `Call`, `MediaUpload`, the thread builder, and
  `DryRun::answer` taking them. Surfaced by A4, T7. Verify: the U5 dry-run walk.
- [ ] **T5 (P2, human: ~1h / CC: ~10min)**: xdk: one template matcher for auth and pricing. Surfaced by Q1. Verify: U4.
- [ ] **T6 (P2, human: ~1h / CC: ~10min)**: xdk: record the `/2/users/me` lookups. Surfaced by A3. Verify: U4.
- [ ] **T7 (P2, human: ~1h / CC: ~10min)**: xdk loader: timeout, cap, no redirect, one-hour hold. Surfaced by P1.
  Verify: U3.
- [ ] **T8 (P3, human: ~30min / CC: ~5min)**: wording and examples (KTD2, KTD13, U5, U7) and `--as-of`. Surfaced by Q2,
  Q3, Q6, T5. Verify: U1 bats and U7's cap warning test.

Effort assumes features at ~10x and tests at ~20x human to CC, adjusted down for review time.

### Reality rows

- REALITY: premise-table finding 19 premises, unverified=4 (X pricing, probe, signing, reference bound) Premises table
- REALITY: already-done pass no prior work on `origin/dev` since 2026-12-11 crates/xdk/src/api/request/mod.rs:170
- REALITY: surface-check finding `like` takes a post id, not a handle crates/xurl-cli/src/cli/mod.rs:1352
- REALITY: binding-decisions pass session-settled decisions and R1 to R13 kept; no branch decisions logged
  docs/plans/2026-12-12-1700-feat-thread-and-cost-estimates-plan.md:60
- REALITY: numbers finding dry-run example re-derived from KTD3 and KTD10 [estimated: plan's quoted rates]
  docs/plans/2026-12-12-1700-feat-thread-and-cost-estimates-plan.md:333
- REALITY: deferred-asks pass no linked issue; the brainstorm's gaps map to R1 to R13
  docs/brainstorms/2026-12-11-thread-reconstruction-and-cost-estimates-inputs.md:1
- REALITY: pr-count pass five PRs, set by AGENTS.md crate-split rule; three lanes cost no extra review round
  AGENTS.md:459

### Completion summary

- Step 0: Scope Challenge: scope accepted as-is (one sequencing finding, S1).
- Reality rows: 7/7 emitted, 4 unverified premises.
- Architecture Review: 4 issues found. Code Quality Review: 6 issues found, 1 withdrawn.
- Test Review: diagram produced, 7 gaps identified. Performance Review: 1 issue found.
- NOT in scope: written. What already exists: written. TODOS.md updates: 0 items proposed (no `TODOS.md` in the repo).
- Failure modes: 3 critical gaps flagged, each now handled and tested in the plan.
- Unresolved decisions: 0 new; Brett's three are under Open Questions.
- Outside voice: skipped; the run's instructions forbid subagents and network requests.
- Parallelization: 3 lanes, 2 parallel at the start, PR5 sequential after both.
- Lake Score: N/A (no question asked).

Suppressed findings (confidence 3 to 4): a closed loopback port may take seconds to refuse on Windows (not checked, and
moot with helpers at `off`); `raw.githubusercontent.com` caches a file for minutes, immaterial beside the 8-hour cache.

## Open Questions

- **Deferred to implementation:** whether X accepts `post.fields=author_id` although the vendored spec omits it. If it
  does, the default thread could carry author ids without user objects; settling it takes one live request, which this
  plan does not send.
- **Deferred to implementation:** how closely the URL detector follows X's link shortening. It starts with schemes,
  `www.`, and a bare domain ending in a top-level domain, and errs toward the with-URL row.

## Review log

- 2026-12-12: plan written. Reviews picked, one round each, in this order: `/compound-engineering:ce-doc-review` for the
  requirements and the process prose; `/plan-devex-review` for the new command, its flags, the `cost` output, and
  `XURL_RATES_URL`; `/plan-eng-review` for the library design, the workflow and ruleset change, and the test plan. None
  skipped.
- 2026-12-12: `/compound-engineering:ce-doc-review` round 1 started, `mode:non-interactive`, on Opus, effort high, as
  its own process from a clone of the commit that adds this line.
- 2026-12-12: `/compound-engineering:ce-doc-review` round 1 ended, having reviewed `44336917` (`claude-opus-5-5` only,
  478 s, 51 turns; coherence, feasibility, scope-guardian, security-lens, and adversarial lenses run inline, no
  cross-model peer): 1 fix applied, 2 proposed fixes, 1 decision, 1 FYI, and 1 residual concern, all six folded in. The
  applied fix adds U6's test for a reply whose root X answers not found (R7). P1: a field on `EnvOverrides`, whose
  fields are public and which is not `#[non_exhaustive]`, fails the `release-type: minor` semver gate, so `xr` reads
  `XURL_RATES_URL` in `env.rs` and passes the URL to the loader, and the help line and test helpers move to PR3 (KTD8,
  U3, U5). P2: KTD2 clamped `--max-pages` while U7 refused it; both now refuse outside 1..25 with `invalid-args`, as
  clap's range check does for a command's own counts such as `trends -n`. The decision on R5 and AE1 is settled by the
  author as a wording fix that keeps AE1: the tree is built from the posts returned as `data`, and an orphan carries its
  parent post when X included it (R5, KTD4, U6). The FYI limits the rate card load to runs that recorded a request or
  quote a dry run (U5). The residual corrects the success criterion, since the root fills one of the 100 search slots.
- 2026-12-12: `/plan-devex-review` round 1 started, on Opus, effort high, as its own process from a clone of the commit
  that adds this line.

- 2026-12-12: `/plan-devex-review` round 1 ended, having reviewed `5ef331d5` (`claude-opus-5-5` only, 575 s, 60 turns,
  run inline with no outside voice): DX 6/10 to 8/10, its changes taken as written after the author checked each code
  and README name it cites. KTD13 fixes the `cost` object's keys, its closed `unavailable.reason` set, and the text
  line; KTD8 and KTD11 add the default URL constant, the cache-write warning, the log's `take`, and `#[non_exhaustive]`
  on the new library types; U1 and U2 add the assembler's usage and error lines and the rate card job's runbook; U5 adds
  the README section and a `docs/migrating/` guide; U7 sets the text tree with escaped post text, the cap and window
  warnings, and help that names each flag's cost; the Risks row corrects the with-URL ratio. Of its five open questions
  the author settles two from the repo: `XURL_RATES_URL=off` turns the fetch off, since README § "Flag and variable
  precedence" makes an empty variable unset (KTD8, U5), and a renamed pricing row keeps R12 as written, since
  `row-not-in-card` names the cause. Open for Brett: the release type and the skill bundle; for `/plan-eng-review`: the
  failed-fetch cache.
- 2026-12-12: `/plan-eng-review` round 1 started, on Opus, effort high, as its own process from a clone of the commit
  that adds this line.
- 2026-12-12: `/plan-eng-review` round 1 ended, having reviewed `b9bdc63f` (`claude-opus-5-5` only, 1045 s, 120 turns,
  run inline with no outside voice): 18 findings and a scope note, A1, A2, and T1 critical, each accepted and folded in
  after the author checked the code the critical ones cite. The cost log is one handle per run that `make_client` passes
  to every client, the OAuth2 `/2/users/me` lookups included (KTD11); `RunHooks` carries the rates URL in process with
  off as its default, so no in-process test reaches the rates host (KTD8); a cycle, a duplicate, or a self-parent heads
  an orphan subtree (KTD4); a failed fetch holds for an hour, under a 5 s timeout, a 256 KiB cap, and no redirects,
  settling the question this review owned (KTD8); PR1 and PR4 leave the stack, which runs in three lanes. Open for
  Brett: the `dev` ruleset bypass, the release type, and the skill bundle.
- 2026-12-12: Brett settled the three: the rate card lands on `main` through a narrow gate, one fixed branch name and
  one file that passes the card's schema, merged by a dedicated App whose bypass on `main` works only through a pull
  request, with the same card brought to `dev` by an auto-merged pull request; this takes the place of the `dev`-only
  card and its `dev` bypass (Key Decisions, R12, R13, KTD5, KTD7, KTD8, U1, U2). The release is a minor with a
  `docs/migrating/` guide, so PR3's changelog heading is `### Added` (U5). The skill bundle gets a PR to its repository
  once PR5 merges (Deferred to Follow-Up Work). Brett chose `ce-work`, built by agent slots in the three lanes.
- 2026-12-12: PR1 (#748) reviews picked, one round each: `/compound-engineering:ce-code-review` for the scripts and the
  workflow, and `/cso` for the App, its bypass on `main`, the gate, and the page fetch. `/devex-review` skipped: no `xr`
  command, flag, or output changes.
- 2026-12-12: `/compound-engineering:ce-code-review` and `/cso` round 1 on PR1 started, on Opus, effort high, each as
  its own process from a clone of the commit that adds this line, one after the other.
- 2026-12-13: `/compound-engineering:ce-code-review` round 1 on PR1 ended, having reviewed `11a7defe` (`claude-opus-5-5`
  only, lite path in one context; cut once by the usage limit and resumed in the same session): ready with fixes, no P0
  or P1. P2: the App id is still the placeholder in both rulesets, so the PR stays a draft until the id is in. Three P3,
  all fixed: the assembler keeps the card's order and `as_of` when a page only reorders rows, and refuses an Owned Reads
  endpoint that appears twice; the runbook sentence about a renamed row moves from U2 to U4, which creates the files it
  names.
- 2026-12-13: `/cso` round 1 on PR1 ended, having reviewed `f13c87ab` (`claude-opus-5-5` only, `--diff`, lite path in one
  context): a partial run, with OWASP and STRIDE not run, no scanner run, and `AGENTS.md` left out by the helper's
  redaction. One medium finding, fixed: `check-jsonschema`, whose dependencies nobody pins, ran in the step that held the
  App's token. The schema check runs in the workflow's `assemble` job, which has no environment, key, or write token, and
  the gate in `land` compares the head's card byte for byte with the card that passed (KTD7, U2).
- 2026-12-13: with the endpoint table and the fixture card on `dev` (#749), xurl-rs-prime moved the renamed-row sentence
  of PR1's runbook back to U2 step 7, since PR1 (#748) carries it, with no new review round.
- 2026-12-13: PR2 (#749), `ce-code-review` and `/cso` round 1 started on `54e500a0`, on Opus, effort high, each as its
  own process from a clone of the commit that adds this line.
- 2026-12-13: PR2 (#749), `ce-code-review` round 1 ended on `188b576`: ready with fixes, 0 P0, 0 P1, 1 P2, 1 P3. On
  the P2, a request log that grows until drained, xurl-rs-prime chose recording only into a log the caller hands in.
- 2026-12-13: PR2 (#749), `/cso` round 1 stopped partway on its helper's 10-minute budget with no findings. Its
  completion started on `1c5e8e3f`, over the changed files it did not read, on Opus, effort high.
- 2026-12-13: PR2 (#749), `/cso` round 1 completed on `2656925d`: no security findings, partial only on
  `pricing/rows.rs` and `quote.rs`, which map endpoints to rows and add. Every `ce-code-review` finding is fixed or
  answered on the PR.
- 2026-12-13: PR4 (#747), `ce-code-review` round 1 started on Opus, effort high, as its own process from a clone of
  the commit that adds this line.
- 2026-12-13: PR4 (#747), `ce-code-review` round 1 ended on `bb09c2e`: ready to merge, 0 P0, 0 P1, 0 P2, 1 P3. The P3,
  `max_pages` raising 0 to 1 rather than refusing it, stands as xurl-rs-prime decided it. The testing gap the review
  named, the serialized shape of `Thread`, has a test.
- 2026-12-13: PR3 (#750), `ce-code-review` and `/devex-review` round 1 started, on Opus, effort high, each as its own
  process from a clone of the commit that adds this line.
- 2026-12-13: PR3 (#750), `ce-code-review` round 1 ended on `740876b`: ready with fixes, 0 P0, 0 P1, 1 P2, 1 P3, both
  fixed in `dcd41fc`.
- 2026-12-13: PR3 (#750), `/devex-review` round 1 ended on `740876b`: 7/10, eight findings. `dcd41fc` fixes the unpriced
  total's text, the `--dry-run` help, and the unavailable messages; xurl-rs-prime agreed to leave the rest, on the rule
  that no release carries PR3 without PR1.
- 2026-12-13: PR5 (#751), `ce-code-review` and `/devex-review` round 1 started, on Opus, effort high, each as its own
  process from a clone of the commit that adds this line.
- 2026-12-13: PR5 (#751), `ce-code-review` round 1 ended on `a307509`: ready to merge, 0 P0, 0 P1, 0 P2, 1 P3, fixed
  in `896187a`.
- 2026-12-13: PR5 (#751), `/devex-review` round 1 ended on `a307509`: 7/10, one important finding and three nits, all
  fixed in `896187a`. The important one: `thread`'s help and dry run name `xr schema thread --full`, since the default
  view shows one post of `data`.

## GSTACK REVIEW REPORT

| Review         | Trigger               | Why                               | Runs | Status      | Findings                                                     |
| -------------- | --------------------- | --------------------------------- | ---- | ----------- | ------------------------------------------------------------ |
| CEO Review     | `/plan-ceo-review`    | Scope and strategy                | 0    | not run     | n/a                                                          |
| Outside Review | none                  | Independent second opinion        | 0    | skipped     | n/a                                                          |
| Eng Review     | `/plan-eng-review`    | Architecture and tests (required) | 1    | issues_open | 18 issues, 3 critical gaps, each folded into the plan        |
| Design Review  | `/plan-design-review` | UI and UX gaps                    | 0    | not run     | n/a                                                          |
| DX Review      | `/plan-devex-review`  | Developer experience gaps         | 1    | issues_open | score: 6/10 to 8/10, TTHW: under 1 min to under 2 min target |

- **OUTSIDE COVERAGE:** none. The outside voice was skipped for the devex and eng phases, since the run's instructions
  forbid subagents and network requests; no provider ran, so neither review has outside coverage.
- **VERDICT:** no review is CLEAR. The eng review's 18 findings are folded into the KTDs and units, and its logged
  status stays `issues_open` because it found issues; eng review required by the dashboard's rule.

**UNRESOLVED DECISIONS:**

- None open. Brett settled the three this review left: the rate card lands on `main` through a dedicated App's
  pull-request-only bypass and a one-file gate (KTD7), the release is a minor with a guide, and the skill bundle gets a
  follow-up PR after PR5.
- Prior reviews add 5 unresolved, as the devex review logged them: three are settled in this plan (the off value and the
  renamed row by the author, the failed-fetch hold by this review) and two are the release type and the skill bundle,
  which Brett settled.
