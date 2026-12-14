---
date: 2026-12-11
topic: thread-reconstruction-and-cost-estimates
---

# Thread Reconstruction and Cost Estimates: Planning Inputs

Two candidate `xr` features: rebuilding a conversation as a reply tree, and estimating what each request costs under X's
pay-per-use pricing. Both exist in a separate CLI built on `xdk-rs` 0.2.0. These notes record what that implementation
does and the gaps a design in `xr` should close. They are inputs to a plan, not a port plan: a plan for either feature
goes through `AGENTS.md` § "Where a change goes" and § "Command grammar", and is free to change the design.

## Thread reconstruction

### What the existing implementation does

- **Input:** a post ID of 1 to 20 digits.
- **Root lookup:** `GET /2/tweets/{id}` for the input post, with post, user, and media fields and the expansions
  `attachments.media_keys,author_id,in_reply_to_user_id,referenced_posts`. It reads `conversation_id` from that post.
  When the input is a reply, it searches the root's conversation and prints `following to root conversation` on stderr,
  but it never fetches the root post: the tree is rooted at the input post. A 200 response carrying an `errors` array
  fails with the API's `detail`.
- **Replies:** pages of `GET /2/tweets/search/recent`, with the same fields and expansions,
  `query=conversation_id:<id>`, `max_results=100`, `sort_order=recency`, and `next_token`, up to `--max-pages` (clamped
  to 1..25), with a 150 ms pause between pages. Posts are deduplicated by ID, the input post included. Paging stops when
  a page has no `next_token` or no data.
- **Tree:** a post's parent is its `referenced_posts` entry of type `replied_to`. Children sort by `created_at`, oldest
  first. Depth comes from a breadth-first walk from the input post; the output order is a depth-first walk, with a
  `depth` field added to each post.
- **Output:**
  `{data: [posts with depth], meta: {conversation_id, post_count, pages_fetched, complete, root_post_age_days}}`, plus a
  stderr summary line (`[thread] N posts | M pages fetched | complete`).
- **Cost:** every page is priced and printed as it arrives (§ "Cost estimates").

### Gaps a design should close

- **A reply input loses the conversation.** For a reply, the output is the input post and its descendants. The root, the
  input's ancestors, and its sibling branches come back in the search pages, are paid for, and are dropped. The stderr
  line says the opposite, and `root_post_age_days` and the 7-day warning measure the input post, not the root.
- **Paid expansions the output discards.** Every request asks for four expansions. The implementation's estimate bills
  three of them: `author_id` and `in_reply_to_user_id` (users, at $0.010 each) and `referenced_posts` (each post's
  replied-to parent and any quoted post, at $0.005 each). The output keeps only `data`, so nothing in `includes` reaches
  it. The fourth, `attachments.media_keys`, returns `includes.media`, which the estimate does not bill and the output
  does not use; `media.fields` is unneeded too. By the rates in § "Cost estimates", a 100-post page costs $0.50 in
  posts, plus up to $2.00 in users (100 authors and up to 100 replied-to users, who need not appear on the page) and up
  to $1.00 in included posts (up to 100 parents and 100 quoted posts): up to $3.50 a page, seven times the data alone.
  The estimate counts a parent fetched on the page twice, once in `data` and once in `includes`; whether X bills it
  twice is unknown. The reconstruction itself needs only `conversation_id`, `created_at`, and each post's link to its
  replied-to parent. In the vendored spec (2.175), the `tweet.fields` parameter of recent search lists no parent-link
  field, and `referenced_posts` appears only as an expansion, so the link comes through the expansion that bills the
  included posts.
- **Partial errors are fatal.** The root lookup checks `errors` before `data`, so a 200 response carrying `data` beside
  a partial error, such as a deleted or protected post in the `referenced_posts` expansion, fails the whole command. A
  design should fail only when `data` is absent.
- **The 7-day window.** Recent search covers only the last 7 days, so replies older than that are missing; full-archive
  search needs a higher X access tier. `complete` means paging ended, not that the conversation was covered.
- **Dropped replies.** A reply whose parent was not fetched (older than the window, deleted, or protected) is never
  reached from the input post, so it is left out of the output without notice.
- **Root age.** `root_post_age_days` approximates the calendar (every month 30 days) and can panic on a multibyte
  character. The 7-day warning compares whole days while the window is 7×24 hours. An unreadable `created_at` reports 0,
  though the output schema allows null.

### Questions for the plan

