# Changelog

All notable changes to this project will be documented in this file.

## [0.14.0] - 2027-01-02

### Added

- Add `Client::get_broadcast_cohosts`, which reads the co-hosts of one of the caller's broadcasts as `BroadcastCohost` records, and `Client::invite_broadcast_cohost`, `Client::remove_broadcast_cohost`, and `Client::set_broadcast_cohost_on_air`, which invite a co-host, remove one, and put one on or off air, answering `CohostInvitedResult`, `DeletedResult`, and `CohostOnAirResult`. The endpoint constants are `GET_BROADCAST_COHOSTS`, `INVITE_BROADCAST_COHOST`, `REMOVE_BROADCAST_COHOST`, and `SET_BROADCAST_COHOST_ON_AIR`. by @brettdavies in [#764](https://github.com/brettdavies/xurl-rs/pull/764)

### Changed

- Change `API_SPEC_SHA256` and `API_SPEC_DATE` to follow the vendored spec's new content; `API_SPEC_VERSION` stays 2.175. by @brettdavies in [#764](https://github.com/brettdavies/xurl-rs/pull/764)

### Fixed

- Fix `shortcuts::validate_username` refusing a username of 16 to 20 characters, which the spec's pattern now accepts. by @brettdavies in [#764](https://github.com/brettdavies/xurl-rs/pull/764)

**Full Changelog**: [xdk-rs-v0.13.0...xdk-rs-v0.14.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.13.0...xdk-rs-v0.14.0)

## [0.13.0] - 2026-12-17

### Added

