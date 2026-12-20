# Command families

What `xr <command> --help` does not tell you, by family. Run that help for flags and examples. A verb that changes
something goes through the gate. Some that remove something report `confirmation_required: true` on their dry run and
take `--force` on the live call; `unfollow`, `dm-block`, `lists members remove`, `broadcasts moderators remove`, and
`media subtitles remove` report none and take none, so read each dry run.

## Posts and reading

- `xr posts` reads up to 100 posts in one request: use it in place of a loop of `xr read`.
- `xr search`, `xr search-counts`: recent posts only, the last 7 days.
- `xr thread`: reaches back 7 days and sends several requests, so run it with `--dry-run` first to see the cost.
  `--max-pages` (1 to 25, default 5) bounds it and `meta` says whether the read is complete. Run it bare, not through
  the paginator.
- `xr drafts`: X may not serve post drafts yet. The error then carries `next_step.action` `wait-for-x`: stop and tell
  the user. `remove` deletes the whole draft for good, and answers `deleted: true` even for an id that is not yours.
  Leave a draft that lists `unsupported_content` alone unless its owner asks.
- `xr whoami --cached` answers from the token store, and asks X only when the store holds no identity for the login. It
  does not test the login.
- `xr bookmark`, `xr unbookmark`, `xr bookmark-folders add`: OAuth2 login only.

## Lists, communities, news, Spaces, trends

- `xr lists`: `add` creates a list; `members add` puts an account on one. `--of <account>` reads another account's lists.
- `xr communities`, `xr news`: reads only.
- `xr spaces`: an OAuth2 login or the app's bearer token, not OAuth1.
- `xr trends`: a place is a WOEID (1 is worldwide), and `trends locations` lists them. `trends personal` needs a login.

## Publishing

- `xr articles`: `draft` takes plain text (`--body-file <path>`; `-` reads stdin, which the gate script cannot take).
  `publish` asks first and makes it public.
- `xr notes`: a live write needs an app X has admitted to its AI Note Writer program; `--test` is for one it is still
  admitting and keeps a note off the public surface. `write` refuses a text with no source URL, and `quota` shows what
  is left of the limit.

## Broadcasts and calls

`xr` manages and reads them. It takes no part in one that is live.

- `xr broadcasts`: `sources add` and `sources stream-key` print a stream key. Whoever holds it can stream as the user:
  pipe it straight to the program that needs it, never to chat or a log: `add` through the gate, once the user has
  confirmed, as `scripts/dry-run-gate.sh --yes -- xr broadcasts sources add … | jaq -r .data.stream_key | <program>`
  (a piped gate has no terminal to ask at), and `stream-key`, a read, as
  `xr broadcasts sources stream-key <id> --output json | jaq -r .data.stream_key | <program>`.
  `cohosts list`, `moderators list`, and `sources list` are one page.
- `xr calls`: a preview whose requests and scopes may change. The join secret is `id` from `calls get`,
  `call_id` from `calls scheduled`, and `join_url` from either.
  Scheduling emails the invitees unless `--no-notify`. A login X refuses here lacks the calls scopes: sign in again.

## Webhooks and the filtered stream

- `xr webhooks listen` runs until stopped (`--max-events <N>` ends it) on `127.0.0.1:8080`, and X reaches it only
  through a public HTTPS URL of your own. Start it, register the URL, then subscribe. X bills each event it delivers, and
  `replay` bills them again: dry-run a replay first.
- `xr stream rules`: the app's bearer token only. `--validate-only` sends a real request that saves nothing, and
  `--dry-run` sends nothing. Reading the stream itself is raw mode, `xr -s /2/tweets/search/stream --auth app`, and
  it never ends: bound it with `timeout <secs>`.
