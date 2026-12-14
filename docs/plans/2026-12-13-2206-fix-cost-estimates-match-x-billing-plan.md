---
title: Cost Estimates Match X Billing - Plan
type: fix
date: 2026-12-13
artifact_contract: ce-unified-plan/v1
product_contract_source: ce-plan-bootstrap
execution: code
---

# Cost Estimates Match X Billing - Plan

**Target repo:** brettdavies/xurl-rs. **Base:** `dev` at `94b1b8e7`, which holds the unreleased cost estimates from
`docs/plans/2026-12-12-1700-feat-thread-and-cost-estimates-plan.md`. Billing facts come from X's pricing page fetched
2026-12-13 and the X staff posts cited under Sources.

---

## Goal Capsule

- **Objective:** an `xr` user's cost estimate counts every resource X bills a read for, gives the $0.001 owned rate only
  where X would, and says plainly when it charged the normal rate because it does not know who owns the app.
- **Means:** count the expanded media, polls, and places with prices per line (KTD6), record each app's owner in a file
  of `xr`'s beside the token store (KTD1, KTD2), and revalidate the rate card with its ETag (KTD8).
- **Authority:** the Requirements win on behavior, the KTDs on mechanism, and a unit overrides neither. `AGENTS.md` §
  "Where a change goes", § "Command grammar", § "Output formats", § "Auth paths", § "Token store", and § "Adding a
  command family" bind every unit. Brett decides any change to scope.
- **Stop conditions:** stop and report to xurl-rs-prime when a unit would need a live X request; when it would rename,
  retype, or remove a key `xr` 4.10.0 or `xdk-rs` 0.11.0 shipped; or when X's pricing page gains rows for media, polls,
  or places under names KTD6 did not pick.
- **Execution profile:** two stacked PRs on `dev` (PR1 and PR2 under Implementation Units), built by agent slots
  (KTD11).
- **Who finishes:** slots build and review each PR. xurl-rs-prime merges reviewed green `dev` PRs. Brett decides when
  the release that ships the cost estimates goes out, and both PRs land before it.

---

## Product Contract

### Summary

Estimates count every object X bills inside a response's `includes`: users and posts as today, plus media, polls, and
places. A line X's pricing page has no price for is shown unpriced, and the rest of the request keeps its price. The
owned rate applies only when the signed-in account is the recorded owner of the app, and on three endpoints it also
covers the expanded objects. Each app's owner is recorded with `--owner` on `xr auth apps update`, `xr auth oauth2`, or
`xr auth oauth1`, or by a yes at an interactive `xr auth oauth2` sign-in. Until it is recorded, own-data reads take the
normal rate, and every such estimate says so and how to change it. The rate card refresh every 8 hours sends the cached
card's ETag, so an unchanged card is not downloaded again.

### Problem Frame

The cost estimates on `dev` predate two billing changes. Since 2026-11-22, X bills every object in `includes` at its
resource's rate, media, polls, and places included, and each media object separately. The estimator counts only users
and posts. X also gives the Owned Reads price of $0.001 only when the signed-in account owns the developer app, and no X
API says who owns an app. The estimator gives the owned price whenever the path's `{id}` is the signed-in account, so it
estimates too low when someone signs in to an app another account owns. It also prices expanded objects on owned reads
at the normal rate, which X staff say bill at $0.001 on three endpoints.

### Key Decisions

- **Unpriced until X lists the row.** Media, polls, and places are counted but carry no amount until X's page, and so
  the rate card, lists their rows. (session-settled: user-directed — chosen over pricing them at $0.005 from X's forum
  post: the card is the one source of prices.) Governs R1, R2.
- **Owner recorded by flag and by question.** Both a flag and a question at sign-in record the owner. (session-settled:
  user-directed — chosen over a flag alone or a question alone: agents need the flag, people meet the question.) Governs
  R6, R7, R8.
- **Normal rate until the owner is known.** An own-data read takes the normal rate while the owner is unknown or another
  account, and the estimate says so every time. (session-settled: user-directed — chosen over the owned rate whenever
  the account matches: an estimate must never come out low.) Governs R3, R5.
- **ETag on the 8-hour refresh.** The refresh stays every 8 hours and revalidates with the ETag. (session-settled:
  user-directed — chosen over a commit-SHA check or no change: one header and one status, nothing more for a 3 KB file.)
  Governs R12.

### Requirements

**Counting what X bills**

- R1. A read's estimate counts each media object, poll, and place in its response's `includes` under that resource's
  row, once per run, alongside the users and posts it already counts.
- R2. A line whose row the loaded rate card lacks carries `unpriced: "row-not-in-card"` and no amount, while the
  request's other lines keep their amounts and the total sums the priced lines; a request none of whose lines is priced
  also carries `unpriced` itself, and keeps those lines with their counts.

**The owned rate**

- R3. A read of the signed-in account's own `{id}` on an endpoint the rate card lists under Owned Reads takes the owned
  price only when that account is the recorded owner of the app whose credential the request used.
- R4. On such a read of `GET /2/users/{id}/tweets`, `GET /2/users/{id}/mentions`, or `GET /2/users/{id}/liked_tweets`,
  the objects in `includes` take the owned price too.
- R5. When R3 fails only because the owner is unknown, is another account, or the account said it does not own the app,
  the read takes the normal rate and the estimate says so: text output prints a `tip:` line under the cost line, and the
  structured `cost` object carries `owned_rate_withheld` (KTD9). A dry run's quote says the same.

**Recording the owner**

- R6. `xr auth apps update NAME --owner <ACCOUNT>` records the owner of app NAME, where ACCOUNT is `me`, a handle with
  or without `@`, or a numeric user id; `--owner ""` clears it.
- R7. `xr auth oauth2` and `xr auth oauth1` take `--owner <ACCOUNT>` with the same values, where `me` is the account
  signing in, so a sign-in without a terminal can record the owner, and `""` forgets the recorded owner once the
  credential is saved.
- R8. An `xr auth oauth2` sign-in asks once whether the account owns the app, with three short bullets on why, when all
  of these hold: the run can prompt, it is not a dry run, it learned the account's id, the store can hold an owners file
  (KTD1), the app has no recorded owner, that account has not answered no for the app, and `--owner` was not given. A
  yes records the account as owner. A no is remembered for that account, and a later sign-in by another account asks
  again.
- R9. The owner survives Go `xurl` rewriting `~/.xurl/auth.yml`, applies only to the developer app it was recorded for,
  and `xr auth status` shows each app's recorded owner.
- R10. Under `--dry-run`, a command given `--owner` records nothing and reports the owner it would record, and the
  sign-in asks no question.
- R11. The `--help` of each command that takes `--owner` explains X's owner rule in full: the owned price, the two
  conditions, that no X API reports the owner, and that `xr` prices at the normal rate until told.

**The rate card refresh**

- R12. A cached card older than 8 hours is revalidated with the ETag it was served with, and a `304 Not Modified` renews
  the card's age without downloading it again.

### Acceptance Examples

- AE1. **Covers R3, R5.**
  - **Given:** app `work` has no recorded owner, and `@brett` is signed in to it.
  - **When:** `xr timeline --output json` reads `GET /2/users/{id}/timelines/reverse_chronological`, which is not an
    Owned Reads endpoint.
  - **Then:** the posts take the normal rate and `cost` carries no `owned_rate_withheld`, because the owned rate never
    applied.
- AE2. **Covers R3, R5.**
  - **Given:** the same store.
  - **When:** `xr bookmarks --output json` reads `GET /2/users/{id}/bookmarks` with `{id}` set to `@brett`'s id.
  - **Then:** the posts take `Posts: Read`, and `cost.owned_rate_withheld` has `reason: "owner-unknown"`, `app: "work"`,
    and a `next_step` whose `template` is `xr --output json auth apps update work --owner me`. Text output prints the
    cost line, then a `tip:` line naming the same command.
- AE3. **Covers R3, R4.**
  - **Given:** `@brett` is the recorded owner of `work`.
  - **When:** a raw `xr '/2/users/<id>/tweets?expansions=author_id,attachments.media_keys'` with `@brett`'s id returns
    10 posts, 1 user, and 4 media.
  - **Then:** all 15 resources take the owned price on one `Owned Reads` line, and no line is unpriced, since the owned
    price comes from the card's `owned_reads` entry.
- AE4. **Covers R1, R2.**
  - **Given:** the card lists no media row, and no owner applies.
  - **When:** a search returns 10 posts and 4 media.
  - **Then:** the request has a `Posts: Read` line with its amount and a `Media: Read` line with `count: 4`,
    `unpriced: "row-not-in-card"`, and no amount. The total is the posts' amount, and the text line ends
    `, 4 resources unpriced`.
