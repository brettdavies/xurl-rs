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
  daily job assembles from X's pricing page and `xr` fetches from the repository's `dev` branch (KTD7).
- **Authority:** the Requirements below win on behavior, the KTDs on mechanism, and a unit overrides neither.
  `AGENTS.md` § "Where a change goes", § "Command grammar", § "Output formats", and § "Adding a command family" bind
  every unit. Brett decides any change to scope.
- **Stop conditions:** stop and report to xurl-rs-prime when a unit would rename, retype, or remove an existing envelope
  key or public library item; when X's pricing page no longer carries the tables the assembler reads; or when a unit
  would need a live X request.
- **Execution profile:** five stacked PRs on `dev` (PR1 to PR5 under Implementation Units), built by agent slots.
- **Who finishes:** slots build and review each PR. xurl-rs-prime merges reviewed green `dev` PRs and applies the `dev`
  ruleset change once Brett approves it. Brett decides when a release ships.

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

- **Rate card on `dev` only, fetched at runtime.** The daily job commits the rate card straight to `dev`, the release
  guard keeps it off `main`, and `xr` reads the `dev` copy through an 8-hour cache. (session-settled: user-directed —
  chosen over committing the rate card to `main`: a release overlays `dev`'s tree onto `main`, so an older `dev` copy
  carried in a release would overwrite a newer one committed to `main`.) Governs R12, R13.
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

- R12. A daily job assembles the rate card from X's pricing page, commits it to `dev` when it changes, and the release
  guard keeps it off `main`.
- R13. `xr` fetches the `dev` copy of the rate card, caches it for 8 hours, never fails a command over pricing, and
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
- Considered and not built: tracking X's 24-hour deduplication across runs. Estimates count each distinct resource once
  per run and are an upper bound across runs (KTD10); only X's own usage figures know what was already billed that day.

#### Deferred to Follow-Up Work

- Pricing rows X lists that no `xr` command reaches today (for example `Counts: All` and `Trends`) stay unmapped until a
  command reaches them; raw mode reports their requests as unpriced.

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
  `next_token` when the cap stops it, so the help-claims guard's page-token check holds; a resumed run lists replies
  whose parents were on earlier pages as orphans. No `-n`: a page is always 100 posts, the size that costs the fewest
  requests per post.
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
  dropped. The typed response `Thread` (deriving `JsonSchema`) lives in a new
  `crates/xdk/src/api/response/types/threads.rs` and holds the ordered posts, the orphans, `includes` when `--authors`
  asked for them, any partial `errors`, and a `meta` with the conversation id, the root id, the given post's id, the
  post count, the pages fetched, whether paging completed, the next page token, and whether the root is older than the
  search window.
- KTD5. **The rate card is a JSON file at `pricing/x-api-rates.json` on `dev`.** It records its source URL, a format
  version, `as_of` (the UTC date its rows last changed), every read and write row as X names it with its unit and its
  price as a decimal string, and the Owned Reads price with its endpoint list. The assembler keeps `as_of` when the rows
  match the previous card, so the same page always yields the same bytes and the daily job commits only when a row
  changes. The library parses prices into integer micro-dollars and refuses an unknown format version, an oversized
  file, or a malformed row, reporting the rate card unavailable.
- KTD6. **Assembly is a script the daily job runs.** `scripts/assemble-x-rates.sh` reads the pricing page's markdown
  tables under "Read operations", "Write operations", and "Owned Reads" and writes the rate card. It exits non-zero,
  writing nothing, when a table is missing or a price does not parse, so a page redesign leaves the last good card in
  place and fails the job visibly.