- Add `Error::PostDraftsNotServed { status, body }`, which `get_post_drafts`, `create_post_draft`, and `delete_post_draft` return when X's API answers as one that routes no drafts endpoint: post lookup's 400 refusing `drafts` as the post id, or a 404 with an empty body. `kind()` and `exit_code()` are those of the answer (`invalid-request` and 1, or `not-found` and 4), `next_action()` is `NextAction::WaitForX`, and `docs_url()` names the CLI README section on the drafts endpoints. by @brettdavies in [#763](https://github.com/brettdavies/xurl-rs/pull/763)
- Add `NextAction::WaitForX`: X documents the endpoint and its API does not route it, so neither a change to the request nor another try succeeds until X serves it.

**Full Changelog**: [xdk-rs-v0.12.0...xdk-rs-v0.13.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.12.0...xdk-rs-v0.13.0)

## [0.12.0] - 2026-12-14

### Added

- Add `Client::get_notes_quota`, its `NotesQuota` response type, and `auth_matrix::endpoints::GET_NOTES_QUOTA`. by @brettdavies in [#741](https://github.com/brettdavies/xurl-rs/pull/741)
- Add `media` to the scope names `Auth::with_oauth2_scopes` and `narrow_oauth2_scopes` take.
- Add `Client::thread`, which reads the conversation a post belongs to and returns a `Thread`: the reply tree under the root, depth first; the replies whose parent is not among the posts read; and how far the search got. A request that fails after the given post is read keeps what was already read. `ThreadRead::quote` says what the read could bill before anything is sent. Replies come from the last 7 days. by @brettdavies in [#747](https://github.com/brettdavies/xurl-rs/pull/747)
- Add `xdk::api::pricing` to estimate what requests cost under X's pay-per-use pricing: a client handed a `RequestLog` (`ClientBuilder::request_log`, or `Auth::with_request_log` for a store-backed client) records the billable units of what it sends, `Client::quote`, `Call::quote`, and `MediaUpload::quote` say what a request could bill before it is sent, and `price_units` prices either with a rate card that `load_rate_card` fetches and caches. by @brettdavies in [#749](https://github.com/brettdavies/xurl-rs/pull/749)
- Add included media, polls, and places to `xdk::pricing` estimates, with `PricedLine::unpriced` for a line whose row the card lacks, which a request with no price keeps too, and revalidate the cached rate card with its `ETag`. by @brettdavies in [#752](https://github.com/brettdavies/xurl-rs/pull/752)
- Add `store::AppOwners`, the record of which account owns each app's developer app, kept in `app-owners.yml` beside the token store. Cost estimates apply the Owned Reads price only for that account, to what its posts, mentions, and liked posts include as well, and `PricedRequest::unconfirmed_owner` says when a read of its own data took the normal rate. by @brettdavies in [#753](https://github.com/brettdavies/xurl-rs/pull/753)

### Changed

- Change the vendored X API spec to newer upstream content of 2.175, which adds `meta` to the two bookmark-folder list responses, a `minLength` to the page token of `GET /2/users/{id}/bookmarks/folders/{folder_id}`, and XChat third-party app signature schemas; `API_SPEC_SHA256` and `API_SPEC_DATE` follow. by @brettdavies in [#734](https://github.com/brettdavies/xurl-rs/pull/734)
- Change `get_oauth2_scopes` to list `media` in place of `media.write`, so a sign-in requests `media`, and name `media` on the media endpoints in the auth matrix. by @brettdavies in [#741](https://github.com/brettdavies/xurl-rs/pull/741)

### Deprecated

- Deprecate `media.write` as a scope name; `with_oauth2_scopes` and `narrow_oauth2_scopes` take it as `media`, which covers access to media as well as upload, and `with_oauth2_scopes` emits a warning on `xdk::auth`. by @brettdavies in [#741](https://github.com/brettdavies/xurl-rs/pull/741)

**Full Changelog**: [xdk-rs-v0.11.0...xdk-rs-v0.12.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.11.0...xdk-rs-v0.12.0)

## [0.11.0] - 2026-12-08

### Breaking changes

- Change `Client::add_chat_mute` and `Client::remove_chat_mute` to take `Option<ChatMuteScope>` where they took a broadcast id as `Option<&str>`, so a mute names another host by a live broadcast or by user id, never both. A call that passes `None` compiles unchanged. by @brettdavies in [#709](https://github.com/brettdavies/xurl-rs/pull/709)

  ```rust
  // Before
  client.add_chat_mute(user_id, Some(broadcast_id), until, None);
  client.remove_chat_mute(user_id, Some(broadcast_id));

  // After
  use xdk::api::shortcuts::ChatMuteScope;

  client.add_chat_mute(user_id, Some(ChatMuteScope::Broadcast(broadcast_id)), until, None);
  client.remove_chat_mute(user_id, Some(ChatMuteScope::Broadcast(broadcast_id)));
  ```

### Added

- Add `ChatMuteScope`, whose `Broadcast` variant names the host of a live (`RUNNING`) broadcast and whose `Host` variant names a host by user id, sent as the `host_id` X added to both chat mute requests. by @brettdavies in [#709](https://github.com/brettdavies/xurl-rs/pull/709)
- Add `validate_host_id`, which holds a chat mute's host id to the spec's pattern and answers `invalid-host-id`.

### Changed

- Change the vendored X API spec to the 2026-12-06 upstream content of 2.175, which adds an optional `host_id` to the body of `POST /2/broadcasts/chat/mutes` and to the query of `DELETE /2/broadcasts/chat/mutes/{user_id}`; `API_SPEC_SHA256` and `API_SPEC_DATE` follow. by @brettdavies in [#709](https://github.com/brettdavies/xurl-rs/pull/709)

### Fixed

- Fix RUSTSEC-2026-0649 and RUSTSEC-2026-0650 in the tested dependency set by updating `serde_json` to 1.0.157. The published manifest is unchanged; a crate that depends on `xdk-rs` takes the fix in its own lockfile with `cargo update -p serde_json`. by @brettdavies in [#730](https://github.com/brettdavies/xurl-rs/pull/730)

**Full Changelog**: [xdk-rs-v0.10.0...xdk-rs-v0.11.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.10.0...xdk-rs-v0.11.0)

## [0.10.0] - 2026-12-03

### Breaking changes

- Remove `impl Default for TokenStore`, which opened the store under the home directory without naming it. Call `TokenStore::new()` for that store, or `TokenStore::new_with_path(path)` for one at a path you name: by @brettdavies in [#706](https://github.com/brettdavies/xurl-rs/pull/706)

  ```rust
  // before
  let store = TokenStore::default();

  // after
  let store = TokenStore::new();
  let store = TokenStore::new_with_path("auth.yml");
  ```

### Added

- Add `webhooks::Receiver::close`, which stops the receiver and returns once X's deliveries whose events the caller took have been answered, for a caller that ends its runtime or process next. by @brettdavies in [#647](https://github.com/brettdavies/xurl-rs/pull/647)
- Add `OnTokenRefreshed::on_token_rotated`, a provided method that receives the rotated pair with the refresh token the client spent, so a hook that keeps several logins can write the pair over the one that minted it. The client calls it after every refresh, and its default calls `on_token_refreshed`. by @brettdavies in [#651](https://github.com/brettdavies/xurl-rs/pull/651)

### Changed

- Change `webhooks::Receiver` to answer X's delivery only once `Receiver::next_event` returns its event, and to answer 503 and drop an event the caller has not taken within X's 10-second wait. A caller that awaits slow work, such as a forward, before it takes the next event loses the events behind it. Hand each event to a task or a channel, as the `UrlTarget` example does. by @brettdavies in [#647](https://github.com/brettdavies/xurl-rs/pull/647)
- Change `testing::deliver_signed_sample` to return its status only once the receiver's caller has taken the event, as every delivery to a `webhooks::Receiver` now waits. A test that awaits it before `Receiver::next_event` waits forever. Run it beside the call that takes the event, as its example does.
- Change the vendored X API spec to the 2026-12-02 upstream content of 2.175, which adds two optional pinned-message key fields to the XChat group key rotation bundles and no longer requires `base64_encoded_encrypted_pmk` in them; `API_SPEC_SHA256` and `API_SPEC_DATE` follow, and no shortcut or type changes. by @brettdavies in [#692](https://github.com/brettdavies/xurl-rs/pull/692)
- `Client::stream_request` puts `options.data` on the wire only under POST, PUT, PATCH, and DELETE, the methods `Client::send_request` sends it under; a streamed `GET` carrying data goes out with no body, where it went out with one. by @brettdavies in [#703](https://github.com/brettdavies/xurl-rs/pull/703)

### Fixed

- Fix `Auth`'s OAuth2 refresh storing the rotated pair only after its `/2/users/me` lookup answered, so a process that ended during the lookup lost the login: the pair is now stored before the lookup. by @brettdavies in [#645](https://github.com/brettdavies/xurl-rs/pull/645)
- Fix `TokenStore::new`, `TokenStore::with_credentials`, and `TokenStore::import_from_twurlrc` replacing a stored bearer token with the `.twurlrc` one: the import now fills only a bearer the app does not hold. by @brettdavies in [#646](https://github.com/brettdavies/xurl-rs/pull/646)
- Fix `webhooks::Receiver` answering X's delivery with 200 before the caller took the event: the answer now waits for `Receiver::next_event` to return it, and an event the caller does not take in time is answered 503. by @brettdavies in [#647](https://github.com/brettdavies/xurl-rs/pull/647)
- Fix `Client::upload_media` sending APPEND segments that disagree with the size INIT declared when the file changed size during the upload: it now returns `Error::Io` before FINALIZE. by @brettdavies in [#648](https://github.com/brettdavies/xurl-rs/pull/648)
- Fix the token store's refresh hook (`TokenStore`, `TokenStore::refresh_hook_for`) writing the pair a client rotated over another login, or bringing back a cleared one: another app's login after the default app changed, or the default user's cleared login. It now writes only over the login that holds the spent refresh token, and refuses with `Error::TokenStore` when no login in the app holds it, an app with no OAuth2 login included. by @brettdavies in [#651](https://github.com/brettdavies/xurl-rs/pull/651)
- Fix `TokenStore` replacing a stored app named `default`, with its client and logins, when it writes to the default app while the store's `default_app` names no app.
- Fix a refresh through an `Auth` with no app name leaving the rotated pair unsaved when another process makes a second app the default during the grant; the pair is now stored in the app the login was read from. by @brettdavies in [#653](https://github.com/brettdavies/xurl-rs/pull/653)
- Fix a lost write: a `TokenStore` opened at the single-file path or its `.migrating` path, after a move into the directory layout took the file away, now refuses to save with an `Error::TokenStore` that names where the store is, instead of writing a file no later call reads. by @brettdavies in [#659](https://github.com/brettdavies/xurl-rs/pull/659)
- Fix `adopt_directory_layout` moving the token store while a refresh through `~/.xurl` or a stranded `~/.xurl.migrating` had its grant out, which sent one refresh token in two grants or lost the rotated pair: the move now takes each path's refresh lock before its store lock and holds them until the file is in the directory or kept as a backup. by @brettdavies in [#661](https://github.com/brettdavies/xurl-rs/pull/661)
- Fix `adopt_directory_layout` leaving the pending sign-in state behind when a move died after renaming the store, so `run_remote_step2` found no flow; the next call carries it, never over state saved since. by @brettdavies in [#666](https://github.com/brettdavies/xurl-rs/pull/666)
- Fix `Auth::remote_oauth2_step2` and the browser sign-in spending the code on tokens the store then refused, when `adopt_directory_layout` moved the store during the exchange: the exchange holds the store's refresh lock, and the move waits for it. by @brettdavies in [#670](https://github.com/brettdavies/xurl-rs/pull/670)
- Fix `Auth::remote_oauth2_step2` and the browser sign-in, on an `Auth` with no app named, storing the login under the store's default at the save rather than the app the `Auth` took its client from. by @brettdavies in [#671](https://github.com/brettdavies/xurl-rs/pull/671)
- Fix `build_oauth1_header` and `build_oauth1_header_with_nonce_ts` for a URL whose port is not the scheme's default, whose query repeats a name, or whose query carries a percent-escape that is not UTF-8: the port is part of the signed URL, every value of a repeated name signs, the query's bytes sign as the bytes they are, and the parameters sort by encoded name and then encoded value. An additional parameter with the name of a query parameter signs beside it, and a query or additional parameter named like one the signer adds (`oauth_consumer_key`, `oauth_nonce`, `oauth_signature_method`, `oauth_timestamp`, `oauth_token`, `oauth_version`) signs beside the signer's value, where the signer's value replaced it. by @brettdavies in [#697](https://github.com/brettdavies/xurl-rs/pull/697)
- Fix `auth::pending::load` on non-Unix targets to return `Error::Io` (`exit_code()` 5) where it returned the `Error::Auth` with `PENDING_NOT_FOUND` (77), when the pending file's metadata cannot be read for a reason other than the file being missing. by @brettdavies in [#698](https://github.com/brettdavies/xurl-rs/pull/698)
- Fix `Client::send_request`, `Client::stream_request`, and `Client::get_auth_header_public` under `OAuth1` for a body that goes out as `application/x-www-form-urlencoded`, under the caller's own `Content-Type` or the default for a body that is not JSON: the signature covers the body's parameters. `build_oauth1_header` and `build_oauth1_header_with_nonce_ts` leave an `oauth_signature` pair in the query or the additional parameters out of the base string. by @brettdavies in [#703](https://github.com/brettdavies/xurl-rs/pull/703)

### Documentation

- Document that an in-code `OAuth2Credential` copied from a stored login shares that login's single-use refresh token, so only one client can refresh it, and that a client built over the token store shares the login with `xr`. by @brettdavies in [#655](https://github.com/brettdavies/xurl-rs/pull/655)

**Full Changelog**: [xdk-rs-v0.9.1...xdk-rs-v0.10.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.9.1...xdk-rs-v0.10.0)

## [0.9.1] - 2026-11-26

### Changed

- Change the vendored X API spec to the 2026-11-25 upstream content of 2.175, which adds and moves XChat operations; `API_SPEC_SHA256` and `API_SPEC_DATE` follow, and no shortcut or type changes. by @brettdavies in [#638](https://github.com/brettdavies/xurl-rs/pull/638)

**Full Changelog**: [xdk-rs-v0.9.0...xdk-rs-v0.9.1](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.9.0...xdk-rs-v0.9.1)

## [0.9.0] - 2026-11-25

### Breaking changes

- Change `TokenStore::resolve_app_mut` to return `Result<&mut App>`. A name the store does not hold is refused with `Error::AppNotFound` and creates nothing; it used to return the default app, and to create it when the store held none. The empty name is still the default app. by @brettdavies in [#610](https://github.com/brettdavies/xurl-rs/pull/610)

  ```rust
  // Before
  let app = store.resolve_app_mut(name);
  app.redirect_uri = uri.to_string();

  // After
  let app = store.resolve_app_mut(name)?;
  app.redirect_uri = uri.to_string();
  ```
- Change the OAuth2 code exchange and refresh to return `Error::TokenEndpointUnexpected { status, body }` for a token endpoint answer that carries no OAuth error code and has no reading of its own (a 400 or a 401 with no code among the six, a 3xx, or a status such as 418). Only a JSON `error` among the six RFC 6749 section 5.2 codes returns `Error::Auth`. A 403 is still `Error::TokenEndpointForbidden`, and a 404, a 408, a 429, and a 5xx are still `Error::Api`. by @brettdavies in [#613](https://github.com/brettdavies/xurl-rs/pull/613)

  ```rust
  // Before
  match client.get_me().send().await {
      Err(Error::Auth { .. }) => sign_in_again(),
      Err(Error::Api { status, .. }) => report(status),
      other => other.map(drop).unwrap_or(()),
  }

  // After
  match client.get_me().send().await {
      Err(Error::Auth { .. }) => sign_in_again(),
      Err(Error::TokenEndpointUnexpected { status, .. }) => check_token_url_and_proxy(status),
      Err(Error::Api { status, .. }) => report(status),
      other => other.map(drop).unwrap_or(()),
  }
  ```

### Added

- Add `Client::update_broadcast` with `BroadcastChanges` and `BroadcastUpdated`, and `Client::get_trend_locations` with `TrendLocation`. by @brettdavies in [#583](https://github.com/brettdavies/xurl-rs/pull/583)
- Add `Client::create_post_draft`, `get_post_drafts`, and `delete_post_draft`, with `PostDraft`, `PostDraftCreated`, `PostDraftMedia`, `PostDraftReply`, `PostDraftThreadPost`, and `validate_draft_id`.
- Add the app-only bearer token to the credentials `Client::search_users` accepts.
- Add `Error::AppNotFound { name, held }` for an app name the store does not hold, and `Auth::refuse_if_app_missing`. Store operations return the variant where they returned `Error::TokenStore` with the same message, and a request through a `Client` returns it before it is sent. by @brettdavies in [#602](https://github.com/brettdavies/xurl-rs/pull/602)

### Changed

- Change `API_SPEC_VERSION`, `API_SPEC_SHA256`, and `API_SPEC_DATE` to follow upstream 2.175. by @brettdavies in [#583](https://github.com/brettdavies/xurl-rs/pull/583)

### Fixed

- Fix `TokenStore::resolve_app` and the readers built on it, `Auth::with_app_name`, `Auth::has_oauth2_token`, and `SigningSecrets::for_app` returning the default app's data for a name the store does not hold. They return an app with no credentials. by @brettdavies in [#602](https://github.com/brettdavies/xurl-rs/pull/602)
- Fix the page `Error::docs_url()` names for a 403 `client-not-enrolled`: the repository README's "X Platform Enrollment" section covered one cause, and now covers both the app that is not enrolled in a package and the endpoint that needs a higher X access level. by @brettdavies in [#603](https://github.com/brettdavies/xurl-rs/pull/603)
- Fix the description of `NextAction::EnrollApp`, which said X refused the app and to enroll it; it now names both causes.
- Fix `Auth::remote_oauth2_step1` saving an empty `app_name` in the pending flow when the `Auth` names no app; it saves the store's active app. by @brettdavies in [#606](https://github.com/brettdavies/xurl-rs/pull/606)
- Fix the OAuth2 code exchange and refresh following a redirect from the token URL, which sent the grant to the host the redirect named. A 3xx from the token URL is now an `Error::Api` with that status. by @brettdavies in [#607](https://github.com/brettdavies/xurl-rs/pull/607)
- Fix `Auth::has_oauth2_token` looking a named login up in the default app. It reads the app the `Auth` names, so an app that holds no login no longer answers true for a login only the default app holds. `Auth::get_oauth2_header` reads it too, and its answer for that case does not change. by @brettdavies in [#610](https://github.com/brettdavies/xurl-rs/pull/610)
- Fix `xdk::auth::pending::save` to refuse a directory at the pending path with an `Error::Io` that names it, in place of the operating system's bare "Is a directory". by @brettdavies in [#617](https://github.com/brettdavies/xurl-rs/pull/617)
- Fix the error for an authorization URL no URL can be built from to be `Error::InvalidUrl`, as the token URL's is, in place of `Error::Auth`. Its message starts with the new constant `xdk::error::AUTH_URL_UNUSABLE`, then the quoted URL.
- Fix RUSTSEC-2026-0592 in the tested dependency set by updating url to 2.5.9. The published manifest is unchanged; an embedder's own lockfile takes the fix with `cargo update -p url`. by @brettdavies in [#618](https://github.com/brettdavies/xurl-rs/pull/618)
- Fix `validate_webhook_url` to return `webhook-url-has-credentials` for a URL that carries a username or password, and to read the authority as a URL parser does, so `webhook-url-has-port` covers a port written after extra slashes or a tab and a backslash ends the authority. by @brettdavies in [#620](https://github.com/brettdavies/xurl-rs/pull/620)

**Full Changelog**: [xdk-rs-v0.8.0...xdk-rs-v0.9.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.8.0...xdk-rs-v0.9.0)

## [0.8.0] - 2026-11-21

### Added

- Add `shortcuts::validate_source_id`, which checks a stream source id is 1 to 19 digits before a request goes out. by @brettdavies in [#594](https://github.com/brettdavies/xurl-rs/pull/594)

### Fixed

- Fix auto-detect ignoring `RequestOptions::username`: a request that names a login is served by that login's OAuth2 token, or by a bearer token on an endpoint that accepts no OAuth2, and otherwise fails with `Error::Auth` for the missing OAuth2 token. `Client::auth_preflight` reports the same choice. by @brettdavies in [#592](https://github.com/brettdavies/xurl-rs/pull/592)

**Full Changelog**: [xdk-rs-v0.7.0...xdk-rs-v0.8.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.7.0...xdk-rs-v0.8.0)

## [0.7.0] - 2026-11-13

### Added

- Add `PostClip`, `Client::create_clip_post`, and `validate_post_clip`, which send and check a post that shares a clip of another post's video, with `validate_clip_post_id` for the source post's id. by @brettdavies in [#563](https://github.com/brettdavies/xurl-rs/pull/563)
- `NO_OAUTH1_TOKEN` and `NO_BEARER_TOKEN`, the messages of a missing OAuth1 and a missing bearer token, beside `NO_OAUTH2_TOKEN`. by @brettdavies in [#570](https://github.com/brettdavies/xurl-rs/pull/570)

### Changed

- Change `API_SPEC_SHA256` and `API_SPEC_DATE` to follow the refreshed vendored spec, which adds the clip object on post creation. by @brettdavies in [#563](https://github.com/brettdavies/xurl-rs/pull/563)
- `Error::next_action()` returns `NextAction::FixInput` for an `Error::TokenStore` that names an app name the store already holds or a login the app does not hold, and `Error::docs_url()` returns the page on writing the store for an `Error::Io` from a lock file or a store save that the directory or the file system refuses; both returned `None` for these. by @brettdavies in [#570](https://github.com/brettdavies/xurl-rs/pull/570)
- Change `shortcuts::validate_post_id` to return `Err("invalid-post-id")` for a value that is neither digits nor a post URL, where it returned `Ok(())` for any non-empty string. by @brettdavies in [#572](https://github.com/brettdavies/xurl-rs/pull/572)

### Fixed

- Fix `TokenStore::rehearse` leaving `save_locked`, `save_to_file`, and `update_at` free to write: each returns `Error::Internal` while a rehearsal runs. by @brettdavies in [#572](https://github.com/brettdavies/xurl-rs/pull/572)
- Fix the store mutators that name an app or a login answering "the store holds no app named" for a store that could not be loaded: they refuse it first, naming the file.
- Fix the `Error::Io` for a store write whose temp file cannot be created dropping the OS error code: `raw_os_error()` is reachable by walking `source()`.

### Documentation

- Describe in the `Call::auth_preflight` section of the README what the call returns, as the rustdoc on `Client::auth_preflight` does: the mismatch, `Error::Auth`, and the refresh errors an expired token meets, and `None` for a request with no credential attached. by @brettdavies in [#570](https://github.com/brettdavies/xurl-rs/pull/570)

**Full Changelog**: [xdk-rs-v0.6.0...xdk-rs-v0.7.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.6.0...xdk-rs-v0.7.0)

## [0.6.0] - 2026-11-11

### Breaking changes

- Change a `TokenStore` write whose directory cannot be created to return `Error::Io`, naming the directory, where it returned `Error::TokenStore`. Its `exit_code()` is 5 where it was 77, and `Error::docs_url()` names the page on an unwritable store for it. by @brettdavies in [#564](https://github.com/brettdavies/xurl-rs/pull/564)

  ```rust
  // Before: the store's directory cannot be created
  let err = store.save_bearer_token_for_app("work", token).unwrap_err();
  assert!(matches!(err, xdk::Error::TokenStore { .. }));

  // After
  let err = store.save_bearer_token_for_app("work", token).unwrap_err();
  assert!(matches!(err, xdk::Error::Io { .. }));
  assert_eq!(err.exit_code(), 5);
  ```
- Change `Client::auth_preflight` to return the store's refusal for an expired OAuth2 token from a token store that does not load (`Error::TokenStore`) or cannot be written (`Error::Io`), the check its refresh makes before the grant, where it returned the credential with `token_expired: true`. A caller that reads any error as "no credential" now meets the refusal there. by @brettdavies in [#566](https://github.com/brettdavies/xurl-rs/pull/566)

  ```rust
  // Before: an expired token in a store that cannot be written
  let found = client.auth_preflight(&options).await?;
  assert!(found.is_some_and(|f| f.token_expired));

  // After: the refresh's own refusal, before any request
  let err = client.auth_preflight(&options).await.unwrap_err();
  assert!(matches!(err, xdk::Error::Io { .. }));
  ```

### Changed

- Change the vendored X API spec to the 2026-11-10 content of upstream 2.174, which widens Space ids to 24 characters and the user search query to letters and digits in any language, and adds `user_id` to X Chat public keys. `API_SPEC_SHA256` and `API_SPEC_DATE` follow. by @brettdavies in [#552](https://github.com/brettdavies/xurl-rs/pull/552)
- `Error::next_action()` returns `NextAction::FixInput` for the `Error::TokenStore` of an app name the store does not hold, as `xr` renders it. by @brettdavies in [#565](https://github.com/brettdavies/xurl-rs/pull/565)

### Fixed

- Fix `validate_space_id` and `validate_space_ids` refusing Space ids of 14 to 24 letters or digits, which the spec now allows. by @brettdavies in [#552](https://github.com/brettdavies/xurl-rs/pull/552)
- Fix `validate_user_search_query` refusing queries the spec now allows: up to `USER_SEARCH_QUERY_MAX_CHARS` characters, each a letter, mark, or digit in any script, a space separator, or one of `_ ' ’ . @ & " -`.
- Fix an `OAuth2` refresh that saved its new pair over a login another process stored or cleared in the same slot during the grant, and a `/2/users/me` answer recorded on a token that replaced the one its request went out with. Each write now lands only while the slot still holds the token it came from. by @brettdavies in [#555](https://github.com/brettdavies/xurl-rs/pull/555)
- Fix `refresh_oauth2_token`, `oauth2_flow`, and `remote_oauth2_step2` sending their grant when the store file exists but cannot be loaded: each now returns `Error::TokenStore` before the refresh token or authorization code is sent, and `check_remote_oauth2_step2` names the same refusal. by @brettdavies in [#556](https://github.com/brettdavies/xurl-rs/pull/556)
- Fix a `TokenStore` reload keeping the earlier view's apps when the file holds none, was deleted, or no longer parses, which let the next write put removed apps and their credentials back. A view now holds exactly the file's apps, except that a file with nothing but whitespace in it leaves the view as it was, so an app placed in a `TokenStore`'s `apps` without being written (a struct literal, or a direct insert) no longer survives the store's next write; add apps through `add_app`. by @brettdavies in [#558](https://github.com/brettdavies/xurl-rs/pull/558)
- Fix `locate_store` answering with the empty `<dir>/auth.yml` while an interrupted move had left the store at `<dir>.migrating`, which let a write create a new store and the next `adopt_directory_layout` rename the real one to `.bak`. It now returns the stranded file until the move finishes, when the current user owns it and no one else may write it, and a `tracing` warning on `xdk::store` names a stranded store whenever one is renamed to `.bak`. by @brettdavies in [#559](https://github.com/brettdavies/xurl-rs/pull/559)
- Fix `StreamLines` yielding the part of a line received before a broken connection as a line after it reports the error. The stream now ends at its error. by @brettdavies in [#560](https://github.com/brettdavies/xurl-rs/pull/560)
- Fix `pending::load` failing with `Error::Io` on a saved flow that is not UTF-8. It now returns the `PendingStateInvalid` refusal a flow that does not parse gets, naming the file and the offset of the first byte that is not UTF-8. by @brettdavies in [#561](https://github.com/brettdavies/xurl-rs/pull/561)
- Fix `Auth::oauth2_flow`, `Auth::remote_oauth2_step1`, and `run_oauth2_flow` asking for consent on a token store that cannot be loaded or written: they now return the store's refusal before the authorize URL is built, the listener binds, or the flow is saved. A store that cannot be written is `Error::Io`. by @brettdavies in [#564](https://github.com/brettdavies/xurl-rs/pull/564)
- Fix `refresh_oauth2_token` sending the refresh grant when the token store cannot be written, which spent the refresh token on a pair it could not save. It now returns the store's refusal before the grant.
- Fix `TokenStore::save_bearer_token_for_app`, `save_oauth2_token_for_app`, `save_oauth2_token_unnamed_for_app`, and `save_oauth1_tokens_for_app` writing to the default app when the named app is not in the store as re-read under its lock: they now return `Error::TokenStore`. An empty app name still writes to the default app. The store's refresh hook (`TokenStore::refresh_hook_for`) saves through the same check, so a refresh for an app removed meanwhile is refused rather than written to the default app. by @brettdavies in [#565](https://github.com/brettdavies/xurl-rs/pull/565)
- Fix `Auth::oauth2_flow`, `Auth::remote_oauth2_step1`, and the code exchange running for an app name the store does not hold: they return `Error::TokenStore` before the authorize URL is built, and the exchange returns it before the code is sent.
- Fix a `TokenStore` save that could not write its file returning an `Error::Io` whose message named neither the file nor its directory. by @brettdavies in [#566](https://github.com/brettdavies/xurl-rs/pull/566)

**Full Changelog**: [xdk-rs-v0.5.2...xdk-rs-v0.6.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.5.2...xdk-rs-v0.6.0)

## [0.5.2] - 2026-11-09

### Changed

- Change the vendored X API spec to the 2026-11-09 content of upstream 2.174, which removes the `header-three` article block type. `API_SPEC_SHA256` and `API_SPEC_DATE` follow. by @brettdavies in [#547](https://github.com/brettdavies/xurl-rs/pull/547)

### Fixed

- Fix `article_blocks` producing a `header-three` block for a `### ` line, a type X's Articles API no longer lists. The line now becomes `header-two`. by @brettdavies in [#547](https://github.com/brettdavies/xurl-rs/pull/547)

**Full Changelog**: [xdk-rs-v0.5.1...xdk-rs-v0.5.2](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.5.1...xdk-rs-v0.5.2)

## [0.5.1] - 2026-11-08

### Changed

- Change the vendored X API spec to the 2026-11-08 content of upstream 2.174, which adds `cta_url_click_count`, `cta_watch_click_count`, and `watch_time_ms` to a media's `organic_metrics` (read into `Media.extra` when a request asks for it). `API_SPEC_SHA256` and `API_SPEC_DATE` follow. by @brettdavies in [#539](https://github.com/brettdavies/xurl-rs/pull/539)

**Full Changelog**: [xdk-rs-v0.5.0...xdk-rs-v0.5.1](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.5.0...xdk-rs-v0.5.1)

## [0.5.0] - 2026-11-07

### Breaking changes

- Remove `StreamSource::stream_key`. X no longer answers the key when a source is listed, read, or renamed, so `get_stream_sources`, `get_stream_source`, and `rename_stream_source` return sources without it. by @brettdavies in [#523](https://github.com/brettdavies/xurl-rs/pull/523)

  ```rust
  // Before
  let sources = client.get_stream_sources().send().await?;
  let key: Option<&String> = sources.data[0].stream_key.as_ref();

  // After: the answer carries no key. `get_stream_source_key` reads it.
  let sources = client.get_stream_sources().send().await?;
  let key = client.get_stream_source_key(&sources.data[0].id).send().await?.data.stream_key;
  ```
- Change `Client::create_stream_source` to return `ApiResponse<StreamSourceCreated>`, whose `stream_key` is a `String`, so an answer without one does not decode.

  ```rust
  // Before
  let created = client.create_stream_source("Studio A", "us-east-1").send().await?;
  let key: Option<String> = created.data.stream_key;

  // After
  let created = client.create_stream_source("Studio A", "us-east-1").send().await?;
  let key: String = created.data.stream_key;
  ```

### Added

- Add `error::REDIRECT_MISSING_STATE`, `REDIRECT_STATE_MISMATCH`, and `REDIRECT_MISSING_CODE`, the messages of the `Error::Auth` a headless step 2 returns when it refuses its redirect URL. by @brettdavies in [#515](https://github.com/brettdavies/xurl-rs/pull/515)
- Add `error::PENDING_NOT_FOUND` and `PENDING_EXPIRED`, the messages of the `Error::Auth` a headless step 2 returns when no live flow is saved, and `PENDING_APP_MISMATCH`, `PENDING_SCOPE_MISMATCH`, and `REDIRECT_INVALID_URL`, the start of the message when the saved flow belongs to another client, names other scopes, or the redirect URL does not parse. by @brettdavies in [#517](https://github.com/brettdavies/xurl-rs/pull/517)
- Add `error::PENDING_PERMISSIONS`, `PENDING_INVALID`, `TOKEN_EXCHANGE_CLIENT_REFUSED`, `TOKEN_EXCHANGE_CODE_REFUSED`, and `TOKEN_EXCHANGE_NO_TOKEN`, the start of the message of the `Error::Auth` a sign-in returns when its pending file cannot be read or its token exchange fails. by @brettdavies in [#521](https://github.com/brettdavies/xurl-rs/pull/521)
- Add `Client::get_stream_source_key`, which reads a stream source's key from `GET /2/sources/{id}/stream_key`, and `StreamSourceKey`, its response. `Debug` for `StreamSourceKey` and `StreamSourceCreated` prints the key as redacted. by @brettdavies in [#523](https://github.com/brettdavies/xurl-rs/pull/523)
- Add `error::REFRESH_CLIENT_REFUSED`, `REFRESH_TOKEN_REFUSED`, and `REFRESH_NO_TOKEN`, the start of the message of the `Error::Auth` a refresh returns when the token endpoint refuses the client or the refresh token, or answers with no access token, and `error::TOKEN_URL_UNUSABLE`, the start of the message of the `Error::InvalidUrl` for a token URL no request can go to. by @brettdavies in [#526](https://github.com/brettdavies/xurl-rs/pull/526)
- Add `Error::TokenEndpointForbidden`, the error for a 403 from the `OAuth2` token endpoint that is no OAuth refusal, with `kind()` `forbidden`, `next_action()` `FixInput`, and `docs_url()` on the README section about the token endpoint, `TOKEN_URL`, and proxies. by @brettdavies in [#530](https://github.com/brettdavies/xurl-rs/pull/530)

### Changed

- Raise the minimum supported Rust version to 1.96.0, the toolchain the repository pins. by @brettdavies in [#470](https://github.com/brettdavies/xurl-rs/pull/470)
- Change the pre-1.0 version rule: an addition now moves the middle number, as a break does (`0.4.x` to `0.5.0`), so a `^0.4` requirement receives only fixes until it opts in to new API.
- Change the vendored X API spec to the 2026-11-05 content of upstream 2.173, which adds `GET /2/sources/{id}/stream_key` and takes `stream_key` out of the answers that list, read, and rename a source. `API_SPEC_SHA256` and `API_SPEC_DATE` follow. by @brettdavies in [#523](https://github.com/brettdavies/xurl-rs/pull/523)
- Change the vendored X API spec to upstream 2.174, which adds `POST /2/broadcasts`. `API_SPEC_VERSION`, `API_SPEC_SHA256`, and `API_SPEC_DATE` follow. by @brettdavies in [#532](https://github.com/brettdavies/xurl-rs/pull/532)

### Fixed

- Fix `webhooks::Receiver` cancelling the `CancellationToken` given to `Receiver::bind` when it drops: it stops on a child of that token, so a token shared with a signal handler or other work stays as the caller left it. Cancelling the token still stops the receiver. by @brettdavies in [#497](https://github.com/brettdavies/xurl-rs/pull/497)
- Fix a token exchange answered with a 5xx and a body that is not JSON reporting a decode failure. by @brettdavies in [#521](https://github.com/brettdavies/xurl-rs/pull/521)
- Fix a token exchange X did not process returning `Error::Auth`. No answer returns `Error::Http`, a 5xx or a 429 returns `Error::Api`, and a token URL no request can go to returns `Error::InvalidUrl`, so `kind()`, `exit_code()`, and `next_action()` say what happened. `Auth::oauth2_flow` and `Auth::remote_oauth2_step2` document each. by @brettdavies in [#525](https://github.com/brettdavies/xurl-rs/pull/525)
- Fix a token refresh returning `Error::Auth` for every failure. No answer returns `Error::Http`, a 5xx or a 429 returns `Error::Api`, and a token URL no request can go to returns `Error::InvalidUrl`, and a refused refresh token no longer reports a missing access token. A refresh answered with a 5xx or a 429 also emits an `xdk::auth` warning naming the refresh. `oauth2::refresh_oauth2_token` documents each. by @brettdavies in [#526](https://github.com/brettdavies/xurl-rs/pull/526)
- Fix the token exchange and a token refresh returning `Error::Auth` for a failure status that is no OAuth refusal. A status other than a 400 or a 401, whose body is not JSON with a string `error`, returns the `Error::Api` any request gets, or `Error::TokenEndpointForbidden` for a 403. Both grants log an `xdk::auth` warning that names the token endpoint and the status. by @brettdavies in [#530](https://github.com/brettdavies/xurl-rs/pull/530)
- Fix `Error::next_action` returning `ReportIssue` for a 408: it returns `Retry`, and `Error::docs_url` returns the response-code reference.
- Fix the `PendingStateInvalid` message of a saved sign-in file that does not parse, and the error of a failed `TokenStore::import_from_twurlrc`, quoting a crop of the file. Each message now names the file and the line and column where parsing stopped, and the error's `source()` and `Debug` no longer carry a crop of it. The error variants, `kind()`, `exit_code()`, and `next_action()` are unchanged, and `source()` is still the YAML parse error. by @brettdavies in [#534](https://github.com/brettdavies/xurl-rs/pull/534)

### Documentation

- Describe `NextAction::ResumeWait` as a wait on the processing of an upload that ended before X reported a final state, with the upload intact, rather than only a wait whose deadline passed. by @brettdavies in [#524](https://github.com/brettdavies/xurl-rs/pull/524)
- Correct the `TokenStore::with_credentials` and `TokenStore::new_with_credentials_and_path` docs: loading a legacy-format file rewrites it once as the current YAML. by @brettdavies in [#534](https://github.com/brettdavies/xurl-rs/pull/534)

**Full Changelog**: [xdk-rs-v0.4.2...xdk-rs-v0.5.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.4.2...xdk-rs-v0.5.0)

## [0.4.2] - 2026-11-03

### Added

- Add `error::CALLBACK_INVALID_STATE`, `CALLBACK_EMPTY_CODE`, `CALLBACK_TIMED_OUT`, and `BROWSER_OPEN_FAILED`, the messages of the `Error::Auth` an interactive sign-in returns when its callback is refused or never arrives, or when the browser cannot be opened, and `CALLBACK_PROVIDER_REFUSED`, the start of the message of a sign-in the authorization server refused. by @brettdavies in [#480](https://github.com/brettdavies/xurl-rs/pull/480)

### Changed

- Change the vendored X API spec to the 2026-11-03 content of upstream 2.173, which adds `receives_your_chat` to the user object (read into `User.extra` when a request asks for it) and a plaintext `content` body to the Chat send-message request. `API_SPEC_SHA256` and `API_SPEC_DATE` follow. by @brettdavies in [#474](https://github.com/brettdavies/xurl-rs/pull/474)

### Fixed

- Fix `POST_MEDIA_MAX`, and with it `validate_media_attachments`, holding a post to 4 media. X takes up to 20. by @brettdavies in [#474](https://github.com/brettdavies/xurl-rs/pull/474)
- Fix `auth::callback::wait_for_callback_with` and `wait_for_callback_on` comparing the callback's `state` without decoding it: they decode `code` and `state` as form-urlencoded, as `run_remote_step2` does, and both sign-in flows generate `state` in the URL-safe base64 alphabet without padding, so no character of it is encoded. by @brettdavies in [#480](https://github.com/brettdavies/xurl-rs/pull/480)
- Fix `wait_for_callback_with`, `wait_for_callback_on`, `run_oauth2_flow`, and `run_oauth2_flow_on` cancelling the caller's `CancellationToken` when they end: they stop on a child of it, so a token shared with a signal handler or other work stays as the caller left it.
- Fix the callback listener and `run_remote_step2` ignoring the `error` a redirect carries: a denied consent returns an `Error::Auth` whose message starts with `error::CALLBACK_PROVIDER_REFUSED` and names `error` and `error_description`, where it used to read as a missing code.
- Fix the callback listener answering one connection at a time, which let a connection that sends nothing hold up the redirect: each connection is answered on its own task.

### Documentation

- Remove the claim from `StreamSource::is_stream_active` that publishing a broadcast needs it; X no longer states it. by @brettdavies in [#474](https://github.com/brettdavies/xurl-rs/pull/474)

**Full Changelog**: [xdk-rs-v0.4.1...xdk-rs-v0.4.2](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.4.1...xdk-rs-v0.4.2)

## [0.4.1] - 2026-11-02

### Changed

- Change the vendored X API spec to the 2026-10-31 upstream content of 2.173, which lets `POST /2/bots` and `POST /2/bots/{id}/token` take an OAuth 2.0 user token, lets three broadcast request fields take strings and integers, and lets `GET /2/users/{id}/broadcasts` take an empty `pagination_token`. `API_SPEC_SHA256` and `API_SPEC_DATE` follow; no typed response or shortcut changes. by @brettdavies in [#466](https://github.com/brettdavies/xurl-rs/pull/466)

### Fixed

- Fix the OAuth2 callback listener (`auth::callback::wait_for_callback_with` and `wait_for_callback_on`) closing a connection without an answer when the request arrives after the connection is accepted, which `tokio` 1.54 and later make common, and failing with `invalid state parameter` when a request arrives in more than one piece. by @brettdavies in [#473](https://github.com/brettdavies/xurl-rs/pull/473)

**Full Changelog**: [xdk-rs-v0.4.0...xdk-rs-v0.4.1](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.4.0...xdk-rs-v0.4.1)

## [0.4.0] - 2026-10-30

### Breaking changes

- Change the stream-source shortcuts to the shape X now answers with. `get_stream_sources` returns `ApiResponse<Vec<StreamSource>>`, and `create_stream_source`, `get_stream_source`, and `rename_stream_source` return `ApiResponse<StreamSource>`; `StreamSources` and `StreamSourceResult` are removed. `StreamSource` drops `rtmp_region`, `rtmp_stream_key`, `creation_time`, and `owner_id` for `region`, `stream_key`, and `created_at_ms`, and `StreamSourceDeleted` gains `deleted`. by @brettdavies in [#409](https://github.com/brettdavies/xurl-rs/pull/409)

  ```rust
  // Before
  let list = client.get_stream_sources().send().await?;
  for source in &list.data.sources {
      println!("{} {:?}", source.id, source.rtmp_stream_key);
  }

  // After
  let list = client.get_stream_sources().send().await?;
  for source in &list.data {
      println!("{} {:?}", source.id, source.stream_key);
  }
  ```
- Change `Error::Validation(String)` to `Error::Validation { rule: &'static str, value: Option<String> }`: the kebab-case code of the input rule that failed and the offending input, with no prose. `Error::validation` takes `&'static str`, and `Display` is the rule with the value after a colon. by @brettdavies in [#450](https://github.com/brettdavies/xurl-rs/pull/450)

  ```rust
  // 0.3.0
  match error {
      Error::Validation(message) => eprintln!("{message}"),
      other => eprintln!("{other}"),
  }

  // 0.4.0
  match error {
      Error::Validation { rule, value } => eprintln!("{rule}: {value:?}"),
      other => eprintln!("{other}"),
  }
  ```

### Added

- Add `get_chat_mutes`, `add_chat_mute`, and `remove_chat_mute` on `Client`, with the `ChatMute` response type. by @brettdavies in [#409](https://github.com/brettdavies/xurl-rs/pull/409)
- Add `end_broadcast` and `delete_broadcast` on `Client`, with the `BroadcastEnded` response type, and `get_region`, which returns the bare `IngestRegion`.
- Add `Error::validation_of(rule, value)`, for a refusal that names its offending input. by @brettdavies in [#450](https://github.com/brettdavies/xurl-rs/pull/450)
- Add `Error::MediaProcessingFailed { media_id, detail }` (`kind()` `invalid-request`) for a job X refused after processing, and `Error::AccountNotFound { account }` (`not-found`, exit 4) for a handle a lookup found no account for.
- Add `auth::callback::wait_for_callback_on` and `auth::oauth2::run_oauth2_flow_on`, which serve the OAuth2 callback on a listener the caller has already bound instead of binding the redirect URI's port: for a socket bound before privileges drop, handed over by a service manager, or bound by a test. A listener on a port other than the redirect URI's is refused before anything is served. by @brettdavies in [#455](https://github.com/brettdavies/xurl-rs/pull/455)

### Changed

- Change the vendored X API spec to upstream 2.173. `API_SPEC_SHA256` and `API_SPEC_DATE` follow. by @brettdavies in [#409](https://github.com/brettdavies/xurl-rs/pull/409)
- Change a 200 with `errors` and no `data` from `Validation` to `Error::Api { status: 200, .. }`, classified by X's problem `type`: `not-found`, `forbidden`, or `invalid-request`. A lookup by handle (`lookup_user`, `lookup_users_by_username`) that X answers this way with `resource-not-found` is `Error::AccountNotFound` naming the first handle. by @brettdavies in [#450](https://github.com/brettdavies/xurl-rs/pull/450)
- Change `Receiver::bind` and `SignedSample::new` with no secret to rule `no-signing-secret`, and the receiver's CRC answer with no secret, which `bind` already refuses, to `Internal`.

### Fixed

- Fix the `io` error `read_checkpoint` returns for a file that is not a checkpoint to name the shape a checkpoint holds, `{"last_event_at": <Unix seconds>}`. by @brettdavies in [#443](https://github.com/brettdavies/xurl-rs/pull/443)

**Full Changelog**: [xdk-rs-v0.3.0...xdk-rs-v0.4.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.3.0...xdk-rs-v0.4.0)

## [0.3.0] - 2026-10-27

### Breaking changes

- Add `user_id` to `OAuth2Token` and `OAuth1Token`, the id of the account the credential belongs to. A struct literal of either names one more field. by @brettdavies in [#328](https://github.com/brettdavies/xurl-rs/pull/328)

  ```rust
  // Before
  let token = OAuth2Token { access_token, refresh_token, expiration_time };

  // After
  let token = OAuth2Token { access_token, refresh_token, expiration_time, user_id: None };
  ```
- Add `account_username` and `display_name` to `OAuth2Token` and `OAuth1Token`, the account's username and display name from the `/2/users/me` answer that stored `user_id`. A struct literal of either names two more fields. by @brettdavies in [#345](https://github.com/brettdavies/xurl-rs/pull/345)

  ```rust
  // Before
  let token = OAuth2Token { access_token, refresh_token, expiration_time, user_id: None };

  // After
  let token = OAuth2Token {
      access_token,
      refresh_token,
      expiration_time,
      user_id: None,
      account_username: None,
      display_name: None,
  };
  ```
- Change `xdk::Error`'s YAML conversion from `serde_yaml::Error` to `serde_saphyr::Error`: the `From` impl takes a `serde_saphyr::Error`, and a token-store YAML failure's `source()` downcasts to `serde_saphyr::Error`. by @brettdavies in [#348](https://github.com/brettdavies/xurl-rs/pull/348)

  ```rust
  // Before
  let err: xdk::Error = serde_yaml::from_str::<Config>(text).unwrap_err().into();
  let yaml = std::error::Error::source(&err).and_then(|s| s.downcast_ref::<serde_yaml::Error>());
  // After
  let err: xdk::Error = serde_saphyr::from_str::<Config>(text).unwrap_err().into();
  let yaml = std::error::Error::source(&err).and_then(|s| s.downcast_ref::<serde_saphyr::Error>());
  ```
- Add `active_follower_count` to `User`, filled by `Client::get_me`. A struct literal of `User` names one more field. by @brettdavies in [#373](https://github.com/brettdavies/xurl-rs/pull/373)

  ```rust
  // Before
  let user = User { id, name, username, ..Default::default() };

  // After: unchanged when built with `..Default::default()`; a literal that names every field adds
  let user = User { id, name, username, active_follower_count: None, ..Default::default() };
  ```

### Added

- Add `store::default_store_path`, `store::locate_store`, and `store::adopt_directory_layout`, with the `store::AUTH_FILE_NAME` and `store::STORE_TARGET` constants. `locate_store` finds a store in either layout and moves nothing; `adopt_directory_layout` moves a single-file store into its directory and reports it as a `tracing` event. by @brettdavies in [#315](https://github.com/brettdavies/xurl-rs/pull/315)
- Add `Call::auth_preflight()` and `Client::auth_preflight(&RequestOptions)`, which report the credential a request would be sent with and send nothing. An expired OAuth2 token is reported, not refreshed. by @brettdavies in [#322](https://github.com/brettdavies/xurl-rs/pull/322)
- Add `AuthPreflight`, their answer: `scheme`, `app`, `username`, and `token_expired`.
- Add `TokenStore::first_oauth2_user_for_app`, the user a request with no username is sent as, with that user's token.
- Add `NextAction::Retry`, `NextAction::FixInput`, and `NextAction::ReportIssue`. `Error::next_action()` returns them for a transport failure or a 5xx, for a 400, 404, 422, an unreadable file, or a refused input, and for a status with no reading of its own, an unreadable body, or a broken invariant. by @brettdavies in [#325](https://github.com/brettdavies/xurl-rs/pull/325)
- Add pointers to `Error::docs_url()`: X's response-code page for a 400, 404, 422, or 5xx, and the issue tracker for a fault of the library.
- Add `AuthPreflight::user_id`, the account id stored beside the credential a request would be sent with. by @brettdavies in [#328](https://github.com/brettdavies/xurl-rs/pull/328)
- Add `TokenStore::set_oauth2_user_id_for_app`, `TokenStore::set_oauth1_user_id_for_app`, and `TokenStore::name_unnamed_oauth2_token_for_app`.
- Add `Client::get_webhooks`, `create_webhook`, `validate_webhook`, `delete_webhook`, and `create_webhook_replay` for the `/2/webhooks` endpoints, with the response types `Webhook`, `WebhookValidation`, and `WebhookReplayJob`. `testing::MockX` answers each. by @brettdavies in [#333](https://github.com/brettdavies/xurl-rs/pull/333)
- Add the offline validators `validate_webhook_url`, `validate_webhook_id`, and `validate_replay_time`, and the constant `WEBHOOK_URL_MAX_CHARS`, which hold the spec's bounds for the webhook endpoints. by @brettdavies in [#334](https://github.com/brettdavies/xurl-rs/pull/334)
- Add `Client::get_account_activity_subscription_count`, `get_account_activity_subscriptions`, `check_account_activity_subscription`, `create_account_activity_subscription`, and `delete_account_activity_subscription`, with the response types `AccountActivitySubscriptionCount`, `AccountActivitySubscriptions`, `AccountActivitySubscription`, and `SubscribedResult`. `testing::MockX` answers each. by @brettdavies in [#336](https://github.com/brettdavies/xurl-rs/pull/336)
- Add the offline validator `validate_user_id`.
- Add `Client::get_webhook_stream_links`, `create_webhook_stream_link`, and `delete_webhook_stream_link`, with the response types `WebhookStreamLink` and `ProvisionedResult`. `testing::MockX` answers each. by @brettdavies in [#337](https://github.com/brettdavies/xurl-rs/pull/337)
- Add the `webhooks` module: `Receiver`, `ReceiverConfig`, `SigningSecrets`, `Event`, `Signature`, and `sign`. A `Receiver` binds an address, answers X's CRC check, and yields each event whose signature verifies. by @brettdavies in [#338](https://github.com/brettdavies/xurl-rs/pull/338)
- Add the refusals `webhook-url-not-https` and `webhook-url-has-port` to `validate_webhook_url`, the two URL rules X documents.
- Add the call shortcuts on `Client`: `get_call`, `get_scheduled_calls`, `schedule_call`, `get_scheduled_call`, `update_scheduled_call`, `cancel_scheduled_call`, and `respond_to_scheduled_call`. They come with the response types `XCall`, `ScheduledCall`, `ScheduledCallInvitee`, `ScheduledCallUpdated`, `ScheduledCallCancelled`, and `ScheduledCallRsvp`, and the request types `NewScheduledCall`, `ScheduledCallChanges`, `Occurrences`, `OccurrenceScope`, and `RsvpAnswer`. The validators are `validate_call_time`, `validate_new_scheduled_call`, `validate_scheduled_call_changes`, and `validate_occurrences`. by @brettdavies in [#340](https://github.com/brettdavies/xurl-rs/pull/340)
- Add the stream-source shortcuts on `Client`: `get_stream_sources`, `create_stream_source`, `get_stream_source`, `rename_stream_source`, and `delete_stream_source`, with `StreamSource`, `StreamSources`, `StreamSourceResult`, `StreamSourceDeleted`, `validate_source_name`, and `validate_source_region`.
- Add `calls.read` and `calls.write` to `get_oauth2_scopes`, the set a sign-in requests when the caller names none.
- Add `Client::get_bookmark_folders`, `Client::create_bookmark_folder`, and `Client::get_bookmark_folder_posts`, with the `BookmarkFolder` and `BookmarkFolderPost` response types and the `validate_bookmark_folder_name` and `validate_bookmark_folder_id` validators. by @brettdavies in [#341](https://github.com/brettdavies/xurl-rs/pull/341)
- Add `TokenStore::set_oauth2_account_for_app` and `TokenStore::set_oauth1_account_for_app`, which store an account's id with its username and display name. by @brettdavies in [#345](https://github.com/brettdavies/xurl-rs/pull/345)
- Add `AuthPreflight::account_username` and `AuthPreflight::display_name`, read offline from the store beside the credential a request would go out under.
- Add `headers` and `received_at` to `webhooks::Event`: the `Content-Type` and signature header the delivery carried, and when it arrived. by @brettdavies in [#353](https://github.com/brettdavies/xurl-rs/pull/353)
- Add `Error::AddressInUse`, which `webhooks::Receiver::bind` returns when another socket holds the address, with kind `address-in-use`, exit code 5, and the OS error as its source. Any other bind failure stays `Error::Io`. by @brettdavies in [#354](https://github.com/brettdavies/xurl-rs/pull/354)
- Add `webhooks::SignedSample`, a sample event signed with the secret a `Receiver` verifies with, and make `OAUTH2_SIGNATURE_HEADER` and `LEGACY_SIGNATURE_HEADER` public. by @brettdavies in [#355](https://github.com/brettdavies/xurl-rs/pull/355)
- Add `testing::deliver_signed_sample`, which posts a signed sample to a bound `Receiver` for an embedder's tests.
- Add `webhooks::UrlTarget`, which forwards a verified event to an HTTP endpoint with X's bytes, `Content-Type`, and signature, an `Idempotency-Key` derived from the bytes, and the caller's headers, following no redirect. A URL or header it could not send is refused before anything is sent. by @brettdavies in [#356](https://github.com/brettdavies/xurl-rs/pull/356)
- Add `webhooks::RetryBudget` with `Attempt`, `AttemptTimedOut`, and `Outcome`: four attempts with 1, 2, and 4 seconds between them, each under an attempt timeout, for a URL or any other target.
- Add `webhooks::ForwardFailure` and `Event::sha256`.
- Add `webhooks::validate_forward_url`, which checks a forward URL offline and names the refusal as `forward-url-invalid`, `forward-url-not-http`, or `forward-url-has-credentials`. `UrlTarget::new` prefixes its URL refusals with the same reason. by @brettdavies in [#357](https://github.com/brettdavies/xurl-rs/pull/357)
- Add `webhooks::CheckpointWriter`, `read_checkpoint`, `replay_window`, and `ReplayWindow`: record how far a webhook receiver got, at most once a minute and atomically, and turn that record into the window X can replay, clamped to X's 24 hours with what is lost named. by @brettdavies in [#359](https://github.com/brettdavies/xurl-rs/pull/359)
- Add `Client::get_my_followers` and `Client::get_my_following` over `/2/users/me/followers` and `/2/users/me/following`, with routes for both in the testing mock. by @brettdavies in [#383](https://github.com/brettdavies/xurl-rs/pull/383)
- Add `Client::hide_reply` over `PUT /2/tweets/{tweet_id}/hidden`, the `HiddenResult` response, and a route for the endpoint in the testing mock. by @brettdavies in [#384](https://github.com/brettdavies/xurl-rs/pull/384)
- Add `Client::get_liking_users`, `Client::get_reposted_by`, and `Client::get_quote_posts`, with routes for all three in the testing mock. by @brettdavies in [#386](https://github.com/brettdavies/xurl-rs/pull/386)
- Add `Client::read_posts` over `GET /2/tweets`, `validate_lookup_ids`, `LOOKUP_IDS_MAX`, and a route for the endpoint in the testing mock. by @brettdavies in [#387](https://github.com/brettdavies/xurl-rs/pull/387)
- Add `Client::get_user_posts` over `GET /2/users/{id}/tweets`, with a route for the endpoint in the testing mock. by @brettdavies in [#388](https://github.com/brettdavies/xurl-rs/pull/388)
- Add `Client::search_users` over `GET /2/users/search`, `validate_user_search_query`, `USER_SEARCH_QUERY_MAX_CHARS`, and a route for the endpoint in the testing mock. by @brettdavies in [#389](https://github.com/brettdavies/xurl-rs/pull/389)
- Add `Client::count_recent_posts` over `GET /2/tweets/counts/recent`, the `PostCount` response, `validate_time_window`, and a route for the endpoint in the testing mock. by @brettdavies in [#390](https://github.com/brettdavies/xurl-rs/pull/390)
- Add `Client::post_analytics` over `GET /2/tweets/analytics`, the `PostAnalytics`, `AnalyticsMetrics`, and `AnalyticsBucket` response types, and a route for the endpoint in the testing mock. by @brettdavies in [#391](https://github.com/brettdavies/xurl-rs/pull/391)
- Add `Client::get_trends` and `Client::get_personalized_trends`, the `Trend` and `PersonalizedTrend` response types, and routes for both endpoints in the testing mock. by @brettdavies in [#392](https://github.com/brettdavies/xurl-rs/pull/392)
- Add `Client::search_news` and `Client::get_news`, the `NewsStory` and `NewsClusterPost` response types, `validate_news_id`, and routes for both endpoints in the testing mock. by @brettdavies in [#393](https://github.com/brettdavies/xurl-rs/pull/393)
- Add `Client::search_communities` and `Client::get_community`, the `Community` response type, `validate_community_id`, and routes for both endpoints in the testing mock. by @brettdavies in [#394](https://github.com/brettdavies/xurl-rs/pull/394)
- Add `Client::create_dm_conversation`, `send_to_conversation`, `get_conversation_events`, `get_dm_events_with`, `get_dm_event`, `delete_dm_event`, `block_dms`, and `unblock_dms`, the `DmBlockResult` response type, `validate_participant_count`, `validate_conversation_id`, `validate_dm_event_id`, `DM_GROUP_PARTICIPANTS_MIN` and `_MAX`, and routes for every endpoint in the testing mock. by @brettdavies in [#395](https://github.com/brettdavies/xurl-rs/pull/395)
- Add the list shortcuts on `Client` (`create_list`, `get_list`, `update_list`, `delete_list`, `get_list_posts`, `get_list_members`, `get_list_followers`, `add_list_member`, `remove_list_member`, `get_owned_lists`, `get_followed_lists`, `get_list_memberships`, `get_pinned_lists`, `follow_list`, `unfollow_list`, `pin_list`, `unpin_list`), the `List`, `ListUpdatedResult`, `ListMemberResult`, and `PinnedResult` response types, `ListDetails`, `validate_list_id`, `validate_new_list`, `validate_list_changes`, `LIST_NAME_MAX_CHARS`, `LIST_DESCRIPTION_MAX_CHARS`, and routes for every list endpoint in the testing mock. by @brettdavies in [#396](https://github.com/brettdavies/xurl-rs/pull/396)
- Add the broadcast shortcuts on `Client` (`list_broadcasts`, `get_broadcast`, `list_scheduled_broadcasts`, `get_scheduled_broadcast`, `create_scheduled_broadcast`, `update_scheduled_broadcast`, `delete_scheduled_broadcast`, `go_live`, `get_broadcast_chat`, `send_broadcast_chat`, `mute_chat_user`, `unmute_chat_user`, `delete_chat_message`), the `Broadcast`, `ScheduledBroadcast`, `BroadcastChatMessage`, `ChatSentResult`, and `ChatMutedResult` response types, the `NewScheduledBroadcast` and `ScheduledBroadcastChanges` inputs, `validate_broadcast_id`, `validate_scheduled_broadcast_id`, `validate_chat_message_id`, `validate_chat_message`, `BROADCAST_CHAT_MAX_CHARS`, and routes for every endpoint in the testing mock. by @brettdavies in [#398](https://github.com/brettdavies/xurl-rs/pull/398)
- Add `Client::create_note`, `evaluate_note`, `delete_note`, `get_notes_written`, and `get_posts_eligible_for_notes`, the `Note`, `NoteInfo`, `NoteCreated`, and `NoteEvaluation` response types, the `NewNote` input, `validate_note_id`, `validate_note_text`, and routes for every endpoint in the testing mock. by @brettdavies in [#399](https://github.com/brettdavies/xurl-rs/pull/399)
- Add `Client::create_article_draft` and `Client::publish_article`, `article_blocks` and `ArticleBlock` for turning plain text into article blocks, the `ArticleDraft` and `ArticlePublished` response types, `validate_article_title`, `validate_article_body`, `validate_article_id`, and routes for both endpoints in the testing mock. by @brettdavies in [#400](https://github.com/brettdavies/xurl-rs/pull/400)
- Add `Client::lookup_users_by_id` and `Client::lookup_users_by_username` over `GET /2/users` and `GET /2/users/by`, `validate_user_lookup`, `validate_username`, `is_user_id_form`, and routes for both endpoints in the testing mock. by @brettdavies in [#401](https://github.com/brettdavies/xurl-rs/pull/401)
- Add `Client::get_media` and `Client::get_media_analytics` over `GET /2/media` and `GET /2/media/analytics`, the `Media`, `MediaAnalytics`, and `MediaAnalyticsBucket` response types, `validate_media_key`, `validate_media_keys`, and routes for both endpoints in the testing mock. by @brettdavies in [#402](https://github.com/brettdavies/xurl-rs/pull/402)
- Add `Client::search_spaces`, `Client::get_spaces`, `Client::get_spaces_by_creator`, and `Client::get_space_posts` over `GET /2/spaces/search`, `GET /2/spaces`, `GET /2/spaces/by/creator_ids`, and `GET /2/spaces/{id}/tweets`; the `Space` response type; `validate_space_id`, `validate_space_ids`, and `user_ids_for_accounts`, which maps a mix of numeric ids and usernames to ids from the answer to a username lookup; and routes for all four endpoints in the testing mock. by @brettdavies in [#403](https://github.com/brettdavies/xurl-rs/pull/403)
- Add `Client::get_stream_rules`, `Client::add_stream_rule`, `Client::remove_stream_rules`, and `Client::get_stream_rule_counts` over `GET` and `POST /2/tweets/search/stream/rules` and `GET /2/tweets/search/stream/rules/counts`; the `StreamRule`, `StreamRuleCounts`, and `StreamRuleAppCount` response types; `validate_rule_id` and `validate_rule_ids`; and routes for the three endpoints in the testing mock. by @brettdavies in [#404](https://github.com/brettdavies/xurl-rs/pull/404)
- Add `validate_accounts`, which checks up to 100 accounts named by any mix of numeric ids and usernames. by @brettdavies in [#407](https://github.com/brettdavies/xurl-rs/pull/407)

### Changed

- Change the default token store to `~/.xurl/auth.yml`. `Config::default_store_path` returns it, and `TokenStore::new`, `TokenStore::with_credentials`, `Auth::new`, and `Client::from_env` open it there, or a single-file store still at `~/.xurl`, without moving anything. by @brettdavies in [#315](https://github.com/brettdavies/xurl-rs/pull/315)
- Change the vendored X API spec to the 2026-10-08 upstream content of 2.169, which adds `created_at` to `ActivityStreamResponse.data` and lets an id in `UpdateRulesDelete.ids` be an integer. `API_SPEC_SHA256` and `API_SPEC_DATE` follow; no typed response or shortcut changes. by @brettdavies in [#327](https://github.com/brettdavies/xurl-rs/pull/327)
- Change `Auth::refresh_oauth2_token` to save the refreshed token where the old one is stored, and to look the account up only when the store lacks its name or id. by @brettdavies in [#328](https://github.com/brettdavies/xurl-rs/pull/328)
- Change the vendored X API spec to upstream 2.172, which adds the calls, stream-source, and XChat endpoints. `API_SPEC_SHA256` and `API_SPEC_DATE` follow. by @brettdavies in [#340](https://github.com/brettdavies/xurl-rs/pull/340)
- Change `TokenStore::set_oauth2_user_id_for_app` and `TokenStore::set_oauth1_user_id_for_app` to drop the stored username and display name when the id changes. by @brettdavies in [#345](https://github.com/brettdavies/xurl-rs/pull/345)
- Change sign-in, refresh, and `Call::send_saving_identity` to store the account's username and display name beside its id.
- Change the token store's YAML to double-quote quoted strings and to quote values a YAML 1.1 reader would misread; stores written in the earlier layout load with every value intact. by @brettdavies in [#348](https://github.com/brettdavies/xurl-rs/pull/348)
- Change the vendored X API spec to the 2026-10-24 upstream content of 2.172, which adds `POST /2/calls`, `POST /2/calls/{id}/join`, `POST /2/calls/{id}/leave`, `GET /2/users/me/followers`, and `GET /2/users/me/following` with their schemas. `API_SPEC_SHA256` and `API_SPEC_DATE` follow, and the auth matrix gains the five operations; no typed response or shortcut changes. by @brettdavies in [#366](https://github.com/brettdavies/xurl-rs/pull/366)
- Change `Client::get_me` to request `active_follower_count`. by @brettdavies in [#373](https://github.com/brettdavies/xurl-rs/pull/373)
- Change `TokenStore::set_oauth2_account_for_app` and `set_oauth1_account_for_app` to also write the names they record onto every `OAuth2` login and `OAuth1` access pair the store holds for the same `user_id`, in every app. Each returns whether the store changed anywhere. A sign-in or refresh that asks `/2/users/me` does the same. A refresh that asks nothing keeps the names the store holds for the slot it writes, so it never writes back names an answer recorded during its grant replaced. by @brettdavies in [#376](https://github.com/brettdavies/xurl-rs/pull/376)

### Deprecated

- Deprecate `POST_BODY_MAX_CHARS`: X sets a post's length limit per account, and nothing in the library checks the constant. by @brettdavies in [#311](https://github.com/brettdavies/xurl-rs/pull/311)

### Fixed

- Fix `Client::get_mentions` and `Client::get_liked_posts` sending a `max_results` outside the 5 to 100 X accepts: the value is brought into that range, as `Client::search_posts` does with 10 to 100. by @brettdavies in [#310](https://github.com/brettdavies/xurl-rs/pull/310)
- Fix `validate_post_body` refusing a body over 280 characters; it returns `empty-body` for an empty one and accepts every other. by @brettdavies in [#311](https://github.com/brettdavies/xurl-rs/pull/311)
- Fix `TokenStore::clear_all`, `clear_oauth1_tokens`, `clear_oauth2_token`, `clear_bearer_token`, and their `_for_app` forms returning `Ok` for a store that failed to load; each returns the token-store error every other write returns. by @brettdavies in [#313](https://github.com/brettdavies/xurl-rs/pull/313)
- Fix scheme auto-detect on a store-backed client ignoring an OAuth2 token stored without a username: a call that names no user is sent with it. by @brettdavies in [#324](https://github.com/brettdavies/xurl-rs/pull/324)
- Fix a refresh without a username saving the new token under the username X answered with, which left the entry it was minted from holding a dead refresh token. by @brettdavies in [#328](https://github.com/brettdavies/xurl-rs/pull/328)
- Fix TLS certificate verification accepting a path through distrusted intermediates, by updating rustls-webpki to 0.103.16 (RUSTSEC-2026-0382). by @brettdavies in [#352](https://github.com/brettdavies/xurl-rs/pull/352)
- Fix RUSTSEC-2026-0385 in the tested dependency set by updating ctutils to 0.4.6. The published manifest is unchanged; an embedder's own lockfile takes the fix with `cargo update -p ctutils`. by @brettdavies in [#369](https://github.com/brettdavies/xurl-rs/pull/369)

### Documentation

- List the `webhooks` module in the README's published surface. by @brettdavies in [#339](https://github.com/brettdavies/xurl-rs/pull/339)
- Add an example to `webhooks::Receiver` that binds and reads events. by @brettdavies in [#353](https://github.com/brettdavies/xurl-rs/pull/353)
- Add the `webhook_forward` example, which receives events, forwards each to an endpoint under `RetryBudget`, and keeps a checkpoint, and name the forwarding and checkpoint items in the README's `webhooks` entry. by @brettdavies in [#361](https://github.com/brettdavies/xurl-rs/pull/361)
- Say in the `testing` module's summary that it is built only with the `testing` feature, in place of the docs.rs feature badge. by @brettdavies in [#364](https://github.com/brettdavies/xurl-rs/pull/364)

**Full Changelog**: [xdk-rs-v0.2.0...xdk-rs-v0.3.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.2.0...xdk-rs-v0.3.0)

## [0.2.0] - 2026-10-07

### Breaking changes

- Change `api::execute_media_status` to take the deadline to wait to as `Option<Duration>`, where it took a `bool`. `None` reads the status once. by @brettdavies in [#281](https://github.com/brettdavies/xurl-rs/pull/281)

  ```rust
  // Before
  let status = execute_media_status(id, "", "", true, false, &[], &client).await?;

  // After
  use xdk::api::DEFAULT_PROCESSING_WAIT;
  let status =
      execute_media_status(id, "", "", Some(DEFAULT_PROCESSING_WAIT), false, &[], &client).await?;
  ```
- Add the `reset_at` field to `Error::Api`: the reset a 429's own response named, as seconds since the Unix epoch. A pattern that names every field of the variant gains `..`, and a literal becomes `Error::api`. by @brettdavies in [#282](https://github.com/brettdavies/xurl-rs/pull/282)

  ```rust
  // Before
  match err {
      Error::Api { status, body } => eprintln!("api {status}: {body}"),
      other => eprintln!("{other}"),
  }
  let err = Error::Api { status: 404, body: String::new() };

  // After
  match err {
      Error::Api { status, body, .. } => eprintln!("api {status}: {body}"),
      other => eprintln!("{other}"),
  }
  let err = Error::api(404, "");
  ```
- Change `Error::Http`, `Error::Io`, `Error::Json`, `Error::Auth`, and `Error::TokenStore` from tuple variants holding a message to struct variants holding `message` and `source`, so the lower-level failure is reachable through `std::error::Error::source()`. by @brettdavies in [#284](https://github.com/brettdavies/xurl-rs/pull/284)

  ```rust
  // Before
  match err {
      Error::Auth(message) => eprintln!("sign in again: {message}"),
      Error::Http(_) | Error::Io(_) => eprintln!("check the connection"),
      other => eprintln!("{other}"),
  }
  let err = Error::Io("disk full".to_string());

  // After
  match &err {
      Error::Auth { message, .. } => eprintln!("sign in again: {message}"),
      Error::Http { .. } | Error::Io { .. } => eprintln!("check the connection"),
      other => eprintln!("{other}"),
  }
  let err = Error::io("disk full");
  if let Some(io) = std::error::Error::source(&err).and_then(|s| s.downcast_ref::<std::io::Error>()) {
      eprintln!("caused by {:?}", io.kind());
  }
  ```
- Change `Error::InvalidUrl` from a tuple variant to a struct variant holding `message` and `source`, so a URL that failed to parse carries the `url::ParseError`. by @brettdavies in [#285](https://github.com/brettdavies/xurl-rs/pull/285)

  ```rust
  // Before
  if let Error::InvalidUrl(url) = &err {
      eprintln!("bad URL: {url}");
  }

  // After
  if let Error::InvalidUrl { message, .. } = &err {
      eprintln!("bad URL: {message}");
  }
  ```

### Added

- Add `Auth::with_oauth2_scopes` to narrow the scopes a sign-in requests, `Auth::oauth2_scopes` to read them, `oauth2::narrow_oauth2_scopes` to validate a selection, and `oauth2::OFFLINE_ACCESS`. A sign-in that narrows nothing requests every scope, as before. by @brettdavies in [#277](https://github.com/brettdavies/xurl-rs/pull/277)
- Add `Error::ProcessingTimeout { media_id, waited }` for a wait that reaches its deadline, with `kind()` `processing-timeout` and `next_action()` `NextAction::ResumeWait`. by @brettdavies in [#281](https://github.com/brettdavies/xurl-rs/pull/281)
- Add `MediaUpload::processing_deadline` and `api::DEFAULT_PROCESSING_WAIT` (60 seconds).
- Add `NextAction::WaitAndRetry`, which a 429 that named its reset returns from `next_action()`. by @brettdavies in [#282](https://github.com/brettdavies/xurl-rs/pull/282)
- Add `ClientBuilder::wait_on_rate_limit` and `Config::rate_limit_max_wait`: wait for a 429's reset and send the request once more, when the wait fits the bound. Off by default.
- Add `Error::http`, `Error::io`, and `Error::json` constructors, `Error::with_source` to attach a cause, and the `error::Source` alias for the boxed cause. by @brettdavies in [#284](https://github.com/brettdavies/xurl-rs/pull/284)
- Add `Error::invalid_url` to build the variant from a message. by @brettdavies in [#285](https://github.com/brettdavies/xurl-rs/pull/285)
- Add `MediaUploadOutcome::response()`: FINALIZE's response carrying the final processing state when a wait completed, and FINALIZE's response unchanged otherwise. by @brettdavies in [#296](https://github.com/brettdavies/xurl-rs/pull/296)
- Add `TokenStore::set_default_app_and_user`, which sets the default app and that app's default `OAuth2` user in one write after checking both names. by @brettdavies in [#299](https://github.com/brettdavies/xurl-rs/pull/299)

### Changed

- Change `Client::upload_media` to wait on a video's processing for at most `DEFAULT_PROCESSING_WAIT` unless `processing_deadline` sets another bound. A wait that reaches it reports `Error::ProcessingTimeout` in `MediaUploadOutcome::processing`, with the media id still valid. by @brettdavies in [#281](https://github.com/brettdavies/xurl-rs/pull/281)

### Fixed

- Fix `Auth::refresh_oauth2_token` spending one refresh token twice when two processes, or two `Auth` values on one store, refresh the same expired login concurrently. The refresh runs under `<store>.refresh.lock` and re-reads the stored token first. by @brettdavies in [#279](https://github.com/brettdavies/xurl-rs/pull/279)
- Fix `auth::oauth1::encode` and the OAuth1 signer to percent-encode as RFC 5849 section 3.6 requires: a space is `%20`, `~` stays bare, and `*` is `%2A`. X's published signature example now produces its published `oauth_signature`. by @brettdavies in [#280](https://github.com/brettdavies/xurl-rs/pull/280)
- Fix the processing wait never ending when the status carries no `processing_info`: that status is returned as finished. by @brettdavies in [#281](https://github.com/brettdavies/xurl-rs/pull/281)
- Fix `Client::send_request` and `send_multipart_request` returning `{}` for a success body that is not JSON; the body is returned as a JSON string. by @brettdavies in [#282](https://github.com/brettdavies/xurl-rs/pull/282)
- Fix a non-JSON error body being replaced in `Error::Api`; the body is carried as sent.
- Fix a failed read of a response body returning an empty success; it is `Error::Http`.
- Fix `impl From<url::ParseError> for Error` producing `Error::Http`; it produces `Error::InvalidUrl`, and a raw URL that does not parse is rejected as one before the request is built, on every auth scheme. by @brettdavies in [#285](https://github.com/brettdavies/xurl-rs/pull/285)
- Fix `impl From<serde_yaml::Error> for Error` and the token store's save producing `Error::Json`; they produce `Error::TokenStore`.
- Fix `Client::upload_media` not waiting for a non-video upload whose FINALIZE answer reports processing still under way. `MediaUploadOutcome::processing` is `Some` for such an upload when waiting is on. by @brettdavies in [#297](https://github.com/brettdavies/xurl-rs/pull/297)
- Fix the list shortcuts returning `Error::Json` for a page with no results, which X sends as `meta` with a `result_count` of zero and no `data` key. `ApiResponse<Vec<T>>` decodes it with an empty `data`; a single item with no `data` is still an error. by @brettdavies in [#303](https://github.com/brettdavies/xurl-rs/pull/303)

### Documentation

- Add a Stability section to the README naming the crate's contract: the public Rust API and the behavior its rustdoc documents. by @brettdavies in [#292](https://github.com/brettdavies/xurl-rs/pull/292)
- Replace the README's version-pinned dependency snippets with `cargo add` commands, so the install instructions no longer name a version line that predates the examples beside them. by @brettdavies in [#301](https://github.com/brettdavies/xurl-rs/pull/301)

**Full Changelog**: [xdk-rs-v0.1.4...xdk-rs-v0.2.0](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.1.4...xdk-rs-v0.2.0)

## [0.1.4] - 2026-10-04

### Changed

- Change the vendored X API spec to the 2026-10-02 upstream content of 2.169, which adds an optional `user_id` query parameter to `GET /2/activity/subscriptions`: it narrows the list to subscriptions whose filter names that user, and a user-context token can only name the authenticated user. `API_SPEC_SHA256` and `API_SPEC_DATE` follow; no typed response or shortcut changes. by @brettdavies in [#258](https://github.com/brettdavies/xurl-rs/pull/258)

**Full Changelog**: [xdk-rs-v0.1.3...xdk-rs-v0.1.4](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.1.3...xdk-rs-v0.1.4)

## [0.1.3] - 2026-09-30

### Added

- Add `Client::set_media_alt_text`, `Client::add_media_subtitles`, and `Client::remove_media_subtitles`, with the `MediaMetadataResult` and `MediaSubtitlesResult` response types, the `VideoCategory` enum, and `testing` mock routes for all three endpoints. by @brettdavies in [#252](https://github.com/brettdavies/xurl-rs/pull/252)
- Add the dry-run checks `shortcuts::validate_media_id`, `validate_alt_text`, and `validate_language_code`, and the `ALT_TEXT_MAX_CHARS` constant.

### Changed

- Change the vendored X API spec to 2.169, which adds 23 `/2/chat` operations and removes nothing; `API_SPEC_VERSION`, `API_SPEC_SHA256`, and `API_SPEC_DATE` follow. by @brettdavies in [#252](https://github.com/brettdavies/xurl-rs/pull/252)

### Fixed

- Fix `Client::send_request` and every `Call` dropping the body of a DELETE request; the body and its `Content-Type` now go out as they do for POST, PUT, and PATCH. by @brettdavies in [#252](https://github.com/brettdavies/xurl-rs/pull/252)

**Full Changelog**: [xdk-rs-v0.1.2...xdk-rs-v0.1.3](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.1.2...xdk-rs-v0.1.3)

## [0.1.2] - 2026-09-24

### Changed

- Change the vendored X API spec to the 2026-09-24 upstream content of 2.168, which adds an optional `expires_at` to activity subscriptions: an RFC 3339 expiration on the create request, and the subscription's expiration time in the create, list, and update responses. `API_SPEC_SHA256` and `API_SPEC_DATE` follow; no typed response or shortcut changes. by @brettdavies in [#219](https://github.com/brettdavies/xurl-rs/pull/219)

**Full Changelog**: [xdk-rs-v0.1.1...xdk-rs-v0.1.2](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.1.1...xdk-rs-v0.1.2)

## [0.1.1] - 2026-09-24

### Added

- Add `xdk::api::VOCABULARY_TARGET` (`"xdk::vocabulary"`), the `tracing` target of a `DEBUG` event for each legacy post-vocabulary key a typed response was read under its current name, once per key per response. The event carries `legacy`, `normalized`, `value_type`, `value_len`, and `collision`, and never a value, an id, or a request path. by @brettdavies in [#215](https://github.com/brettdavies/xurl-rs/pull/215)

### Changed

- Change typed responses to read X's legacy post vocabulary under the names the spec uses, at any depth: every `Call` and `deserialize_response` rename a key such as `edit_history_tweet_ids` to `edit_history_post_ids` before deserializing, with the value unchanged, and keep the current spelling when one object carries both. Deserializing the response types directly with serde still accepts the legacy spelling of an aliased field, but fails with serde's `duplicate field` error on an object carrying both spellings; calls through the library never hit it. by @brettdavies in [#214](https://github.com/brettdavies/xurl-rs/pull/214)

  ```text
  // Before: xr post "hi" --output json
  {
    "data": {
      "edit_history_tweet_ids": [
        ""
      ],
      "id": "2101712260468977783",
      "text": "hi"
    }
  }

  // After: xr post "hi" --output json
  {
    "data": {
      "edit_history_post_ids": [
        ""
      ],
      "id": "2101712260468977783",
      "text": "hi"
    }
  }
  ```

### Fixed

- Fix `Post.referenced_posts`, `PostPublicMetrics.repost_count`, and `Includes.posts` reading empty when a body spells them `referenced_tweets`, `retweet_count`, or `tweets`: each field accepts either spelling, as `UserPublicMetrics.post_count` does for `tweet_count`. by @brettdavies in [#213](https://github.com/brettdavies/xurl-rs/pull/213)
- Fix `api::is_streaming_endpoint` returning `false` for seven streaming endpoints the X spec declares. It now answers from the vendored spec's `x-twitter-streaming` marker, so a stream X adds is recognized after the next spec refresh. by @brettdavies in [#220](https://github.com/brettdavies/xurl-rs/pull/220)

### Documentation

- Document `api::VOCABULARY_TARGET` in the crate README's `api` entry, and state on `Includes.posts`, `Post.referenced_posts`, `PostPublicMetrics.repost_count`, and `UserPublicMetrics.post_count` that direct serde deserialization reads the legacy spelling but fails with `duplicate field` on an object carrying both, which the crate's own calls never hit. by @brettdavies in [#216](https://github.com/brettdavies/xurl-rs/pull/216)
- Add a subscriber example for `api::VOCABULARY_TARGET` to the crate docs, and rustdoc search aliases so a search for a legacy name such as `retweet_count` or `edit_history_tweet_ids` lands on the field or target that reads it. by @brettdavies in [#218](https://github.com/brettdavies/xurl-rs/pull/218)
- Give `ApiResponse`, its `data` field, and the four renamed post fields JSON Schema descriptions written for the wire; the Rust-specific detail stays in their rustdoc.
- Document how `xdk-rs` is versioned before 1.0: a breaking change or an MSRV bump moves the middle number, and additions and fixes move the last, so a `^0.y` requirement picks up every compatible release. by @brettdavies in [#228](https://github.com/brettdavies/xurl-rs/pull/228)
- Document on `NextAction` that a newer release can add a member, so a caller treats one it does not recognize as its default branch. by @brettdavies in [#229](https://github.com/brettdavies/xurl-rs/pull/229)
- Document the `0.x` version rule by the number that moves: a breaking change or an MSRV bump moves the middle number (`0.1.x` to `0.2.0`), and an addition or a fix moves the last (`0.1.0` to `0.1.1`), which a `^0.1` requirement picks up. by @brettdavies in [#234](https://github.com/brettdavies/xurl-rs/pull/234)

**Full Changelog**: [xdk-rs-v0.1.0...xdk-rs-v0.1.1](https://github.com/brettdavies/xurl-rs/compare/xdk-rs-v0.1.0...xdk-rs-v0.1.1)

## [0.1.0] - 2026-09-18

### Breaking changes

- Change the error type to `xdk::Error`, re-exported with `xdk::Result` at the crate root and marked `#[non_exhaustive]`, so a match outside the crate needs a wildcard arm. Display strings are lowercase fragments with no prefix and no trailing period, every variant carries an explicit exit code, and the `EnvelopeAlreadyEmitted` variant is gone because it was the binary's control flow rather than anything an embedder can act on. by @brettdavies in [#171](https://github.com/brettdavies/xurl-rs/pull/171)

  ```rust
  // Before
  use xurl::error::{XurlError, exit_code_for_error};

  match client.get_me(&opts) {
      Ok(me) => println!("{}", me.data.username),
      Err(XurlError::Auth(msg)) => {
          eprintln!("{msg}");
          std::process::exit(exit_code_for_error(&XurlError::Auth(msg)));
      }
      Err(err) => return Err(err),
  }

  // After
  use xdk::Error;

  match client.get_me().send().await {
      Ok(me) => println!("{}", me.data.username),
      Err(err @ Error::Auth(_)) => {
          eprintln!("{}: {err}", err.kind());
          std::process::exit(err.exit_code());
      }
      Err(err) => return Err(err),
  }
  ```
- Change the library to async throughout: the client's methods, token exchange and refresh, media upload, and the OAuth2 callback listener are `async fn`s on the caller's runtime, and constructing a client returns `Result`. Shortcuts no longer take a `&CallOptions` by reference at the call site. by @brettdavies in [#172](https://github.com/brettdavies/xurl-rs/pull/172)

  ```rust
  // Before: blocking, options passed by reference
  let posts = client.search_posts("rust", 10, &opts)?;

  // After: async on the caller's runtime
  let posts = client.search_posts("rust", 10).send().await?;
  ```
- Change `stream_request` to return a `StreamLines`, which implements `futures_core::Stream<Item = Result<String>>` and offers `next_line().await`. The caller drives the loop and decides when to stop, and dropping the stream closes the connection.

  ```rust
  // Before
  for line in client.stream_request(&opts)? {
      println!("{}", line?);
  }

  // After
  let mut lines = client.stream_request(&opts).await?;
  while let Some(line) = lines.next_line().await? {
      println!("{line}");
  }
  ```
- Change the browser sign-in to `Client::oauth2_flow(username, cancel, opener)`, which takes a cancellation token and an opener closure and returns the username it signed in. The library performs no terminal output and launches no browser, and it registers no signal handler, so cancellation is the caller's to own.

  ```rust
  // Before
  let username = auth.oauth2_flow(&out, &mut stderr, open::that, None)?;

  // After
  use tokio_util::sync::CancellationToken;

  let username = client
      .oauth2_flow("", CancellationToken::new(), |url| open::that(url))
      .await?;
  ```
- Change `ApiClient` to `Client`, drop the `&CallOptions` parameter from every shortcut, and make `CallOptions` private. A shortcut returns `Call<T>`, finished by `send().await`, which carries the per-call `auth`, `username`, `trace`, `no_auth`, `timeout`, `pagination_token`, and `header` settings that used to live on `CallOptions`. by @brettdavies in [#173](https://github.com/brettdavies/xurl-rs/pull/173)

  ```rust
  // Before
  use xurl::api::{ApiClient, CallOptions};

  let mut opts = CallOptions::default();
  opts.username = Some("brettdavies".to_string());
  let posts = client.search_posts("rust", 10, &opts)?;

  // After
  use xdk::api::Client;

  let posts = client
      .search_posts("rust", 10)
      .username("brettdavies")
      .send()
      .await?;
  ```
- Change `Client::auth()` to an `async fn` returning a `Result`, because a client built from credentials in code holds no token store to hand back.

  ```rust
  // Before: an infallible accessor
  let auth = client.auth();

  // After
  let auth = client.auth().await?;
  ```
- Add `xdk-rs` as the library: the `xurl` library target no longer ships in `xurl-rs`, and every module it exported lives under `xdk::`. The client is async and every shortcut is a builder finished by `.send().await`. `docs/migrating/v4.0.0.md` carries the full rename table. by @brettdavies in [#174](https://github.com/brettdavies/xurl-rs/pull/174)

  ```rust
  // Before: Cargo.toml had xurl-rs = "3"
  use xurl::api::{ApiClient, CallOptions};
  use xurl::auth::Auth;
  use xurl::config::Config;

  let cfg = Config::new();
  let mut client = ApiClient::new(&cfg, Auth::new(&cfg));
  let posts = client.search_posts("rust", 10, &CallOptions::default())?;

  // After: Cargo.toml has xdk-rs = "0.1"
  use xdk::api::Client;
  use xdk::auth::Auth;
  use xdk::config::Config;

  let cfg = Config::new();
  let client = Client::new(&cfg, Auth::new(&cfg))?;
  let posts = client.search_posts("rust", 10).send().await?;
  ```
- Change the published surface to what the documentation names. The OAuth1 signing primitives, the OAuth2 callback listener, the pending sign-in state, the token-store snapshot, and the raw-URL media helpers are no longer part of the documented API, and `Call::auth_wire` is `Call::auth_wire_unchecked` because it bypasses the auth-method check. by @brettdavies in [#175](https://github.com/brettdavies/xurl-rs/pull/175)

  ```rust
  // Before
  let call = client.search_posts("rust", 10).auth_wire("oauth2");

  // After
  let call = client.search_posts("rust", 10).auth_wire_unchecked("oauth2");
  ```
- Change `Error::AuthMethodMismatch` to carry a boxed `AuthMismatch` struct, which brings `xdk::Error` to 48 bytes so a function returning `xdk::Result` no longer trips clippy's `result_large_err`. by @brettdavies in [#178](https://github.com/brettdavies/xurl-rs/pull/178)

  ```rust
  // Before
  return Err(Error::AuthMethodMismatch {
      requested: "oauth2".into(),
      required: "oauth1".into(),
  });

  // After
  return Err(Error::from(AuthMismatch {
      requested: "oauth2".into(),
      required: "oauth1".into(),
  }));
  ```
- Remove the unread `pagination_token` field from `RequestOptions` and `execute_media_upload` from the documented API. A list shortcut's cursor is `Call::pagination_token`, and `Client::upload_media` is the embedder path.

  ```rust
  // Before
  let mut opts = RequestOptions::default();
  opts.pagination_token = Some(cursor);

  // After
  let page = client.get_bookmarks().pagination_token(cursor).send().await?;
  ```
- Change `Client::send_dm` to return `Call<ApiResponse<DmSentResult>>` instead of `Call<ApiResponse<DmEvent>>`. The API's reply never carried the fields `DmEvent` declared, so the call failed deserialization; read `dm_event_id` where you read `id`, and `dm_conversation_id` for the conversation. by @brettdavies in [#194](https://github.com/brettdavies/xurl-rs/pull/194)

  ```rust
  // Before
  let sent = client.send_dm(participant_id, "hello").send().await?;
  println!("{}", sent.data.id);

  // After
  let sent = client.send_dm(participant_id, "hello").send().await?;
  println!("{} in {}", sent.data.dm_event_id, sent.data.dm_conversation_id);
  ```
- Change `Error::kind()` to name an API refusal by its status: 403 reports `forbidden`, 400 and 422 report `invalid-request`, 5xx reports `server-error`, and any other status reports `api-error`. `network-error` now names only a request that got no answer, and `Error::exit_code()` returns 5 for a transport failure instead of a code read from digits in the request URL. by @brettdavies in [#198](https://github.com/brettdavies/xurl-rs/pull/198)

  ```rust
  // Before: every status but 401, 404 and 429 arrived as a transport failure
  match err.kind() {
      "network-error" => retry_after_backoff(),
      other => report(other),
  }

  // After: a refusal names itself, and network-error means no answer came back
  match err.kind() {
      "forbidden" => check_app_permissions(),
      "invalid-request" => fix_request(),
      "server-error" | "api-error" => retry_after_backoff(),
      "network-error" => retry_after_backoff(),
      other => report(other),
  }
  ```

### Added

- Add `Error::docs_url()`, which names the documentation page for an enrollment refusal, a credential failure, or a rate limit. by @brettdavies in [#171](https://github.com/brettdavies/xurl-rs/pull/171)
- Add `Client::builder()`, so a consumer can build a client from a bearer token, an OAuth2 token pair, or OAuth1 credentials held in code, with no token store and no environment variable. by @brettdavies in [#173](https://github.com/brettdavies/xurl-rs/pull/173)

  ```rust
  let client = Client::builder()
      .bearer(std::env::var("BEARER")?)
      .build()?;
  ```
- Add the `OnTokenRefreshed` hook: the client hands every rotated OAuth2 pair to it, `TokenStore` implements it for its default app, and `TokenStore::refresh_hook_for(app)` scopes it to a named app.
- Add `Client::last_rate_limit()` and the `RateLimit` type, reporting the `x-rate-limit-*` window from the most recent response. by @brettdavies in [#175](https://github.com/brettdavies/xurl-rs/pull/175)
- Add the `rustls` (default) and `native-tls` Cargo features, which select the TLS backend. A build with neither fails at compile time with the fix named rather than at the first request.
- Add a doctested README as the crate's docs.rs landing page, opening with a complete bearer-token program and covering authentication, errors, rate limits, testing, and the TLS features. by @brettdavies in [#176](https://github.com/brettdavies/xurl-rs/pull/176)
- Add `examples/`: read a post, search, authenticate with the refresh hook, post with media, stream, and a credential-free `offline_search`.
- Add the `testing` feature and `xdk::testing::MockX`, an in-process mock of the API seeded from the crate's own fixtures, so a consumer's tests need no credentials and spend nothing.
- Add `Client::upload_media(path)`, a `MediaUpload` builder that infers the media type and category from the file, takes the same per-call `auth`, `username`, `trace`, and `header` settings a `Call` does, awaits a video's processing, and returns a `MediaUploadOutcome` whose `media_id()` feeds `create_post`. by @brettdavies in [#178](https://github.com/brettdavies/xurl-rs/pull/178)
- Add `Client::get_chat_moderators`, `add_chat_moderator`, and `remove_chat_moderator`, with a `ChatModeratorsResult` response type and a `chat_moderators` fixture in the `testing` mock. by @brettdavies in [#182](https://github.com/brettdavies/xurl-rs/pull/182)
- Add routes for every declared shortcut endpoint to the `testing` mock (`MockX`): the user-graph reads, the undo verbs, the media upload phases, and usage credits. by @brettdavies in [#191](https://github.com/brettdavies/xurl-rs/pull/191)
- Add `crates/xdk/CHANGELOG.md`, generated on the release branch like the binary's. by @brettdavies in [#202](https://github.com/brettdavies/xurl-rs/pull/202)

### Changed

- Change the client to a cheap-`Clone`, `&self` handle that shares one HTTP client and one credential lock, so a token refresh cannot be lost to a dropped request or duplicated by a concurrent one. by @brettdavies in [#172](https://github.com/brettdavies/xurl-rs/pull/172)
- Change `ClientBuilder`, `Call`, `Auth`, and `TokenStore` to implement `Debug` with every secret redacted. by @brettdavies in [#176](https://github.com/brettdavies/xurl-rs/pull/176)
- Change `Client::from_env()` to build over the `~/.xurl` store without `CLIENT_ID` exported; the store's default app supplies the client id. by @brettdavies in [#178](https://github.com/brettdavies/xurl-rs/pull/178)
- Change the OAuth2 scopes requested at enrollment to include `broadcast.read` and `broadcast.write`; a token issued before this release must be re-enrolled before the broadcast shortcuts work. by @brettdavies in [#182](https://github.com/brettdavies/xurl-rs/pull/182)

### Fixed

- Fix credential writes made during a legacy-store migration or a twurlrc import bypassing the store lock, and make every store write durable across a crash, unique per writer, and safe on a symlinked store path. by @brettdavies in [#171](https://github.com/brettdavies/xurl-rs/pull/171)
- Fix a token exchange, refresh, or username lookup hanging forever when the HTTP client builder failed: the client is built once, and a build failure is an error rather than a fallback with no timeout. by @brettdavies in [#172](https://github.com/brettdavies/xurl-rs/pull/172)
- Fix a token refresh whose response omits `refresh_token` dropping the existing one; the stored refresh token is kept. by @brettdavies in [#177](https://github.com/brettdavies/xurl-rs/pull/177)
- Fix the headless OAuth2 sign-in writing its pending state through a symlink at the pending path; it refuses instead.
- Fix `Debug` output of the token store's app and token types to redact every credential.
- Fix warnings raised while the token store loads, such as a rejected `REDIRECT_URI` or a legacy-store migration, reaching stderr again.
- Fix `Config` and `EnvOverrides` printing the client secret and bearer token under `Debug`. by @brettdavies in [#178](https://github.com/brettdavies/xurl-rs/pull/178)
- Fix credential-store writes so a crash or a concurrent writer can no longer leave the store truncated or drop a rotated refresh token: saves are atomic, `0600` from creation, and serialized by an OS file lock beside the store. by @brettdavies in [#180](https://github.com/brettdavies/xurl-rs/pull/180)
