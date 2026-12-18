# X API essentials

This file is about the **X API itself**: where the authoritative docs live, what the API surface looks like, the auth
model, tier and rate-limit conventions, response shape, and the categories of endpoints `xr` does not ship a shortcut
for. It is intentionally a **drift-resistant pointer** rather than a copy of the X docs, because the API changes faster
than this bundle is republished.

For how to drive the API from the command line, look elsewhere in this bundle: [auth-modes.md](auth-modes.md),
[agent-flags.md](agent-flags.md), [output-envelope.md](output-envelope.md), and the four templates.

**Verified on:** 2026-09-30 (every URL below answered HTTP 200 that day). Treat any concrete name, number, or path below
as a hint that should be confirmed at the official URL before you act on it.

> **Iron rule:** never invent X API endpoint paths, OAuth scopes, billing tiers, or rate-limit numbers. They change.
> See [escalation.md](escalation.md) for the full lookup order.

## Where the authoritative answers live

### Official docs: agent-friendly markdown

Every page at <https://docs.x.com/> supports markdown by appending `.md` to the URL. Use this with the agent's
`fetch-web` or `defuddle` skill to get clean markdown without MDX clutter.

High-value entry points:

- <https://docs.x.com/llms.txt>: the top-level index; it links nested per-product indexes rather than pages.
- <https://docs.x.com/x-api/llms.txt>: the X API v2 index (370+ reference pages, grouped by category).
- <https://docs.x.com/AGENTS.md>: X's own instructions for agents reading the docs.
- <https://docs.x.com/x-api/introduction.md>: X API v2 entry point.
- <https://docs.x.com/fundamentals/authentication/overview.md>: the authentication guides.
- <https://docs.x.com/fundamentals/authentication/oauth-2-0/authorization-code.md>: OAuth2 scopes catalog.
- <https://docs.x.com/x-api/fundamentals/rate-limits.md>: rate-limit conventions.
- <https://docs.x.com/x-api/fundamentals/pagination.md>: cursor pagination.
- <https://docs.x.com/x-api/getting-started/about-x-api.md>: tier overview.
- <https://developer.x.com/en/portal/products>: current pricing and tier configuration.

## API versions

X serves two coexisting versions plus streaming endpoints:

| Version   | Status                                     | Path prefix     | Typical surface                                                        |
| --------- | ------------------------------------------ | --------------- | ---------------------------------------------------------------------- |
| v2        | Current; preferred for new work            | `/2/...`        | Posts, users, search, social graph, DMs, lists, spaces, usage          |
| v1.1      | Legacy; still required for select paths    | `/1.1/...`      | Some media endpoints, a few read paths the v2 surface has not absorbed |
| Streaming | Live filtered or sampled streams over HTTP | `/2/tweets/...` | `tweets/search/stream`, `tweets/sample/stream`; long-lived connections |

When in doubt, look up the path at <https://docs.x.com/x-api/introduction.md>; the docs split content by category, not
by API version, so a single concept (e.g., posts) may have both v1.1 and v2 surfaces.

## Authentication model

X defines three authentication contexts. Each maps to a different surface and a different set of operations.

| Context                      | Grant flow                                  | Acts as | Typical surface                          |
| ---------------------------- | ------------------------------------------- | ------- | ---------------------------------------- |
| OAuth 1.0a (User Context)    | Three-legged consumer-key / token signing   | A user  | Legacy v1.1 + a few v2 write paths       |
| OAuth 2.0 Authorization Code | PKCE; user grants scopes via consent screen | A user  | All v2 user-scoped reads and writes      |
| App-only Bearer              | Client-credentials token                    | An app  | Read-only v2 endpoints and recent-search |

### Scopes (OAuth 2.0)

OAuth 2.0 scopes are granted at two layers: at app configuration time in the developer portal (which scopes the app may
request) and at consent time by the user (which of those scopes they grant). The scope catalog is a **closed set**
defined by X; do not invent names. Scope groups historically include reads on tweets and users, writes on tweets,
follows, likes, bookmarks, DMs, mutes/blocks, media upload, alt text, and subtitles (`media`), broadcast chat moderation
(`broadcast.read` / `broadcast.write`; both as named in the spec revision the documented `xr` vendors), and
offline-access (refresh-token).

Authoritative catalog: <https://docs.x.com/fundamentals/authentication/oauth-2-0/authorization-code.md>.