- KTD7. **The daily job commits to `dev` and the release guard keeps the file off `main`.** A new workflow,
  `.github/workflows/x-rates-drift.yml`, runs daily, fetches the page, runs the assembler, and commits the card to `dev`
  when it changed, naming rows added, removed, or repriced in the job summary. It commits through GitHub's contents API
  under the workflow token, so GitHub signs the commit and `dev`'s `required_signatures` rule holds with no signing key
  in the job. The commit still needs a bypass entry for GitHub Actions in `.github/rulesets/protect-dev.json`, since
  `dev` otherwise takes changes only by pull request. A run that removes or renames a row commits the card and then
  fails, so the red run names the rows the endpoint table (KTD9) must follow. `pricing/` joins `extra_paths` in
  `.github/workflows/guard-main-docs.yml`, which `scripts/release/guarded-paths.sh` reads, so
  `scripts/release/cut-release-branch.sh` leaves it out of every release. Governs the rate card Key Decision.
- KTD8. **Fetch and cache belong to the library.** A loader in `xdk` fetches
  `https://raw.githubusercontent.com/brettdavies/xurl-rs/dev/pricing/x-api-rates.json`, writes it with its fetch time to
  a cache path its caller names, and refreshes it once it is 8 hours old. `xr` names `x-api-rates.json` in the token
  store's directory, since `XURL_TOKEN_STORE` is the binary's alone. The cache is written to a temporary file and
  renamed into place, and a failed write leaves the fetched card in use for the run. Nothing in the library fetches on
  its own: `xr` calls the loader once per run, so an embedder that never calls it sends nothing new. A failed refresh
  keeps the stale card and reports its age. The loader takes the URL as an argument: `xr` reads `XURL_RATES_URL` in
  `crates/xurl-cli/src/cli/env.rs`, beside `XURL_TOKEN_STORE`, and passes it on, and an empty value turns fetching off.
  `EnvOverrides` therefore gains no field: its fields are public and it is not `#[non_exhaustive]`, so a new field would
  fail the `release-type: minor` semver gate. The fetch uses a short timeout and a size cap, sends a `User-Agent` naming
  `xr` and the repository and nothing else, and a dry run reads only the cache (R13).
- KTD9. **Pricing rows map to endpoints in one table in `xdk`.** Each `SHORTCUT_TEMPLATES` endpoint, keyed by method and
  spec path template, names its pricing row exactly as X's page names it, or `unpriced` when X lists no row for it. A
  raw request is matched to a template by the auth matrix's matcher (`crates/xdk/src/api/auth_matrix.rs`). A walk in
  `crates/xdk/tests/all/pricing_coverage.rs` fails, with a `Cause:` line, for a declared endpoint the table does not
  classify and for a row name the fixture rate card does not hold, so a new command family adds its pricing row.
  `AGENTS.md` § "Adding a command family" gains that surface.
- KTD10. **An estimate is computed from the request and the response, in two steps.** The client first records each
  request's billable units: the pricing row and how many resources or requests it bills. Prices apply afterwards, when
  the caller multiplies the units by a loaded rate card, so recording units sends nothing and needs no card. A read
  counts the distinct resources the response returns: `data` at the endpoint's row, `includes.users` at `User: Read`,
  and `includes.posts` at `Posts: Read`, each id once per run, since X bills a resource once per UTC day. A read of an
  Owned Reads endpoint whose `{id}` is the credential's stored `user_id` takes the owned row. A write records one unit
  of the row its request names: `POST /2/tweets` takes the with-URL row when its text holds a URL X would shorten, else
  the summoned row when its body has a `reply` key, else the plain row. A request X answers outside 2xx records no
  units. The estimate is an upper bound across runs, and says so.
- KTD11. **The client keeps the run's billable units.** Every request a `Client` sends records its units in a log an
  embedder can read, so commands that send several requests (lookups before an action, media upload, a thread) report
  each request without per-command code.
- KTD12. **`xr` carries `cost` in the stderr closing document, not in stdout.** Stdout stays X's response, which raw
  mode, `--raw`, and `jaq` pipelines depend on, and X owns the response's `meta`. The closing document,
  `{"status":"ok",...}`, is written whenever a run sent a request to X, not only when a warning fired; the error
  envelope and the dry-run envelope gain `cost` the same way. Every key is additive, and `schema/output.schema.json`
  declares it. Amounts are decimal strings in US dollars.

### High-Level Technical Design

How a price reaches a run:

