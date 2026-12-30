# Mode 2: a refresh that needs code

Code was needed for six kinds of drift: an added operation in a family `xr` has; a new request field on an endpoint a
shortcut sends; a response field X stopped sending; an enum value or input pattern a shortcut checks; a security list
change on a shortcut's endpoint; and a description that `xr` help repeats or that changes what a user would do. Mode 2
runs Mode 1's steps 1 to 3, then the steps below in place of Mode 1's steps 4 to 8. Stop before building whenever
`references/stops.md` names the case.

## 1. Map every change

With Mode 1's classification checks, list each change in the drift detail as "builds", "fixes", "documents", or "no
change needed", with what reads it. Settle the map before writing code: decide every drift item by §§ 2 to 6 and
`references/stops.md`, then write the decision record (`references/run-start.md` § The decision record).

## 2. Endpoints

An added operation that no decision covers gets a command when it fits `xr`: it belongs to a family `xr` has or a domain
it serves, uses a credential `xr` holds, and is a read or an action a user or agent would run from a CLI.

- Build each one that fits, in a family `xr` already has, through every surface in `AGENTS.md` § "Adding a command
  family". A new command family is a stop (`new-family`).
- One that does not fit gets an `endpoint-decisions.json` entry when it matches a precedent (§ Agent-written
  decisions); otherwise stop (`decision-needed`).
- An operation that needs a scope, credential, or client flow `xr` lacks is a stop (`missing-credential`). One that
  acts inside a live broadcast or call is a stop (`live-session`).

The precedents, each with the factor that decided it:

| Endpoint (operations) | Decision | Deciding factor |
| --- | --- | --- |
| `GET /2/sources/{id}/stream_key` | command `broadcasts sources stream-key` | a read in an existing family, same credentials |
| `clip` object on `POST /2/tweets` | flags `--clip`, `--clip-start`, `--clip-end` on `xr post` | new request fields tune an endpoint a command sends; a flag never selects an endpoint |
| `GET /2/trends/locations` | command `trends locations` | a read in an existing family |
| `PUT /2/broadcasts/{id}` | command `broadcasts update`, without `--category` | an admin change to a resource; the category list is raw-only |
| `GET /2/users/search` gains Bearer | its accepted-auth row changes | the security list of a shortcut's endpoint |
| `/2/media/library/**`, `/2/media/amplify/**` | `planned` (`media-library`) | X refused the scopes for `xr`'s app |
| `/2/chat/**` | `not-supported` (`xchat`) | end-to-end encryption needs keys `chat-xdk-core` handles |
| live call join and start | `not-supported` (`calls-live`) | a single-use token for an audio socket `xr` does not drive |
| `/2/activity/**` | `raw-only` (`activity`) | raw mode covers subscriptions and streams the feed |
| 14 stream operations | `raw-only` (`streams`) | `xr -s <path>` streams every declared stream |
| full-archive search and counts | `raw-only` | a flag on `xr search` would select an endpoint |
| reposts as objects, minor user reads, legacy DM media, ticket buyers | `raw-only` | niche reads; raw mode writes the body |
| bots, compliance, connections, developer account | `raw-only` (`app-administration`) | a command would print minted bearer tokens |
| `GET /2/openapi.json` | `raw-only` | the workflow fetches it |
| `GET /2/users/{id}`, `/2/spaces/{id}`, `/2/media/{key}` | `raw-only` | a batch of one: the batch command takes 1 to 100 ids |
| `/2/users/{id}/broadcasts`, `/2/users/{id}/sources` | `raw-only` | a second, deprecated path to what `xr broadcasts` reads |
| two-step go-live, `POST /2/broadcasts` | `not-supported` | going live belongs to the app that drives the encoder |
| `GET /2/broadcasts/categories` | `raw-only` | the list only feeds the go-live call `xr` leaves out |

`endpoint-decisions.json` is the full record; read it for each entry's id, reason, and `revisit_when`.

## 3. Agent-written decisions

Write an `endpoint-decisions.json` entry only when all of these hold; otherwise stop with `decision-needed`:

1. The operation matches an existing entry's deciding factor exactly, or extends that entry's own scope: a path under
   its glob, a second path to what a command reads, a batch of one, a stream, a go-live, end, or chat action in a live
   session, or an XChat operation.
