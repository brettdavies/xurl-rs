//! What a client records for each request it sends, what it quotes before
//! sending, and what a rate card makes of both.

use std::path::Path;

use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xdk::api::pricing::{
    Estimate, PricedRequest, RateCard, RequestLog, RequestUnits, UnconfirmedReason, Unpriced,
    price_units,
};
use xdk::api::{Client, RequestOptions, RequestTarget};
use xdk::auth::{Auth, OAuth2Credential};
use xdk::config::{Config, EnvOverrides};
use xdk::store::{AppKeys, AppOwners, TokenStore};

const FIXTURE: &[u8] = include_bytes!("../fixtures/x-api-rates.json");
const APP: &str = "pricing-app";

fn card() -> RateCard {
    RateCard::parse(FIXTURE).expect("the fixture rate card parses")
}

async fn answering(verb: &str, route: &str, status: u16, body: serde_json::Value) -> MockServer {
    let server = MockServer::start().await;
    mount(&server, verb, route, status, body).await;
    server
}

async fn mount(server: &MockServer, verb: &str, route: &str, status: u16, body: serde_json::Value) {
    Mock::given(method(verb))
        .and(path(route))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(server)
        .await;
}

/// An app-only client and the log it records into.
fn app_client(server: &MockServer) -> (Client, RequestLog) {
    let log = RequestLog::new();
    let client = Client::builder()
        .bearer("app-token")
        .base_url(server.uri())
        .request_log(log.clone())
        .build()
        .expect("client builds");
    (client, log)
}

fn user_client(server: &MockServer) -> (Client, RequestLog) {
    let log = RequestLog::new();
    let client = Client::builder()
        .oauth2(OAuth2Credential {
            client_id: "client-id".into(),
            client_secret: "client-secret".into(),
            access_token: "user-at".into(),
            refresh_token: None,
            expires_at: None,
        })
        .base_url(server.uri())
        .token_url(format!("{}/token", server.uri()))
        .request_log(log.clone())
        .build()
        .expect("client builds");
    (client, log)
}

/// A client over a store at `dir` whose one `OAuth2` login, `alice`, holds no
/// account id and expires at `expires_at`.
fn stored_client(dir: &Path, server: &MockServer, expires_at: u64) -> (Client, RequestLog) {
    let file = dir.join(".xurl");
    let mut store = TokenStore::new_with_path(&file.to_string_lossy());
    store
        .add_app(APP, "CLIENT-ID", "CLIENT-SECRET")
        .expect("add app");
    store
        .save_oauth2_token_for_app(APP, "alice", "ALICE-ACCESS", "REFRESH", expires_at)
        .expect("save the login");
    client_over(&file, server)
}

/// A client over the store at `file`, reading its app's owner anew.
fn client_over(file: &Path, server: &MockServer) -> (Client, RequestLog) {
    let overrides = EnvOverrides {
        api_base_url: Some(server.uri()),
        token_url: Some(format!("{}/token", server.uri())),
        ..crate::common::offline()
    };
    let cfg = Config::from_overrides(&overrides);
    let log = RequestLog::new();
    let mut auth = Auth::new_with_store_path_and_overrides(&cfg, file, &overrides)
        .with_request_log(log.clone());
    auth.with_app_name(APP);
    (Client::new(&cfg, auth).expect("client builds"), log)
}

/// Records `owner` as the owner of the developer app `dir`'s store holds.
fn record_owner(dir: &Path, owner: &str) {
    let file = dir.join(".xurl");
    let store = TokenStore::new_with_path(&file.to_string_lossy());
    let keys = AppKeys::of(store.get_app(APP).expect("the app"));
    AppOwners::beside(&file)
        .set_owner(APP, &keys, owner)
        .expect("record the owner");
}

const YEAR_2100: u64 = 4_102_444_800;

fn posts(ids: &[&str]) -> serde_json::Value {
    ids.iter()
        .map(|id| serde_json::json!({"id": id, "text": "hello"}))
        .collect()
}

fn raw(verb: &str, url: String) -> RequestOptions {
    RequestOptions {
        method: verb.to_string(),
        target: RequestTarget::RawUrl(url),
        ..RequestOptions::default()
    }
}

/// Each billed row of one request as `(row, count, amount)`.
fn lines(request: &PricedRequest) -> Vec<(&str, u64, Option<u64>)> {
    request
        .lines
        .iter()
        .map(|line| (line.row, line.count, line.amount_micros))
        .collect()
}