```mermaid
flowchart TB
  P[X pricing page .md] -->|daily job, assembler| R[pricing/x-api-rates.json on dev]
  R -->|guard-main-docs| M[never on main]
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

### Risks

| Risk                                                                                                                                                 | Mitigation                                                                                                                                                                |
| ---------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The stderr closing document now appears on every run that sends a request, and a caller that treated an empty stderr as success may read it as noise | The document is the format's existing one (`AGENTS.md` § "Output formats"); `/devex-review` on PR3 checks the change; the README and `AGENTS.md` state when it is written |
| X redesigns the pricing page                                                                                                                         | The assembler fails without writing (KTD6) and the job goes red; the last good card stays in use                                                                          |
| The ruleset bypass lets any workflow with `contents: write` push to `dev`                                                                            | `/cso` on PR1 lists every workflow whose token gains the bypass and the permissions each requests                                                                         |
| X renames or removes a pricing row                                                                                                                   | The card commits and the job fails naming the row; estimates report the endpoint unpriced until the table follows (KTD7, KTD9)                                            |
| The fetched card is untrusted input                                                                                                                  | Size cap, strict format, version check (KTD5); prices only change displayed numbers                                                                                       |
| URL detection differs from X's                                                                                                                       | The with-URL rate is 20 times the plain one, so the detector errs toward the URL row (Open Questions)                                                                     |

### System-Wide Impact

- **New network egress from `xr`:** one HTTPS GET to `raw.githubusercontent.com` at most every 8 hours. The README
  states it, and `XURL_RATES_URL=` turns it off.
- **Test isolation:** from PR3 on, the CLI's spawn helpers (`common::xr()` and its siblings) and the environment data
  in-process runs take point `XURL_RATES_URL` at `http://127.0.0.1:1`, and `crates/xurl-cli/tests/all/offline_guard.rs`
  treats it as an endpoint variable. The library's loader tests pass their mock's URL to the loader.
- **Help:** `xr --help` lists `XURL_RATES_URL` from PR3 on, since `crates/xurl-cli/tests/all/agentic_tests.rs` fails for
  a variable either crate reads that the help leaves out.
- **Golden fixtures:** dry-run envelopes and the structured success documents gain `cost`, so those fixtures move in
  PR3, the change the surface names.
- **`AGENTS.md`:** § "Output formats" (the `cost` key and when the closing document is written), § "Where a change goes"
  (the new variable), § "Adding a command family" (the pricing row).

---

## Implementation Units

xurl-rs ships plan work as a stack of PRs, one stack per slot, and `AGENTS.md` § "Where a change goes" makes an `xr`
command a separate change from the library work it exposes. The groups below follow both rules.

### PR1: Rate card pipeline

Waits on: nothing. Merging waits on Brett approving the `dev` ruleset bypass (Open Questions).

### U1. Rate card assembler, first card, and release guard

- **Goal:** turn X's pricing page into the rate card and keep it off `main`.
- **Requirements:** R12. KTD5, KTD6, KTD7.
- **Dependencies:** none.
- **Files:** `scripts/assemble-x-rates.sh`, `scripts/tests/assemble-x-rates.bats`,
  `scripts/tests/fixtures/x-pricing.md`, `pricing/x-api-rates.json`, `.github/workflows/guard-main-docs.yml`,
  `.github/workflows/ci.yml` and `scripts/hooks/pre-push` (the `Release scripts` job and its pre-push mirror run
  `bats scripts/tests` beside `bats scripts/release/tests`).
- **Approach:**
  1. Parse the three tables by their headings; read each price as a decimal string and each unit as `resource` or
     `request`.
  2. Write the card with the source URL, format version 1, and `as_of`, kept from the previous card when the rows match.
  3. Commit the first card, assembled from the live page.
  4. Add `pricing/` to `extra_paths`.
- **Patterns to follow:** `scripts/diff-x-openapi-spec.sh` for a script the drift job calls;
  `scripts/release/tests/*.bats` for bats layout.
