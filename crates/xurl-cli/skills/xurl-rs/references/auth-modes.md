# Authentication modes

`xr` supports four auth paths and picks per-request based on what's staged in the token store and the environment. This
file describes each path, when to use it, how to verify it, and how to recover when a verb exits `77`.

> **Verify, don't guess.** Run `xr auth status --output json` to see what's actually configured before reaching for a
> flow. The answer is `{"status":"ok","apps":[...]}`; read it through `.apps[]`.

## The four paths

| Path                   | Command to set up                      | When used                                     | Surface                                                 |
| ---------------------- | -------------------------------------- | --------------------------------------------- | ------------------------------------------------------- |
| OAuth2 PKCE (browser)  | `xr auth oauth2`                       | Desktop with a browser; user-scoped endpoints | All v2 user-scoped endpoints                            |
| OAuth2 PKCE (headless) | `xr auth oauth2 --no-browser --step …` | SSH / containers / CI                         | Same as above                                           |
| OAuth1 (HMAC-SHA1)     | `xr auth oauth1`                       | You already hold OAuth1 keys and a token pair | v2 user-context endpoints whose spec entry lists it     |
| Bearer (app-only)      | `xr auth app --bearer-token-file -`    | No user context needed                        | Reads, search, streams, filtered-stream rules, webhooks |

With no `--auth`, the CLI picks per request the first scheme the active app's credentials (and `XURL_BEARER_TOKEN`) can
serve and the endpoint accepts, trying OAuth2, then OAuth1, then the Bearer:

- A stored login therefore wins over a Bearer on an endpoint that accepts both. The Bearer drives the call when no login
  serves the endpoint or `--auth app` names it.
- A Bearer in `XURL_BEARER_TOKEN` wins over a stored one.
- Multi-app: `--app <name>` (or `XURL_APP=<name>`) overrides which app's credentials run the call.
- `--auth <oauth1|oauth2|app>` forces a specific path, and goes after the command word. Forcing a scheme the endpoint
  rejects answers `reason: "auth-method-mismatch"`, exit `2`, with the accepted schemes in `supported`. Forcing
  `--auth oauth2` on an app that has client credentials but no stored token answers `reason: "auth-required"`, exit
  `77`, with a `sign-in` `next_step`; it never opens a browser mid-request.

## What `auth status` returns

```bash
xr auth status --output json
```

```json
{
  "status": "ok",
  "apps": [
    {
      "name": "my-app",
      "client_id_hint": "abcdefgh",
      "default": true,
      "oauth2_users": ["alice"],
      "oauth1": false,
      "bearer": true,
      "bearer_source": "store",
      "redirect_uri": "http://localhost:8080/callback",
      "redirect_uri_source": "built-in-default"
    }
  ]
}
```

Per app: `name`, `client_id_hint` (first 8 characters of the client id, never the secret), `default`, `oauth2_users`
(usernames with a stored OAuth2 token: names only, no expiry), `oauth2_accounts` (each login's `user_id`, `username`,
and `display_name` as the store holds them), `oauth1` and `bearer` (presence booleans), `bearer_source` (`env` or
`store`; omitted when `bearer` is `false`; `env` appears only on a registered app, so an `XURL_BEARER_TOKEN` with no app
in the store is not listed at all, though read verbs still use it), `redirect_uri` with `redirect_uri_source` (`env-var`
/ `app-config` / `built-in-default`) and `redirect_uri_stored` when the env var overrides a stored value, and
`oauth2_unnamed` only when a `/2/users/me`-failed salvage token exists. No secret or token value is ever rendered.

It does not hit the X API. An empty store answers `{"status":"ok","apps":[]}`. `xr auth apps list --output json` returns
the same shape.

```bash
xr auth status --output json | jaq -r '.apps[] | select(.default) | .name'        # active app
xr auth status --output json | jaq -r '.apps[] | "\(.name): \(.oauth2_users | join(","))"'
xr auth status --output json | jaq -e '.apps[] | select(.default) | .oauth2_users | length > 0' >/dev/null \
  && echo "a user token is staged on the default app"
```

Token expiry is not reported; `xr` refreshes an expired OAuth2 access token transparently on the next call when a
refresh token is stored, and answers `reason: "auth-required"` (exit `77`) when it cannot. An HTTP 401 from the API is
the same `auth-required` at `77`, with an `auth` object naming the credential X refused and a `next_step` that gets it
again.

## When a verb exits 77

Exit `77` is `auth-required` (or `token-store`): nothing usable was staged for the call. The envelope says what to do
next, so read `next_step` rather than guessing:

```bash
xr auth status --output json                 # {"status":"ok","apps":[...]}; each entry carries client_id_hint and bearer
xr whoami --output json 2>&1 >/dev/null      # the failure itself, carrying next_step
```