fn priced(log: &RequestLog) -> Estimate {
    price_units(&log.take(), Some(&card()))
}

/// The rows `units` names, with their counts.
fn rows(units: &RequestUnits) -> Vec<(&str, u64)> {
    units
        .lines
        .as_deref()
        .expect("a priced endpoint")
        .iter()
        .map(|line| (line.row, line.count))
        .collect()
}

async fn received(server: &MockServer) -> usize {
    server
        .received_requests()
        .await
        .expect("the server records requests")
        .len()
}

#[tokio::test]
async fn a_search_page_is_priced_by_its_posts_and_the_distinct_users_it_includes() {
    let data: Vec<_> = (0..100)
        .map(|post| serde_json::json!({"id": format!("9{post}"), "text": "hello"}))
        .collect();
    let users: Vec<_> = (0..100)
        .map(|user| {
            let id = format!("7{}", user % 40);
            serde_json::json!({"id": id, "name": "n", "username": "u"})
        })
        .collect();
    let server = answering(
        "GET",
        "/2/tweets/search/recent",
        200,
        serde_json::json!({"data": data, "includes": {"users": users}}),
    )
    .await;
    let (client, log) = app_client(&server);

    client
        .search_posts("rust", 100)
        .send()
        .await
        .expect("search");
    let estimate = priced(&log);

    assert_eq!(estimate.total_micros, Some(900_000));
    assert_eq!(estimate.requests[0].endpoint, "/2/tweets/search/recent");
    assert_eq!(
        lines(&estimate.requests[0]),
        [
            ("Posts: Read", 100, Some(500_000)),
            ("User: Read", 40, Some(400_000)),
        ]
    );
    assert_eq!(received(&server).await, 1, "recording sends nothing");
}

#[tokio::test]
async fn a_resource_is_counted_once_between_two_drains() {
    let server = answering(
        "GET",
        "/2/tweets/search/recent",
        200,
        serde_json::json!({"data": posts(&["1"]), "includes": {"tweets": posts(&["1", "2"])}}),
    )
    .await;
    let (client, log) = app_client(&server);
    let search = || async {
        client
            .search_posts("rust", 10)
            .send()
            .await
            .expect("search");
    };

    search().await;
    search().await;
    let first = log.take();
    search().await;
    let second = log.take();

    assert_eq!(rows(&first[0]), [("Posts: Read", 2)]);
    assert_eq!(rows(&first[1]), []);
    assert_eq!(rows(&second[0]), [("Posts: Read", 2)]);
}

#[tokio::test]
async fn the_signed_in_users_own_reads_take_the_owned_price_once_their_id_is_known() {
    let server = MockServer::start().await;
    mount(
        &server,
        "GET",
        "/2/users/me",
        200,
        serde_json::json!({"data": {"id": "42", "name": "Alice", "username": "alice"}}),
    )
    .await;
    for user in ["42", "7"] {
        mount(
            &server,
            "GET",
            &format!("/2/users/{user}/bookmarks"),
            200,
            serde_json::json!({"data": posts(&["1", "2"])}),
        )
        .await;
    }
    let tmp = TempDir::new().expect("tempdir");
    let (client, log) = stored_client(tmp.path(), &server, YEAR_2100);
    record_owner(tmp.path(), "42");
    let bookmarks = |user: &'static str| {
        let client = client.clone();
        async move {
            client
                .get_bookmarks(user, 10)
                .send()
                .await
                .expect("bookmarks");
        }
    };

    bookmarks("42").await;
    let unknown_id = priced(&log);
    client
        .get_me()
        .send_saving_identity()
        .await
        .expect("who am I");
    let _ = log.take();
    bookmarks("42").await;
    let own = priced(&log);
    bookmarks("7").await;
    let another = priced(&log);
    client
        .send_request(&raw(
            "GET",
            format!("{}/2/users/42/bookmarks", server.uri()),
        ))
        .await
        .expect("raw bookmarks");
    let own_raw = priced(&log);

    assert_eq!(
        lines(&unknown_id.requests[0]),
        [("Posts: Read", 2, Some(10_000))]
    );
    assert_eq!(lines(&own.requests[0]), [("Owned Reads", 2, Some(2_000))]);
    assert_eq!(
        lines(&another.requests[0]),
        [("Posts: Read", 2, Some(10_000))]
    );
    assert_eq!(
        lines(&own_raw.requests[0]),
        [("Owned Reads", 2, Some(2_000))]
    );
}