- **Test scenarios:**
  - The fixture page yields 12 read rows, 16 write rows, and the 12 Owned Reads endpoints at $0.001.
  - A page missing the "Write operations" table exits non-zero and writes nothing.
  - A row whose price cell is not a dollar amount exits non-zero and names the row.
  - Two runs over the same page produce byte-identical cards.
  - A page with one price changed writes that price and sets `as_of` to the run's UTC date.
  - `scripts/release/guarded-paths.sh` lists `pricing/`.
- **Verification:** the bats suite passes in CI, and the committed card matches the live page.

### U2. Daily job and the `dev` push

- **Goal:** keep the card current without a person.
- **Requirements:** R12. KTD7.
- **Dependencies:** U1.
- **Files:** `.github/workflows/x-rates-drift.yml`, `.github/rulesets/protect-dev.json`.
- **Approach:**
  1. Schedule daily and on `workflow_dispatch`; fetch `https://docs.x.com/x-api/getting-started/pricing.md` with retry.
  2. Run the assembler; when the card differs, commit it to `dev` through the contents API with the workflow token.
  3. Write the row diff to the job summary; fail the job when the fetch or the assembler fails, and after the commit
     when a row was removed or renamed.
  4. Add the GitHub Actions bypass to the ruleset file; xurl-rs-prime applies it with `gh api -X PUT` after Brett
     approves.
- **Patterns to follow:** `.github/workflows/spec-drift.yml` (retry fetch, concurrency key, SHA-pinned actions, report
  steps).
- **Test expectation:** none -- workflow and ruleset config; `actionlint` and a `workflow_dispatch` run after the
  ruleset applies are the proof.
- **Verification:** a dispatched run with the card unchanged commits nothing; a run against a changed page adds one
  commit to `dev`, which GitHub shows as verified.

### PR2: Pricing in the library

Waits on: PR1, merge order only. A separate PR per the stack rule; until PR1's card is on `dev`, the loader reports the
card unavailable.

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
  3. Expose a cache-only load for dry runs.
- **Patterns to follow:** `crates/xdk/src/store/layout.rs` for paths in the store's directory.
- **Test scenarios:**
  - A cache written 7 hours ago is used and no request reaches the mock.
  - A cache written 9 hours ago is refreshed from the mock and rewritten.
  - A refresh answering 500 keeps the 9-hour-old card and reports it stale.
  - No cache and a closed port report unavailable, naming the fetch failure.
  - A load given no URL sends nothing and reports fetching turned off.
  - Format version 2 and a 10 MB body are each refused as unavailable.
  - The cache-only load never sends a request.
  - A cache path in a directory that cannot be written still yields the fetched card for the run.
- **Verification:** the loader tests pass offline, and the semver gate shows only additions to `xdk-rs`.

### U4. Estimator, endpoint table, and client log

- **Goal:** record what every request a `Client` sends bills, and price it with a loaded card.
- **Requirements:** R8, R10, R11. KTD9, KTD10, KTD11.
- **Dependencies:** U3.
- **Files:** `crates/xdk/src/api/pricing/rows.rs`, `crates/xdk/src/api/pricing/estimate.rs`,
  `crates/xdk/src/api/request/call.rs`, `crates/xdk/src/api/request/transport.rs`, `crates/xdk/src/api/media_upload.rs`,
  `crates/xdk/tests/all/pricing_coverage.rs`, `crates/xdk/tests/all/pricing_estimate_tests.rs`, `AGENTS.md`.
- **Approach:**
  1. Classify every declared endpoint; match raw paths through the auth matrix.
  2. Count units for reads from the response, for writes from the request, and for quotes from the request alone (a
     read's quote is its page size, or one resource for a single lookup, plus the expansions' worst case).
  3. Record each request's units in the client's log; expose the log, and a function that prices units with a card.
  4. Add the pricing-row bullet to `AGENTS.md` § "Adding a command family".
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
  - A raw request to a path no template fits is unpriced.
  - A 403 answer records no units.
  - A media upload's four phases each record an entry.
  - The walk fails naming an endpoint removed from the table.