When an endpoint returns a missing-scope error after a successful authentication, the fix is to grant the additional
scope in the developer portal and re-run the OAuth 2.0 flow, not to retry. See [auth-modes.md](auth-modes.md) for how to
re-run via `xr`.

### Which context for which endpoint

Every endpoint page on `docs.x.com` lists its supported authentication context(s) and required scope(s). When you need
to plan an integration, read the per-endpoint doc first, because context and scope requirements vary even within a
single category.

## Billing

X bills its API by use: a request, or each resource a read returns, has a published price, and X bills a resource once a
day however many times it is read. Which endpoints a project may call and its rate-limit budget can still depend on its
access level. The prices and caps change, so quote one to the user only from `xr`: a dry run's `cost` (`basis: "quote"`,
the most the requests could bill) and a run's closing `cost` (`basis: "estimate"`) carry the amounts, and
[the CLI README](https://github.com/brettdavies/xurl-rs/blob/main/crates/xurl-cli/README.md#cost-estimates) explains
them. `xr usage` shows the project's post usage against its cap and takes an app bearer token; `xr usage credits` shows
the credits of a pay-per-use project and also takes an OAuth2 login.

Authoritative:

- <https://docs.x.com/x-api/getting-started/about-x-api.md>: the API overview.
- <https://docs.x.com/x-api/getting-started/pricing.md>: current pricing.

## Rate limits

X enforces multiple overlapping limits:

- **Per-app windows**: rolling 15-minute windows that apply across all users of an app.
- **Per-user windows**: rolling 15-minute windows that apply to a single authenticated user.
- **Project-level post cap**: a pool that posts and reads draw from, where the project has one; `xr usage` reports it.

Conventions (stable):

- Responses include `x-rate-limit-remaining`, `x-rate-limit-limit`, and `x-rate-limit-reset` headers. `xr --verbose`
  echoes them on stderr in text mode (`xr <cmd> --verbose 2>wire.log`); structured output modes suppress them.
- A 429 response means you've hit a limit; `Retry-After` (when present) names the seconds to wait.
- The right response is to wait until the window resets OR pivot to cached data. Tight-looping makes the limit worse.

Authoritative: <https://docs.x.com/x-api/fundamentals/rate-limits.md>.

## Response shape (v2)

Most v2 endpoints return a JSON object with up to four top-level fields:

| Field      | Meaning                                                                          |
| ---------- | -------------------------------------------------------------------------------- |
| `data`     | The primary resource(s). Single object for lookup; array for list endpoints.     |
| `includes` | Related resources joined via expansions (users, referenced tweets, media, etc.). |
| `meta`     | Pagination cursors (`next_token`, `previous_token`), result counts, ids.         |
| `errors`   | Partial errors; present alongside `data` when some entries failed to resolve.    |

`xr` prints this document as the API returned it, with no wrapper and no `status` key; a failure never reaches stdout
because `xr` turns an HTTP error into a `status: "error"` envelope on stderr (see
[output-envelope.md](output-envelope.md)). The API's own problem document (`{title, type, status, detail}`) survives as
that envelope's `message` string.

X names post fields in a post vocabulary (`edit_history_post_ids`, `public_metrics.repost_count`) that the spec and the
docs use, but some endpoints still answer with the tweet-era spellings (`edit_history_tweet_ids`, `retweet_count`).
Typed `xr` verbs print the spec's names; raw mode prints whichever spelling X sent, so a raw-mode pipeline reads both.
See [output-envelope.md](output-envelope.md#api-backed-success-the-x-api-document-no-status).

Per-resource shapes (Tweet, User, DM, etc.) are documented per endpoint. For the shapes `xr` types, see `xr schema
<name> --output json`; those mirror the API as of the bundled `xr` version.

## Pagination

X uses cursor-based pagination across every list-style endpoint:

- The first request returns up to `max_results` records and a `meta.next_token`.
- The next page is fetched by re-running with `pagination_token=<next_token>` as a query parameter.
- `meta.next_token` is omitted when there are no more pages.
- A page with no results is `meta` with `result_count: 0` and no `data` key. The typed list verbs print it with
  `"data": []`; raw mode prints it as sent, so read it with `.data[]?`.

X **does not support offset pagination** (`page=N`). Tools that expose `--page` for X are always translating to cursors
internally.

Authoritative: <https://docs.x.com/x-api/fundamentals/pagination.md> and, for search,
<https://docs.x.com/x-api/posts/search/integrate/paginate.md>.

## Identifier shapes

| Identifier      | Shape                                                                     |
| --------------- | ------------------------------------------------------------------------- |
| Post (Tweet) ID | Snowflake integer (~19 digits), e.g. `1234567890123456789`.               |
| User ID         | Snowflake integer.                                                        |
| Username        | Handle without `@` in API responses; with `@` in colloquial CLI inputs.   |
| Status URL      | `https://x.com/<username>/status/<post_id>`; the trailing path is the ID. |

## Endpoint categories

`xr` ships shortcut verbs over the common endpoints (posts and drafts, lookups, search, timelines, likes, reposts,
bookmarks, follows, mutes and blocks with their list reads, DMs, lists, spaces, communities, news, trends, articles,
Community Notes, broadcasts, calls, webhooks, usage, analytics, media upload with alt text and subtitles); `xr --help`
lists them all. For everything else, drop to raw mode and consult the docs category index:

| Category         | Docs entry                                                          |
| ---------------- | ------------------------------------------------------------------- |
| Posts (lookup)   | <https://docs.x.com/x-api/posts/lookup/introduction.md>             |
| Posts (create)   | <https://docs.x.com/x-api/posts/create-post.md>                     |
| Timelines        | <https://docs.x.com/x-api/posts/timelines/introduction.md>          |
| Users (lookup)   | <https://docs.x.com/x-api/users/lookup/introduction.md>             |
| Follows          | <https://docs.x.com/x-api/users/follows/introduction.md>            |
| Blocks           | <https://docs.x.com/x-api/users/blocks/introduction.md>             |
| Mutes            | <https://docs.x.com/x-api/users/mutes/introduction.md>              |
| Search           | <https://docs.x.com/x-api/posts/search/introduction.md>             |
| Filtered streams | <https://docs.x.com/x-api/stream/stream-filtered-posts.md>          |
| Sampled streams  | <https://docs.x.com/x-api/stream/stream-sampled-posts.md>           |
| Direct Messages  | <https://docs.x.com/x-api/direct-messages/manage/introduction.md>   |
| Lists            | <https://docs.x.com/x-api/lists/manage-lists/introduction.md>       |
| Spaces           | <https://docs.x.com/x-api/spaces/introduction.md>                   |
| Bookmarks        | <https://docs.x.com/x-api/posts/bookmarks/introduction.md>          |
| Likes            | <https://docs.x.com/x-api/posts/likes/introduction.md>              |
| Media            | <https://docs.x.com/x-api/media/quickstart/media-upload-chunked.md> |
| Media alt text   | <https://docs.x.com/x-api/media/create-media-metadata.md>           |
| Media subtitles  | <https://docs.x.com/x-api/media/create-media-subtitles.md>          |
| Chat (X Chat)    | One page per endpoint under the `Chat` heading of `x-api/llms.txt`  |
| Usage            | <https://docs.x.com/x-api/usage/introduction.md>                    |
| Broadcasts       | Not indexed in `x-api/llms.txt` on the verified date; see below     |

When a page moves, <https://docs.x.com/x-api/llms.txt> lists the current path under the same category heading.

The broadcast chat moderator endpoints (`/2/broadcasts/chat/moderators`, which `xr broadcasts moderators` wraps) are in
the X API spec the documented `xr` vendors, tagged `Broadcasts`, but no docs page for them was indexed in
`x-api/llms.txt` on the verified date. Look for a `Broadcasts` heading there before citing a URL; until one exists,
`xr broadcasts moderators <verb> --help` and `xr schema broadcasts moderators list --output json` are the only shape
references.

When `xr` does not ship a shortcut for an endpoint, the raw-mode pattern is:

```bash
xr /2/<path>                            # GET
xr -X POST /2/<path> -d '{"...": "..."}' --dry-run --output json   # preflight a write
```

The live call is a separate command, run once the user has confirmed and `would_succeed` is `true`:

```bash
xr -X POST /2/<path> -d '{"...": "..."}'
```

## When the X API surprises you

The X API has historically:

- Renamed scopes between OAuth 2.0 releases.
- Tightened tier gating on previously open endpoints (e.g., search).
- Adjusted rate-limit windows without changelog entries.
- Deprecated v1.1 endpoints with limited notice.

When an unexpected error comes back and the envelope's `message` (or text-mode `xr --verbose`) shows the raw API
response, **trust the API's message over any cached expectation in this bundle**. If the discrepancy is durable (a docs
page or this bundle is wrong, not just out-of-date for one call), open an issue with the `[skill]` prefix at
<https://github.com/brettdavies/xurl-rs/issues/new/choose>.
