# Mode 2: a refresh that needs code

Code was needed for six kinds of drift: an added operation in a family `xr` has; a new request field on an endpoint a
shortcut sends; a response field X stopped sending; an enum value or input pattern a shortcut checks; a security list
change on a shortcut's endpoint; and a description that `xr` help repeats or that changes what a user would do. Mode 2
runs Mode 1's steps 1 to 3, then the steps below in place of Mode 1's steps 4 to 8. Stop before building whenever
`references/stops.md` names the case.

## 1. Map every change

With Mode 1's classification checks, list each change in the drift detail as "builds", "fixes", "documents", or "no
change needed", with what reads it. Settle the map before writing code: decide every drift item by §§ 2 to 6 and
`references/stops.md`, then write the decision record (`references/run-start.md` § The decision record). A drift item
that describes only a parameter or schema that operations this refresh adds reference, and no existing operation, is
`no-change` in the record: the operation's own row carries its outcome.

## 2. Endpoints

Decide each added operation by the first of these steps that applies:

1. **A decision covers it.** The body's "Endpoint decisions" list names it. A `raw-only` or `not-supported` one gets no
   command while it holds (`decision`). A `planned` one names the family to build it in: build it with the rest of the
   refresh (`command`), unless a stop in step 3 holds for it.
2. **A precedent decides it.** It matches an existing entry by § 3's rule: write the entry.
3. **A stop holds.** Check these before any build:
   - it starts a broadcast or a call, which is going live even when its endpoint reads as creating a resource
     (scheduling one for later is admin), acts inside a live broadcast or call, or changes who is on air, such as
     inviting or removing a co-host or putting a speaker on air, even when it reads as roster admin: stop
     (`live-session`). A host's standing chat settings, such as a mute or moderator list that applies to all of its
     broadcasts, are a resource the host administers, not an act inside a session, and reading them is a read;
   - it needs a scope, credential, or client flow `xr` lacks: stop (`missing-credential`);
   - it would stay in the library as a shortcut with no command, an outcome only Brett chooses: stop
     (`decision-needed`);
   - it needs a new command family: stop (`new-family`).
4. **It fits `xr`.** It belongs to a family `xr` has, uses a credential `xr` holds, and is a read or an admin action
   (adding, updating, removing, or cancelling a resource) a user or agent would run from a CLI: build it in that family
   through every surface in `AGENTS.md` § "Adding a command family".
5. **Otherwise** stop (`decision-needed`).

A library shortcut with no command is a settled outcome. Add no command for an operation whose shortcut in
`crates/xdk/src/api/shortcuts.rs` no command sends, whatever the drift says about it; reconcile the shortcut itself by
§ 4.

A change to an operation or schema that a standing `raw-only` or `not-supported` entry already covers, such as a new
request field or a changed constraint, is `no-change` while the entry's trigger has not fired, even when the change
weakens the reason the entry gives. Name that change in the PR body's Summary for Brett, and do not stop on it. An
operation the refresh adds is decided by step 1, even when an entry covers it.

### Where precedents come from

This skill names no endpoint's outcome. Read the precedents from the checkout:

- `endpoint-decisions.json`, whole: each entry's operations, status, reason, and `revisit_when`;
- `AGENTS.md` § "Command grammar: flags vs subcommands" and § "Spec-refresh PRs";
- the squash messages of earlier refreshes, which name each command a refresh added and why:
  `git log --grep='refresh vendored X API spec' origin/dev`;
- the decision guide under `docs/research/`, when the checkout holds one.

The deciding factors they follow. A factor here decides an agent-written entry only through an entry in the checkout
whose own reason states it (§ 3).

- A read or admin action in a family `xr` has, under a credential it holds, is a command.
- A new request field on an endpoint a command sends is a flag on that command when a user or agent would set it from a
  CLI to change what the request does. A field a client sets for transport, such as a key for retry deduplication, is
  `no-change`. A flag never selects an endpoint, so a variant of an endpoint that a flag would have to select stays raw.
- A change to the security list of a shortcut's endpoint moves its accepted-auth row.
- A second path to what a command already reads, a batch of one where a batch command takes many ids, and a stream that
  `xr -s <path>` already reaches stay raw.
- An operation whose answer a command would print as a minted secret, such as a bearer token, stays raw.
- An operation that needs a scope X refuses `xr`'s app, keys `xr` does not hold, or a socket `xr` does not drive gets
  no command.
- Going live, which includes starting a broadcast or a call, ending a session, acting in its chat while it runs, and
  changing who is on air belong to the app that drives the session: no command, and any library shortcut stays. A host's
  standing chat settings, such as a mute or moderator list that applies to all of its broadcasts, are admin.
- A list that only feeds an operation `xr` leaves out stays raw.

## 3. Agent-written decisions

Write an `endpoint-decisions.json` entry only when all of these hold; otherwise stop with `decision-needed`:

1. The operation matches the deciding factor an existing entry's own `reason` states, or falls in that entry's own
   scope: a path under its glob, or an operation in a domain the entry rules out as a whole. A reason of the same kind
   is no match: a second path, a batch of one, a stream, or a list that feeds an operation `xr` leaves out is a
   precedent only through an entry whose reason states that factor, and that entry is the one cited.
2. The status and `revisit_when` are copied from that entry.
3. The operation does not fit a command by § 2: a plain read or admin action that passes § 2's stops is built, not
   decided.
4. When the precedent's reason already covers the path, add the operation to that entry's `operations` rather than
   writing a new entry.

Write `"by": "agent, on #<N>, per <precedent-id>"`, `decided` as the merge date, and a `reason` in the file's
present-tense style that names the precedent's factor. List every agent-written entry under an `### Agent decisions`
heading inside the PR body's Summary.

Never write an entry for an operation that needs a scope, credential, or sign-in flow `xr` lacks; for one that starts a
broadcast or a call, acts inside a live one, or changes who is on air, even when an entry's reason names going live; for
a new command family; for a `not-supported` entry with an external trigger; for a change to an existing entry or a fired
trigger; or for an operation in a domain with no entry and no command. Each is a stop.

## 4. Reconcile X's changes to existing surfaces

In this order:

- **A rename or removal of what a shortcut sends** (an enum value, a parameter, a pattern): change the request so the
  call X now accepts goes out, filed under `### Fixed` in each crate whose behavior changed.
- **A response field X stopped sending:** remove it from the typed response. That is an `xdk-rs` `### Breaking changes`
  bullet with before and after code, and the `xr` output change is `### Fixed`. It ships as a minor of `xdk-rs` when a
  replacement API exists, such as the field's new name or a new operation that returns it; with none, stop
  (`break-without-replacement`). When another command reads the same type and its answer still carries the field, that
  command takes a type of its own that keeps it, and the drift item on its answer's schema, such as a change to the
  schema's `required` list, is a `fix` to that command.
- **A rename X makes while the old field still arrives:** stop (`rename-old-still-arrives`). `RELEASES.md` § "X API
  changes" reads both spellings in that case.
- **An added response field:** leave it out unless a command shows it; it lands in the type's unknown-field capture.
  Adding a field to a public struct breaks `xdk-rs`.
- **A bound X raised or lowered:** move the constant and let `spec_bounds` hold it, filed as `### Fixed`.
- **A security list change on a shortcut's endpoint:** change the row in
  `crates/xurl-cli/src/cli/accepted_auth.rs` and the `--auth` help, filed as `### Added`.
- **An operation X re-publishes away before merge:** remove the code built for it.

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