/// A mock answering `alice` as account 42, and the bookmarks of 42, 43, and
/// 7, and 42's home timeline.
async fn own_reads() -> MockServer {
    let server = answering(
        "GET",
        "/2/users/me",
        200,
        serde_json::json!({"data": {"id": "42", "name": "Alice", "username": "alice"}}),
    )
    .await;
    for route in [
        "/2/users/42/bookmarks",
        "/2/users/43/bookmarks",
        "/2/users/7/bookmarks",
        "/2/users/42/timelines/reverse_chronological",
    ] {
        mount(
            &server,
            "GET",
            route,
            200,
            serde_json::json!({"data": posts(&["1", "2"])}),
        )
        .await;
    }
    server
}

/// A store in `dir` whose login `alice` is known to be account 42.
async fn identified_store(dir: &Path, server: &MockServer) {
    let (client, _) = stored_client(dir, server, YEAR_2100);
    client
        .get_me()
        .send_saving_identity()
        .await
        .expect("who am I");
}

/// The one recorded request of reading `user`'s bookmarks as `login`, before
/// any price.
async fn bookmarks_as(dir: &Path, server: &MockServer, user: &str, login: &str) -> RequestUnits {
    let (client, log) = client_over(&dir.join(".xurl"), server);
    client
        .get_bookmarks(user, 10)
        .username(login)
        .send()
        .await
        .expect("bookmarks");
    log.take().remove(0)
}

#[tokio::test]
async fn an_own_data_read_takes_the_normal_rate_until_its_account_is_the_recorded_owner() {
    let server = own_reads().await;
    let tmp = TempDir::new().expect("tempdir");
    identified_store(tmp.path(), &server).await;
    let read = || bookmarks_as(tmp.path(), &server, "42", "");

    let unrecorded = read().await;
    record_owner(tmp.path(), "7");
    let another = read().await;
    record_owner(tmp.path(), "42");
    let own = read().await;

    for (units, reason) in [
        (&unrecorded, UnconfirmedReason::OwnerUnknown),
        (&another, UnconfirmedReason::NotOwner),
    ] {
        let note = units.unconfirmed_owner.as_ref().expect("a note");
        assert_eq!(note.reason, reason);
        assert_eq!(note.app.as_deref(), Some(APP));
        assert_eq!(note.account_id, "42");
        assert_eq!(note.account_username.as_deref(), Some("alice"));
        assert!(note.me_resolves);
        let priced = price_units(std::slice::from_ref(units), Some(&card()));
        assert_eq!(
            lines(&priced.requests[0]),
            [("Posts: Read", 2, Some(10_000))]
        );
        assert_eq!(priced.requests[0].unconfirmed_owner.as_ref(), Some(note));
    }
    assert_eq!(own.unconfirmed_owner, None);
    let priced = price_units(&[own], Some(&card()));
    assert_eq!(
        lines(&priced.requests[0]),
        [("Owned Reads", 2, Some(2_000))]
    );
}

#[tokio::test]
async fn no_note_is_kept_where_the_owned_rate_never_applied() {
    let server = own_reads().await;
    let tmp = TempDir::new().expect("tempdir");
    identified_store(tmp.path(), &server).await;
    let (client, log) = client_over(&tmp.path().join(".xurl"), &server);

    let not_owned_reads = client
        .send_request(&raw(
            "GET",
            format!(
                "{}/2/users/42/timelines/reverse_chronological",
                server.uri()
            ),
        ))
        .await;
    not_owned_reads.expect("the home timeline");
    let timeline = priced(&log);
    let another_users = bookmarks_as(tmp.path(), &server, "7", "").await;
    let without_a_card = price_units(&[bookmarks_as(tmp.path(), &server, "42", "").await], None);

    assert_eq!(timeline.requests[0].unconfirmed_owner, None);
    assert_eq!(another_users.unconfirmed_owner, None);
    assert_eq!(without_a_card.requests[0].unconfirmed_owner, None);
}