- **Verification:** both new test files pass, and the walk names no unclassified endpoint.

### PR3: Estimates in `xr` output

Waits on: PR2, merge order only. A separate PR per `AGENTS.md` § "Where a change goes", which makes the `xr` surface a
separate change from the library work.

### U5. `cost` line, `cost` key, and dry-run quotes

- **Goal:** show every run's estimate to people and agents.
- **Requirements:** R8, R9, R10, R11. KTD12.
- **Dependencies:** U4.
- **Files:** `crates/xurl-cli/src/cli/output/mod.rs`, `crates/xurl-cli/src/cli/output/dry_run.rs`,
  `crates/xurl-cli/src/cli/output/cost.rs`, `crates/xurl-cli/src/cli/envelope.rs`, `crates/xurl-cli/src/cli/env.rs`,
  `crates/xurl-cli/src/cli/mod.rs` (the `xr --help` line), `schema/output.schema.json`, `crates/xurl-cli/tests/common/`,
  `crates/xurl-cli/tests/all/offline_guard.rs`, `crates/xurl-cli/tests/all/cost_output_tests.rs`, the dry-run and
  success golden fixtures, `crates/xurl-cli/README.md`, `AGENTS.md`.
- **Approach:**
  1. After a run, read the client's log; render one text line, or add `cost` to the closing document, error envelope, or
     dry-run envelope.
  2. Write the closing document whenever the log is non-empty.
  3. Load the card from the token store's directory only once the run has recorded a request's units, or for a dry run's
     quote, cache-only under `--dry-run`, so a command that never reaches X (`xr schema`, `xr auth status`, help)
     fetches nothing.
  4. Read `XURL_RATES_URL` in `env.rs`, list it in `xr --help`, and point the test helpers at the closed port
     (System-Wide Impact).
  5. Document the key, the line, the variable, and the egress.
- **Patterns to follow:** `OutputConfig::write_kept_warnings` and `keeps_warning` for the closing document; `ErrorBody`
  for envelope keys; `crates/xurl-cli/src/cli/output/dry_run.rs` for the dry-run envelope.
- **Test scenarios:**
  - Covers AE2. A `post` with a URL under `--output json` leaves stdout as X's body and closes stderr with `cost` at
    $0.200.
  - Covers AE3. `whoami` with no card succeeds and `cost` names the reason.
  - A `like` given a handle reports two requests (the lookup and the like) and their total.
  - A run failing on its second request carries `cost` for the first in the error envelope.
  - Text output prints one `cost:` line; `--quiet` prints none.
  - A dry run of `post` quotes $0.015 with the card cached and sends nothing.
  - A dry run with no cache quotes nothing, says the card is unavailable, and sends nothing to the rates URL.
  - `-s` streaming prints no `cost`.
  - `xr schema --list` and `xr auth status` send nothing to the rates URL.
  - `XURL_RATES_URL` set empty sends nothing to any rates URL, and `cost` says fetching is off.
  - `schema/output.schema.json` validates every new document.
- **Verification:** the suite passes, the moved golden fixtures change only by `cost`, and `/devex-review` runs on the
  PR.

### PR4: Thread in the library

Waits on: PR3, merge order only. A separate PR per `AGENTS.md` § "Where a change goes".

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
- **Verification:** the thread tests pass, and the semver gate shows only additions to `xdk-rs`.

### PR5: `xr thread`

Waits on: PR4, merge order only. A separate PR per `AGENTS.md` § "Where a change goes".

### U7. The command and its family surfaces

- **Goal:** expose the thread to `xr` users and agents.
- **Requirements:** R1 to R7, R10. KTD2, KTD3.
- **Dependencies:** U5, U6.
- **Files:** `crates/xurl-cli/src/cli/mod.rs`, `crates/xurl-cli/src/cli/commands/reads.rs`,
  `crates/xurl-cli/src/cli/commands/mod.rs`, `crates/xurl-cli/src/cli/accepted_auth.rs`,
  `crates/xurl-cli/src/cli/commands/schema/mod.rs`, `crates/xurl-cli/src/cli/commands/validate.rs`,
  `crates/xurl-cli/src/cli/commands/examples.rs`, `crates/xurl-cli/src/cli/output/` (the text tree), `schema/`,
  `completions/`, `.anc.toml`, `crates/xurl-cli/tests/golden/help-thread.golden`,
  `crates/xurl-cli/tests/all/cli_tests/reads.rs`, `crates/xurl-cli/README.md`.