Branch on `next_step.action`:

- `register-app`: nothing is registered. `next_step.template` is
  `<secret-command> | xr --output json auth apps add <name> --client-id <client-id> --client-secret-file -`, where
  `<secret-command>` is whatever prints the client secret (`op read …`); ask the user for the values, never invent them.
- `sign-in`: the app has client credentials but no usable login. `next_step.command` is the headless two-step form
  (`xr --output json auth oauth2 --no-browser --step 1 --app <name>`); run it verbatim, then step 2.
- `select-app`: another registered app is the one to use. `next_step.command` names it with `--app`. When the failed
  call was a write, the command repeats it: give it the dry run and the user's confirmation again.
- `inspect-store`: the token store exists but could not be read. `next_step.command` is `xr auth status`, whose
  `message` names the file, and `next_step.docs` says how to recover it. Repair the file or move it aside, then re-run
  the flow; `xr auth clear` does not rewrite a store it could not load.
- `fix-input`: a name the store does not hold (`command` lists what it holds), or a credential only the user can supply
  (`template`).

Every message-shaped auth verb (`apps add`, `apps update`, `apps remove`, `default`, `clear`, `app --bearer-token`)
answers `{"status":"ok","message":"…"}` under `--output json`; `apps add` also carries `default` (whether the new app
became the default) and a `sign-in` `next_step` so the following command is already spelled out. The full recipe with a
script skeleton is in [errors.md § Exit 77 recipe](errors.md#exit-77-recipe).

## OAuth2 PKCE browser flow (the default for humans)

```bash
xr auth oauth2
```

`xr` opens the browser, the user grants scopes, the loopback callback finalizes the exchange, the access and refresh
tokens land in `~/.xurl/auth.yml`. Done.

The sign-in asks for every scope `xr` can use. `--scopes tweet.read,users.read` asks for those alone plus
`offline.access`, which is always added so the login can refresh; on the headless flow the flag goes on step 1. A scope
X does not define is `reason: "validation"`, exit `1`, with the valid names in `message` (`The scopes are: …`).

If multiple apps are registered, `xr` uses the default app unless `--app <name>` is passed. Set the default with
`xr auth default <name>` (or run `xr auth default` for an interactive picker).

Optional positional `<USERNAME>`: skips the `/2/users/me` lookup at the end (saves one API call when the user already
knows which account they're authenticating).

## OAuth2 PKCE headless flow (the default for agents)

When stdout is not a TTY (piped runs, CI), `--no-browser` auto-engages. To use it explicitly:

```bash
# Step 1: emit the auth URL. Under --output json the URL is the `auth_url` field.
xr auth oauth2 --no-browser --step 1 --output json

# User opens that URL in any browser, completes the grant, copy-pastes the redirect URL back.

# Step 2: exchange. Use `-` to read the redirect URL from stdin (recommended on shared machines).
printf 'Redirect URL: '; stty -echo; IFS= read -r REDIRECT_URL; stty echo; printf '\n'
printf '%s\n' "$REDIRECT_URL" | xr auth oauth2 --no-browser --step 2 --auth-url - --output json
```

The hidden prompt needs a terminal. With none (an agent's shell), write the pasted URL to a file with a file-writing
tool, then `xr auth oauth2 --no-browser --step 2 --auth-url - --output json < redirect-url.txt`, and delete the file.

The two-step shape is the only safe path for agents driving a remote machine. Never `--auth-url` on the command line on
a multi-user host, because the URL contains the authorization code, which shell history will store.

Override the default with `XURL_NO_BROWSER=1` on hosts that should never attempt to open a browser.

Step 1 against an app with no client id answers `reason: "client-credentials-missing"`, exit `2`, with a `select-app`
`next_step` when another registered app has credentials, or a `register-app` `next_step` (a `template`, values from the
user) when none does.

## OAuth1

```bash
op read 'op://<vault>/<item>/token_secret' | xr auth oauth1 \
  --consumer-key "$CONSUMER_KEY" \
  --consumer-secret-file consumer-secret.txt \
  --access-token-file access-token.txt \
  --token-secret-file -
```

All four values are required; a bare `xr auth oauth1` is `invalid-args`, exit `2`, not a prompt. Each of the three
secrets comes from its `-file` flag (a path, or `-` for stdin on one of them) or from the plain flag of the same name
without `-file`.

Tokens persist in `~/.xurl/auth.yml` under the active app. An OAuth2 login wins over OAuth1 on an endpoint that accepts
both; pass `--auth oauth1` to use the OAuth1 pair.

## Bearer (app-only)

```bash
op read 'op://<vault>/<item>/bearer_token' | xr auth app --bearer-token-file -
# or, without storing it:
XURL_BEARER_TOKEN="$(op read op://...)" xr search "rustlang" --auth app
```

For reads, search, streams, and the app-level surface (filtered-stream rules, webhooks). It cannot act as a user: post,
like, follow, and the rest are out. A write verb against an app whose only credential is a Bearer answers
`reason: "auth-method-mismatch"`, exit `2`, with `available_in_app: ["app"]`, the schemes the endpoint accepts in
`supported`, and a `next_step` to get one. Forcing `--auth app` on a read when no bearer is stored answers
`reason: "auth-required"`, exit `77`, with a `fix-input` step whose `template` stores one.

## Multi-app management

```bash
# Register an app. Answers status: "ok" with a sign-in next_step.
op read 'op://<vault>/<item>/client_secret' | xr auth apps add my-app --client-id "$ID" --client-secret-file - --output json

# List, update, remove.
xr auth apps list --output json | jaq -r '.apps[].name'
xr auth apps update my-app --client-secret-file new-client-secret.txt --output json
xr auth apps remove my-app --force --output json      # --force skips the prompt; required without a TTY

# Set default app for new shells.
xr auth default my-app             # by name
xr auth default my-app alice       # app + default user together: one answer, and both are saved or neither
xr auth default                    # interactive picker

# Per-request override (no default change).
xr --app my-app /2/users/me --output json
```

Each app carries its own per-user OAuth2 tokens and its own OAuth1 keys.

The OAuth2 redirect URI is per-app and configurable:

```bash
xr auth apps redirect-uri get my-app --output json              # effective value, its source, and the stored value
xr auth apps redirect-uri set my-app "<URI>" --output json      # must match the app's registered URI in X's developer portal
xr auth apps redirect-uri set my-app ""                         # clear the stored value
```

## Clearing tokens

`xr auth clear` needs a selector; without one it answers `reason: "validation"`, exit `1`. Destructive, so it prompts on
a TTY; pass `--force` when running unattended. On a store it could not load it answers `reason: "token-store"`, exit
`77`, and leaves the file as it was.

```bash
xr auth clear --all --force --output json                       # every credential on the active app
xr auth clear --bearer --force --output json                    # only the bearer
xr auth clear --oauth2-username alice --force --output json     # one OAuth2 user
xr auth clear --oauth1 --force --output json                    # only the OAuth1 token
xr auth clear --all --force --app my-app --output json          # a specific app
```

Use this before re-running a flow when `xr auth status` shows an entry you no longer want.

## Token store

YAML at `~/.xurl/auth.yml`, the file Go `xurl` 1.3.0 and later use, so the two tools share one store (override the path
with `XURL_TOKEN_STORE`). A single-file store at `~/.xurl`, where an older `xr` kept it, is moved into the directory by
the first command that opens it; the move is one-way, and a release from before it cannot read the directory, so upgrade
every copy of `xr` that shares the store. Multi-app, with transparent format migration on every load. Beside each login
the store keeps the X account id it belongs to, which the commands that act as you read in place of asking
`/2/users/me`. Every write is atomic, created `0600`, and serialized across concurrent `xr` processes by an OS file lock
at `<store>.lock` (`~/.xurl/auth.yml.lock`), so two agents refreshing a token at once cannot truncate the store or drop
a rotated refresh token. Don't hand-edit it; use `xr auth ...` commands. If the file is corrupt, `xr auth status`
answers `reason: "token-store"` (exit `77`) naming the path; back it up, move it aside, and run a fresh
`xr auth apps add` + `xr auth oauth2`.

## Where to find scope and grant details

`xr` does not enumerate the X-API-side scope catalog. Scopes change with OAuth2 client configuration in X's developer
portal, and the authoritative list lives at
<https://docs.x.com/fundamentals/authentication/oauth-2-0/authorization-code.md> (append `.md` for agent-friendly
markdown).

A bare `reason: "forbidden"` after a successful auth flow is most often a scope the login lacks, not a `xr` bug: X's 403
for it says only `Forbidden`. Have the user grant the scope in the developer portal, re-run the OAuth2 flow, and re-try.
When X refuses the app itself (a 403 whose body names `client-not-enrolled` or `client-forbidden`), the envelope carries
an `enroll-app` `next_step` whose `docs` URL is the enrollment recipe.

`xr auth oauth2` requests the scopes the `broadcasts` verbs need (`broadcast.read` and `broadcast.write`; the vendored X
API spec agrees). A token enrolled before those scopes were requested does not carry them: `xr broadcasts moderators …`
answers `auth-required` (or a bare `forbidden`) until the user re-runs `xr auth oauth2` for that app, after the app's
developer-portal configuration allows the scopes.