#[tokio::test]
async fn the_note_says_whether_me_would_name_the_account_that_was_read() {
    let server = own_reads().await;
    let tmp = TempDir::new().expect("tempdir");
    identified_store(tmp.path(), &server).await;
    let file = tmp.path().join(".xurl");
    let mut store = TokenStore::new_with_path(&file.to_string_lossy());
    store
        .save_oauth2_token_for_app(APP, "bob", "BOB-ACCESS", "REFRESH", YEAR_2100)
        .expect("save bob");
    store
        .set_oauth2_user_id_for_app(APP, "bob", "43")
        .expect("name bob's account");
    store
        .save_oauth2_token_for_app(APP, "carol", "CAROL-ACCESS", "REFRESH", YEAR_2100)
        .expect("save carol");
    let me_resolves = |units: RequestUnits| units.unconfirmed_owner.expect("a note").me_resolves;

    store.set_default_user(APP, "alice").expect("default alice");
    let default_login = me_resolves(bookmarks_as(tmp.path(), &server, "42", "alice").await);
    let other_login = me_resolves(bookmarks_as(tmp.path(), &server, "43", "bob").await);
    store.set_default_user(APP, "carol").expect("default carol");
    let default_without_id = me_resolves(bookmarks_as(tmp.path(), &server, "42", "alice").await);

    assert!(default_login);
    assert!(!other_login);
    assert!(!default_without_id);
}

/// Ten posts with the one author and four media they include.
fn page_with_includes() -> serde_json::Value {
    let ids: Vec<String> = (1..=10).map(|id| id.to_string()).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    serde_json::json!({
        "data": posts(&ids),
        "includes": {
            "users": [{"id": "42", "username": "alice"}],
            "media": media(&["3_1", "3_2", "3_3", "3_4"]),
        },
    })
}

#[tokio::test]
async fn an_owners_timeline_prices_what_it_includes_at_the_owned_rate() {
    let server = own_reads().await;
    mount(
        &server,
        "GET",
        "/2/users/42/tweets",
        200,
        page_with_includes(),
    )
    .await;
    let tmp = TempDir::new().expect("tempdir");
    identified_store(tmp.path(), &server).await;
    record_owner(tmp.path(), "42");
    let (client, log) = client_over(&tmp.path().join(".xurl"), &server);

    client
        .send_request(&raw(
            "GET",
            format!(
                "{}/2/users/42/tweets?expansions=author_id,attachments.media_keys",
                server.uri()
            ),
        ))
        .await
        .expect("the timeline");

    assert_eq!(
        lines(&priced(&log).requests[0]),
        [("Owned Reads", 15, Some(15_000))]
    );
}

#[tokio::test]
async fn other_owned_reads_and_unconfirmed_owners_price_includes_at_their_own_rows() {
    let server = own_reads().await;
    mount(
        &server,
        "GET",
        "/2/users/42/tweets",
        200,
        page_with_includes(),
    )
    .await;
    let tmp = TempDir::new().expect("tempdir");
    identified_store(tmp.path(), &server).await;
    let timeline = || async {
        let (client, log) = client_over(&tmp.path().join(".xurl"), &server);
        client
            .send_request(&raw("GET", format!("{}/2/users/42/tweets", server.uri())))
            .await
            .expect("the timeline");
        priced(&log)
    };

    let unknown = timeline().await;
    record_owner(tmp.path(), "42");
    Mock::given(method("GET"))
        .and(path("/2/users/42/bookmarks"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": posts(&["1"]),
            "includes": {"users": [{"id": "5", "username": "eve"}]},
        })))
        .with_priority(1)
        .mount(&server)
        .await;
    let (client, log) = client_over(&tmp.path().join(".xurl"), &server);
    client
        .send_request(&raw(
            "GET",
            format!("{}/2/users/42/bookmarks", server.uri()),
        ))
        .await
        .expect("bookmarks");
    let bookmarks = priced(&log);

    assert_eq!(
        lines(&unknown.requests[0]),
        [
            ("Posts: Read", 10, Some(50_000)),
            ("User: Read", 1, Some(10_000)),
            ("Media: Read", 4, None),
        ]
    );
    assert_eq!(
        lines(&bookmarks.requests[0]),
        [
            ("Owned Reads", 1, Some(1_000)),
            ("User: Read", 1, Some(10_000)),
        ]
    );
}

#[tokio::test]
async fn an_owners_quote_prices_the_most_it_could_include_at_the_owned_rate() {
    let server = own_reads().await;
    let tmp = TempDir::new().expect("tempdir");
    identified_store(tmp.path(), &server).await;
    record_owner(tmp.path(), "42");
    let (client, _) = client_over(&tmp.path().join(".xurl"), &server);

    let quoted = client
        .quote(&raw(
            "GET",
            format!(
                "{}/2/users/42/tweets?max_results=10&expansions=author_id,attachments.media_keys",
                server.uri()
            ),
        ))
        .await
        .expect("a quote");

    let priced = price_units(&[quoted], Some(&card()));
    assert_eq!(
        lines(&priced.requests[0]),
        [("Owned Reads", 60, Some(60_000))]
    );
}