- AE5. **Covers R8.**
  - **Given:** a terminal, app `work` with no recorded owner.
  - **When:** `@alice` completes `xr auth oauth2 --app work` and answers no.
  - **Then:** nothing is recorded as owner, `@alice`'s no is remembered, and her next sign-in to `work` does not ask.
    `@brett` signing in to `work` later is asked.
- AE6. **Covers R5.**
  - **Given:** app `work` with no recorded owner, whose default login is `@brett`, and which also stores a login for
    `@alice`.
  - **When:** `xr bookmarks -u alice --output json` reads `GET /2/users/{id}/bookmarks` with `{id}` set to `@alice`'s
    id.
  - **Then:** `cost.owned_rate_withheld` names `account: "alice"`, and its `template` records `@alice` by her numeric
    id, `xr --output json auth apps update work --owner <alice's id>`, since `--owner me` there would record `@brett`.

### Scope Boundaries

Non-goals, considered and not built:

- **Stream and webhook pricing.** X has not said whether payload expansions bill (topic 281439). An answer from X would
  change this.
- **X's once-a-day billing across runs.** An estimate stays an upper bound across runs. A daily ledger shared between
  runs would change this.
- **A rate card inside the binary.** The cached and fetched card stays the one source. A loader that is often offline at
  first run would change this.
- **A lock on the owners file.** Two sign-ins finishing at the same moment could drop one answer. The cost is a repeated
  question or a normal-rate estimate that says how to fix it, both visible at once. Reports of lost answers would change
  this.
- **`--owner` on `xr auth apps add`.** Before a sign-in, `me` and a handle have nothing to resolve them with (KTD3).
  `xr auth apps update` covers the same need a step later.
- **Checking the owner against X.** No X API reports an app's owner, so `xr` records what the caller says.
- **Caching another account's handle as the owner.** The record holds the owner's id alone. `AGENTS.md` § "Token store"
  never caches another user's handle, because a handle can pass to another account.
- **An owners file for a store `xr` cannot move.** A `~/.xurl` that is a symbolic link to a file stays in the
  single-file layout, so it has no owners file (KTD1). Its owner-unknown tip still names
  `xr auth apps update <app> --owner me`, which is refused with an error naming the path, so the estimate stays at the
  normal rate until the store moves into the directory layout. The refusal shows at once and the estimate is never low.
  Reports of such stores would change this.
- **The question on a text no-browser step 2.** The step-2 command that step 1 prints pipes the redirect URL on stdin
  (`--auth-url -`), so stdin is not a terminal and the run asks nothing, as R8 says of every run that is not at a
  terminal. `--owner` given at step 1 rides into that command (KTD13), and the first own-data estimate after carries the
  `owner-unknown` tip. Reports that headless users never record an owner would change this.
- **Telling apart an app entry that mixes two developer apps.** An entry holding a `client_id` from one developer app
  and an OAuth1 consumer key from another, when its owner is recorded, has both keys fingerprinted under that owner. No
  local check can tell, and no X API reports a key's developer app. Such an API would change this.
- **One owners file per store in a shared directory.** Two stores at non-default paths in one directory share
  `app-owners.yml`, keyed by app name. An app named alike in both shares one record, which the fingerprint (KTD2)
  refuses wherever the keys differ, so the estimate falls back to the normal rate, never below it.
- **A fingerprint that follows `CLIENT_ID`.** The variable fills an empty stored client id, so the fingerprint can
  differ between runs with and without it. The owner then reads as unknown, which errs to the normal rate.

### Deferred to Follow-Up Work

- **Media, poll, and place rows once X lists them.** When the daily rates job's summary shows `added:` rows for them, a
  person checks the names against KTD6. Matching names need no change. Others need the constants in
  `crates/xdk/src/api/pricing/rows.rs` respelled.

### Sources

- X pricing page, fetched 2026-12-13: <https://docs.x.com/x-api/getting-started/pricing.md> (Owned Reads table and its
  owner condition).
- devcommunity.x.com topic 279110, "[Inform] X API PPU - Expansions Update" (2026-10-23): `includes` bill from
  2026-11-22 at post $0.005, user $0.010, media, poll, and place $0.005.
- devcommunity.x.com topic 279443, X staff reply 2026-10-28: each media object bills separately, the owner condition,
  and the owned price for expanded objects on `/tweets`, `/mentions`, and `/liked_tweets`.
- Go `xurl` `store/tokens.go` (xdevplatform/xurl): `App` holds only `client_id`, `client_secret`, `redirect_uri`,
  `default_user`, `oauth2_tokens`, `oauth1_token`, and `bearer_token`. The store unmarshals into those structs and
  marshals them back, so any other key is dropped on its next write.
- `raw.githubusercontent.com` answers each card with an `ETag` and answers a matching `If-None-Match` with `304` and an
  empty body (checked 2026-12-13).

---

## Planning Contract

### Key Technical Decisions