- **Approach:**
  1. Add `thread <post>` with `--max-pages` and `--authors`, checking the post with `valid_post_id` first.
  2. Route it in the reads group; print the tree as indented text, or the `Thread` document in a structured format.
  3. Fill each family surface the recipe in `AGENTS.md` names, each walk confirming it.
  4. A dry run names the credential through the same preflight the real run uses, as `dry_run_guard.rs` demands, and
     quotes the reads it could send at the cap.
- **Patterns to follow:** `search` in `crates/xurl-cli/src/cli/commands/reads.rs`; the family recipe.
- **Test scenarios:**
  - Covers AE4. `--dry-run thread <id> --max-pages 2` sends nothing and quotes 2 search pages plus 2 lookups at their
    maxima.
  - `thread abc` refuses with `invalid-post-id` before any request.
  - A post URL resolves to its id.
  - `--max-pages 0` and `--max-pages 26` refuse with `invalid-args` at exit 2 before any request.
  - Text output indents each reply by its depth and marks the given post.
  - `--output json thread` validates against `xr schema thread`.
  - The thread's `cost` reports one entry per request.
- **Verification:** every family walk passes, `help-thread.golden` exists, completions and schemas are fresh, and
  `/devex-review` runs on the PR.

---

## Verification Contract

| Gate                       | Command or check                                                                             | Applies to |
| -------------------------- | -------------------------------------------------------------------------------------------- | ---------- |
| Unit and integration tests | `cargo nextest run --workspace --no-fail-fast`                                               | PR2 to PR5 |
| Doc tests                  | `cargo test --doc --workspace`                                                               | PR2, PR4   |
| Local CI mirror            | `scripts/hooks/pre-push`                                                                     | every PR   |
| Assembler                  | `bats scripts/tests/assemble-x-rates.bats`                                                   | PR1        |
| Workflows                  | `actionlint`                                                                                 | PR1        |
| Schemas and completions    | `scripts/generate-response-schemas.sh`, `scripts/generate-completions.sh`, then a clean tree | PR3, PR5   |
| Public API                 | the semver gate shows additions only in `xdk-rs`                                             | PR2, PR4   |
| Agent-native audit         | CI's `Agent-native audit` at or above its floor                                              | PR5        |

No unit sends a request to X. A manual run of a development `xr` sets `XURL_TOKEN_STORE` to a scratch path and points
`API_BASE_URL`, `TOKEN_URL`, `AUTH_URL`, and `XURL_RATES_URL` at `http://127.0.0.1:1`.

## Definition of Done

- Every requirement R1 to R13 has a passing test or a named check above.
- PR1's job has run once from `workflow_dispatch` after the ruleset applied, and `pricing/x-api-rates.json` on `dev`
  matches X's page.
- Every family walk and guard passes on PR5, and no golden fixture moved for a reason other than `cost` or the new
  command.
- `AGENTS.md`, `crates/xurl-cli/README.md`, and `CONCEPTS.md` describe the `cost` key, the rate card, `XURL_RATES_URL`,
  and `xr thread` as they ship.
- Each PR carries its review verdicts as PR comments: `ce-code-review` on all five, `/devex-review` on PR3 and PR5,
  `/cso` on PR1 (ruleset bypass, push credential) and PR2 (network fetch of untrusted data).
- No abandoned-attempt code, scratch files, or unused helpers remain in any PR's diff.

---

## Open Questions

- **Gate on merging PR1 (Brett):** approve the GitHub Actions bypass on the `dev` ruleset that lets the daily job push
  the card.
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