#[tokio::test]
async fn a_client_built_from_credentials_holds_no_account_to_note() {
    let server = own_reads().await;
    let (client, log) = user_client(&server);

    client
        .get_bookmarks("42", 10)
        .send()
        .await
        .expect("bookmarks");

    let priced = priced(&log);
    assert_eq!(
        lines(&priced.requests[0]),
        [("Posts: Read", 2, Some(10_000))]
    );
    assert_eq!(priced.requests[0].unconfirmed_owner, None);
}

#[tokio::test]
async fn a_new_post_is_priced_by_what_it_holds_both_quoted_and_sent() {
    let server = answering(
        "POST",
        "/2/tweets",
        201,
        serde_json::json!({"data": {"id": "1", "text": "hello"}}),
    )
    .await;
    let (client, log) = user_client(&server);
    let cases = [
        (
            client.create_post("see https://a.example", &[]),
            "Post: Create (with URL)",
            200_000,
        ),
        (
            client.create_post("see example.com", &[]),
            "Post: Create (with URL)",
            200_000,
        ),
        (
            client.reply_to_post("1", "thanks", &[]),
            "Post: Create (summoned)",
            10_000,
        ),
        (client.create_post("hello", &[]), "Post: Create", 15_000),
    ];

    for (call, row, amount) in cases {
        let before = received(&server).await;
        let quote = call.quote().await.expect("quote");
        assert_eq!(rows(&quote), [(row, 1)]);
        assert_eq!(received(&server).await, before, "a quote sends nothing");

        call.send().await.expect("post");
        let estimate = priced(&log);
        assert_eq!(lines(&estimate.requests[0]), [(row, 1, Some(amount))]);
    }
}

#[tokio::test]
async fn a_raw_request_is_priced_by_the_template_it_fits_on_the_clients_own_host() {
    let server = MockServer::start().await;
    let elsewhere = MockServer::start().await;
    for (on, verb, route) in [
        (&server, "DELETE", "/2/users/1/likes/2"),
        (&server, "GET", "/2/not/an/endpoint"),
        (&elsewhere, "GET", "/2/users/me"),
    ] {
        mount(
            on,
            verb,
            route,
            200,
            serde_json::json!({"data": {"id": "1"}}),
        )
        .await;
    }
    let (client, log) = user_client(&server);
    for options in [
        raw("DELETE", format!("{}/2/users/1/likes/2", server.uri())),
        raw("GET", format!("{}/2/not/an/endpoint?x=1", server.uri())),
        raw("GET", format!("{}/2/users/me", elsewhere.uri())),
    ] {
        client.send_request(&options).await.expect("sent");
    }

    let estimate = priced(&log);

    let [delete, unfitted, foreign] = &estimate.requests[..] else {
        panic!("three requests: {estimate:?}");
    };
    assert_eq!(delete.endpoint, "/2/users/{id}/likes/{tweet_id}");
    assert_eq!(lines(delete), [("Interaction: Delete", 1, Some(10_000))]);
    assert_eq!(unfitted.endpoint, "/2/not/an/endpoint");
    assert_eq!(unfitted.unpriced, Some(Unpriced::NoRow));
    assert_eq!(foreign.endpoint, "/2/users/me");
    assert_eq!(foreign.unpriced, Some(Unpriced::NoRow));
    assert_eq!(estimate.total_micros, Some(10_000));
}

#[tokio::test]
async fn a_refused_request_is_recorded_and_bills_nothing() {
    let server = MockServer::start().await;
    for (verb, route) in [("GET", "/2/tweets/search/recent"), ("POST", "/2/tweets")] {
        mount(
            &server,
            verb,
            route,
            403,
            serde_json::json!({"title": "Forbidden"}),
        )
        .await;
    }
    let (client, log) = user_client(&server);

    client
        .search_posts("rust", 10)
        .send()
        .await
        .expect_err("refused");
    client
        .create_post("hello", &[])
        .send()
        .await
        .expect_err("refused");
    let estimate = priced(&log);

    assert_eq!(estimate.total_micros, Some(0));
    assert_eq!(estimate.requests.len(), 2);
    for request in &estimate.requests {
        assert_eq!(lines(request), []);
        assert_eq!(request.unpriced, None);
    }
}