- KTD1. **The owner lives in `app-owners.yml` beside the store, not in `auth.yml`.** Go `xurl` 1.3.0 and later share
  `~/.xurl/auth.yml` and drop every key their structs lack on each write (Sources), so an owner field there would vanish
  the next time Go `xurl` saved. The file sits beside the configured store path, the way the rate card cache does, and
  `xdk::store` owns it, since it is store data an embedder can read (`AGENTS.md` § "Where a change goes", rule 2). A
  store whose directory does not exist yet, or a single-file store `xr` has not moved, has no owners file: owners read
  as unknown, and a write that cannot land is an error naming the path. (session-settled: user-approved — chosen over a
  field in the app's `auth.yml` entry: Brett confirmed the fallback for the case research found.) Governs R9.
- KTD2. **A record binds to the developer app, not just the app's name.** Each record carries a SHA-256 fingerprint of
  every key the app entry holds when the record is written: its `client_id`, which its OAuth2 logins are issued under,
  and its OAuth1 consumer key, which its access pair signs with. A read compares the fingerprint of the key its own
  scheme uses, the `client_id`'s for an OAuth2 read and the consumer key's for an OAuth1 read. A record with no
  fingerprint for that key, or one that no longer matches it, reads as no record. An app entry pointed at another
  developer app (`xr auth apps update --client-id`), handed another developer app's OAuth1 pair
  (`xr auth oauth1 --consumer-key`), or removed and added again for another one, so never carries an owner across to the
  changed key and never estimates low, while reads under the unchanged key keep it. A key added after the record was
  written reads as no record until the owner is recorded again, which the `owner-unknown` tip names. The fingerprint
  copies no credential into a second file. An app with neither value has no user credential to own data with, and
  `--owner` on it is refused as `validation`. Governs R9.
- KTD3. **The flag sits on `xr auth apps update`, `xr auth oauth2`, and `xr auth oauth1`.** `xr auth app` stores a
  bearer token, which acts as no user, so it has no account to own anything. `xr auth apps add` runs before any sign-in,
  when `me` and a handle have no credential to resolve them under. On `xr auth apps update`, `me` resolves as
  `xr whoami --app NAME` does: the stored id when the store holds it, else one `/2/users/me` lookup, through
  `resolve_my_user_id` in `crates/xurl-cli/src/cli/commands/accounts.rs`. On a sign-in, `me` is the credential that
  sign-in stored and no other, which `resolve_my_user_id` cannot name: its `-u` branch (`my_id_call`) looks the login's
  label up as a handle at `/2/users/by/username/`, and with no `-u` or `--auth` its lookup goes out under the app's
  default login. On `xr auth oauth2`, `me` is the login the sign-in saved: its stored id, else one `get_me` sent under
  that login's key. On `xr auth oauth1`, `me` is the pair it stored: its stored id, else one `get_me` sent under
  `--auth oauth1`. A sign-in whose own lookup failed stores its token in the unnamed slot, which no key selects, so `me`
  is asked once more under the access token the sign-in returned, on a client built from that token: the id X answers is
  recorded, and a failure ends the run as a failed owner record does (U5). A handle resolves through the shared account
  lookup every command uses (`resolve_account_id` in the same file), and an all-digit value is an id as it is. Each
  lookup bills like any request and shows in `cost`. The record stores the id alone (Scope Boundaries). On
  `xr auth apps update`, `me` is the account of the login `xr whoami --app NAME` would use, the app's default login or,
  with none, its OAuth1 pair, and the success document names the account it resolved, so a caller sees which one was
  recorded. A value that is none of the three is refused before any request as `validation` with the existing
  `invalid-username` rule and the value in `value`. `--owner` counts as a change on `xr auth apps update`, so `--owner`
  alone passes the `no-app-changes` check, and that rule's sentence in `crates/xurl-cli/src/cli/output/validation.rs`
  names `--owner` beside the other four flags. An app with neither a client id nor a consumer key is refused as
  `validation` with the rule `no-user-credential`, naming the app, with a `fix-input` step whose `docs` is the README
  subsection. Governs R6, R7.
- KTD4. **The question is asked at `xr auth oauth2` alone, under the prompt rule destructive commands use.** That rule
  is `--no-interactive` unset, `--quiet` unset, and stdin and stderr both terminals (`is_interactive` in
  `crates/xurl-cli/src/cli/commands/sending.rs`, shared rather than copied). `xr auth oauth1` learns no account id
  without a billed lookup, so it has no account to bind an answer to. A `xr auth oauth2 NAME` sign-in skips the lookup
  the same way and is not asked. `Client::oauth2_flow` and `Client::remote_oauth2_step2` return only the access token,
  so the account is read back from the store: the app's login holding that token, with the `user_id` and
  `account_username` the sign-in's lookup stored on it. A login saved under NAME, or in the unnamed slot after a failed
  lookup, holds no id, and the run asks nothing. The default answer is no, so Enter records a no. An unreadable answer,
  or end of input, records nothing. The question writes to stderr, so stdout stays the sign-in's result in every format.
  It is asked wherever the sign-in completes: the interactive flow and a `--step 2` run at a terminal. A
  `--step 2 --auth-url -` run reads the URL from stdin, so stdin is not a terminal and the run asks nothing. After an
  answer, one line on stderr says what happened, silent under `--quiet`: `Recorded @brett as the owner of "work".` for a
  yes, and for a no `xr will not ask @brett about "work" again. To change it: xr auth apps update work --owner me`. The
  success document carries `owner` (KTD12) when the run recorded one, by `--owner` or by a yes. A yes whose write fails
  prints a `warning:` naming the owners file and the store-write cause, and the sign-in still exits 0, since the caller
  asked for the sign-in and the question was `xr`'s. Governs R8.
- KTD5. **The owner condition travels as data from the library to the CLI.** `AuthPreflight` gains the app-owner status
  of the credential's account: confirmed owner, owner unknown, or another account's app, which is also what an account
  that answered the question no reads as. `reads_own_data` in `crates/xdk/src/api/pricing/client.rs` returns that
  three-way answer instead of a bool. `UnitLine::own_data` stays true only for a confirmed owner, so `price_line` in
  `estimate.rs` keeps its one condition. `RequestUnits` and `PricedRequest` gain an optional unconfirmed-owner note,
  which `PricedRequest` keeps only when the card lists the endpoint under Owned Reads, since only then did the caller
  lose the saving. Without a loaded card nothing is priced, so no note is kept and no estimate says the owned rate was
  withheld. The note holds the reason, the credential's app, the account's id, the account's stored username when the
  store holds one, and whether `me` on `xr auth apps update` would resolve to that account from what the store holds:
  the credential a `GET /2/users/me` with no `-u` or `--auth` goes out under is the request's own, or stores the same
  id. A credential that stores no id answers no. All of it is read from `AuthPreflight` and the app entry when the
  request is recorded or quoted: the CLI's pricing sees only the units, so the note is where KTD9's `app`, `account`,
  and ACCOUNT come from. A client built from credentials holds no account id, so it cannot tell a read of its own data:
  its reads take the normal rate with no note. `xr` builds one only for the lookup KTD3 describes, which reads no user's
  own data. All of it is additive on `#[non_exhaustive]` types: `AuthPreflight` shipped in `xdk-rs` 0.11.0, so its new
  field is an addition, and the pricing types have not shipped. Governs R3, R5.
- KTD6. **Each line is priced on its own, and the new rows follow the page's pattern.** The new rows are `Media: Read`,
  `Poll: Read`, and `Place: Read`, after `Posts: Read`, `User: Read`, and `List: Read` on X's page. `PricedLine` gains
  `unpriced: Option<Unpriced>`, and `price()` in `estimate.rs` keeps a request's other lines when one row is missing.
  Media dedupe on `media_key`, the key X gives media objects. Polls and places dedupe on `id`, under their own rows, in
  the run-wide `counted` set `Entries` already holds. Governs R1, R2.
- KTD7. **Expanded objects take the owned rate through a fixed endpoint list in `rows.rs`.** The pricing page does not
  state this rule, so the card cannot carry it. `OWNED_INCLUDES` names `GET_USER_POSTS`, `GET_MENTIONS`, and
  `GET_LIKED_POSTS`, with a comment citing topic 279443. `Entries::count` and `quote_units` in `quote.rs` mark an
  include line as own data when the request is a confirmed owned read of one of them, so a dry run's quote and a read
  whose body was lost, both priced through `quote_units`, price includes as the answered read does. `price_line` then
  prices that line at the owned rate under the card's `owned_reads` entry, which prices media there even before the card
  lists `Media: Read`. Governs R4.
- KTD8. **The ETag rides in the existing cache file.** `CacheFile` in `crates/xdk/src/api/pricing/loader.rs` gains
  `etag`. A refresh sends `If-None-Match` only when this build reads the held card. A `304` rewrites the cache with
  `fetched_at` set to now, the same card and ETag, and no failure, and serves at age zero. `fetch` checks for `304`
  before its redirect refusal, since `304` is a 3xx status. A `200` stores the new ETag, or none when the answer carries
  none. A failed fetch keeps the held card's ETag beside the card, as it keeps the card, so one offline refresh does not
  cost the next one a full download. An ETag is stored only when it is visible ASCII (`HeaderValue::to_str` succeeds),
  and any other is stored as none: a value `reqwest` refuses to send would fail every later refresh as a request that
  cannot be built, so the card would never refresh again. Governs R12.
- KTD9. **`cost.owned_rate_withheld` is one object, additive on `Cost`.** Its fields are `reason` (closed set
  `owner-unknown`, `not-owner`), `app`, `account` (the signed-in username when the store holds it), `message`, and
  `next_step`. The two reasons are an enum of their own, not members of `envelope::Reason`, which names failures and
  whose every member takes a row in the README's "Which Errors Carry a Step" table. The README documents them in a new
  `#### Owned reads and the app owner` subsection of § "Cost Estimates", which `hints.rs` names as the docs anchor. For
  `owner-unknown` the step is `fix-input` with a `template`, `xr auth apps update <app> --owner <ACCOUNT>`: recording it
  asserts a fact only the person knows, so it is never a `command`, as the `confirm` template never is. ACCOUNT is `me`
  when `me` on `xr auth apps update` (KTD3) resolves to the account whose read lost the owned rate, and that account's
  numeric id otherwise, as when the read ran under `-u` for a login that is not the app's default, or under the OAuth1
  pair of an app whose default login is another account. A `me` there would record the wrong account and make later
  estimates low. The id is always known, since the owned rate applies only when the path's id is the credential's, and
  the note says whether `me` would resolve to it (KTD5), so a default login that stores no id gives the id. Its
  `message` says what was withheld and what only the caller can confirm, for example `X gives the Owned Reads price only
  when the signed-in account owns the developer app; xr does not know whether @brett owns "work".` For `not-owner` the
  `message` says the app is recorded as not owned by the account, which holds whether another account is recorded or
  this one answered no, and the step is `fix-input` with `docs` alone, the same subsection, which explains creating a
  developer app of your own at X's developer console. The step is a `CarriedStep` made by `OutputConfig::carry`, so it
  takes the run's format spelling (`AGENTS.md` § "Output formats"). `priced()` builds the object inside `Ledger::settle`
  and `Ledger::quote`, which cannot reach `carry` today, so both take the run's `OutputConfig`: the runner's call and
  the dry runs' calls in `sending.rs` and `signin.rs` already hold it. The object appears once per `cost` when any
  request lost the owned rate. `CostLine` gains `unpriced`. Governs R2, R5.

  Text output carries the same facts in one `tip:` line, printed wherever text prints the estimate: under the cost line
  that closes a successful run, under the cost line of a failed run's error output (`emit_error_envelope_as` in
  `crates/xurl-cli/src/cli/output/mod.rs`), and under a dry run's quote sentence in its summary. One function in
  `crates/xurl-cli/src/cli/output/cost.rs` returns the line beside `estimate_line` and `quote_sentence`, so the three
  callers cannot drift. As direction for wording:

  ```text
  tip: own-data reads priced at the normal rate: xr does not know who owns app "work". If @brett owns it: xr auth apps update work --owner me
  tip: own-data reads priced at the normal rate: app "work" is recorded as not owned by @brett. See <docs URL>
  ```

  The text form's command is the step's, carried for the text run.
