# xurl-rs

[![Crates.io](https://img.shields.io/crates/v/xurl-rs.svg)](https://crates.io/crates/xurl-rs)
[![CI](https://github.com/brettdavies/xurl-rs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/brettdavies/xurl-rs/actions/workflows/ci.yml)
[![agent-native](https://anc.dev/badge/xr.svg)](https://anc.dev/score/xr)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT_OR_Apache--2.0-blue.svg)](#license)

A fast, ergonomic CLI for the X (Twitter) API. OAuth1, OAuth2 PKCE, Bearer auth. Media upload. Streaming. Webhooks.
Agent-native.

Rust port of [xurl](https://github.com/xdevplatform/xurl): faster, type-safe, with shell completions and
machine-readable output. An independent project, not affiliated with, endorsed by, or maintained by X.

## Install

Every method installs the same binary, named `xr`. Verify with `xr --version`.

### Homebrew

```bash
brew tap brettdavies/tap
brew install xurl-rs
```

The formula links `xurl-rs` as an alias, so the formula name runs too. The documentation and the shell completions use
`xr`. It installs the pre-built archive this repository's release publishes for your platform, checked against the
checksum the formula pins, so nothing is compiled. The tap pins a checksum only after it has verified the archive
against the release's build-provenance attestation;
[Verifying an archive](https://github.com/brettdavies/homebrew-tap#verifying-an-archive) in the tap's README has the
command that repeats the check.

### Pre-built Binary

Download from [GitHub Releases](https://github.com/brettdavies/xurl-rs/releases) for Linux, macOS, and Windows.

Each archive carries a build-provenance attestation and an attested SBOM, signed by the release workflow. To check that
an archive you downloaded was built by it, from this repository:

```bash
gh attestation verify xurl-rs-x86_64-unknown-linux-gnu.tar.gz --repo brettdavies/xurl-rs \
  --signer-workflow brettdavies/.github/.github/workflows/rust-release.yml
```

Releases up to 4.2.1 carry no attestation; compare those against the release's `sha256sum.txt`.

### Cargo

```bash
cargo install --locked xurl-rs
```

`--locked` builds with the dependency versions the release was tested against. Without it, cargo resolves the newest
compatible versions at install time, and with cc 1.6.0 that breaks the aws-lc-sys build whenever `CFLAGS` carries an
optimization flag such as `-O2` ([aws/aws-lc-rs#1252](https://github.com/aws/aws-lc-rs/issues/1252)).

### From Source

```bash
git clone https://github.com/brettdavies/xurl-rs
cd xurl-rs
cargo build --release
# Binary at ./target/release/xr
```

## Before you start

`xr` calls the X API v2 with an app of your own. The repository README walks through creating it under
[Before you start: an X app](https://github.com/brettdavies/xurl-rs#before-you-start-an-x-app); the OAuth2 redirect URI
to register is `http://localhost:8080/callback`, which is where `xr auth oauth2` listens. The X API is pay-per-use:
every request draws credits at the rates on X's [pricing page](https://docs.x.com/x-api/getting-started/pricing). `xr`
is free; the calls it makes are not.

## Quick Start

```bash
# Set up OAuth2 (browser-based, 30 seconds). The secret is piped from a vault, so it never reaches argv.
op read 'op://<vault>/<item>/client_secret' | xr auth apps add myapp --client-id YOUR_ID --client-secret-file -
xr auth oauth2

# Post
xr post "Hello from xurl-rs!"

# Read
xr read 1585341984679469056

# Search
xr search "rust programming" -n 20

# Check your profile
xr whoami
```

## Commands

Most shortcut commands honor `-u USERNAME` to bypass the `/2/users/me` lookup. When set, the user-ID resolver hits
`/2/users/by/username/<u>` instead, which is useful when `/me` is temporarily failing on X. Example: `xr like POST_ID -u
alice`.

### Posting

```bash
xr post "Hello world!"                        # Post
xr post "With media" --media-id 12345          # Post with media
xr post "Worth watching" --clip 1585341984679469056 --clip-start 30 --clip-end 60 # Post a clip of another post's video
xr reply 1585341984679469056 "Nice!"           # Reply
xr reply https://x.com/elonmusk/status/1585341984679469056 "Nice!" # Reply by URL
xr quote 1585341984679469056 "My take"         # Quote
xr delete 1585341984679469056                  # Delete
```

### Post Drafts

```bash
xr drafts list -n 10                           # Your drafts, newest first
xr drafts add "Launch day photos" --media-id 1850000000000000020 --reply-to 1585341984679469056
xr drafts remove 1850000000000000011           # Delete (asks first; --force skips)
```

`add` saves a draft to your account without publishing it. X keeps a draft's text, media, and the post it replies to,
and `--reply-to` takes a post id or URL. `list` prints each draft with its id, which `remove` takes. A draft that lists
`unsupported_content` holds more than the listing shows, so leave it alone unless its owner asks. `remove` deletes the
whole draft, any part `list` does not show included, and it cannot be restored; X answers `deleted: true` for an id that
is not one of your drafts. `add` refuses an empty text, so a draft of media alone, the users tagged in the media, and the
AI and paid-partnership disclosures a draft also keeps are set through raw mode.

If X answers these commands as an API that does not route the drafts endpoints, they say X does not serve post drafts
yet; see [Post Drafts Are Not Served](#post-drafts-are-not-served).

### Reading

```bash
xr read 1585341984679469056                    # Read a post
xr thread 1346889436626259968                  # The conversation a post belongs to, as a reply tree
xr posts 20 1585341984679469056                # Up to 100 posts in one request
xr search "golang" -n 20                       # Search (10-100 results)
xr search-users "rust lang"                    # Find accounts by keyword
xr search-counts rustlang --granularity day    # Matching posts per day
xr analytics 20 --start 2026-10-01T00:00:00Z --end 2026-10-02T00:00:00Z  # Impressions and engagement for your post
xr likers 1585341984679469056                  # Who liked a post
xr reposters 1585341984679469056               # Who reposted a post
xr quotes 1585341984679469056                  # Posts that quote a post
xr whoami                                      # Your profile
xr whoami --cached                             # Your id, username, and name from the store; no request
xr user @elonmusk                              # Look up user
xr users @XDevelopers @jack                    # Up to 100 accounts, by handle or by id
xr user-posts @XDevelopers                     # A user's posts, newest first
xr timeline                                    # Home timeline
xr mentions                                    # Your mentions
```

`xr thread` takes a post id or URL and reads that post, the conversation's first post when it is a reply, and recent
search for the replies, 100 to a page and newest first. Recent search reaches back 7 days. `--max-pages` sets how many
pages it reads (1 to 25, default 5), `--authors` adds each author's id, username, and name, `--cursor` starts from the
page an earlier run named, and `--dry-run` quotes what it could cost.

Text output is an indented tree, one post to a line, with `>` on the post you gave. A structured format prints the
document `xr schema thread --full` describes: `data` holds the tree with each post's `depth`, `orphans` the replies
whose parent X did not return, and `meta` whether the read is complete and where to continue. Without `--full`,
`xr schema thread` describes one post of `data`.

### Lists

```bash
xr lists list                                      # Lists you own
xr lists followed                                  # Lists you follow
xr lists memberships                               # Lists you are on
xr lists list --of @XDevelopers                    # Lists another account owns (also followed, memberships)
xr lists pinned                                    # Lists you pinned
xr lists get 1146654567674912769                   # One list, by id
xr lists posts 1146654567674912769                 # Posts from a list's members
xr lists followers 1146654567674912769             # Who follows a list
xr lists members list 1146654567674912769          # The accounts on a list
xr lists members add 1146654567674912769 @jack     # Add an account
xr lists members remove 1146654567674912769 @jack  # Take one off
xr lists add Rustaceans --private                  # Create a private list
xr lists update 1146654567674912769 --public       # Change name, description, privacy
xr lists remove 1146654567674912769                # Delete (asks first; --force skips)
xr lists follow 1146654567674912769                # Follow; unfollow undoes it
xr lists pin 1146654567674912769                   # Pin; unpin undoes it
```

### Communities

```bash
xr communities search rust                     # Communities about a topic
xr communities get 1146654567674912769         # One community, by id
```

### News

```bash
xr news search "open source" --max-age-hours 24  # Stories from the last day
xr news get 1850000000000000000                # One story, with the posts it clusters
```

### Spaces

```bash
xr spaces search rust --state live             # Live Spaces about a topic
xr spaces get 1DXxyRYNejbKM 1YpKkgVgQwvGj      # Up to 100 Spaces, by id, in one request
xr spaces by-creator @XDevelopers @jack        # The Spaces up to 100 accounts created
xr spaces posts 1DXxyRYNejbKM                  # The posts shared in a Space
```

`xr spaces by-creator` takes handles and numeric ids in any mix: it resolves every handle in one lookup before it asks
for the Spaces, and passes ids through as they are. A Space id is 1 to 24 letters or digits; anything else is refused
with `invalid-space-id` before any request.

### Filtered stream rules

```bash
xr stream rules list                                          # The rules on the filtered stream
xr stream rules add "from:XDevelopers has:media" --tag devs   # Add a rule with a tag
xr stream rules add "from:XDevelopers" --validate-only        # Have X check a rule, saving nothing
xr stream rules remove 1585341984679469056                    # Remove rules by id (asks first; --force skips)
xr stream rules count                                         # Your app's rules against X's caps
```

The rules endpoints take the app's bearer token only, so a user login alone is refused with `auth-method-mismatch`.
`--validate-only` sends the change with X's `dry_run`: X checks it and saves nothing, and the request is a real one.
`--dry-run` sends nothing at all, so `--dry-run --validate-only` sends nothing either. A removal X only checks asks for
no confirmation.

### Articles

```bash
xr articles draft --title "Why Rust" --body-file why-rust.md  # Save a draft
cat why-rust.md | xr articles draft --title "Why Rust" --body-file -
xr articles publish 1850000000000000003        # Publish (asks first; --force skips)
```

The body is plain text: a blank line ends a paragraph, and a line that starts with `#`, `##`, or `###` and a space is a
header (X articles have two header levels, so `###` reads as `##`), `-` a list item, `1.` a numbered item, and `>` a
quote. `xr` turns it into the blocks X's Articles API takes. `--cover <MEDIA_ID>` puts an image uploaded with
`xr media upload` above the article.

### Community Notes

```bash
xr notes eligible --test                       # Posts you could write a note on
xr notes evaluate 1585341984679469056 --text "From 2019: https://example.com"
xr notes write 1585341984679469056 --text "From 2019: https://example.com" --classification not_misleading --test
xr notes written --test                        # The notes you wrote
xr notes quota                                 # Your writing limit and what is left of it
xr notes remove 1850000000000000002            # Delete (asks first; --force skips)
```

These run on X's AI Note Writer API, which takes an app X has admitted to the program; when X refuses the app, the error
names the enrollment step. `evaluate` scores a draft without writing it. `quota` shows how many notes you may write
in 24 hours and how many are left. `--test` writes and lists in test mode, where a
note is not publicly visible. A note's text carries a source URL, and `write` refuses one without before sending.

### Trends

```bash
xr trends place 1 -n 10                        # Top ten trends worldwide (WOEID 1)
xr trends personal                             # The trends X picks for you
xr trends locations                            # Every place that has trends, with its WOEID
```

A place is named by its Yahoo Where On Earth ID: 1 is worldwide, 23424977 the United States, 44418 London. `xr trends
locations` lists every place X reports trends for. Like `xr trends place`, it takes an OAuth2 login or an app-only
bearer token.

### Engagement

```bash
xr like 1585341984679469056                    # Like
xr unlike 1585341984679469056                  # Unlike
xr hide 1585341984679469056                    # Hide a reply to your post
xr unhide 1585341984679469056                  # Show a hidden reply again
xr repost 1585341984679469056                  # Repost
xr unrepost 1585341984679469056                # Undo repost
xr bookmark 1585341984679469056                # Bookmark
xr unbookmark 1585341984679469056              # Remove bookmark
xr bookmarks                                   # List bookmarks
xr bookmark-folders list                       # Your bookmark folders
xr bookmark-folders posts 1146654567674912769  # Posts in a folder, by ID
xr bookmark-folders add "Reading list"         # Create a folder
xr likes                                       # List likes
```

A folder lists its posts by ID alone; `xr posts` turns up to 100 of them into posts in one request, as in
`xr bookmark-folders posts <id> --output json | jaq -r '.data[]?.id' | xargs xr posts`. X's API creates folders and
lists them, and has no endpoint that moves a bookmark into a folder or deletes one, so those stay in the X app.

### Social Graph

```bash
xr follow @user                                # Follow
xr unfollow @user                              # Unfollow
xr following                                   # Who you follow
xr followers                                   # Your followers
xr mute @user                                  # Mute
xr unmute @user                                # Unmute
xr muted                                       # Users you have muted
xr block @user                                 # Block
xr unblock @user                               # Unblock
xr blocked                                     # Users you have blocked
```

Every command that names one account, here and in the sections below, takes a handle (`@jack` or `jack`) or a numeric
user ID. An argument made only of digits is read as an ID and sent as it is, so an all-digit handle takes its `@`
(`xr follow @1234`). A handle is looked up in one request before the command's own.

### Direct Messages

```bash
xr dm @user "Hey!"                             # Send DM
xr dms                                         # List DMs
xr conversations start @a @b --text "Hi"       # Start a group with two people
xr conversations send 1580705921830768643 Hi   # Send into a conversation, by id
xr conversations history 1580705921830768643   # A conversation's messages
xr conversations with @alice                   # Your messages with one person
xr dm-events get 1580705921830768647           # One message, by event id
xr dm-events remove 1580705921830768647        # Delete one (asks first; --force skips)
xr dm-block @spammer                           # Stop someone messaging you
xr dm-unblock @spammer                         # Let them again
```

### Usage and Validation

```bash
xr usage                                       # Post-cap usage for the project
xr usage credits                               # Credits-based usage
xr validate --schema post < post.json          # Validate JSON against a response schema
xr examples                                    # Curated invocation examples
```

### Schema Discovery

```bash
xr schema post                                 # post's data, every reference resolved in place
xr schema webhooks subscriptions count         # a command's schema, named by the words you run it with
xr schema post --path public_metrics           # one node of data, through arrays and nullable values
xr schema post --full                          # the complete schema, as committed under schema/responses/
xr schema --common                             # the wrapper every typed command shares: includes, meta, errors
xr schema --list                               # All commands and response types
xr schema --list --output json                 # one record per command: command, type, file
xr schema --all                                # every command's default view in one JSON document
xr schema --envelope                           # the output envelope every command prints
```

By default `xr schema <command>` prints the schema of the command's `data` with every `$ref` resolved, labelled with
`command`, `data_cardinality` (`object`, or `array` when the body describes one element of a list), `data_type`,
`common_schema` (`xr schema --common`) when the command answers with the API wrapper, and `data_nullable` when `data`
may be null. A `--path` segment that names no property is refused with `invalid-args`, `path`, `known_properties`, and a
`fix-input` step whose `template` ends in `<property>`.

`xr schema` names a command by the same words `xr` and `xr help` take. A word that names no command is refused the way
`xr help` refuses it (`unknown-command`). A hyphen-joined name from before, such as `webhooks-subscriptions-count`, and
a bare `envelope`, are refused with `invalid-args` and a `fix-input` step that carries the invocation that works.

Generate typed clients from schema output:

```bash
# TypeScript
xr schema post --full | bunx json-schema-to-typescript > types.ts

# Python
xr schema post --full | uvx --from datamodel-code-generator datamodel-codegen --output models.py
```

### Raw API Access

```bash
xr /2/users/me                                 # GET request
xr -X POST /2/tweets -d '{"text":"Hello!"}'    # POST with JSON body
xr --auth oauth1 /2/users/me                   # Explicit auth type
xr -s /2/tweets/search/stream                  # Streaming
```

These flags (`-X`, `-H`, `-d`, `--auth`, `-u`, `-t`, `-s`, `-F`) belong to a raw request. Given before a command word,
one is refused at exit 2 with reason `invalid-args`, because the command reads only its own copy and would otherwise
run without it: `xr -u work whoami` names `xr whoami -u work` as its step, and a flag the command does not take names
the command's help.

### Media Upload

```bash
xr media upload video.mp4                      # Upload media; waits up to 60 s for a video to process
xr media upload video.mp4 --wait=300           # Wait up to five minutes
xr media upload video.mp4 --wait=false         # Return after FINALIZE
xr media status 1234567890                     # Check status
xr media get 3_1146654567674912769             # Uploads by media key, up to 100
xr media analytics 7_1146654567674912770 --start 2026-10-01T00:00:00Z --end 2026-10-02T00:00:00Z
xr media status 1234567890 --wait=120          # Wait on processing, up to two minutes
xr media alt-text 1234567890 "A dog asleep"    # Set alt text on an upload
xr media upload captions.srt --media-type text/srt --category subtitles
xr media subtitles add 1234567890 1234567891 --language en --name English
xr media subtitles remove 1234567890 --language en
```

`--wait` takes its value after `=`: bare or `true` waits up to 60 seconds, a number that many seconds, and `false` or `0`
not at all. `media status` does not wait unless asked. `media upload` waits by default, for a video and for any other
upload X reports as still processing when it is finalized, such as an animated GIF; an upload X reports as ready
returns at once. A wait ends when X reports the job finished or failed, or when the status carries no processing
information, as an image's does.

An upload that succeeds answers one JSON document on stdout: FINALIZE's response, with `data.processing_info` holding
the final state when the upload waited for one. One that fails leaves stdout empty, in every format. Anything that ends
the wait after the upload finished, a job X failed or a status read that failed among them, names the media in the
envelope's `media_id` and in `message`. A status read that failed for a 5xx, a 408, or a network error carries
`resume-wait` as its step, the same `xr media status <id> --wait=<secs>` for as long as the wait that failed, so the
file is not sent again. A 429 on that read carries `wait-and-retry`: when X named the reset, the same command under
`--wait-on-rate-limit`, which waits out the time left before it reads, and when X named none, the command as a
`template`, to run once the window passes. A 401 carries `fix-input` with it as a `template`, to run once the credential
works, and so does an answer from the token endpoint that a refresh during the wait meets and that carries no OAuth
error code, other than a 404, a 408, a 429, or a 5xx, to run once `TOKEN_URL` and the proxy are fixed. Every one of
these steps repeats the `--app`, `--auth`, and `-u` the command ran under, and with `-H` it is a `template` that hides
each header's value.

A wait that reaches its deadline exits 1 with reason `processing-timeout`. The upload itself is intact, and X keeps a
media id for 24 hours, so the envelope carries the id and the command that resumes the wait for twice as long:

```json
{
  "status": "error",
  "reason": "processing-timeout",
  "exit_code": 1,
  "message": "media 1234567890 was still processing when the 60-second wait ended",
  "media_id": "1234567890",
  "next_step": {
    "action": "resume-wait",
    "command": "xr media status 1234567890 --wait=120"
  }
}
```

### Broadcasts

```bash
xr broadcasts list                                 # Your broadcasts
xr broadcasts get 1YqKDqWqdPLGV                    # One broadcast, by id
xr broadcasts update 1YqKDqWqdPLGV --title "Second take" --chat-option 3
xr broadcasts remove 1YqKDqWqdPLGV                 # Delete a broadcast and its replay (asks first)
xr broadcasts scheduled list                       # Your scheduled broadcasts
xr broadcasts scheduled add --source 9012345678901234567 --start 2026-11-02T16:00:00Z
xr broadcasts scheduled update 1850000000000000001 --start 2026-11-02T17:00:00Z --end 2026-11-02T18:00:00Z
xr broadcasts scheduled cancel 1850000000000000001 # Cancel (asks first)
xr broadcasts chat history 1YqKDqWqdPLGV           # A broadcast's chat
xr broadcasts cohosts list 1YqKDqWqdPLGV           # Who co-hosts a broadcast, and who is on air
xr broadcasts moderators list                      # Who moderates your broadcast chats
xr broadcasts moderators add @helper               # Add a chat moderator
xr broadcasts mutes list                           # Who is muted in every chat of your broadcasts
xr broadcasts mutes add @troll --until 2026-11-02T17:00:00Z
xr broadcasts mutes remove @troll                  # Unmute
xr broadcasts mutes add @troll --host @jack        # As a moderator, in jack's chats
xr broadcasts sources list                         # Your RTMP and RTMPS ingest points
xr broadcasts sources region                       # The ingest region to pass to add --region
xr broadcasts sources add "Studio A" --region us-east-1
xr broadcasts sources get 9012345678901234567      # Whether the source is receiving video
xr broadcasts sources stream-key 9012345678901234567  # Its stream key, a credential
xr broadcasts sources update 9012345678901234567 --name "Studio B"
xr broadcasts sources remove 9012345678901234567   # Delete; asks first (--force skips)
```

A scheduled broadcast takes its video from a stream source, so `add` names one with `--source`; its times are RFC 3339,
and `xr` sends them as the milliseconds since the Unix epoch X takes. X takes both times on every `update`, and takes the
broadcast live at its start time.

`xr broadcasts mutes add` mutes someone in every chat of your broadcasts, until `--until` or for good. A moderator adds
`--broadcast`, naming a live (`RUNNING`) broadcast, or `--host`, naming the host by `@handle` or id whether or not they
are live, to mute or unmute someone in every chat of that host. The two cannot be combined.

A stream source is a persistent ingest point: point an encoder at its `rtmps_url` (or `rtmp_url`) with its `stream_key`,
then poll `get` until `is_stream_active` is true. `add` answers the stream key and
`xr broadcasts sources stream-key <SOURCE_ID>` reads it again; `list`, `get`, and `update` carry none. Whoever holds the
stream key can stream to the source; keep it out of logs you share, and pipe `--output json` through
`jaq -r .data.stream_key` to hand it to a program without printing it. `--region` takes an ingest region, and
`xr broadcasts sources add --help` lists them; `xr broadcasts sources region` names the one nearest the X server that
answers. The API lists the regions in prose, so `xr` passes the value through rather than refusing one it does not know.

`xr broadcasts update` changes a broadcast's title or its chat option, and sends only the flags you give. A chat option
is 0 to 6: 0 default, 1 chat off, 2 everyone, 3 verified accounts, 4 accounts you follow, 5 your subscribers, 6 accounts
followed by an account you follow. X takes the change before a broadcast starts, while it is live, and after it ends, and
refuses it for a broadcast that was deleted or moderated.

`xr broadcasts remove` deletes a scheduled or ended broadcast with its replay, and X refuses a running one. It asks
first, and `--force` skips the prompt.

`xr` manages broadcasts and reads them, and takes no part in one that is live: ending a broadcast, inviting, removing,
or putting a co-host on or off air, and sending, removing, or muting in its chat belong to the app that drives it. Raw
mode reaches those endpoints.

### Calls

```bash
xr calls scheduled list                            # Calls on your calendar in the next 24 hours
xr calls scheduled list --start 2026-11-02T00:00:00Z --end 2026-11-09T00:00:00Z
xr calls scheduled get 1849302018273645            # One call, with its invitees and their answers
xr calls scheduled add --start 2026-11-02T16:00:00Z --title Standup --duration 15 --invite 2244994945
xr calls scheduled update 1849302018273645 --start 2026-11-02T17:00:00Z
xr calls scheduled cancel 1849302018273645         # Cancel; asks first (--force skips)
xr calls scheduled rsvp 1849302018273645 accepted  # Or declined, tentative
xr calls get 8a6f1c2e                              # Who is in a call, and whether you may join
```

Times are RFC 3339 with a zone, such as `2026-11-02T16:00:00Z`, and one that is not is refused before any request.
`--invite` takes a handle or a numeric user ID and repeats for each person, at most 25 on a new call; on `update` it
replaces the whole invite list. Every handle is looked up in one request before the call is sent. Invitees get an
email about a new, changed, or cancelled call unless `--no-notify` is given. A recurring call takes `--recurrence` (an
RFC 5545 RRULE such as `FREQ=WEEKLY;BYDAY=MO`)
and `--time-zone`. To change, cancel, or answer some occurrences of it, name one with `--occurrence`, its
`occurrence_start_time` as `list` prints it, and `--scope this` or `--scope this-and-following`; with neither flag, the
request applies to every occurrence. `update` with no field to change is refused with `no-call-changes`.

The calls endpoints take a user login with the `calls.read` and `calls.write` scopes, which every `xr auth oauth2`
sign-in requests. A login made before `xr` requested them lacks them, and X refuses the request until you sign in again
with `xr auth oauth2`. A call's `id` and a scheduled call's `call_id` are also the call's join secret.

`xr calls` is a preview. X marks the Calls API as in development and not yet generally available, so its requests and
the scopes it takes may change before it is; `xr calls` follows the vendored spec. Starting, joining, and leaving a live
call (`POST /2/calls`, `/2/calls/{id}/join`, `/2/calls/{id}/leave`) have no command: joining hands out a short-lived
token for a real-time audio WebSocket that `xr` does not drive. They stay reachable in raw mode.

### Webhooks

```bash
xr webhooks list                                   # Webhooks the app has registered
xr webhooks add https://example.com/webhook        # Register a URL; X checks it first
xr webhooks validate 1146654567674912769           # Ask X to check the URL again
xr webhooks remove 1146654567674912769             # Delete; asks first (--force skips)
xr webhooks replay 1146654567674912769 --from 202601150000 --to 202601151200
xr webhooks subscriptions add 1146654567674912769  # Deliver your account's activity there
xr webhooks subscriptions list 1146654567674912769 # Whose activity it receives
xr webhooks stream-links add 1146654567674912769   # Deliver your filtered stream there
xr webhooks listen --port 8080                     # Receive: answer X's check, print events
xr webhooks listen --forward http://127.0.0.1:3000/events --checkpoint listen.json
xr webhooks listen -- ./handle-event               # Run a program per event, body on stdin
xr webhooks replay 1146654567674912769 --from-checkpoint listen.json
```

A webhook is a public URL X delivers events to, in place of a poll or an open stream. Before X is involved, prove the
wiring: once `listen` is up it hands out a signed sample delivery. Under `--output json` the first line carries
`test_command`, a `curl` invocation quoted for a POSIX shell, and `test_request`, the same request as method, URL,
headers, and body for a caller with no POSIX shell; in text the `curl` invocation goes to stderr. The sample is signed
with the app's own secret, so it passes `listen`'s check and anything you forward to, and its body carries
`"xr_test_event": true`: ignore events that carry it. Run the command against the public URL too, once it is exposed.

Three things have to be in place, in this order:

1. **A receiver X can reach.** `xr webhooks listen` binds `127.0.0.1:8080`, answers X's Challenge-Response Check on
   `/webhook`, and prints each event as one JSON line on stdout. X delivers only to a public HTTPS URL with no port, so
   expose that local address through a tunnel or reverse proxy of your own, such as `cloudflared`, the `ngrok` CLI, or
   Tailscale Funnel. `xr` opens no tunnel. A port another process holds answers with reason `address-in-use` and the
   same invocation on `--port 0`.
2. **The URL registered.** `xr webhooks add <URL>` registers it and prints the webhook's id. X sends its check to the
   URL before it answers, so the listener has to be up and exposed first. A URL that is not HTTPS, that names a port, or
   that carries a username or password is refused before any request.
3. **Something subscribed to it.** `xr webhooks subscriptions add <WEBHOOK_ID>` subscribes the signed-in account's
   activity. `xr webhooks stream-links add <WEBHOOK_ID>` delivers the posts your filtered-stream rules match.

X bills each event it delivers; its pricing page lists the rate per event type.

`listen` prints only what it has verified. X signs its check and every event with the app's OAuth2 client secret, or
with the OAuth1 consumer secret for an app that has no client secret. `listen` uses the client secret when the app has
one, and `--secret oauth1` names the consumer secret instead. An event whose signature is wrong or missing is answered
401 and not printed; `--allow-unsigned` also prints a POST that carries no signature, for a local test with `curl`. It
runs until interrupted, or exits 0 once `--max-events <N>` events have printed, and under `--output json` its first line
is `{"status":"listening","url":...}`.

#### Forward events to your app

`--forward <URL>` POSTs each verified event to an `http` or `https` URL of yours, and everything after `--` is a program
`listen` runs once per event. Give either or both: each target receives every event, in the order X delivered them, and
X's answer does not wait for a forward. A target that falls far behind fills its queue of 256 events, and from then on
X's deliveries wait for room rather than being dropped.

- **The URL** receives the event's body exactly as X sent it, with X's `Content-Type` and signature header, so it can
  verify the event with the app's secret the way `listen` does. Each `-H 'Name: Value'` is added, except that `Host`,
  `Content-Length`, and `Idempotency-Key` are `listen`'s own and a `-H` naming one is refused. A 2xx from that URL
  delivers. No redirect is followed, so a 3xx is a failed forward: name the final URL. A URL that carries a username or
  password is refused; pass the credential with `-H 'Authorization: ...'`. A malformed `-H` is refused by its position
  before anything binds, and no header value is ever printed.
- **The program** gets the body on stdin and runs with no shell, so an event cannot become a command. Its stdout and
  stderr go to `listen`'s stderr a whole line at a time, with a newline added to output it leaves unfinished, so a
  record never shares a line with them and stdout keeps one line per event. Exit 0 delivers.
- **Repeats share a key.** The URL gets `Idempotency-Key`, the SHA-256 of the event's bytes as quoted lowercase hex, and
  the program gets the same hex in `XR_EVENT_SHA256`. A retry and a replay of the same event carry the same key, so a
  target can drop what it has seen.
- **Retries.** A failed forward is tried four times in all, 1, 2, then 4 seconds apart, each attempt cut off at
  `--forward-timeout` (30 seconds unless set). A connection failure, a timeout, 408, 429, and 5xx are retried; another
  status is final. A program is retried on a non-zero exit or a timeout, and a run past the timeout is stopped with
  every process it started.
- **Records on stderr.** Each delivery writes one record, never on stdout and never changing `listen`'s exit status:

  ```json
  {"status":"forwarded","target":"url","attempts":1,"http_status":200,"elapsed_ms":4,"received_at":"2026-10-22T15:04:10Z","event_sha256":"3f9a…"}
  {"status":"forward-failed","target":"program","attempts":4,"cause":"the program exited with 3","received_at":"2026-10-22T15:04:10Z","event_sha256":"3f9a…","side_effects":"printed, not delivered","next_step":{"action":"run-command","template":"xr --output json webhooks replay <WEBHOOK_ID> --from 202610221504 --to 202610221505"}}
  ```

  A program's record carries `exit_status` where a URL's carries `http_status`. A failed record's step is the replay of
  the event's minute and the next, with the webhook's id to fill in. Text output prints the same as prose.
- **Shutdown.** On Ctrl+C, SIGTERM, or `--max-events`, `listen` stops taking events, releases the port, and gives the
  targets one attempt timeout plus 7 seconds to deliver what is queued. A second Ctrl+C ends that at once. Whatever is
  left is counted in a `{"status":"forward-incomplete","target":...,"undelivered":N}` record.

#### Recover what a restart missed

X documents no redelivery: an event that arrives while `listen` is down is lost unless you ask X to replay it. Start
`listen` with `--checkpoint <FILE>`, and it records, at most once a minute, when the oldest event not yet delivered to
every target arrived, or the newest event when nothing is waiting. After a restart, look at the window first, then
request it:

```bash
xr --dry-run webhooks replay 1146654567674912769 --from-checkpoint listen.json   # from, to, clamped; sends nothing
xr webhooks replay 1146654567674912769 --from-checkpoint listen.json
```

The window runs from the checkpoint's minute to the current one. X replays at most the last 24 hours: an older
checkpoint is moved up to the earliest minute X can replay, and the answer says `clamped: true` with `lost_from`, the
first minute that cannot be recovered. X bills the events it delivers again, so the dry run is the place to check the
window. Replayed events reach your targets like any other, and the checkpoint covers events still queued when `listen`
stopped, so a target sees repeats; drop them by `Idempotency-Key` or `XR_EVENT_SHA256`. A checkpoint that cannot be read
is refused with reason `io`, and `--from` with `--to` names a window by hand. A checkpoint `listen` cannot write is
reported on stderr as `checkpoint-failed`, and `listen` goes on.

`list`, `add`, `validate`, and `remove` take any stored credential. `replay`, `stream-links`, and `subscriptions count`,
`list`, and `remove` take a bearer token. `subscriptions add` and `check` act for the signed-in account and take a user
login. Each `remove` asks before it deletes, and `replay` takes its window as twelve digits, `yyyymmddhhmm` in UTC.

The X Activity API (`/2/activity/...`) has no command; raw mode reaches it.

## Authentication

Every secret flag (`--client-secret`, `--consumer-secret`, `--access-token`, `--token-secret`, `--bearer-token`) has a
`--<name>-file` twin that reads the value from a file, or from stdin when the path is `-`. A secret passed that way
never appears in the process's arguments or in shell history, and its one trailing line ending is dropped. Stdin carries
one value, so a command that takes several secrets reads at most one from `-` and the rest from files. `-` is refused
when stdin is a terminal: pipe the secret in, or pass a path. A file or a pipe that holds nothing is refused too, at
exit 2: that is what a vault command prints when it fails, and nothing is stored.

### OAuth2 (Recommended)

```bash
op read 'op://<vault>/<item>/client_secret' | xr auth apps add myapp --client-id ID --client-secret-file -
xr auth oauth2                                 # Opens browser
xr auth oauth2 alice                           # Skip /2/users/me; save under "alice"
xr auth oauth2 --app myapp alice               # Same, against a specific app
xr auth oauth2 --scopes tweet.read,users.read  # Request only these scopes
xr auth oauth2 --owner me                      # Record that the account owns the developer app
```

A sign-in requests every scope `xr` can use. `--scopes` narrows it to a comma-separated subset; `offline.access` is
always added, because without a refresh token the login ends within hours. A name X does not define is rejected before
any request, with the valid names listed. `media.write` is deprecated and requests `media`, which X describes as upload
and access, not upload alone. In the headless flow the flag goes on step 1, and step 2 takes the scopes step 1 saved.

`xr auth oauth2` accepts an optional `[USERNAME]` positional. If X's `/2/users/me` endpoint is unreliable, supplying the
handle explicitly skips that lookup and stores the resulting token under the known username so shortcut commands resolve
without `/me`.

### OAuth1

```bash
op read 'op://<vault>/<item>/token_secret' | xr auth oauth1 \
  --consumer-key CK \
  --consumer-secret-file consumer-secret.txt \
  --access-token-file access-token.txt \
  --token-secret-file -
```

`xr auth oauth1` and `xr auth oauth2` take `--owner ACCOUNT`, which records the account that owns the app's developer
app, so reads of that account's own data are priced at X's Owned Reads price (see
[Owned reads and the app owner](#owned-reads-and-the-app-owner)).

### Bearer Token (App-Only)

```bash
op read 'op://<vault>/<item>/bearer_token' | xr auth app --bearer-token-file -
```

### Multi-App Management

```bash
xr auth apps add prod --client-id ... --client-secret-file ...
xr auth apps add dev --client-id ... --client-secret-file ...
xr auth apps list
xr auth default prod                           # Set default
xr --app dev whoami                             # Per-request override
```

`--app` and `XURL_APP` name an app the store holds. A name it does not hold exits 77 with reason `token-store`, the name
in `value`, the apps the store holds in `held` (empty when it holds none), and the step `xr auth status`, before any
request goes out; no other app's credential and no `XURL_BEARER_TOKEN` stands in for it. When `XURL_APP` gave the name,
no `--app` overrode it, and the command was not given the name as an argument of its own, the `message` ends with
`(from XURL_APP)`. An empty name is the default app. A dry run
answers the same refusal with `would_succeed: false` and no `auth` key. A store file that could not be loaded holds no
apps to check the name against, so it is not refused there: `XURL_BEARER_TOKEN`, when set, serves the run as it does
without `--app`.

Register an app with a custom OAuth2 callback URL via `--redirect-uri`:

```bash
xr auth apps add prod \
  --client-id ID \
  --client-secret-file client-secret.txt \
  --redirect-uri http://localhost:8080/callback
```

Update credentials or the stored redirect URI on an existing app:

```bash
xr auth apps update prod --client-id NEW_ID --client-secret-file client-secret.txt
xr auth apps update prod --redirect-uri http://localhost:8080/callback
xr auth apps update prod --owner me    # who owns the developer app; "" forgets it
```

The `REDIRECT_URI` environment variable still overrides the stored app value at runtime, so `auth apps update
--redirect-uri` is best for setting your default per-app callback while env vars stay the temporary override path.

Inspect the effective redirect URI for an app (or the default app when `NAME` is omitted). The output shows the resolved
URI, its source (`env-var` | `app-config` | `built-in-default`), and the stored URI when an env var is overriding it:

```bash
xr auth apps redirect-uri get               # Default app
xr auth apps redirect-uri get prod          # Named app
```

Write the per-app stored redirect URI. The scheme must be `https`, or `http` with a host in `{localhost, 127.0.0.1,
::1}`:

```bash
xr auth apps redirect-uri set prod http://localhost:8080/callback
```

`xr auth clear` removes credentials from one app: the one `--app` or `XURL_APP` names, else the default app. `--all`
clears everything that app holds and no other app's. An app the store does not hold is refused, as is an
`--oauth2-username` the app has no login for. Its prompt, its dry run, and its `confirmation-required` refusal name the
app, and the refusal's `confirm` template carries `--app` so the rerun acts on the same one. A store that holds no app
has none to name: the `app` key is `null`.

If you run `xr auth oauth2` without `--app`, the default app has no `client_id` set, and another registered app does
have credentials, the CLI prints a warning suggesting `xr auth oauth2 --app NAME` so the token lands on the right app
instead of the credential-less default.

### Token Store Location

Credentials live in `~/.xurl/auth.yml`, the file Go `xurl` 1.3.0 and later use, so the two tools share one store. The
owner recorded for each app is kept beside it in `app-owners.yml`, which only `xr` reads and writes.

A store kept as a single file at `~/.xurl`, which is where `xr` 4.3.0 and earlier and Go `xurl` before 1.3.0 put it, is
moved into that directory by the first command that opens it. In text output the command reports the move on stderr
(`Migrated <old path> to <new path>`). The move is one-way, and `xr` 4.3.0 and earlier cannot read the directory, so
upgrade every copy of `xr` that shares the store. A `~/.xurl` that is a symbolic link to a file is used where it points.

Beside each login the store keeps the id of the X account it belongs to, with the account's username and display name
from the same answer. `xr` writes them from `/2/users/me` answered under that login: at sign-in, at the refresh of a
login that has no id, on `xr whoami`, and on the first command that needs the id. A command that acts as you (`like`,
`follow`, `timeline`, `bookmarks`, and the rest of them) then reads the id from the store, where it asked X on every
run. The account sits beside the credential it was asked with and goes when that credential is replaced, so it cannot
name another account. The username and display name of an answer are also written beside every other login the store
holds for the same account id, in any app, so a rename seen through one login shows through all of them. A login stored
without a username gets its name the same way. Someone else's handle is looked up every time, because a handle can pass
to another account.

`xr whoami --cached` answers from the stored account with no request, as `{"data": {"id", "name", "username"}, "source":
"cache"}`. When the store holds no whole account for the login yet, it asks X once, answers with `"source": "api"`, and
stores the answer. `xr whoami` without the flag always asks X, for the live profile and its counts. The stored names are
what X answered when a login for the account last asked, so a rename shows once one of them asks again, as a live `xr
whoami` does. The token is not checked either: an expired login still answers, so `--cached` is no test of a credential,
and `xr --dry-run whoami` says whether the token has expired. `xr --dry-run whoami --cached` carries `source` too,
naming the one the real run would answer from.

Set `XURL_TOKEN_STORE=<path>` to point `xr` at another file; the OAuth2 headless pending state (`<path>.pending`)
follows it. The variable applies to the binary only: a program using `xdk` passes the path to
`Auth::new_with_store_path` and builds its client with `Client::new`.

## Agent-Native Features

Built for AI agents and automation:

### Skill Bundle

```bash
xr skill install claude                        # Write the skill into a host's skills directory
xr skill update --all                          # Replace every installed copy with this xr's
```

`xr skill install <host>` writes the agent skill that `xr` carries into a host's canonical skills directory, so the
command surface, the auth paths, and the error contract are discoverable without a prompt. The skill is built into `xr`,
so neither verb needs `git` or reaches the network. Hosts: `antigravity`, `claude`, `codex`, `copilot`, `cursor`,
`droid`, `hermes`, `openclaw`, and `opencode`; any other word is refused as an unknown host. `xr skill update --all`
replaces every installed copy with the running `xr`'s, and both verbs take `--dry-run`. Run it after upgrading `xr`,
since an installed copy does not change on its own.

A host's destination follows that host's own config-directory variable when it is set (for example `CLAUDE_CONFIG_DIR`;
`xr --help` lists them all); otherwise it sits under `XURL_SKILL_HOME` when that is set, and under `~` when it is not,
where a base-directory variable the host follows (such as `XDG_CONFIG_HOME` for OpenCode, or `OPENCLAW_HOME` for
OpenClaw) relocates its part of the path. A value of one of these variables that is `~` or starts with `~/` stands for
your home directory, as a shell expands it, so a value set where no shell expands it, such as a quoted string or a
service's environment file, still lands where the host looks.

Codex's destination is `~/.agents/skills/xurl-rs`; `xr skill update codex` also removes a copy at
`~/.codex/skills/xurl-rs`, a deprecated location Codex still reads. Hermes's destination is `~/.hermes/skills/xurl-rs`
on every platform, and on native Windows, where Hermes reads `%LOCALAPPDATA%\hermes`, setting `HERMES_HOME` points `xr`
at it. The `antigravity` destination, `~/.gemini/config/skills/xurl-rs`, is read by the Antigravity App, CLI, and IDE,
and the App and the CLI load it ahead of a copy of the same name in `~/.agents/skills` (Codex's destination), so an
`antigravity` copy that outlives an update of the `codex` one is the copy they use. In the CLI, a same-named copy in
`~/.gemini/antigravity-cli/skills` or `~/.gemini/skills` wins over this one. OpenClaw, on its default state directory,
loads `~/.agents/skills` ahead of `~/.openclaw/skills`, so a Codex copy that outlives an update of the `openclaw` one is
the copy OpenClaw uses; `xr skill update --all` refreshes every copy. An earlier `xr` installed to
`~/.kiro/skills/xurl-rs`; `xr` leaves a copy there as it is, so a copy Kiro still loads stays at the version it was, and
you delete it or keep it yourself.

`install` writes into a directory that is missing or empty and refuses anything else. An installed copy holds the
skill's files and `.xr-skill.json`, the record of what `xr` wrote. `xr skill update` replaces a copy only when it is
unedited: one `xr` installed with no file changed or added since (Finder's `.DS_Store` aside), or an unedited clone of
the repository an earlier `xr` installed from. Such a clone is unedited only while its `.git/` holds no branch besides
`main`, stash, linked worktree, or hook of yours, and its `HEAD` is on `main`. It writes the new copy beside the
destination and swaps it in once it is complete, so a failed write leaves the current install as it was. Anything else,
such as an edited copy, a fork, another directory, a file, or a symlink, is refused with `refused_dir` naming it and
nothing changed, and the same goes for a copy at a legacy location: move it elsewhere and run the command again.

Under `--all`, each entry in `installations` reports one host. A failure is an error envelope at the top level as well:
its `reason`, `exit_code`, and `next_step` speak for the first host with the worst exit code, and `message` names every
host that failed.

### Response Schema Discovery

```bash
xr schema --list                               # Discover all commands + response types
xr schema post                                 # Get JSON Schema for any command's output
xr schema webhooks subscriptions count         # Same, for a command of several words
xr schema --all                                # Every command's default view; schema/responses/ holds the full ones
```

### Machine-Readable Output

```bash
xr --output json whoami                        # Raw JSON, no color
xr --output jsonl search "topic"               # The document on one line
export XURL_OUTPUT=json                          # Default to JSON
xr whoami --jsonl                                # A typed format flag wins: JSONL
```

Shortcut commands print X's response under the names the vendored spec gives its keys. Where X still sends a key in its
legacy post vocabulary, the key is renamed to the spec's spelling and its value is left as X sent it:
`edit_history_tweet_ids` prints as `edit_history_post_ids`, `tweet_count` as `post_count`, `retweet_count` as
`repost_count`, `referenced_tweets` as `referenced_posts`, and `includes.tweets` as `includes.posts`. `--verbose` notes
each key it renamed. A raw `xr <URL>` request prints X's body unchanged.

Under a structured format, each stream carries at most one document, and a warning rides inside it rather than printing
as a line of its own. `warnings` is an array of `{message, target}`, where `target` names the part of `xr` that raised
it, such as `xdk::config`, and each distinct warning appears once. A run that fails carries the array in its error
envelope. A run that succeeds leaves stdout as X's response and closes stderr with one document when a warning fired or
the run sent a request to X, carrying `warnings` and the run's [`cost`](#cost-estimates). A dry run sends nothing: its
warnings close stderr the same way, and its `cost` is a key of its envelope. A warning's document reads:

```json
{"status": "ok", "warnings": [{"message": "REDIRECT_URI env value rejected by validation; falling through to next precedence level", "target": "xdk::config"}]}
```

Stderr stays empty when no warning fired and no request was sent. Branch on `target`: the wording of `message` is not
contract. Text output prints a `warning:` line as each one fires, and `--quiet` changes neither form. The record streams
write more than one document: `-s` prints one record per line on stdout, and `xr webhooks listen` prints one JSON record
per line.

`xr --output json auth status` and `xr --output json auth apps list` emit `{"status": "ok", "apps": [...]}`, carrying
one object per registered app under `apps`. An empty store emits `"apps": []`, so the array is iterable without a
zero-app special case. Per-app fields:

- `name`: app name.
- `client_id_hint`: first eight characters of the `client_id`, for visual identification without leaking the full ID.
- `redirect_uri`: the effective redirect URI for this app.
- `redirect_uri_source`: kebab-case provenance: `env-var` | `app-config` | `built-in-default`.
- `redirect_uri_stored`: only present when the `REDIRECT_URI` environment variable overrides a stored app value; carries
  the stored value so precedence is auditable.
- `oauth2_users`: array of usernames with OAuth2 tokens stored under this app.
- `oauth2_accounts`: one object per name in `oauth2_users`, in the same order: `login`, and once X has answered under
  that login, the account's `user_id`, `username`, and `display_name`. The text form prints the id and display name
  beside the login.
- `oauth1`: boolean: OAuth1 credentials are stored for this app.
- `oauth1_account`: only present when the store holds the id of the account the OAuth1 access pair belongs to:
  `user_id`, `username`, and `display_name`.
- `bearer`: boolean: a bearer token is available for this app, stored on it or supplied by `XURL_BEARER_TOKEN`.
- `bearer_source`: only present when `bearer` is `true`: `store` or `env`.
- `default`: boolean: this is the default app.
- `oauth2_unnamed`: only present when `true`; an OAuth2 login is stored without a username, because `/2/users/me` failed
  at the sign-in or refresh that stored it. `xr whoami`, or the next command that asks X who you are, stores it under
  the username X answers with.

```bash
xr --output json auth status | jq '.apps[] | select(.default) | .name'
```

### Cost Estimates

X bills its API by use. Every request `xr` sends to it gets an estimate from X's published rates, and a run that sends
several reports each one and their total. A read is billed per resource it returns, the objects its `includes` carries
among them, and media bill separately from the post that carries them. `xr` counts each user, post, media object (by its
`media_key`), poll, and place once per run. An estimate is an upper bound across runs: X bills a resource once a day
however many runs read it, and `xr` knows only about its own run.

Text output prints one line on stderr, silent under `--quiet`:

```text
cost: ~$0.025 for 2 requests (est., X rates as of 2026-12-12)
```

A request with no price adds `, 1 request unpriced`. A line billed per resource whose row has no price, a line of such a
request included, adds its count to `, 4 resources unpriced`; a write is billed per request and adds to the first only.
A card that a refresh could not replace adds `, rates 2 days old`.
When none of the requests has a price the line reads `cost: not priced, 1 request (no price in X rates as of
2026-12-12)`. With no rate card it reads `cost: not priced, 2 requests (rate card unavailable: <message>)`, and when
fetching is turned off there is no line.

A structured format carries the estimate as a `cost` object: on the document that closes stderr after a run that sent a
request, on the error envelope when X billed a request before the failure, and on a dry run's envelope. Stdout stays X's
response.

```bash
xr --output json post "see example.com"
```

```json
{
  "cost": {
    "basis": "estimate",
    "currency": "USD",
    "total": "0.200",
    "requests": [
      {
        "method": "POST",
        "endpoint": "/2/tweets",
        "lines": [{"row": "Post: Create (with URL)", "unit": "request", "count": 1, "amount": "0.200"}]
      }
    ],
    "rates": {"as_of": "2026-12-12", "source": "https://docs.x.com/x-api/getting-started/pricing", "age_secs": 1200}
  },
  "status": "ok"
}
```

- `basis`: `estimate` after requests were sent, counted from what X returned; `quote` on a dry run, the most the
  requests could cost, leaving out whatever is unpriced.
- `currency`: `USD`. Every amount is a decimal string with at least three decimals.
- `total`: the sum of the priced lines, absent when no rate card is loaded.
- `requests`: one entry per request in the order sent, with its `method`, its `endpoint`, and `lines`, one for each
  pricing row it bills. `lines` is empty when X bills nothing for the request: X answered outside 2xx, or a read
  returned nothing the run had not already been billed for. A request with no price carries `unpriced`: `no-row` when no
  pricing row covers its endpoint, and then it has no `lines`; or `row-not-in-card` when the loaded card lacks every row
  it bills, which a newer `xr` resolves, and then its `lines` stay, each unpriced with its `count`. A line can be
  unpriced by itself: a line for media, polls, or places carries
  `unpriced: "row-not-in-card"` and no `amount` until X's pricing page lists its row, and the next card refresh prices it
  with no upgrade. The request's other lines keep their amounts.
- `rates`: the card's `as_of` and `source`, its `age_secs`, and `stale: true` when a refresh failed and an older card
  served.
- `unavailable`: present in place of `total` and `rates`, with `reason` (`fetching-off`, `fetch-failed`, `card-invalid`,
  or `not-cached`; a newer release can add to the set), `message`, and `docs`.
- `owned_rate_withheld`: present when a read of your own data took the normal rate for want of a recorded owner (see
  [Owned reads and the app owner](#owned-reads-and-the-app-owner)).

A stream (`-s` and the streaming endpoints) reports no cost. A sign-in's dry run quotes the most the real sign-in can
send: the account lookup of an interactive or `--step 2` sign-in with no username, plus the lookup `--owner` can need.
That is one for a handle, and one for `me`, which goes out only when the sign-in names a username or its own lookup
fails.

#### Owned reads and the app owner

X prices a read at its Owned Reads price, a fraction of the normal read price, only when both hold:

- the read is of the signed-in account's own data: its posts, mentions, likes, bookmarks, followers, following, lists,
  blocks, or mutes;
- that account owns the developer app the request goes out under.

[X's pricing page](https://docs.x.com/x-api/getting-started/pricing) names the price and the endpoints. No X API says
which account owns a developer app, so `xr` prices those reads at the normal rate until you say:

```bash
xr auth apps update my-app --owner me      # the app's default login, or else its OAuth1 pair
xr auth apps update my-app --owner @jack   # or a numeric user id
xr auth apps update my-app --owner ""      # forget the recorded owner
xr auth oauth2 --owner me                  # record it as you sign in
```

`--owner` works on `xr auth oauth1` too, and `--owner ""` on either sign-in forgets the recorded owner once the
credential is saved. A typed `--step 1` takes no `--owner`: the refusal's step is the same invocation under
`--no-browser`, whose step-2 command carries it. An `xr auth oauth2` sign-in at a terminal also asks once whether the
account owns the app. The answer defaults to no, and a no is remembered for that account and app. It does not ask under
`--no-interactive` or `--quiet`, when stdin or stderr is not a terminal, or when the sign-in names a username.

When a sign-in saves its credential and cannot record the owner, the error says what is saved (the login, or the OAuth1
pair), and its step records the owner with `xr auth apps update`. When the lookup finds no account (reason `not-found`),
that step is a `template` ending `--owner <handle-or-user-id>`, since the value as given would fail again. When the
failure passes by itself, the step keeps the command: `wait-and-retry` on a 429, under `--wait-on-rate-limit` with the
time left as `--rate-limit-max-wait` when X named its reset, and a `template` to run once the window passes when it
named none; `retry` on a 408, a 5xx, or a dropped connection. A stored credential X refuses with a 401 at that lookup is
named in `auth`, and the step signs that login in again or stores that pair again.

The record is kept in `app-owners.yml` beside the token store, so a tool that rewrites `auth.yml` leaves it alone. It
holds the account's id and a hash of the app's client id and consumer key, so an app given new credentials needs its
owner recorded again: `xr auth apps update --client-id`, and `xr auth oauth1` with another consumer key, warn when they
leave a recorded owner behind, unless the same command names one. `--owner` needs an app with a client id or a consumer
key, which `xr auth apps update NAME --client-id ID --client-secret-file PATH` gives one. `xr auth status` shows each
app's owner.

A read of your own data that took the normal rate for want of a record says so. `cost` carries:

```json
{
  "owned_rate_withheld": {
    "reason": "owner-unknown",
    "app": "my-app",
    "account": "jack",
    "message": "X gives the Owned Reads price only when the signed-in account owns the developer app; xr does not know whether @jack owns \"my-app\".",
    "next_step": {"action": "fix-input", "template": "xr --output json auth apps update my-app --owner me"}
  }
}
```

- `reason`: `owner-unknown` when no owner is recorded, with the command that records one as a `template`, since only you
  know whether the account owns the app; `not-owner` when another account is recorded, or the account answered the
  sign-in question with no, with `docs`. A newer release can add to the set.

Text output prints a `tip:` line with the same facts under the estimate. If another account owns the app, create a
developer app of your own in the [X developer portal](https://developer.x.com/en/portal/dashboard) to read your own data
at the owned price.

#### The rate card

`xr` prices requests from a rate card this repository keeps on `main`, at
`https://raw.githubusercontent.com/brettdavies/xurl-rs/main/pricing/x-api-rates.json`. A run that sent a request to X
fetches it over HTTPS when the cached copy is more than 8 hours old, with the `User-Agent` `xr
(+https://github.com/brettdavies/xurl-rs)`. The copy is cached as `x-api-rates.json` beside the token store (`~/.xurl/`
unless `XURL_TOKEN_STORE` names another file). A refresh sends the cached copy's `ETag`, so an unchanged card is not
downloaded again. A fetch never fails a command: it gives up after 5 seconds, an older copy serves as stale, and the next
fetch waits an hour. A dry run reads only the cache.

`XURL_RATES_URL` names another place to fetch the card from, and `XURL_RATES_URL=off` fetches nothing.

### Flag and variable precedence

A typed flag beats the variables of its own setting, and of several typed flags the last wins, before or after the
command word. The output format has three spellings, `--output`, `--json`, and `--jsonl`, with the variables
`XURL_OUTPUT`, `XURL_JSON`, and `XURL_JSONL`. The page token has two, `--cursor` and `--after`, with `XURL_CURSOR` and
`XURL_AFTER`. A false boolean variable (`XURL_JSON=0`) and an empty variable are unset.

With no spelling typed, one variable decides its setting. Two variables of one setting are refused, and so is a variable
beside a flag it conflicts with, such as `XURL_CURSOR` beside `--page`. The refusal exits 2 with reason `invalid-args`,
names the variable as `the environment variable 'XURL_CURSOR'`, and carries a `tip:` line that says which edit clears
it. Its `next_step` is `fix-input` with `docs` pointing here and no `command`, since no `xr` command changes a caller's
environment. `--page` is refused on every command that pages, so a tip for a conflict with it names the edit that
removes `--page` or `XURL_PAGE`. Two typed flags that conflict keep clap's sentence and the `show-help` step.

### Quiet Mode

```bash
xr --quiet post "Hello"                        # No progress indicators
xr -q search "topic"                           # Short form
```

### Non-Interactive Mode

```bash
xr whoami --no-interactive                     # Error instead of prompt
# Exit code 77 with reason `auth-required` when no credentials are stored
```

### Dry Runs

`--dry-run` sends nothing and changes no stored credential, whichever command it is on: a write, a read, or a raw
request with any method. It checks the inputs and the stored credentials offline, and answers at exit 0. The first
command to open an old-format store upgrades it once, a dry run included: a single-file `~/.xurl` moves into the
directory layout and a legacy-format store is rewritten as the current YAML.

```bash
xr --output json --dry-run post "Hello"
```

```json
{
  "auth": {
    "app": "myapp",
    "scheme": "oauth2",
    "token_expired": false,
    "username": "alice"
  },
  "body": "Hello",
  "command": "post",
  "exit_code": 0,
  "media_ids": [],
  "response_schema": "xr schema post",
  "status": "dry_run",
  "would_succeed": true
}
```

- `would_succeed` is `false` when an input is invalid, when no stored credential serves a request the command would
  send, when the arguments, client id, authorize URL, saved flow, or redirect URL of a sign-in are refused, or when the
  token store would refuse the write the command makes or the refresh its expired OAuth2 login needs. `reason` says
  which, and `exit_code` is the code the real run would end on. Each refusal also carries the keys of the real run's
  error envelope: `message` and the `next_step` the real run would name, plus, for a credential, `endpoint`,
  `supported`, and `available_in_app`. An invalid input's `reason` is `validation`, as in the real run, its `rule` the
  validator's code, such as `webhook-url-has-port`, its `message` the sentence for that rule, and its `value` the
  offending input when the rule names one. A step that reruns the invocation keeps `--dry-run`, so following it sends
  nothing either.
- `auth` names the credential the request would go out under: the `app` it is stored under, its `scheme`, and for an
  OAuth2 login `username` and `token_expired`. A bearer token from `XURL_BEARER_TOKEN` outranks every stored one and
  belongs to no stored app, so it carries no `app`. An expired token is reported, not refreshed, once the store passes
  the check the refresh makes before it asks X: a store that does not load, or whose directory takes no new file,
  answers as the real run's refusal does. Whether X still accepts the credential is not checked, since nothing is sent
  to find out.
- A sign-in's dry run makes the real run's checks of its arguments, the client id, the store, and for `--step 2` the
  saved flow and the redirect URL, in the real run's order, and a refusal answers as the real run's error does: `xr
  --dry-run auth oauth2` checks `--scopes`, the `--step` and `--auth-url` arguments, the client id of the app it would
  sign in, and that the store loads, takes a new file in its directory, and holds the app `--app` names. For `--step 1`
  it also checks that `AUTH_URL` is one an authorize URL can be built from and that the saved flow's path is no symlink
  or directory, and it warns, as the real run does, when the flow it would save replaces one. For `--step 2` it also
  checks the flow step 1 saved beside the store, the app and scopes that flow belongs to, and the redirect URL against
  it. A well-formed redirect URL answers `would_succeed: true`, which does not vouch for its code, since nothing is sent
  to X. A dry run saves no flow, so rehearsing step 2 needs a real step 1 first. It does not check that `TOKEN_URL` is
  one a request can go to, or, in the browser flow, that `AUTH_URL` is one an authorize URL can be built from, that the
  redirect URI parses, or that the callback port binds. An expired flow stays on disk, where the real run deletes it.
  `--auth-url -` reads one line of piped stdin as the real run does and waits for it; on a terminal nothing is read, so
  the URL's contents go unchecked. These answers carry no `auth` key.
- A command that writes the token store, `auth app`, `auth oauth1`, `auth apps add`, `update`, `remove`, and
  `redirect-uri set`, `auth clear`, and `auth default` given an app, makes the checks its write makes, against the store
  as the dry run read it: that the file loads, holds the app or user the command names and no app by the name `auth apps
  add` registers, and takes a new file in its directory. `auth clear` with nothing named answers the real run's
  `nothing-to-clear`. The check of the directory creates one empty file there and removes it at once.
- `confirmation_required: true` marks a destructive command whose real run would stop to ask, and the key appears only
  then. The real run refuses an invalid input, a credential that does not serve, or a store write the store refuses
  before it asks, so a dry run with `would_succeed: false` leaves the key out. The flag outranks `--force` and the
  prompt, so the dry run answers either way: `xr --dry-run delete <id>` carries the key, and `xr --dry-run delete <id>
  --force` leaves it out, since nothing would stop.
  The `confirmation-required` refusal of the same invocation carries each key of the command's input that the dry run
  does, with the same value: `xr --no-interactive lists remove <id>` names `list_id`, as its dry run does. It also
  names in `app` the app of the dry run's `auth`, and its `confirm` template carries `--app` with that name, so the
  rerun acts on the same app where `XURL_APP` is not set. Its `message` does not name the command; `command` does.
- A prompt answered no stops the command before it writes and exits 1. Text prints `Cancelled: nothing was changed.` on
  stderr. A structured format prints one document on stderr, `status` `cancelled`, with `exit_code` 1, `message`
  `cancelled at the prompt`, and the command's context keys beside them: `xr auth clear --all` names `app` and `all`, as
  its dry run does. Any answer but `y` or `yes` declines, an end of input included.
- `cost` is the most the requests could cost, priced from the cached [rate card](#the-rate-card): a dry run fetches
  nothing. A refusal carries none. Text output says it as `Would cost at most ~$7.530 for 7 requests.`, without
  `at most` when part of the quote is unpriced and so left out of the amount. See [Cost Estimates](#cost-estimates).
- `response_schema` names the `xr schema` invocation that describes the command's response, on every command with a
  typed response, whether the real run would succeed or not. A raw request carries none. The same command's `--help`
  ends with a `Response schema:` block naming it.

A command that only reads local state, such as `auth status`, `schema`, or `version`, has nothing to hold back and
answers as it always does. Text output summarizes the same facts in lines: that nothing was sent, whether the real run
would succeed and, when it would not, the exit code and why, then the command's inputs, the credential, the response
schema, and whether it would stop to ask. A refusal prints the advice the real run's error prints, which `--quiet`
leaves out.

```text
$ xr --dry-run bookmark-folders add ""
Dry run of `bookmark-folders-add`: nothing was sent.
The real run would fail with exit code 1: The folder name is empty.
Try 'xr bookmark-folders add --help'.
  name: ""
```

### Structured Exit Codes

| Code | Meaning                                                     | Agent Action                                                   |
| ---- | ----------------------------------------------------------- | -------------------------------------------------------------- |
| 0    | Success                                                     | Continue                                                       |
| 1    | General error, or a prompt answered no (`cancelled`)        | Log and handle                                                 |
| 2    | Invalid arguments, unknown command, or auth-method mismatch | Fix the flag, read `suggestion`, or pick an accepted `--auth`  |
| 3    | Rate limited                                                | Wait `retry_after_secs`, or until `retry_at`, then retry       |
| 4    | Not found                                                   | Resource doesn't exist                                         |
| 5    | Network error, an unreadable local file, or a taken port    | Check connectivity, the path, or the port; `reason` says which |
| 77   | Auth required                                               | See Authentication; agents: read `next_step`                   |

A panic in any `xr` command writes the `internal` error in the active output format and exits 1: the `report-issue` step
names the issue tracker, the message keeps Rust's `panicked at <file>:<line>:<col>`, and a `backtrace` field appears
when `RUST_BACKTRACE` asks for one.

### Rate Limits

A 429 exits 3 with reason `rate-limited`. When X names the reset on that response, the envelope says when to retry, as a
delay and as a time, and the `next_step` names the step:

```json
{
  "status": "error",
  "reason": "rate-limited",
  "exit_code": 3,
  "message": "{\"status\":429,\"title\":\"Too Many Requests\"}",
  "retry_after_secs": 640,
  "retry_at": "2026-10-06T19:12:00Z",
  "next_step": {
    "action": "wait-and-retry",
    "docs": "https://docs.x.com/resources/fundamentals/rate-limits"
  }
}
```

`retry_after_secs` is the seconds left until the reset, zero once it has passed, and `retry_at` is the same moment in
RFC 3339 UTC, for a caller that schedules the retry instead of sleeping. Both come from that response's own
`x-rate-limit-reset` header. A 429 that carries no such header has neither key and no `next_step`, except where `xr` has
a request of its own to send again: the status read after `xr media upload` finished, and the
[owner record](#owned-reads-and-the-app-owner) a sign-in could not write. After an upload that request is the status
read, not the upload, so a 429 carries `wait-and-retry` whether or not it named a reset. With a reset, its `command` is
the `xr media status` invocation that resumes the wait under `--wait-on-rate-limit`, with `--rate-limit-max-wait` set to
the time left, so it waits out the window inside `xr` and can run at once; under `-H` it is a `template`. With none, the
same invocation is a `template` to run once the window passes, carrying any `--wait-on-rate-limit` the upload ran under.

`xr` never retries on its own. `--wait-on-rate-limit` (`XURL_WAIT_ON_RATE_LIMIT`) makes it wait for the reset and send
the request once more, when the wait fits `--rate-limit-max-wait <SECS>` (`XURL_RATE_LIMIT_MAX_WAIT`, 60 by default). A
longer wait, or a 429 with no reset, fails at once, and the second response is final whatever it is.

```bash
xr --wait-on-rate-limit search "rustlang"                           # Wait up to 60 s, retry once
xr --wait-on-rate-limit --rate-limit-max-wait 900 search "rustlang" # Wait up to 15 minutes
```

### Recovering From an Auth Failure

A structured error that has a step the caller can take carries a `next_step` object an agent can act on without
parsing prose; [Which Errors Carry a Step](#which-errors-carry-a-step) lists them. Exit 77 looks like this on a machine
with nothing registered:

```json
{
  "status": "error",
  "reason": "auth-required",
  "exit_code": 77,
  "message": "Auth Error: NoAuthMethod: no authentication method available",
  "next_step": {
    "action": "register-app",
    "template": "<secret-command> | xr auth apps add <name> --client-id <client-id> --client-secret-file -"
  }
}
```

`action` comes from a closed set: `register-app`, `sign-in`, `select-app`, `inspect-store`, `enroll-app`, `resume-wait`,
`wait-and-retry`, `retry`, `wait-for-x`, `fix-input`, `report-issue`, `confirm`, `run-command`, and `show-help`, which
carries the help to read: `xr post --help` for a usage error under `post`, and the help of the nearest command for a
mistyped one (`xr auth status --help` for `xr auth statsu`). `reason` is closed too. A newer release can add to either
set, so treat a value you do not recognize as your default branch. A step carries a `command`, runnable verbatim, or a
`template` the caller finishes or decides on first, and never both: a template holds angle-bracket placeholders only the
caller can fill; under `confirm`, the invocation that destroys once it runs; after a 401 or a 429 with no reset on the
status read after `xr media upload`, the resumed wait to run once the credential works or the window passes; or, after a
429 with no reset on a sign-in's owner lookup, the command that records the owner, to run once the window passes. A step
that runs `xr` names the output format the failed run answered in, after `xr`, spelled as the run chose it: `--json` or
`--jsonl` when that flag, `XURL_JSON`, or `XURL_JSONL` decided the format, `--output <format>` otherwise. Following it
prints the document the caller is parsing; a `show-help` step names none, since help text has one form. A step that runs
the invocation again names `--app` and `--dry-run` as flags when `XURL_APP` or `XURL_DRY_RUN` chose them, so it runs the
same in a shell without the variable. One whose recovery is not an `xr` invocation carries neither, and `docs` when a
page covers it: `enroll-app`, `wait-and-retry` except on that status read or a sign-in's owner record, `retry` except on
that record, `wait-for-x`, `fix-input`, `report-issue`, and `inspect-store` when a store command is what failed. Some
`fix-input` steps carry an invocation: `listen` again on a free port, under `address-in-use`; the invocation with `-u`,
`--auth`, or `-t` moved after the command word it came before, and the `xr schema` invocation that works for an old name
or a scope word, both under `invalid-args`; the `xr schema --path` invocation with the segment that named nothing left
as `<property>`, a template, also under `invalid-args`; and, under `auth-required`, a template that stores the signing
secret `webhooks listen` lacks, and a template that runs `xr auth oauth2 --step 2` again with the redirect URL left as
`<redirect-url>`, because that URL holds an authorization code: when the URL did not parse, or when the saved sign-in
belongs to another app the store holds, which the template names; and the resumed wait after a 401 on the status read
after `xr media upload`, a template too, also under `auth-required`. Under `token-store`, for an app or login name the
store refuses, the step is `xr auth status`, which lists what it holds; a refused app name also carries the apps the
store holds in `held`. A `validation` refusal names the input rule it broke in `rule`, the validator's kebab-case code
(`invalid-username`, `no-list-changes`, ...), with the sentence for it in `message`, and `value` carries the offending
input when the rule names one: an id, a handle, a time, a URL, an app name, a redirect URI, or a header's position among
the `-H` headers. A rule no single input broke (`too-many-ids`, `no-list-changes`) carries none, and for `--forward` and
`webhooks add`, `value` never repeats a URL with an `@` in it, and a dry run's `url` and `forward.url` drop its username
and password, since it may hold a credential. Branch on `rule`, not on the sentence. Text mode prints the same advice as
prose instead; the two need not match word for word.

A request that no stored credential serves takes its step from the schemes its command accepts, the schemes each app
stores, and the scheme `--auth` named. When the active app stores a scheme the command accepts, the step is `fix-input`
with the invocation under `--auth` set to it. When another app does, the step is `select-app` with the invocation under
`--app`. When the scheme to get is OAuth2, the step signs in. Otherwise the step is `fix-input` with a `template` that
stores that scheme, each secret left as a placeholder: `xr auth app --bearer-token-file <path>` for a command that takes
only the app's bearer token. The scheme to get is the one `--auth` named when the command accepts it, else the first the
command accepts. A request that names a login with `-u` is served only by OAuth2 held by an app that stores that login,
or by a bearer token on an endpoint that accepts no OAuth2; a caller who named OAuth1 or the bearer token with `--auth`
has not asked for a login. A raw request is held to the schemes the auth matrix lists for its method and path, a path
that carries an id taking those of the template it fits, and to every scheme when it lists none.

A request X refused over its credential names that credential in the error envelope's `auth` key: the object a dry run
carries, without `token_expired`, so the `app` it is stored under, its `scheme`, and for an OAuth2 login its `username`.
A bearer token from `XURL_BEARER_TOKEN` belongs to no stored app and carries no `app`. A 401 is one (exit 77,
`auth-required`, X's body as `message`), and so is a 403 whose problem `type` is
`https://api.twitter.com/2/problems/unsupported-authentication`, which X gives a scheme the endpoint does not take (exit
1, `forbidden`), when `xr` lists the schemes the command accepts. A request that carries its own `Authorization` header
(`-H`) went out under no stored credential, so its 401 and 403 keep the envelope they had. After a 401 the step gets the
same credential again: `sign-in` for an OAuth2 login, under the login's name and its app, always with `--app`, since an
`XURL_APP` in the caller's shell would otherwise pick another; `fix-input` with a `template` that stores an OAuth1 pair
or a bearer token in its app; and `fix-input` with `docs` alone for `XURL_BEARER_TOKEN`, since no command replaces a
variable. After the 403 the step is the one for a request no stored credential serves, over the schemes the command
accepts but the refused one. X's other 403s name no credential: the generic `about:blank` one it gives a login that
lacks a scope says only `Forbidden`, and an enrollment refusal is about the app. Those carry no `auth` key and keep
their step. A 401 on the status read after `xr media upload` finished keeps the `resume-wait` template above and carries
no `auth` key.

### Which Errors Carry a Step

| `reason`                     | `next_step.action`                                                                                                                                                           |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `auth-required`              | `register-app`, `sign-in`, `select-app`, `inspect-store`, or `fix-input`, as listed below; a request's 401 takes `sign-in` or `fix-input`                                    |
| `client-credentials-missing` | `register-app` or `select-app`                                                                                                                                               |
| `token-store`                | `inspect-store` when the store file could not be loaded; `fix-input` with `xr auth status` for an app or login name it refuses; none otherwise                               |
| `auth-method-mismatch`       | `select-app`, `sign-in`, `register-app`, or `fix-input`, as listed above; none when the error names no app                                                                   |
| `forbidden`                  | `enroll-app` for enrollment; `fix-input` for a token endpoint's 403 that is no OAuth refusal; an `unsupported-authentication` 403, as `auth-method-mismatch`; none otherwise |
| `rate-limited`               | `wait-and-retry` when the 429 names its reset, after `xr media upload` finished, or for a sign-in's owner record (a `template` with no reset or under `-H`); none otherwise  |
| `processing-timeout`         | `resume-wait`; a `template` when `-H` was given                                                                                                                              |
| `invalid-args`               | `show-help`; `fix-input` when `-u`, `--auth`, or `-t` came before a command word that takes it, for an old `xr schema` name, a `--path` miss, or a variable on a side        |
| `unknown-command`            | `show-help`                                                                                                                                                                  |
| `invalid-method`             | `show-help`                                                                                                                                                                  |
| `invalid-url`                | `show-help`                                                                                                                                                                  |
| `invalid-path-param`         | `show-help`                                                                                                                                                                  |
| `unsupported-pagination`     | `show-help`                                                                                                                                                                  |
| `invalid-json`               | `show-help`                                                                                                                                                                  |
| `unknown-schema`             | `show-help`                                                                                                                                                                  |
| `missing-host`               | `show-help`                                                                                                                                                                  |
| `validation`                 | `show-help` for an argument `xr` refused; `fix-input` otherwise                                                                                                              |
| `no-tty`                     | `select-app`, as a template that takes the app's name                                                                                                                        |
| `confirmation-required`      | `confirm`, as a template: the same invocation with `--force`, under the `--app` the refusal names                                                                            |
| `network-error`              | `retry`; `resume-wait` when a status read failed after `xr media upload` finished                                                                                            |
| `server-error`               | `retry`; `resume-wait` when a status read failed after `xr media upload` finished                                                                                            |
| `not-found`                  | `fix-input`; `wait-for-x` when X does not serve post drafts (`drafts add`, `drafts remove`)                                                                                  |
| `invalid-request`            | `fix-input`; `docs` names the token endpoint section for a 400 or a 422 from it with no OAuth error code; `wait-for-x` when X does not serve post drafts (`drafts list`)     |
| `validation-failed`          | `fix-input`                                                                                                                                                                  |
| `io`                         | `fix-input`, with `docs` when the token store's directory cannot be created, the store file cannot be written, or the skill cannot be written                                |
| `address-in-use`             | `fix-input`, carrying `listen` again on `--port 0`: a template when it hides a `-H` value                                                                                    |
| `home-not-set`               | `fix-input`                                                                                                                                                                  |
| `destination-is-file`        | `fix-input`                                                                                                                                                                  |
| `remove-failed`              | `fix-input`                                                                                                                                                                  |
| `destination-not-empty`      | `run-command`: `xr skill update <host>`, from `skill install`; `fix-input` with `docs`, from `skill update`, for anything but an unedited copy                               |
| `not-installed`              | `run-command`: `xr skill install <host>`                                                                                                                                     |
| `internal`                   | `report-issue`                                                                                                                                                               |
| `serialization`              | `report-issue`                                                                                                                                                               |
| `api-error`                  | `retry` on a 408 (`resume-wait` after an upload's status read); `fix-input` for a token endpoint answer with no OAuth code; else `report-issue`                              |

Every reason has a row. The five actions that are not about credentials or help read as follows.

- `retry`: nothing was wrong with the request. Send it again; `docs` names X's page on response codes when X answered.
  After a sign-in that could not record the app's owner, its `command` or `template` records the owner, so the sign-in
  is not run again. After `xr media upload` has finished, a failed status read takes `resume-wait` instead, since
  running the upload again would send the file again.
- `fix-input`: the input, or the local state the command read, is what failed, and the same invocation fails again. No
  `xr` command repairs it, with these exceptions. For a port another process holds, the step is `listen` again with
  `--port 0`, a `command` when the invocation gave no `-H` and a `template` that hides each header's value when it did.
  For `-u`, `--auth`, or `-t` given before a command word that takes it, the step is the invocation with the flag after
  the word. For an `xr auth oauth2 --step 2` whose saved sign-in can still finish, the step is a `template` with the
  redirect URL to fill in. For a 401 on the status read after `xr media upload` finished, the step is the command that
  resumes the wait, as a `template` to run once the credential works, and `docs` names X's authentication page; for an
  answer from the token endpoint on that read that carries no OAuth error code, other than a 404, a 408, a 429, or a
  5xx, it is the same template, to run once `TOKEN_URL` and the proxy are fixed. `docs` names X's page on response codes
  for a 400, a 404, or a 422. For an answer from the token endpoint that carries no OAuth error code, other than a 404,
  a 408, a 429, or a 5xx, `docs` names the repository README's section on the token endpoint, `TOKEN_URL`, and proxies.
- `report-issue`: the fault is in `xr` or its library. `docs` is the issue tracker.
- `confirm`: a destructive command ran without its confirmation. The step is a `template`, never a `command`: it is the
  invocation that destroys once it runs, so an agent that runs every `command` it is handed does not confirm by
  accident.
- `run-command`: one other command repairs this, and `command` is that invocation. A `forward-failed` record from
  `xr webhooks listen` carries it as a `template`: the replay of the event's minute, with `<WEBHOOK_ID>` to fill in.

Under `auth-required`, a failed `xr auth oauth2` names the step that moves the sign-in forward:

- `sign-in` at step 1 when the flow cannot finish: none saved, expired, a file that does not parse, other scopes, a
  redirect URL with no usable `state` or `code`, a code X would not exchange, or a flow from an app the store no longer
  holds. It asks a person for a new consent.
- `fix-input` with a `template` when the flow can still finish: a redirect URL that did not parse, or a flow another
  stored app saved, which the template names.
- `fix-input` with no invocation when the message names what to change: a saved file with the wrong mode, owner, or
  link, or client credentials X refused. Another consent would end at the same refusal.

A failed `xr auth oauth2` that says nothing about credentials takes its own reason. A refused argument (`--auth-url`
missing or empty, given at step 1, or empty or unreadable on stdin) is `invalid-args`. The token endpoint refuses a code
with a JSON body whose `error` is one of the six codes of RFC 6749 section 5.2 (`invalid_request`, `invalid_client`,
`invalid_grant`, `unauthorized_client`, `unsupported_grant_type`, `invalid_scope`) on any status but a 5xx or a 429. Any
other failure is an exchange the endpoint did not process, and it reports what any other request would: `network-error`
with no answer, `server-error` on a 5xx, `rate-limited` on a 429, and the reason for its status on anything else, such
as `not-found` for a token URL with the wrong path or `api-error` with `retry` for a 408. A 400, a 401, a 403, a 3xx, or
any status with no reading of its own that carries no OAuth error code points at `TOKEN_URL` and the proxy in front of
it: `invalid-request` for a 400 or a 422, `forbidden` for a 403, and `api-error` for the rest, each at exit 1 with
`fix-input` and `docs` on the README's section on the token endpoint. Each such answer also carries a warning that names
the token endpoint and its HTTP status. The same invocation finishes once the endpoint answers, or, for a token URL with
the wrong path, once `TOKEN_URL` names the right one, and if X had already spent the code, it answers with the `sign-in`
step above. A `TOKEN_URL` that is not a URL is `invalid-url`, which another try cannot get past, and so is an
`AUTH_URL` that step 1 cannot build the authorize URL from, which its dry run refuses the same way.

Any command whose OAuth2 login has expired refreshes it first, and a failed refresh writes nothing to the store. A
refresh X refused is `auth-required`: a refused refresh token, or an answer with no token, carries the `sign-in` that
stores the same login again, the one `-u` named or else the one the refresh ran for, and refused client credentials
carry `fix-input` with no invocation. A refresh the endpoint did not process reports what any other request would, the
same as the token exchange above, with a warning that names the refresh on a failure status (with no answer, the
`network-error` message names it), and the same command finishes once the endpoint answers, or, for a token URL with the
wrong path, once `TOKEN_URL` names the right one.

### NO_COLOR Support

```bash
NO_COLOR=1 xr whoami                           # Disable color (no-color.org)
```

## Stability

`xr` follows [SemVer 2.0.0](https://semver.org/), with the one exception under Major below. Its public API is the
machine contract a script or an agent depends on:

- **Invocation:** command names and aliases, flags, positional forms, and every environment variable `xr --help` lists.
- **Exit codes:** the table under [Structured Exit Codes](#structured-exit-codes).
- **Structured output:** every shape `--output json|jsonl|ndjson|yaml|csv|tsv` prints, meaning the success responses
  `xr schema` describes and the error envelope, including its `reason` and `next_step.action` sets.
- **Stored state:** the `~/.xurl/auth.yml` token store format.

Text-mode output, help text, colors, `--verbose` diagnostics, suggestion wording, and raw-mode response bodies are not
contract. The one text-mode exception is the plain `xr --version` line, `xr X.Y.Z`, which scripts parse. A script that
needs any other stable output reads a structured format.

How a change arrives:

- **Patch:** fixes only, including behavior brought back to the documented contract.
- **Minor:** anything new that breaks nothing, such as a command, a flag, an environment variable, or an output field,
  and also a deprecation or a raised minimum Rust version. `reason` and `next_step.action` are closed sets that gain
  members in minors, so treat a value you do not recognize as your default branch.
- **Major:** anything in the contract removed, renamed, or retyped, or its documented meaning changed. A name that has
  to change is added in a minor and deprecated there, then removed in a major that batches removals. A break whose
  blast radius the maintainer judges small ships in a minor instead. Either way, its release has a guide under
  [`docs/migrating`](https://github.com/brettdavies/xurl-rs/tree/main/docs/migrating) that maps each old invocation
  to its replacement.

[`RELEASES.md` § Versioning](https://github.com/brettdavies/xurl-rs/blob/main/RELEASES.md#versioning) is the full
policy.

## Shell Completions

```bash
# Bash
xr completions bash > ~/.local/share/bash-completion/completions/xr

# Zsh (writes to the first directory on your fpath)
xr completions zsh > "${fpath[1]}/_xr"

# Fish
xr completions fish > ~/.config/fish/completions/xr.fish

# PowerShell
xr completions powershell > xr.ps1

# Elvish
xr completions elvish > xr.elv
```

Pre-generated scripts are also available in `completions/`.

## Library

Upgrading from a 3.x library dependency:
[`docs/migrating/v4.0.0.md`](https://github.com/brettdavies/xurl-rs/blob/main/docs/migrating/v4.0.0.md).

The X API client behind `xr` is its own crate, `xdk-rs`: credentials in code, one typed call per endpoint, and the same
`~/.xurl/auth.yml` token store this tool writes. See
[crates/xdk/README.md](https://github.com/brettdavies/xurl-rs/blob/main/crates/xdk/README.md) and
[docs.rs](https://docs.rs/xdk-rs).

## Troubleshooting

### X Platform Enrollment

If OAuth succeeds but reads like `xr whoami` fail with an error body containing `client-forbidden` or
`client-not-enrolled`, either the app is not enrolled in a package that serves the endpoint, or the endpoint needs a
higher X access level than the app's package, such as Enterprise. Both are X account settings rather than anything in
`xr`, and the body does not say which one it is. The recipe for the first, and how to tell the two apart, are in the
repository README under
[X Platform Enrollment](https://github.com/brettdavies/xurl-rs#x-platform-enrollment).

### Token Store Could Not Be Read

`xr` keeps every credential in one YAML file, `~/.xurl/auth.yml` unless `XURL_TOKEN_STORE` names another path. When that
path exists and cannot be loaded, a command that manages the store exits 77 with reason `token-store`, a command that
needs a credential exits 77 with reason `auth-required`, and both carry `next_step.action` `inspect-store`. `xr auth
status` names the path in its message. `xr` writes nothing to a store it could not load, so the file stays as it was
found.

What makes a store unloadable:

- **It is not a store.** The file is not YAML `xr` can read: a hand edit, or a file another tool put there.
- **It cannot be opened.** Its permissions deny the user running `xr`.
- **It is a directory.** `XURL_TOKEN_STORE` names a directory, such as `~/.xurl` itself. Point it at the file inside,
  or unset it.

To recover, repair the file, or move it aside and register again (`xr auth apps add`, then `xr auth oauth2`). To keep
`xr`'s credentials apart from Go `xurl`'s, set `XURL_TOKEN_STORE` to a path of `xr`'s own.

### Token Store Could Not Be Written

A command that writes the token store exits 5 with reason `io` when the store cannot be written: its directory takes no
new file, so the store, its temp file, or a lock file beside it cannot be created, or the directory does not exist and
cannot be created, or the save fails after the temp file is made. The message names the store, the lock file, or the
directory. To recover, change the permissions of the directory that holds it, or set `XURL_TOKEN_STORE` to a writable
path.

A sign-in buys tokens only the store can keep, and a refresh spends the refresh token it sends. So `xr auth oauth2` and
the refresh of an expired login check that the store can be written before they ask for consent or send anything, and
the stored login keeps working once the directory takes writes again. A dry run makes the same check wherever its real
run writes the store: a sign-in, a command whose expired login the real run would refresh, and the `auth` commands that
change the store. To check, `xr` creates an empty file where the save creates its own and removes it at once, a dry run
included.

### Post Drafts Are Not Served

X documents the post drafts endpoints, `GET` and `POST /2/posts/drafts` and `DELETE /2/posts/drafts/{id}`, in its API
spec and reference pages, but its API does not route them. A `GET` reaches post lookup, which refuses `drafts` as a post
id with a 400, and a `POST` or a `DELETE` gets a 404 with an empty body. On those answers `xr drafts list`, `drafts add`,
and `drafts remove` say that X does not serve post drafts yet. Each keeps the reason and exit code of X's answer,
`invalid-request` and exit 1 for `list`, `not-found` and exit 4 for `add` and `remove`, and carries `next_step.action`
`wait-for-x` with this section in `docs` and no command: the request is the one X documents, and nothing in it is wrong,
but neither a change to it nor sending it again gets another answer until X routes the endpoints. Once X does, the
drafts commands and raw mode (`xr /2/posts/drafts`) reach them. Any other answer from these endpoints is reported as X
sent it.

## Relationship to xurl

`xr` is an independent Rust port of [`xdevplatform/xurl`](https://github.com/xdevplatform/xurl), X's own Go CLI. It
keeps that tool's shape: curl-style raw requests, the same auth flows, chunked media upload, and shortcut commands over
the common endpoints.

Where it goes further is the machine-readable side: seven output formats, a typed error envelope with structured exit
codes, and `xr schema` for response types. Its webhook receiver opens no `ngrok` tunnel; the caller brings the public
URL, and `xr` adds the commands that register and subscribe a webhook.

Where behavior diverges on purpose,
[`KNOWN_DIFFERENCES.md`](https://github.com/brettdavies/xurl-rs/blob/main/KNOWN_DIFFERENCES.md) names each case and why,
against Go `xurl` 1.3.4, and maps the Go commands `xr` names differently. The table's behavior rows summarize its
sections.

| Feature                                    | Go xurl 1.3.4                       | xurl-rs                                            |
| ------------------------------------------ | ----------------------------------- | -------------------------------------------------- |
| Language                                   | Go                                  | Rust                                               |
| Memory safety                              | GC                                  | Compile-time                                       |
| Binary size, Linux x86_64 release          | ~26 MB, with `chat`                 | ~13 MB                                             |
| Commands in `--help`                       | 60, 29 of them shortcuts            | 160                                                |
| `xurl posts USER`                          | Lists the user's posts              | `xr user-posts USER`; `xr posts` reads posts by id |
| `chat`, `mcp`, `token`                     | Yes                                 | No                                                 |
| Shell completions                          | Built-in (cobra)                    | Built-in (clap_complete)                           |
| `--output json`                            | No                                  | Yes                                                |
| `--quiet`                                  | No                                  | Yes                                                |
| `--no-interactive`                         | No                                  | Yes                                                |
| Structured exit codes                      | No, every failure exits 1           | Yes                                                |
| API errors                                 | Body on stdout                      | On stderr; an envelope under `--output json`       |
| Mistyped command                           | Sent as a path, later words dropped | Exit 2, names the word and any close command       |
| `NO_COLOR` support                         | No                                  | Yes                                                |
| `XURL_OUTPUT` env var                      | No                                  | Yes                                                |
| Typed response structs                     | No                                  | Yes                                                |
| `xr schema` (JSON Schema)                  | No                                  | Yes                                                |
| Caller's user id                           | Asked of `/2/users/me` every run    | Stored per login; `whoami --cached`                |
| `--dry-run`                                | No                                  | Every command, offline                             |
| `delete`, `auth clear`, `auth apps remove` | Run at once                         | Ask first; `--force` skips                         |
| Credential the endpoint does not accept    | Sent anyway                         | Exit 2 before sending                              |
| Next page of a list                        | Raw request with `pagination_token` | `--cursor`                                         |
| Post vocabulary in shortcut output         | As X sends it                       | The spec's names                                   |
| Secrets from a file or stdin               | Bearer token only                   | Every secret, `--<name>-file`                      |

## Contributing

See [CONTRIBUTING.md](https://github.com/brettdavies/xurl-rs/blob/main/CONTRIBUTING.md) for dev setup, the branch and PR
flow, the error contract, and a recipe for exercising `xr` against X's API Playground without an account. Release
procedures live in [RELEASES.md](https://github.com/brettdavies/xurl-rs/blob/main/RELEASES.md).

## License

Licensed under either of [Apache License, Version 2.0](https://github.com/brettdavies/xurl-rs/blob/main/LICENSE-APACHE)
or [MIT license](https://github.com/brettdavies/xurl-rs/blob/main/LICENSE-MIT) at your option.