#[tokio::test]
async fn a_stream_records_nothing() {
    let server = answering(
        "GET",
        "/2/tweets/search/stream",
        200,
        serde_json::json!({"data": {"id": "1", "text": "hello"}}),
    )
    .await;
    let (client, log) = app_client(&server);

    let stream = client
        .stream_request(&raw(
            "GET",
            format!("{}/2/tweets/search/stream", server.uri()),
        ))
        .await
        .expect("stream opens");
    drop(stream);

    assert_eq!(log.take(), []);
}

#[tokio::test]
async fn clients_built_with_one_log_record_into_it() {
    let server = answering(
        "GET",
        "/2/tweets/search/recent",
        200,
        serde_json::json!({"data": []}),
    )
    .await;
    let log = RequestLog::new();
    for _ in 0..2 {
        Client::builder()
            .bearer("app-token")
            .base_url(server.uri())
            .request_log(log.clone())
            .build()
            .expect("client builds")
            .search_posts("rust", 10)
            .send()
            .await
            .expect("search");
    }

    assert_eq!(log.take().len(), 2);
    assert_eq!(log.take(), [], "one drain empties it");
}

#[tokio::test]
async fn a_search_quote_counts_the_most_its_expansions_could_add_and_sends_nothing() {
    let server = MockServer::start().await;
    let (client, _) = app_client(&server);
    let with_references = raw(
        "GET",
        format!(
            "{}/2/tweets/search/recent?query=rust&max_results=100&expansions=author_id,referenced_posts",
            server.uri()
        ),
    );

    let shortcut = client
        .search_posts("rust", 100)
        .quote()
        .await
        .expect("quote");
    let referencing = client.quote(&with_references).await.expect("quote");

    assert_eq!(rows(&shortcut), [("Posts: Read", 100), ("User: Read", 100)]);
    // Each of the 100 posts can reference two more.
    assert_eq!(
        rows(&referencing),
        [("Posts: Read", 300), ("User: Read", 100)]
    );
    assert_eq!(received(&server).await, 0);
}

#[tokio::test]
async fn a_refresh_records_the_identity_lookup_it_sends() {
    let server = MockServer::start().await;
    mount(
        &server,
        "POST",
        "/token",
        200,
        serde_json::json!({"access_token": "NEW", "refresh_token": "NEXT", "expires_in": 7200}),
    )
    .await;
    mount(
        &server,
        "GET",
        "/2/users/me",
        200,
        serde_json::json!({"data": {"id": "42", "name": "Alice", "username": "alice"}}),
    )
    .await;
    mount(
        &server,
        "GET",
        "/2/tweets/search/recent",
        200,
        serde_json::json!({"data": posts(&["1"])}),
    )
    .await;
    let tmp = TempDir::new().expect("tempdir");
    let (client, log) = stored_client(tmp.path(), &server, 1);

    client
        .search_posts("rust", 10)
        .send()
        .await
        .expect("search");
    let units = log.take();

    let endpoints: Vec<&str> = units.iter().map(|unit| unit.endpoint.as_str()).collect();
    assert_eq!(endpoints, ["/2/users/me", "/2/tweets/search/recent"]);
    assert_eq!(rows(&units[0]), [("User: Read", 1)]);
}

#[tokio::test]
async fn a_media_upload_quotes_and_records_each_request_it_makes() {
    let server = MockServer::start().await;
    let init = serde_json::json!({"data": {"id": "5", "media_key": "7_5"}});
    mount(
        &server,
        "POST",
        "/2/media/upload/initialize",
        200,
        init.clone(),
    )
    .await;
    mount(
        &server,
        "POST",
        "/2/media/upload/5/append",
        200,
        serde_json::json!({}),
    )
    .await;
    mount(&server, "POST", "/2/media/upload/5/finalize", 200, init).await;
    mount(
        &server,
        "GET",
        "/2/media/upload",
        200,
        serde_json::json!({"data": {"id": "5", "processing_info": {"state": "succeeded"}}}),
    )
    .await;
    let (client, log) = user_client(&server);
    let tmp = TempDir::new().expect("tempdir");
    let video = tmp.path().join("clip.mp4");
    // One byte past a chunk, so the upload appends twice.
    std::fs::write(&video, vec![0_u8; 4 * 1024 * 1024 + 1]).expect("write");
    let phases = [
        "/2/media/upload/initialize",
        "/2/media/upload/{id}/append",
        "/2/media/upload/{id}/append",
        "/2/media/upload/{id}/finalize",
        "/2/media/upload",
    ];

    let quoted = client.upload_media(&video).quote().await.expect("quote");
    assert_eq!(received(&server).await, 0, "a quote sends nothing");
    client.upload_media(&video).send().await.expect("upload");
    let sent = log.take();

    for units in [quoted, sent] {
        let endpoints: Vec<&str> = units.iter().map(|unit| unit.endpoint.as_str()).collect();
        assert_eq!(endpoints, phases);
    }
}