2. The status and `revisit_when` are copied from that entry.
3. No command in an existing family could serve the operation as a plain read or admin action: those are built, not
   decided.
4. When the precedent's reason already covers the path, add the operation to that entry's `operations` rather than
   writing a new entry.

Write `"by": "agent, on #<N>, per <precedent-id>"`, `decided` as the merge date, and a `reason` in the file's
present-tense style that names the precedent's factor. List every agent-written entry under an `### Agent decisions`
heading inside the PR body's Summary.

Never write an entry for an operation that needs a scope, credential, or sign-in flow `xr` lacks; for a new command
family; for a `not-supported` entry with an external trigger; for a change to an existing entry or a fired trigger; or
for an operation in a domain with no entry and no command. Each is a stop.

## 4. Reconcile X's changes to existing surfaces

In this order:

- **A rename or removal of what a shortcut sends** (an enum value, a parameter, a pattern): change the request so the
  call X now accepts goes out, filed under `### Fixed` in each crate whose behavior changed (#547, #552).
- **A response field X stopped sending:** remove it from the typed response. That is an `xdk-rs`
  `### Breaking changes` bullet with before and after code, and the `xr` output change is `### Fixed` (#523, #409). It
  ships as a minor of `xdk-rs` when a replacement API exists, such as the field's new name or a new operation that
  returns it; with none, stop (`break-without-replacement`).
- **A rename X makes while the old field still arrives:** stop (`rename-old-still-arrives`). `RELEASES.md` § "X API
  changes" reads both spellings in that case, and no refresh has met it.
- **An added response field:** leave it out unless a command shows it; it lands in the type's unknown-field capture
  (#474). Adding a field to a public struct breaks `xdk-rs`.
- **A bound X raised or lowered:** move the constant and let `spec_bounds` hold it, filed as `### Fixed` (#474).
- **A security list change on a shortcut's endpoint:** change the row in
  `crates/xurl-cli/src/cli/accepted_auth.rs` and the `--auth` help, filed as `### Added` (#583).
- **An operation X re-publishes away before merge:** remove the code built for it (#409).

Never rename, retype, or remove an `xr` contract surface or an `xdk-rs` public item that X did not force: stop
(`unforced-contract-change`). A fix that reaches files outside the refresh's surfaces, or a dependency, stops too
(`outside-surfaces`). A change that only X's live behavior could settle stops (`live-check-needed`), and so does one
only a live sign-in could confirm (`live-sign-in`).

## 5. The auth matrix and shortcut templates

A build panic names a `SHORTCUT_TEMPLATES` row in `crates/xdk/build.rs` whose path left the spec. Repoint the row and
the shortcut to the path X names now. When X names none, the shortcut is retired: stop (`retired-shortcut`).

## 6. `ALLOWED_DIVERGENCES`

`ALLOWED_DIVERGENCES` in `crates/xdk/tests/all/spec_types_validation.rs` has never held an entry. Reconcile a renamed or
removed field in the type. A case that seems to need an entry, such as X sending a field its spec does not declare, is
a stop (`allowed-divergence`).

## 7. Regenerate and document

Run `scripts/generate-response-schemas.sh`, `scripts/generate-completions.sh`, and `cargo fmt`. Re-bless only the golden
fixtures a surface in `AGENTS.md` § "Adding a command family" says moved. Update `crates/xurl-cli/README.md`, help
text, `crates/xurl-cli/src/cli/commands/examples.rs`, and `KNOWN_DIFFERENCES.md` where a scope or behavior differs from
Go `xurl`.

## 8. Review

Push the branch (after `scripts/hooks/pre-push`), then run one `compound-engineering:ce-code-review` round in a
subagent that has not seen the build, on the pushed head, from a throwaway clone with `XURL_TOKEN_STORE` at a scratch
path and every URL `xr` reads at a closed loopback port. Fix every finding in scope and post the verdict as a PR
comment. A P0 or P1 finding that one fix round does not clear is a stop (`review-unresolved`).

## 9. Changelog, body, and merge

The changelog takes Mode 1's two `### Changed` bullets plus an entry for each change: a command or flag under
`### Added`, which makes the bump a minor; a fix under `### Fixed`; a forced `xdk-rs` break under
`### Breaking changes` with before and after code. Then Mode 1's steps 6 and 7, with Reviews naming the round in step
8, and `references/release.md`.