- KTD10. **The answers and flags write through one library call.** `xdk::store` exposes the owners file with reads by
  app and fingerprint and writes of an owner, a cleared owner, and a declined account, each through the store's
  `write_atomically`, each starting from the records the file holds at that moment, so a record another process wrote
  since the run read the file survives. A record holds the fingerprints (KTD2), the owner's id or none, and the ids of
  accounts that answered no. The file is read once per `Auth`, the first time a credential's owner status is asked, and
  the copy is held there for the run, so the run's requests, each of which reads its credential two or three times, do
  not each read the file, and a file that does not parse warns once. The copy is a private field of `Auth`: `TokenStore`
  gains no field, since its fields are all public and it is not `#[non_exhaustive]`, so a new one breaks `xdk-rs`
  semver. A write made through the same `Auth` replaces the copy, so the copy and the file agree within a run. The
  library also answers whether an owner write could land, writing nothing. Every `--owner` command asks before its first
  lookup and its first store change, and `xr auth oauth2 --owner` asks before the sign-in's first request or saved flow.
  Each refuses with the store-write reason and step below, so an owner that cannot be recorded costs no lookup, no
  half-applied `apps update`, and no sign-in to repeat. On `apps update` the app check comes first: an app the store
  does not hold is refused as a write that names no owner refuses it, since no write would produce the app. A store that
  did not load is refused ahead of that check. A dry run asks too, and answers `would_succeed: false` with that refusal,
  as a store write the token store would refuse does (`AGENTS.md` § "Output formats"). R8's "the store can hold an
  owners file" is the same answer. The CLI resolves the account, asks, and renders. The library holds the facts and the
  file (`AGENTS.md` § "Where a change goes", rules 2 and 4). A file that does not parse holds no records and raises one
  `tracing` warning naming the path and the parse error, which renders as a `warning:` line or a `warnings` entry
  (`OutputConfig::keeps_warning`), so owners that vanish come with their cause. A write that cannot land returns the
  store-write error the token store's own writes return, naming the path, and its CLI refusal takes the same reason and
  step as a store write the directory refuses (README § "Token store could not be written"). Governs R6, R7, R8, R9.