#[tokio::test]
async fn a_row_the_card_lacks_leaves_the_request_unpriced_and_no_card_prices_nothing() {
    let server = answering(
        "GET",
        "/2/tweets/search/recent",
        200,
        serde_json::json!({"data": posts(&["1"])}),
    )
    .await;
    let (client, log) = app_client(&server);
    client
        .search_posts("rust", 10)
        .send()
        .await
        .expect("search");
    let units = log.take();
    let mut card: serde_json::Value = serde_json::from_slice(FIXTURE).expect("the fixture is JSON");
    card["reads"]
        .as_array_mut()
        .expect("reads")
        .retain(|row| row["row"] != "Posts: Read");
    let lacking = RateCard::parse(card.to_string().as_bytes()).expect("parses");

    let unpriced = price_units(&units, Some(&lacking));
    let no_card = price_units(&units, None);

    assert_eq!(unpriced.requests[0].unpriced, Some(Unpriced::RowNotInCard));
    assert_eq!(lines(&unpriced.requests[0]), [("Posts: Read", 1, None)]);
    let only = unpriced.requests[0].lines.first();
    assert_eq!(
        only.and_then(|line| line.unpriced),
        Some(Unpriced::RowNotInCard)
    );
    assert_eq!(unpriced.total_micros, Some(0));
    assert_eq!(lines(&no_card.requests[0]), [("Posts: Read", 1, None)]);
    assert_eq!(no_card.total_micros, None);
}

/// An origin that answers 200 and hangs up before the body it declared.
async fn answering_without_its_body() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut request = [0u8; 4096];
        let _ = socket.read(&mut request).await;
        let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{";
        let _ = socket.write_all(answer).await;
    });
    format!("http://{address}")
}

#[tokio::test]
async fn a_read_whose_body_never_arrives_bills_the_most_it_could_return() {
    let log = RequestLog::new();
    let client = Client::builder()
        .bearer("app-token")
        .base_url(answering_without_its_body().await)
        .request_log(log.clone())
        .build()
        .expect("client builds");

    let search = client.search_posts("rust", 10).send();
    crate::common::bounded::within("the search", search)
        .await
        .expect_err("the body never arrives");

    assert_eq!(
        rows(&log.take()[0]),
        [("Posts: Read", 10), ("User: Read", 10)]
    );
}

#[tokio::test]
async fn a_post_and_a_user_with_the_same_id_are_two_resources() {
    let server = answering(
        "GET",
        "/2/tweets/search/recent",
        200,
        serde_json::json!({
            "data": posts(&["20"]),
            "includes": {"users": [{"id": "20", "name": "n", "username": "u"}]},
        }),
    )
    .await;
    let (client, log) = app_client(&server);

    client
        .search_posts("rust", 10)
        .send()
        .await
        .expect("search");

    assert_eq!(
        rows(&log.take()[0]),
        [("Posts: Read", 1), ("User: Read", 1)]
    );
}

#[tokio::test]
async fn a_raw_path_two_templates_fit_equally_keeps_its_path_and_has_no_price() {
    // `/2/broadcasts/scheduled/{id}` and `/2/broadcasts/{id}/chat` both fit.
    let server = answering(
        "GET",
        "/2/broadcasts/scheduled/chat",
        200,
        serde_json::json!({"data": {"id": "1"}}),
    )
    .await;
    let (client, log) = user_client(&server);

    client
        .send_request(&raw(
            "GET",
            format!("{}/2/broadcasts/scheduled/chat", server.uri()),
        ))
        .await
        .expect("sent");
    let request = &priced(&log).requests[0];

    assert_eq!(request.endpoint, "/2/broadcasts/scheduled/chat");
    assert_eq!(request.unpriced, Some(Unpriced::NoRow));
}