- Do conversation paging and tree building belong in `xdk-rs`, with `xr` as the surface?
- Does a reply input return the whole conversation, the reply's subtree, or the path from the root to the reply?
- Does the output show author names? If it does, the `author_id` expansion earns its cost; if not, request only the
  fields above.
- Does X return a post's parent link without the `referenced_posts` expansion, and so without billing the included
  posts?
- Does X bill a resource returned in both `data` and `includes` once or twice?
- How are replies whose parent is missing shown?
- Is full-archive search offered where the account's tier allows it?

## Cost estimates

### What the existing implementation does

- **Rates**, each quoted from X's pricing page (<https://docs.x.com/x-api/getting-started/pricing>) in a source comment:

| Row                      | USD   | Per      |
| ------------------------ | ----- | -------- |
| Posts: Read              | 0.005 | resource |
| User: Read               | 0.010 | resource |
| Owned Reads              | 0.001 | resource |
| Post: Create             | 0.015 | request  |
| Post: Create (with URL)  | 0.200 | request  |
| Post: Create (summoned)  | 0.010 | request  |
| DM Interaction: Create   | 0.015 | request  |
| User Interaction: Create | 0.015 | request  |
| Interaction: Delete      | 0.010 | request  |
| Mute: Delete             | 0.005 | request  |

- **Reads** are priced from the response, per resource returned. `data` counts as its array length, or 1 for an object.
  Whether those are posts or users follows the endpoint: `/2/users/...` returns users, except the `tweets`, `mentions`,
  `liked_tweets`, `bookmarks`, and `timelines` suffixes, which return posts. `includes.users` and `includes.posts` add
  to the counts. A read of `/2/users/{caller_id}/<suffix>` on the pricing page's Owned Reads list bills every resource
  at the owned rate.
- **Writes** are priced from the request alone (method, path, body), but the price is computed and printed only after
  the request returns, and `--dry-run` carries no price:
  - `POST /2/tweets` is a post create. Text with a URL takes the with-URL rate; otherwise a body with a `reply` key
    takes the summoned rate; otherwise the plain rate. A URL is detected only by the substrings `http://`, `https://`,
    and `www.`.
  - `POST /2/dm_conversations/...` is a DM interaction.
  - `POST /2/users/{id}/{likes,retweets,following,muting,blocking}` is a user interaction, and `DELETE` of those is an
    interaction delete.
  - `DELETE` of muting is a mute delete.
  - Any other write has no known row and prices at $0.
- **Cache:** a response answered from the implementation's local response cache costs $0.
- **Display:** one stderr line per request, such as `[cost] ~$0.0150 (Post: Create)`,
  `[cost] ~$0.0050 (1 post, cache miss)`, or `[cost] $0.00 (from store)`. It is silent under `-q` and in JSON output,
  and JSON is the default whenever stderr is not a terminal, so agents and pipelines never see an estimate. Only the
  ledger records it.
- **Ledger:** each request's estimate is appended to a JSONL spend ledger. A `spend` command totals it over a window
  (`--since`), and `--sync` fetches X's actual usage beside it. The ledger keeps 90 days of records, and nothing is
  appended when the cache is bypassed (`--no-cache`). `xr usage` already reads X's own usage figures (`/2/usage/tweets`
  and `/2/usage/credits`).

### Gaps a design should close

- The rate table is copied by hand and has no date or check, so it goes stale when X changes prices.
- A write or endpoint missing from the table prices at $0 without saying it is unknown.
- No price is quoted before sending: a read's cost prints after the response and a write's after the request returns,
  though a write's price is computable from the request alone.
- Any reply without a URL prices as summoned ($0.010, below Post: Create's $0.015), and a bare domain such as
  `example.com` misses the $0.200 URL rate. Check both rules against X's definitions of a summoned post and a post with
  a URL.
- `data` counts as users only under `/2/users/...`, so user-returning endpoints elsewhere (`liking_users`,
  `retweeted_by`, list members) price at $0.005 instead of $0.010.
- The owned-read rate applies only when the caller's ID is known, which the implementation learns from a `/2/users/me`
  response earlier in the same run. Without it an owned read prices at $0.005 instead of $0.001.
- Agents never see an estimate, because cost lines are stderr diagnostics that JSON mode suppresses.

### Questions for the plan

- Do the rates live in `xdk-rs` as facts about the API, per `AGENTS.md` § "Where a change goes"?
- Does `xr` print a line per request, a run total, or both?
- Does `--dry-run` quote a write's price?
- Do estimates go in the JSON envelope (for example under `meta`) so agent callers see them?