- KTD11. **Two stacked PRs.** PR1 holds the counting and refresh changes, which need no owner. PR2 holds the owner
  record and everything that reads it. (session-settled: user-approved — chosen over one PR: Brett confirmed "a short
  plan, then slots", ending in two stacked PRs.)
- KTD12. **`owner` has one shape wherever it appears.** On `xr auth status` app entries, on the success document of a
  command that recorded one, and in a dry run's context, `owner` is an object shaped like `oauth1_account`'s
  `StoredAccountEntry` without `login`: `user_id`, and `username` and `display_name` when the store holds them for that
  id. A dry run whose ACCOUNT needs a lookup (`me` with no stored id, or a handle) carries `owner` with `given`, the
  value as typed, in place of `user_id`, and quotes the lookup. A clear reports `owner_cleared: true` and no `owner`.
  `xr auth status` text prints one line per app, `owner: @brett (2244994945)` when recorded and `owner: not recorded`
  otherwise, so a person sees why own-data reads take the normal rate. Governs R6, R7, R9, R10.
- KTD13. **`--owner` before the sign-in completes is carried, not recorded.** Step 1 of the no-browser flow saves
  neither the login's name nor the app, so `step_two` in `signin.rs` writes both into the step-2 invocation it hands
  back. `--owner` rides the same way: an `xr auth oauth2 --owner me` that runs the no-browser flow's first step
  (explicit `--no-browser`, or stdout not a terminal) records nothing and puts `--owner me` in the step-2 command its
  `instructions` name, in text and structured output. A typed `--step 1` prints a fixed `instructions` sentence that
  agents pin, so `--step 1 --owner` is refused as `invalid-args` with a `fix-input` step whose `command` is the same
  invocation with `--no-browser` in place of `--step 1`, and a `message` that says `--owner` rides into step 2 under
  `--no-browser`. Governs R7.
- KTD14. **The help and the question name no dollar amount the card does not supply.** The rate card is the one source
  of prices, and help text is static. The `--owner` help names the price as X's Owned Reads price, says it is a fraction
  of the normal read price, and points at the README subsection (KTD9), which links X's pricing page. The question
  quotes amounts from the cached card when the cache holds one (its `owned_reads` entry and the `Posts: Read` and
  `User: Read` rows), and names the Owned Reads price without amounts otherwise. Governs R8, R11.

### High-Level Technical Design

Which rate an own-data read takes, per request (KTD5, KTD7):

```mermaid
flowchart TB
  A[Read answered] --> B{path id equals the credential's user_id?}
  B -->|no| N[Normal rate, no note]
  B -->|yes| C{card lists the endpoint under Owned Reads?}
  C -->|no| N
  C -->|yes| D{record fingerprints the key this scheme signs with?}
  D -->|no| U[Normal rate, note: owner-unknown]
  D -->|yes| E{recorded owner}
  E -->|none, no answer from this account| U
  E -->|none, this account answered no| X[Normal rate, note: not-owner]
  E -->|another account| X
  E -->|this account| O[Owned rate on data]
  O --> F{endpoint in OWNED_INCLUDES?}
  F -->|yes| G[Owned rate on includes too]
  F -->|no| H[Includes at their own rows]
```

When `xr auth oauth2` asks (KTD4):

```mermaid
flowchart TB
  S[Sign-in saved the token] --> A{--owner given?}
  A -->|yes| R[Resolve and record; no question]
  A -->|no| B{dry run, or the run cannot prompt?}
  B -->|yes| Q[No question]
  B -->|no| C{account id learned?}
  C -->|no| Q
  C -->|yes| D{owner recorded for this developer app?}
  D -->|yes| Q
  D -->|no| E{this account answered no before?}
  E -->|yes| Q
  E -->|no| K[Ask on stderr, default no]
  K -->|y| Y[Record owner]
  K -->|n or Enter| Z[Remember this account's no]
  K -->|end of input| Q
```

The question reads, as direction for wording, with the amounts taken from the cached card (KTD14):

```text
Does @brett own the X developer app "work"?
  - X bills reads of your own posts, likes, followers, and lists at $0.001 per resource, not $0.005 to $0.010, only when the signed-in account owns the app.
  - No X API says who owns an app, so xr prices those reads at the normal rate until you say.
  - Change it any time: xr auth apps update work --owner me
Own this app? [y/N]
```

---

## Implementation Units

### PR1: Count every billed resource, revalidate the card

### U1. Count media, polls, and places, and price each line on its own

- **Goal:** estimates count every object in `includes`, and a line without a price leaves the rest of its request
  priced.
- **Requirements:** R1, R2; KTD6, KTD9 (the `CostLine.unpriced` key).
- **Dependencies:** none.
- **Files:**
  - `crates/xdk/src/api/pricing/rows.rs` (the three row constants and their `INCLUDED_*` names)
  - `crates/xdk/src/api/pricing/log.rs` (`Entries::count`, a dedupe key per row)
  - `crates/xdk/src/api/pricing/estimate.rs` (`PricedLine::unpriced`, `price()`)
  - `crates/xdk/src/api/pricing/quote.rs` (`expansions()`, so a dry run's quote counts the media, polls, and places a
    read could return)
  - `crates/xurl-cli/src/cli/envelope.rs` (`CostLine.unpriced`)
  - `crates/xurl-cli/src/cli/output/cost.rs` (`request()`, `caveats()`)
  - `crates/xurl-cli/README.md` § "Cost Estimates"
  - `schema/` (regenerated)
  - tests: `crates/xdk/tests/all/pricing_estimate_tests.rs`, `crates/xurl-cli/tests/all/` (the cost output tests beside
    the existing ones)
- **Approach:**
  1. Add the three rows and read `includes.media`, `includes.polls`, and `includes.places` in `Entries::count`, deduping
     media on `media_key`.
  2. Price lines one at a time in `price()`. A missing row yields a line with `unpriced` and no amount, and the request
     is unpriced as a whole only when it has lines and none of them is priced; it keeps those lines. A request with no
     lines, such as one X answered outside 2xx, stays priced with empty `lines`.
  3. Add the quote's media, poll, and place expansions in `quote.rs`: `attachments.media_keys` adds up to 4 media per
     resource, `attachments.poll_ids` 1 poll, and `geo.place_id` 1 place, each under its own row, and the comment that
     says they are not billed goes.
  4. Carry `unpriced` on `CostLine`. `caveats()` names each count's unit: `, N request unpriced` for the requests with
     no price, then `, N resource unpriced` for the resources on every unpriced line, those of a wholly unpriced request
     included, each plural when N is not 1. A line billed per request is a write and counts as no resource.
  5. Update the README's `total` and `requests` bullets, and add the media sentence. The `requests` bullet's
     `row-not-in-card`, "which a newer `xr` resolves", gains the line-level case: a line for media, a poll, or a place
     carries it until X's pricing page lists that row, and the next card refresh prices it with no upgrade. The text
     paragraph names the new caveat beside `, 1 request unpriced`.
- **Patterns to follow:** `add_resources` and `unseen` in `log.rs`; the existing `Unpriced` words.
- **Test scenarios:**
  - Covers AE4. A search answer with 10 posts and 4 media, priced with the fixture card: a priced `Posts: Read` line, a
    `Media: Read` line of count 4 with `unpriced` and no amount, and a total equal to the posts' amount.
  - Two requests in one run return the same `media_key`: the second counts 0 media.
  - A media object without `media_key` is counted, as an object without `id` is today.
  - A poll and a place in `includes` count under `Poll: Read` and `Place: Read`.
  - A search quote with `max_results=10` and `expansions=attachments.media_keys,attachments.poll_ids,geo.place_id`
    carries `Media: Read` 40, `Poll: Read` 10, and `Place: Read` 10, each unpriced with the fixture card, beside its
    priced `Posts: Read` line.
  - A request whose only line lacks its row carries `unpriced: "row-not-in-card"` itself and keeps that line, with its
    count, unpriced and with no amount.
  - Text output for AE4 ends `, 4 resources unpriced`. JSON carries `unpriced` on the line and nowhere on the request.
  - A run with one wholly unpriced write and one request with an unpriced media line prints
    `, 1 request unpriced, 4 resources unpriced`, in that order, and the dry run's quote sentence carries the same
    caveats.
  - A run with one wholly unpriced read of 1 user and 4 media prints `, 1 request unpriced, 5 resources unpriced`.
  - A dry run whose quote leaves anything out says `Would cost ~$X`, without `at most`.
- **Verification:** the estimate tests and the cost output goldens pass, `schema/` matches the regenerated envelope
  schema, and `pricing_coverage.rs` still passes, since it reads `TABLE` rows only.

### U2. Revalidate the rate card with its ETag

- **Goal:** a stale card costs one conditional request, and an unchanged card is not downloaded again.
- **Requirements:** R12; KTD8.
- **Dependencies:** none.
- **Files:** `crates/xdk/src/api/pricing/loader.rs`; `crates/xdk/tests/all/pricing_loader_tests.rs`.
- **Approach:**
  1. Add `etag` to `CacheFile`. `held_card` exposes it with the card.
  2. `fetch` takes the held ETag, sends `If-None-Match` when there is one, and returns a not-modified outcome on `304`
     before the 3xx refusal.
  3. `load_rate_card` rewrites the cache on that outcome and serves the held card at age zero.
  4. The failure branch's `write_cache` keeps the held ETag with the held card, and a `200` stores its `ETag` only when
     `HeaderValue::to_str` reads it (KTD8).
- **Patterns to follow:** the existing `write_cache` calls, which rebuild the whole file.
- **Test scenarios:**
  - A stale cache with an ETag: the mock sees `If-None-Match` with that value and answers `304`. The load serves the
    held card with age zero and `stale` false, and the cache's `fetched_at` moves to now.
  - A `200` with an `ETag` header stores it, and the next stale load sends it.
  - A `200` without an `ETag` header clears the stored one, and the next stale load sends a plain GET.
  - A cache from another URL sends no `If-None-Match`, since it is dropped first.
  - A held card this build cannot parse sends no `If-None-Match`.
  - A `304` answer to a request that sent no ETag is still refused as a fetch failure, as any other 3xx is.
  - A stale cache with an ETag whose refresh fails keeps that ETag, and the load after the hold sends it.
  - A `200` whose `ETag` holds a byte outside visible ASCII stores none, and the next stale load sends a plain GET and
    gets a fresh card instead of failing as a request that cannot be built.
- **Verification:** the loader tests pass against the mock, and no test reaches a host outside the loopback
  (`offline_guard.rs`).

### PR2: Record the app owner and price owned reads by it

Waits on: PR1, merge order only. PR2 builds on U1's per-line pricing in `estimate.rs`. Brett directed two stacked PRs
(KTD11).

### U3. Store each app's owner in the library

- **Goal:** `xdk` reads and writes each app's owner record and reports, for a request's credential, whether its account
  owns the app.
- **Requirements:** R3, R9; KTD1, KTD2, KTD5, KTD10.
- **Dependencies:** none within PR2.
- **Files:**
  - `crates/xdk/src/store/owners.rs` (new), declared and re-exported in `crates/xdk/src/store/mod.rs`
  - `crates/xdk/src/store/layout.rs` (the file name beside `AUTH_FILE_NAME`)
  - `crates/xdk/src/auth/mod.rs` (`Auth` holds the owners file's copy, read once, and makes the owner writes, KTD10)
  - `crates/xdk/src/api/request/auth_header.rs` and `crates/xdk/src/api/request/source.rs` (`AuthPreflight` gains the
    owner status, read from that copy for the credential's scheme)
  - `crates/xdk/src/api/pricing/client.rs` (`reads_own_data` returns the three-way answer)
  - `crates/xdk/src/api/pricing/log.rs`, `crates/xdk/src/api/pricing/quote.rs`, `crates/xdk/src/api/pricing/estimate.rs`
    (the unconfirmed-owner note on `RequestUnits` and `PricedRequest`)
  - tests: `crates/xdk/tests/all/` (a new `store_owners_tests.rs`, declared in `main.rs`),
    `crates/xdk/tests/all/pricing_estimate_tests.rs`
- **Approach:**
  1. Write `owners.rs` as KTD10 describes. A file that is missing or does not parse holds no records, and a write
     creates the store directory as `write_cache` does. The owners path is taken beside the store path as configured,
     before `locate_store` or `adopt_directory_layout` resolves it: a configured `~/.xurl/auth.yml` whose `~/.xurl` is
     still a file (a link `xr` leaves in place) gives `~/.xurl/app-owners.yml`, which cannot land, as KTD1 requires. The
     resolved path would give `~/app-owners.yml` in the home directory. A configured path with any other file name, an
     `XURL_TOKEN_STORE` file or the test harness's `<tmp>/.xurl`, gets the file beside it.
  2. Compute the fingerprints from the app entry the store holds: at write time, of every key the entry holds; at read
     time, of the key the credential's scheme uses (KTD2).
  3. Read the owners file once per `Auth`, on the first owner question, and answer from that copy in `stored_credential`
     (KTD10). Add the check that says whether an owner write could land.
  4. Thread the three-way answer through `record` and `quote_units`, setting `own_data` only for a confirmed owner
     (KTD5). Build the note with the account's id and whether `me` would resolve to it, and drop it in `price()` when no
     card is loaded. A write of an owner, a cleared owner, or a declined account re-reads the file first (KTD10).
  5. Rewrite `the_signed_in_users_own_reads_take_the_owned_price_once_their_id_is_known` in `pricing_estimate_tests.rs`,
     which asserts the owned price with no owner recorded, to record the owner first.
  6. `AppOwners::left_behind(app, before, after)`, doc-hidden, says whether a write that changed an app's keys left its
     recorded owner behind, key by key: the record applied to a request signed with an old key and does not to one
     signed with the new one. `xr auth apps update` and `xr auth oauth1` call it.
- **Patterns to follow:** `loader.rs`'s tolerant read and atomic write; `account_names.rs` for an id-keyed store fact.
- **Test scenarios:**
  - Covers AE2. A store whose app has no record: an owned-endpoint read of the account's own id yields `own_data` false
    and the reason `owner-unknown`, and its posts price at `Posts: Read`.
  - A record naming another id yields `not-owner` and the normal rate. So does an account that answered no for the app,
    and no other account's answer does.
  - A record naming the account's id yields the owned rate and no reason.
  - A record whose fingerprint was taken from another `client_id` reads as no record.
  - An app with only an OAuth1 pair fingerprints on its consumer key.
  - A record written while the app held a `client_id` and a consumer key, after the OAuth1 pair is replaced by one with
    another consumer key: an OAuth1 own-data read reads as no record and takes the normal rate with `owner-unknown`, and
    an OAuth2 own-data read keeps the owned rate. A record written before the app held a consumer key reads as no record
    for an OAuth1 read.
  - An owners file that does not parse, read by a client that answers and records two own-data reads, raises one
    warning.
  - Without a loaded card, a read that would carry `owner-unknown` keeps no note in `PricedRequest`.
  - A note's `me` answer is yes for the app's default login holding the account's id, and no for a `-u` login that is
    not the default, and for a default login that stores no id.
  - A client built from credentials prices an own-data read at the normal rate with no note.
  - The write check answers no for a store path whose directory is a regular file, and yes for a store whose directory
    does not exist yet.
  - A read of another user's id carries no reason whatever the record says.
  - Covers AE1. An owned-endpoint read when the card does not list the endpoint carries no reason in `PricedRequest`.
  - A note carries the credential's app and stored username beside its reason.
  - The owners file holds no client id or consumer key in clear.
  - A store path whose directory is a regular file reads as no records, and a write returns an error naming the path.
  - A store configured at a path not named `auth.yml` writes and reads its records beside that file.
- **Verification:** the store and pricing tests pass, and `cargo semver-checks` against `xdk-rs` 0.11.0 reports
  additions only, which a field on `TokenStore` would not.

### U4. Price expanded objects on true owned reads at the owned rate

- **Goal:** on the three endpoints X names, a confirmed owner's expanded objects take $0.001.
- **Requirements:** R4; KTD7.
- **Dependencies:** U3.
- **Files:** `crates/xdk/src/api/pricing/rows.rs` (`OWNED_INCLUDES`); `crates/xdk/src/api/pricing/log.rs`
  (`Entries::count` takes the endpoint); `crates/xdk/src/api/pricing/quote.rs` (`quote_units`' expansion lines);
  `crates/xdk/tests/all/pricing_estimate_tests.rs`.
- **Approach:** `Entries::count` and `quote_units` set `own_data` on include lines when the request's own-data answer is
  a confirmed owner and its endpoint is in `OWNED_INCLUDES`, through one predicate in `rows.rs` both call. `price_line`
  needs no change.
- **Patterns to follow:** the `TABLE` endpoint constants in `rows.rs`.
- **Test scenarios:**
  - Covers AE3. A confirmed owner's `GET /2/users/{id}/tweets` answer with 10 posts, 1 user, and 4 media yields one
    `Owned Reads` line of count 15, all priced, with no unpriced line.
  - A confirmed owner's `GET /2/users/{id}/bookmarks` with included users prices the posts at the owned rate and the
    users at `User: Read`.
  - An unknown owner's `/tweets` answer prices data and includes at their own rows.
  - A confirmed owner's quote of `GET /2/users/{id}/tweets` with `max_results=10` and
    `expansions=author_id,attachments.media_keys` carries one `Owned Reads` line of count 60, as AE3's answered read
    puts its includes there.
- **Verification:** the estimate tests pass. A test fails, naming the constant, when an `OWNED_INCLUDES` endpoint is not
  in the fixture card's Owned Reads list.

### U5. Record the owner from the CLI and say when the owned rate was withheld

- **Goal:** a person or an agent can record an app's owner, sees it in `xr auth status`, and every estimate that
  withheld the owned rate says so and how to change it.
- **Requirements:** R5, R6, R7, R8, R9 (the status key), R10, R11; KTD3, KTD4, KTD9, KTD12, KTD13, KTD14.
- **Dependencies:** U3, U4.
- **Files:**
  - `crates/xurl-cli/src/cli/families/auth.rs` (`--owner` on `AppCommands::Update`, `AuthCommands::Oauth2`,
    `AuthCommands::Oauth1`, with help text per R11 and KTD14, and an `--owner` example in each command's `after_help`)
  - `crates/xurl-cli/src/cli/output/validation.rs` (the `no-app-changes` sentence names `--owner`; the
    `no-user-credential` rule)
  - `crates/xurl-cli/src/cli/commands/auth/apps.rs`, `crates/xurl-cli/src/cli/commands/auth/signin.rs` (resolve, record,
    ask; dry-run context)
  - `crates/xurl-cli/src/cli/commands/auth/mod.rs` (`AppStatusEntry` gains `owner`; `store_command` becomes async, and
    its comment that sign-in is the one auth command that talks to X goes)
  - `crates/xurl-cli/src/cli/commands/sending.rs` (`is_interactive` shared with the question, KTD4)
  - `crates/xurl-cli/src/cli/runner.rs` (`Ledger::settle` takes the run's `OutputConfig`, KTD9)
  - `crates/xurl-cli/src/cli/envelope.rs` (`Cost.owned_rate_withheld`)
  - `crates/xurl-cli/src/cli/output/cost.rs` (the object, the `tip:` line), `crates/xurl-cli/src/cli/output/mod.rs` (the
    `tip:` line at the three places text prints an estimate, KTD9)
  - `crates/xurl-cli/src/cli/hints.rs` (the docs anchor of the README's `#### Owned reads and the app owner`)
  - `crates/xurl-cli/tests/all/next_step_tests.rs` (a `the_page_..._is_in_the_readme` test for that anchor, beside the
    existing three)
  - `crates/xurl-cli/tests/common/invoke.rs` (`store_changed` also compares the owners file)
  - `crates/xurl-cli/README.md` (§ "Cost Estimates" with its new `#### Owned reads and the app owner` subsection, the
    auth sections), `AGENTS.md` § "Token store" (one sentence naming `app-owners.yml`)
  - `crates/xurl-cli/tests/golden/` goldens for the three help pages, the cost outputs, and `auth status`; `schema/`;
    `completions/`
  - tests: `crates/xurl-cli/tests/all/` beside the auth and cost tests
- **Approach:**
  1. Add `--owner <ACCOUNT>` to the three commands. On `oauth2` it applies where the sign-in completes: the interactive
     flow or `--step 2`. The no-browser flow's first step carries it into the step-2 command, and a typed `--step 1`
     refuses it (KTD13).
  2. Before any lookup, store change, or sign-in request, ask U3's write check and refuse as KTD10 says. Resolve ACCOUNT
     per KTD3 after the credential is saved, under the credential that sign-in stored, and record it through U3's
     writer. On `xr auth apps update` the resolution runs on a client built for app NAME, so `store_command`,
     `run_app_command`, and `update` become async, and the owner is written after the store's own change, so a
     `--client-id` given with it fingerprints the new key. Report `owner` (KTD12) in the success document and the
     dry-run context, and in text one line naming the account and app, as the yes answer's line does (KTD4). A sign-in
     that saved its credential and then fails to resolve or record the owner ends at that failure's exit code and
     reason, with a `message` that says the login, or under `xr auth oauth1` the OAuth1 pair, is saved and the owner is
     not recorded, so a caller fixes the cause and runs `xr auth apps update` instead of signing in again. A dry run
     reports an ACCOUNT that needs a lookup as given and quotes that lookup, as `planned_my_id` and
     `planned_for_accounts` in `accounts.rs` do, so its quote is not lower than the real run's cost. The `oauth1`
     handler in `signin.rs` is synchronous today and becomes async for the lookup `me` may need. On a sign-in, `""`
     forgets the recorded owner once the credential is saved, reports `owner_cleared: true`, and asks nothing. The step
     of a failed record names the account without guessing: the id when the store holds it, `me` when a
     `GET /2/users/me` naming no scheme or login would go out under the saved credential, and a `template` with
     `<user-id>` otherwise. A handle lookup that finds no account takes a `template` with `<handle-or-user-id>` and the
     owner docs, since the value as given would fail again. A 429 keeps the invocation under `wait-and-retry`, in the
     shape of the status read after an upload, and a 408, a 5xx, or a dropped connection keeps it under `retry`. A 401
     on an owner lookup sent under a stored credential, a handle lookup included, refuses that credential, so the
     envelope carries `auth` and `rejected_hint`'s step: the record step would repeat the lookup under it. The lookup an
     unnamed sign-in repeats goes out under the token itself and keeps the record step. A real write that gives an app a
     new client id or a new consumer key, leaves its recorded owner behind (U3), and was given no `--owner`, warns once,
     naming the app and `xr auth apps update <app> --owner <me|id>`.
  3. Ask the question per KTD4 and R8 at the end of a successful `oauth2` sign-in, through a function that takes whether
     the run can prompt and the reader the answer comes from, so tests script the answer: `confirm_destructive` reads
     the process's stdin directly. The account it asks about is the login holding the access token the sign-in returned
     (KTD4).
  4. Build `owned_rate_withheld` in `priced()` from the first request carrying a note, with the app and account that
     note holds (KTD5), and the step's ACCOUNT per KTD9, carried with the `OutputConfig` that `Ledger::settle` and
     `Ledger::quote` now take. Print the `tip:` line at the three places KTD9 names, silent under `--quiet` as the cost
     line is.
  5. Add `owner` to each `xr auth status` app entry, absent when none is recorded, and its text line (KTD12).
  6. Widen `store_changed` to the owners file, so `dry_run_guard.rs` fails for a dry run that writes it.
- **Patterns to follow:** `--redirect-uri ""` clearing on `apps update`; `confirm_destructive` in `sending.rs` for the
  prompt rule and its stdin read; `Confirm::gate`'s template-never-command step.
- **Test scenarios:**
  - Covers AE2. A run against the mock, with a scratch store holding `work` with no owner, prints the `tip:` line in
    text and carries `owned_rate_withheld` with `reason`, `app`, and a `template` step in JSON. Its `--dry-run` quote
    carries the same object.
  - A `not-owner` estimate carries a step with `docs` and no `template`, and the docs URL's anchor is a heading in the
    README.
  - Covers AE6. A read of the account's own bookmarks under `-u alice`, where `alice` is not the app's default login,
    carries a template whose `--owner` is alice's numeric id, not `me`. The same read under the default login carries
    `--owner me`.
  - A run whose request lost the owned rate and then failed prints the cost line and the `tip:` line in text, and the
    error envelope's `cost` carries `owned_rate_withheld`. A text dry run prints the `tip:` line under its quote.
  - `xr auth apps update work --owner 2244994945` records the id without any request, and `xr auth status --output json`
    shows it.
  - `xr auth apps update work --owner me` with the id stored sends no request. With it missing, the run sends one
    `/2/users/me` to the mock, and `cost` shows it.
  - `xr auth apps update work --owner @jack` sends one handle lookup and records the id X answered.
  - `xr auth apps update work --owner ""` clears the record.
  - `--owner` on an app with neither client id nor consumer key is refused as `validation` with rule
    `no-user-credential`, naming the app.
  - `xr auth apps update work --owner 'not a handle!'` is refused before any request with rule `invalid-username` and
    the value in `value`. `xr auth apps update work` with no flag names `--owner` in its `no-app-changes` sentence.
  - `xr auth apps update work --client-id NEW --owner 2244994945` records the owner under the new client id's
    fingerprint, so `xr auth status` shows it.
  - `xr auth oauth2 --step 2 ... --owner me` against a store that can hold no owners file is refused with the
    store-write reason before the code is exchanged, and saves no login. `xr auth apps update work --owner @jack` and
    `xr auth apps update work --client-id NEW --owner 2244994945` against that store send nothing and leave the store
    unchanged, and their dry runs answer `would_succeed: false` with the same reason.
  - `xr auth oauth2 --step 2 ... --owner me` whose `/2/users/me` the mock answers 503 saves the login and exits with
    that failure's reason and a `message` that says the login is saved and the owner is not recorded.
  - The step 3 function, given a yes and an owners write that fails after the check passed, prints a `warning:` naming
    the owners file and returns success.
  - `xr auth oauth2 work-login --no-browser --step 2 ... --owner me`, whose login stores no id, sends `/2/users/me`
    under login `work-login`, never `/2/users/by/username/work-login`, and records the id X answered.
  - A sign-in whose own `/2/users/me` failed, so its token went to the unnamed slot, is not asked the question. With
    `--owner me` it looks the account up once more under the new token: an answer is recorded, and a failure ends as a
    failed owner record does.
  - An `owner-unknown` read under an app whose default login stores no id carries a template with the account's numeric
    id. Under `--json`, the template reads `xr --json auth apps update ...`, since `rerun_walk.rs` reads only a
    document's top-level `next_step` and so never sees this one.
  - An owners file that does not parse reads as no records and the run carries one warning naming its path.
  - `xr auth status` text prints `owner: not recorded` for an app with no record and `owner: @brett (<id>)` for one with
    a record whose id the store holds a username for.
  - `xr auth oauth1 ... --owner me` on an app whose default OAuth2 login is another account records the pair's account
    after one `/2/users/me` sent under `--auth oauth1`.
  - Each `--owner` command under `--dry-run` leaves the store and the owners file unchanged and reports `owner`. The
    widened guard catches a deliberate write. A dry run of `--owner @jack` quotes the handle lookup.
  - Covers AE5. The question logic, driven through the step 3 function with a scripted answer: a no records the account
    under `declined`, the same account's next sign-in is not asked, and another account is.
  - A yes records the owner, and an end of input records nothing.
  - A sign-in with stdin not a terminal, or with `--no-interactive`, or with `--quiet`, asks nothing, and so does
    `--step 2 --auth-url -`.
  - `xr auth oauth2 --step 1 --owner me` is refused as `invalid-args` with a `fix-input` step whose `command` is the
    same invocation with `--no-browser` in place of `--step 1`. `xr auth oauth2 --no-browser --owner me --output json`
    prints the `awaiting_callback` envelope whose `instructions` name a step-2 command ending in `--owner me`, and
    records nothing.
  - `--owner ""` on `xr auth oauth2 --step 2` and `xr auth oauth1` saves the credential, clears the record, and reports
    `owner_cleared`, as does each dry run without writing.
  - A sign-in with `--owner me` whose lookup the mock answers 503 and whose store holds no id carries `--owner me` when
    the saved credential is the one `me` goes out under, and `<user-id>` beside another login. A lookup answered 401
    under a stored login or pair carries `auth` and the step that gets it again, and the unnamed sign-in's second
    lookup, refused, keeps the record step with no `auth`. A handle X finds no account for takes the
    `<handle-or-user-id>` template under both sign-ins. A route-level 404 keeps the command, a 503 keeps it under
    `retry`, and a 429 takes `wait-and-retry` with a named reset and with none.
  - `xr auth apps update work --client-id NEW` over a record for both of the app's keys warns once; the same client id,
    a new secret, `--owner` beside the change, and a dry run warn of nothing. So does `xr auth oauth1` for another
    consumer key and for the same one.
  - `xr auth status` names an owner with no stored handle `account <id>`, and no line that carries a name X sent holds a
    control character.
  - The help goldens for the three commands carry the R11 text and no dollar amount (KTD14).
  - The question, given a cached card, quotes its Owned Reads and `Posts: Read` amounts; with no cached card it names no
    amount.
- **Verification:** the goldens move only for the three help pages, the cost outputs, and `auth status`, each re-blessed
  per `AGENTS.md`. The guards that walk commands pass: `dry_run_guard.rs`, `validation_value_guard.rs`, `rerun_walk.rs`,
  and `next_step_tests.rs`. `rerun_walk.rs` reads only a document's top-level `next_step`, so the run's format on
  `cost.owned_rate_withheld.next_step` is held by the `--json` test above, not by that walk. Completions and `schema/`
  are regenerated. A manual run of the built `xr` under a scratch `XURL_TOKEN_STORE` against a loopback mock, at a
  terminal, shows the question and its answer line, the `tip:` line after an own-data read, the `tip:` line gone after
  `xr auth apps update work --owner me`, the `auth status` owner line, and the step-2 command an
  `xr auth oauth2 --no-browser --owner me` prints; the PR body quotes that output.

---

## Verification Contract

| Gate               | Command                                                                                                     | Applies to            |
| ------------------ | ----------------------------------------------------------------------------------------------------------- | --------------------- |
| Tests              | `cargo nextest run --workspace`                                                                             | every unit            |
| Doc tests          | `cargo test --doc --workspace`                                                                              | U3 (new public items) |
| Lint               | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`                                | every unit            |
| Local CI mirror    | `scripts/hooks/pre-push`                                                                                    | each PR before review |
| Goldens            | `XURL_GOLDEN_BLESS=1 cargo test -p xurl-rs --test all golden_tests::`, only for the fixtures U1 and U5 name | U1, U5                |
| Response schemas   | `scripts/generate-response-schemas.sh`, then `schema_tests::`                                               | U1, U5                |
| Completions        | `scripts/generate-completions.sh`                                                                           | U5                    |
| Public API         | `cargo semver-checks` for `xdk-rs` against 0.11.0, additions only                                           | U3                    |
| Token store models | the `verify-token-store` skill, run by xurl-rs-prime on PR2's head from the prime checkout                  | U3                    |

U3 adds a file under `crates/xdk/src/store/` and changes nothing the TLA+ models cover (the refresh, the layout move,
and the headless sign-in). The skill's trigger still fires, and it lives in the prime checkout's untracked `.claude/`,
which a slot clone lacks.

No unit sends a request to X. Every test uses `common::offline()` and a loopback mock, and every manual run sets
`XURL_TOKEN_STORE` to a scratch path.

---

## Definition of Done

- R1 to R12 hold, each shown by a test the unit names, and AE1 to AE6 pass as written.
- Both PRs are merged to `dev` before the release that ships the cost estimates.
- Each new test was seen failing against the code before its fix.
- `owned_rate_withheld`, `CostLine.unpriced`, the `auth status` `owner` key, and the `--owner` flags are documented in
  the README, and `AGENTS.md` § "Token store" names `app-owners.yml`.
- The README's `#### Owned reads and the app owner` subsection exists, states X's owner rule, shows `--owner` on all
  three commands, and is the page `not-owner` and the `--owner` help point at, held by a `next_step_tests.rs` test.
- The PR2 body quotes the manual run U5's verification names, from the built binary, not a test's output.
- An `--owner` command whose owner cannot be recorded sends no request and changes no stored state (KTD10), and no
  record survives a change to the key its read signs with (KTD2).
- No code from a dropped approach remains in either diff.

---

## Review log

- 2026-12-13: plan written. Reviews picked, one round each, in this order: `/compound-engineering:ce-doc-review` for the
  requirements and the process prose; `/plan-devex-review` for the `--owner` flag, the sign-in question, and the new
  `cost` keys; `/plan-eng-review` for the owners file, the pricing changes, and the test plan. None skipped.
- 2026-12-13: `/compound-engineering:ce-doc-review` round 1 started, `mode:non-interactive`, on Opus, effort high, as
  its own process from a clone of the commit that adds this line.
- 2026-12-13: `/compound-engineering:ce-doc-review` round 1 ended, having reviewed `4afd3f9f` (`claude-opus-5-5` only,
  614 s, 88 turns; coherence, feasibility, scope-guardian, adversarial, and security lenses run inline, no cross-model
  peer): 11 fixes applied, no open items, 3 FYIs and 1 residual concern, all folded in after the author checked each
  code name it cites. The fixes that change what gets built: a dry run's quote counts media, polls, and places (U1); the
  unconfirmed-owner note carries the app and account `owned_rate_withheld` names (KTD5, U5); the owners path comes from
  the configured store path, before the layout is resolved (U3); a dry run of `--owner` quotes the lookup it needs (U5).
  The FYIs: xurl-rs-prime runs the token-store models on PR2's head (Verification Contract), U3 rewrites the existing
  owned-price test, and the `oauth1` handler becomes async (U5). The residual, a symbolically linked single-file store
  with no owners file, goes under Scope Boundaries as considered and not built.
- 2026-12-13: `/plan-devex-review` round 1 started, on Opus, effort high, as its own process from a clone of the commit
  that adds this line.
- 2026-12-13: `/plan-devex-review` round 1 ended, having reviewed `bec78215` (`claude-opus-5-5` only, 499 s, 48 turns,
  run inline with no outside voice): DX 5/10 to 8/10, its changes taken as written after the author checked each code
  and README name it cites. The critical finding: the `owner-unknown` template said `--owner me` even when the read ran
  under `-u` or an OAuth1 pair that is not the app's default login, which would record the wrong account; the template
  now carries that account's id unless `me` resolves to it (KTD9, AE6). Also folded in: a README subsection that the
  `not-owner` step and the `--owner` help point at; `--owner` counting as a change on `apps update`; a saved login whose
  owner write fails says the login is saved; step 1 of the no-browser flow carries `--owner` into its step-2 command
  (KTD13); one `tip:` function for the three places text prints an estimate; one shape for `owner` (KTD12); no dollar
  figure in static help (KTD14). Of its four open questions the author settled three from the session: R8 skips the
  question when the store can hold no owners file; R11's "owned price" names X's Owned Reads price without a figure
  (KTD14); the `not-owner` tip prints on every such estimate, as Brett directed. The fourth became AE6.
- 2026-12-13: `/plan-eng-review` round 1 started, on Opus, effort high, as its own process from a clone of the commit
  that adds this line.
- 2026-12-13: `/plan-eng-review` round 1 ended, having reviewed `92c6ac73` (`claude-opus-5-5` only, 838 s, 87 turns, run
  inline with no outside voice): 14 findings, 2 critical, its changes taken as written after the author checked each
  code name it cites. The critical findings: `--owner me` on a sign-in resolved through `resolve_my_user_id`, whose `-u`
  branch looks the login's label up as a handle and whose bare lookup goes out under the default login, so it could
  record another account; `me` is now the credential the sign-in stored (KTD3). And a fingerprint of one key let a
  replaced OAuth1 pair keep the owner; the record now fingerprints every key the entry holds and a read checks the key
  its scheme signs with (KTD2). Also folded in: a write check before any lookup, store change, or sign-in (KTD10); the
  owners file read once per `Auth` and held off `TokenStore`, whose public fields make a new one a semver break; the
  sign-in's account read back from the login holding its token (KTD4); the note carrying the account's id and whether
  `me` resolves to it (KTD5); the store commands becoming async; `Ledger` taking `OutputConfig` (KTD9); the quote
  pricing owned includes (U4); a failed fetch keeping the ETag, and only visible-ASCII ETags stored (KTD8); a `--json`
  test for the nested step, which `rerun_walk.rs` cannot see. Its three open questions the author settled under Scope
  Boundaries: the text no-browser step 2 is not asked, as R8 says of every run not at a terminal, with `--owner` and the
  tip covering it; an entry mixing two developer apps cannot be told locally; the shared-directory and `CLIENT_ID` cases
  fall back to the normal rate.
- 2026-12-14: PR #752 (U1, U2) round 1 started on `00ce1c61`: `/compound-engineering:ce-code-review`, `/devex-review` of
  the `unpriced` key and rows in `cost`, and a plain security audit of the `ETag` handling, each its own
  `claude-opus-5-5` process at effort high from a throwaway clone of the pushed head.
- 2026-12-14: PR #752 round 1 ended, having reviewed `6b8f5b5c` on `claude-opus-5-5` only:
  `/compound-engineering:ce-code-review` "Ready with fixes", two P3; the security audit "approve", two P3;
  `/devex-review` 7/10, four findings without a priority. No P0 or P1, so there is no second round. All are fixed in
  `c92b1252`, the two that change wording this plan states among them (R2, U1), as xurl-rs-prime ruled.
- 2026-12-14: PR #753 (U3 to U5) round 1 started on `6967b8f8`: `/compound-engineering:ce-code-review`, `/devex-review`
  of `--owner`, the sign-in question, `owned_rate_withheld`, and the `owner` keys, and a plain security audit of the
  owners file and the sign-in changes, each its own `claude-opus-5-5` process at effort high from a throwaway clone.
- 2026-12-14: PR #753 round 1 ended, having reviewed `84a88027` on `claude-opus-5-5` only:
  `/compound-engineering:ce-code-review` "Ready with fixes", two P3; the security audit fine to merge, two P3;
  `/devex-review` 7/10, nine findings without a priority. No P0 or P1, so there is no second round. As xurl-rs-prime
  ruled, the findings are fixed in `dc88ff28`, `ab2fb626`, `75521f88`, and `f01ceb80` but for seven points, which stay:
  the first sign-in question quotes no amount (KTD14); `auth status` reads "not recorded" for an app that can hold no
  owner; a write follows a link at `app-owners.yml` as it does for `auth.yml`; a missing token store directory fails
  with an IO error that text output gives no hint for; an unknown `--owner` handle takes a step with no invocation; a
  failed record's message opens with the body X answered with; and a bad `--owner` value takes the `invalid-username`
  sentence.
- 2026-12-14: PR #755 (a fix to U5's record step) round 1 started on `2fa184ca`: `/compound-engineering:ce-code-review`
  and `/devex-review` of the step a sign-in hands back when the owner lookup finds no account, each its own
  `claude-opus-5-5` process at effort high from a throwaway clone.
- 2026-12-14: PR #755 round 1 ended, having reviewed `836fd0a5` on `claude-opus-5-5` only:
  `/compound-engineering:ce-code-review` "Ready with fixes", one P3 and a test gap; `/devex-review` five points without
  a priority. No P0 or P1, so there is no second round. As xurl-rs-prime ruled, the findings are fixed in `1b657da4`,
  the step's action for a failure that passes by itself among them, but for the three spellings of the `--owner`
  placeholder, a failed record's message opening with the body X answered with, and an OAuth1 sign-in's 401 step
  dropping `--owner`.
- 2026-12-14: `verify-token-store` ran on PR #753's head `c6cdaa23`, the check the Verification Contract gives
  xurl-rs-prime: all three models in sync, 174 of 174 runs matching their configs (store-writers 50, layout-move 62,
  headless-sign-in 62). PR #755 changes no store write, lock, move, or sign-in step the models follow, so they were not
  run again for it.
- 2026-12-14: merged to `dev` by xurl-rs-prime: #752 as `6c22fcfd` and #753 as `16dd64ca`, as one stack, then #755 as
  `eae71190`.