fn media(keys: &[&str]) -> serde_json::Value {
    keys.iter()
        .map(|key| serde_json::json!({"media_key": key, "type": "photo"}))
        .collect()
}

#[tokio::test]
async fn media_the_card_lacks_are_counted_unpriced_and_their_posts_keep_their_price() {
    let data: Vec<_> = (0..10)
        .map(|post| serde_json::json!({"id": format!("9{post}"), "text": "hello"}))
        .collect();
    let server = answering(
        "GET",
        "/2/tweets/search/recent",
        200,
        serde_json::json!({"data": data, "includes": {"media": media(&["3_1", "3_2", "3_3", "3_4"])}}),
    )
    .await;
    let (client, log) = app_client(&server);

    client
        .search_posts("rust", 10)
        .send()
        .await
        .expect("search");
    let estimate = priced(&log);
    let request = &estimate.requests[0];

    assert_eq!(
        lines(request),
        [("Posts: Read", 10, Some(50_000)), ("Media: Read", 4, None),]
    );
    assert_eq!(request.unpriced, None);
    assert_eq!(request.lines[0].unpriced, None);
    assert_eq!(request.lines[1].unpriced, Some(Unpriced::RowNotInCard));
    assert_eq!(estimate.total_micros, Some(50_000));
}

#[tokio::test]
async fn a_media_object_counts_once_under_its_media_key() {
    let server = MockServer::start().await;
    for data in ["1", "2"] {
        Mock::given(method("GET"))
            .and(path("/2/tweets/search/recent"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": posts(&[data]),
                "includes": {"media": media(&["3_1", "3_2"])},
            })))
            .up_to_n_times(1)
            .mount(&server)
            .await;
    }
    let (client, log) = app_client(&server);

    for _ in 0..2 {
        client
            .search_posts("rust", 10)
            .send()
            .await
            .expect("search");
    }
    let sent = log.take();

    assert_eq!(rows(&sent[0]), [("Posts: Read", 1), ("Media: Read", 2)]);
    assert_eq!(rows(&sent[1]), [("Posts: Read", 1)]);
}

#[tokio::test]
async fn a_media_object_without_a_key_is_counted() {
    let server = answering(
        "GET",
        "/2/tweets/search/recent",
        200,
        serde_json::json!({
            "data": posts(&["1"]),
            "includes": {"media": [{"type": "photo"}, {"type": "video"}]},
        }),
    )
    .await;
    let (client, log) = app_client(&server);

    client
        .search_posts("rust", 10)
        .send()
        .await
        .expect("search");

    assert_eq!(
        rows(&log.take()[0]),
        [("Posts: Read", 1), ("Media: Read", 2)]
    );
}

#[tokio::test]
async fn included_polls_and_places_are_counted_under_their_own_rows() {
    let server = answering(
        "GET",
        "/2/tweets/search/recent",
        200,
        serde_json::json!({
            "data": posts(&["1"]),
            "includes": {
                "polls": [{"id": "7", "options": []}],
                "places": [{"id": "abc", "full_name": "Somewhere"}],
            },
        }),
    )
    .await;
    let (client, log) = app_client(&server);

    client
        .search_posts("rust", 10)
        .send()
        .await
        .expect("search");

    assert_eq!(
        rows(&log.take()[0]),
        [("Posts: Read", 1), ("Poll: Read", 1), ("Place: Read", 1)]
    );
}

#[tokio::test]
async fn a_quote_counts_the_most_media_polls_and_places_its_expansions_could_add() {
    let server = MockServer::start().await;
    let (client, _) = app_client(&server);
    let options = raw(
        "GET",
        format!(
            "{}/2/tweets/search/recent?query=rust&max_results=10&expansions=attachments.media_keys,attachments.poll_ids,geo.place_id",
            server.uri()
        ),
    );

    let quote = client.quote(&options).await.expect("quote");
    let estimate = price_units(std::slice::from_ref(&quote), Some(&card()));

    assert_eq!(
        rows(&quote),
        [
            ("Posts: Read", 10),
            ("Media: Read", 40),
            ("Poll: Read", 10),
            ("Place: Read", 10),
        ]
    );
    assert_eq!(
        lines(&estimate.requests[0]),
        [
            ("Posts: Read", 10, Some(50_000)),
            ("Media: Read", 40, None),
            ("Poll: Read", 10, None),
            ("Place: Read", 10, None),
        ]
    );
}
