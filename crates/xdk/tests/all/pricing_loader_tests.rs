//! The rate card loader: what it fetches, what it keeps in its cache file,
//! and what it reports when there is no card. Every URL here is a mock or an
//! address nothing listens on.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing::instrument::WithSubscriber;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xdk::api::pricing::{
    LoadedRateCard, PRICING_TARGET, RateCardUnavailable, UnavailableReason, cached_rate_card,
    load_rate_card,
};

use crate::common;
use crate::common::bounded::within;
use crate::common::captured::Captured;

const CARD: &str = include_str!("../fixtures/x-api-rates.json");
const AGENT: &str = "pricing-test/1";
const CARD_PATH: &str = "/pricing/x-api-rates.json";

fn card_url(server: &MockServer) -> String {
    format!("{}{CARD_PATH}", server.uri())
}

async fn serve(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(CARD_PATH))
        .respond_with(response)
        .mount(server)
        .await;
}

fn serving_card() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_string(CARD)
}

async fn requests(server: &MockServer) -> usize {
    server
        .received_requests()
        .await
        .expect("requests recorded")
        .len()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("after the epoch")
        .as_secs()
}

/// A card dated `as_of`, so a test can tell which card served.
fn card_dated(as_of: &str) -> Value {
    let mut card: Value = serde_json::from_str(CARD).expect("fixture card");
    card["as_of"] = json!(as_of);
    card
}

/// A cache filled from `url` `age_secs` ago.
fn write_cache(cache: &Path, url: &str, age_secs: u64, card: &Value) {
    let file = json!({"url": url, "fetched_at": now() - age_secs, "card": card});
    std::fs::write(cache, file.to_string()).expect("write cache");
}

fn read_cache(cache: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(cache).expect("cache file")).expect("cache JSON")
}

fn cache_in(dir: &TempDir) -> PathBuf {
    dir.path().join("x-api-rates.json")
}

async fn load(url: Option<&str>, cache: &Path) -> Result<LoadedRateCard, RateCardUnavailable> {
    within("the rate card load", load_rate_card(url, cache, AGENT)).await
}

#[tokio::test]
async fn a_card_fetched_seven_hours_ago_serves_without_a_request() {
    let server = MockServer::start().await;
    serve(&server, serving_card()).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);
    write_cache(
        &cache,
        &card_url(&server),
        7 * 3600,
        &card_dated("2026-01-01"),
    );

    let loaded = load(Some(&card_url(&server)), &cache).await.expect("loads");

    assert_eq!(loaded.card.as_of, "2026-01-01");
    assert!(!loaded.stale);
    assert!(loaded.age >= Duration::from_secs(7 * 3600));
    assert_eq!(requests(&server).await, 0);
}

#[tokio::test]
async fn a_card_fetched_nine_hours_ago_is_fetched_again_and_rewritten() {
    let server = MockServer::start().await;
    serve(&server, serving_card()).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);
    write_cache(
        &cache,
        &card_url(&server),
        9 * 3600,
        &card_dated("2026-01-01"),
    );

    let loaded = load(Some(&card_url(&server)), &cache).await.expect("loads");

    assert_eq!(loaded.card.as_of, "2026-12-12");
    assert!(!loaded.stale);
    assert!(loaded.age < Duration::from_secs(60));
    let received = server.received_requests().await.expect("requests recorded");
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].headers["user-agent"], AGENT);
    let written = read_cache(&cache);
    assert_eq!(written["card"]["as_of"], "2026-12-12");
    assert!(written["fetched_at"].as_u64().expect("fetch time") >= now() - 60);
}

#[tokio::test]
async fn a_failed_refresh_serves_the_older_card_as_stale() {
    let server = MockServer::start().await;
    serve(&server, ResponseTemplate::new(500)).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);
    write_cache(
        &cache,
        &card_url(&server),
        9 * 3600,
        &card_dated("2026-01-01"),
    );

    let loaded = load(Some(&card_url(&server)), &cache).await.expect("loads");

    assert_eq!(loaded.card.as_of, "2026-01-01");
    assert!(loaded.stale);
    assert!(loaded.age >= Duration::from_secs(9 * 3600));
}

#[tokio::test]
async fn an_unreachable_url_with_no_cache_names_the_fetch_failure() {
    let dir = TempDir::new().expect("tempdir");
    let url = format!("{}{CARD_PATH}", common::CLOSED);

    let unavailable = load(Some(&url), &cache_in(&dir))
        .await
        .expect_err("no card");

    assert_eq!(unavailable.reason, UnavailableReason::FetchFailed);
    assert!(
        unavailable.message.to_lowercase().contains("refused"),
        "the message names the cause: {}",
        unavailable.message
    );
}

#[tokio::test]
async fn no_url_sends_nothing_and_says_fetching_is_off() {
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);
    write_cache(&cache, "http://127.0.0.1:1", 60, &card_dated("2026-01-01"));

    let unavailable = load(None, &cache).await.expect_err("turned off");

    assert_eq!(unavailable.reason, UnavailableReason::FetchingOff);
}

#[tokio::test]
async fn a_format_version_this_build_does_not_read_is_invalid() {
    let server = MockServer::start().await;
    let mut card: Value = serde_json::from_str(CARD).expect("fixture card");
    card["format_version"] = json!(2);
    serve(&server, ResponseTemplate::new(200).set_body_json(card)).await;
    let dir = TempDir::new().expect("tempdir");

    let unavailable = load(Some(&card_url(&server)), &cache_in(&dir))
        .await
        .expect_err("refused");

    assert_eq!(unavailable.reason, UnavailableReason::CardInvalid);
    assert!(
        unavailable.message.contains("format_version is 2"),
        "{}",
        unavailable.message
    );
}

/// A server that declares a 10 MB body, sends 300 KiB of it, and then holds
/// the connection open, so only a reader that stops at the cap answers before
/// the fetch timeout.
async fn serve_an_endless_body() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut request = [0u8; 4096];
        let _ = socket.read(&mut request).await;
        let head = "HTTP/1.1 200 OK\r\nContent-Length: 10485760\r\n\r\n";
        let _ = socket.write_all(head.as_bytes()).await;
        let _ = socket.write_all(&vec![b' '; 300 * 1024]).await;
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    format!("http://{address}{CARD_PATH}")
}

#[tokio::test]
async fn a_body_over_the_cap_is_refused_before_the_rest_is_read() {
    let url = serve_an_endless_body().await;
    let dir = TempDir::new().expect("tempdir");

    let unavailable = load(Some(&url), &cache_in(&dir))
        .await
        .expect_err("refused");

    assert_eq!(unavailable.reason, UnavailableReason::CardInvalid);
    assert!(
        unavailable.message.contains("256 KiB"),
        "{}",
        unavailable.message
    );
}

#[tokio::test]
async fn a_failed_fetch_holds_off_the_next_one_for_an_hour() {
    let server = MockServer::start().await;
    serve(&server, ResponseTemplate::new(500)).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);
    let url = card_url(&server);
    let age_the_failure = |minutes: u64| {
        let mut file = read_cache(&cache);
        file["failure"]["at"] = json!(now() - minutes * 60);
        std::fs::write(&cache, file.to_string()).expect("write cache");
    };

    let first = load(Some(&url), &cache).await.expect_err("500");
    assert_eq!(first.reason, UnavailableReason::FetchFailed);
    assert_eq!(requests(&server).await, 1);

    age_the_failure(30);
    let held = load(Some(&url), &cache).await.expect_err("held");
    assert_eq!(held.reason, UnavailableReason::FetchFailed);
    assert!(held.message.contains("500"), "{}", held.message);
    assert_eq!(requests(&server).await, 1, "no request inside the hour");

    age_the_failure(61);
    load(Some(&url), &cache).await.expect_err("500 again");
    assert_eq!(requests(&server).await, 2);
}

#[tokio::test]
async fn a_redirect_from_the_rates_url_is_not_followed() {
    let server = MockServer::start().await;
    serve(
        &server,
        ResponseTemplate::new(302).insert_header("location", "/elsewhere.json"),
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/elsewhere.json"))
        .respond_with(serving_card())
        .mount(&server)
        .await;
    let dir = TempDir::new().expect("tempdir");

    let unavailable = load(Some(&card_url(&server)), &cache_in(&dir))
        .await
        .expect_err("not followed");

    assert_eq!(unavailable.reason, UnavailableReason::FetchFailed);
    assert!(
        unavailable.message.contains("302")
            && unavailable.message.contains("redirects are not followed"),
        "{}",
        unavailable.message
    );
    assert_eq!(requests(&server).await, 1);
}

#[tokio::test]
async fn the_cache_alone_serves_an_old_card_and_reports_an_empty_cache() {
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);

    let empty = cached_rate_card(&cache).expect_err("nothing cached");
    assert_eq!(empty.reason, UnavailableReason::NotCached);

    write_cache(
        &cache,
        "http://127.0.0.1:1",
        48 * 3600,
        &card_dated("2026-01-01"),
    );
    let loaded = cached_rate_card(&cache).expect("cached");
    assert_eq!(loaded.card.as_of, "2026-01-01");
    assert!(loaded.stale);
}

#[tokio::test]
async fn a_cache_that_cannot_be_written_still_yields_the_card_and_warns_once() {
    let server = MockServer::start().await;
    serve(&server, serving_card()).await;
    let dir = TempDir::new().expect("tempdir");
    // A regular file where the cache's directory would be refuses the write on
    // every platform.
    let blocker = dir.path().join("store");
    std::fs::write(&blocker, "a file").expect("write blocker");
    let cache = blocker.join("x-api-rates.json");
    let log = Captured::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();

    let loaded = load(Some(&card_url(&server)), &cache)
        .with_subscriber(subscriber)
        .await
        .expect("loads");

    assert_eq!(loaded.card.as_of, "2026-12-12");
    let warned: Vec<String> = log
        .text()
        .lines()
        .filter(|line| line.contains(PRICING_TARGET))
        .map(str::to_string)
        .collect();
    assert_eq!(warned.len(), 1, "one warning: {warned:?}");
    assert!(warned[0].contains("WARN"), "{}", warned[0]);
    assert!(
        warned[0].contains(&cache.display().to_string()),
        "{}",
        warned[0]
    );
}

#[tokio::test]
async fn a_card_or_a_failure_cached_from_another_url_is_not_reused() {
    let broken = MockServer::start().await;
    serve(&broken, ResponseTemplate::new(500)).await;
    let first = MockServer::start().await;
    serve(&first, serving_card()).await;
    let second = MockServer::start().await;
    serve(&second, serving_card()).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);

    load(Some(&card_url(&broken)), &cache)
        .await
        .expect_err("no card from a broken URL");
    load(Some(&card_url(&first)), &cache)
        .await
        .expect("the other URL's failure holds nothing off");
    load(Some(&card_url(&second)), &cache).await.expect("loads");

    assert_eq!(requests(&first).await, 1);
    assert_eq!(
        requests(&second).await,
        1,
        "the first URL's card is not the second's"
    );
}

const ETAG: &str = "\"v1\"";

/// A cache filled from `url` nine hours ago with the card's `ETag`.
fn write_stale_cache(cache: &Path, url: &str, etag: &str, card: &Value) {
    let file = json!({
        "url": url,
        "fetched_at": now() - 9 * 3600,
        "card": card,
        "etag": etag,
    });
    std::fs::write(cache, file.to_string()).expect("write cache");
}

/// Makes the cached card nine hours old, so the next load fetches.
fn age(cache: &Path) {
    let mut file = read_cache(cache);
    file["fetched_at"] = json!(now() - 9 * 3600);
    std::fs::write(cache, file.to_string()).expect("write cache");
}

/// The `If-None-Match` of each request `server` was sent, in order.
async fn if_none_match(server: &MockServer) -> Vec<Option<String>> {
    server
        .received_requests()
        .await
        .expect("requests recorded")
        .iter()
        .map(|request| {
            request
                .headers
                .get("if-none-match")
                .map(|value| value.to_str().expect("ascii").to_string())
        })
        .collect()
}

#[tokio::test]
async fn an_unchanged_card_answers_304_and_serves_as_new() {
    let server = MockServer::start().await;
    serve(&server, ResponseTemplate::new(304)).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);
    write_stale_cache(&cache, &card_url(&server), ETAG, &card_dated("2026-01-01"));

    let loaded = load(Some(&card_url(&server)), &cache).await.expect("loads");

    assert_eq!(if_none_match(&server).await, [Some(ETAG.to_string())]);
    assert_eq!(loaded.card.as_of, "2026-01-01");
    assert!(!loaded.stale);
    assert!(loaded.age < Duration::from_secs(60));
    let written = read_cache(&cache);
    assert_eq!(written["card"]["as_of"], "2026-01-01");
    assert_eq!(written["etag"], ETAG);
    assert!(written["fetched_at"].as_u64().expect("fetch time") >= now() - 60);
    assert_eq!(written.get("failure"), None);
}

#[tokio::test]
async fn a_fetched_etag_is_sent_when_the_card_is_stale_again() {
    let server = MockServer::start().await;
    serve(&server, serving_card().insert_header("etag", ETAG)).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);

    load(Some(&card_url(&server)), &cache).await.expect("loads");
    assert_eq!(read_cache(&cache)["etag"], ETAG);
    age(&cache);
    load(Some(&card_url(&server)), &cache).await.expect("loads");

    assert_eq!(if_none_match(&server).await, [None, Some(ETAG.to_string())]);
}

#[tokio::test]
async fn a_card_served_without_an_etag_clears_the_stored_one() {
    let server = MockServer::start().await;
    serve(&server, serving_card()).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);
    write_stale_cache(&cache, &card_url(&server), ETAG, &card_dated("2026-01-01"));

    load(Some(&card_url(&server)), &cache).await.expect("loads");
    assert_eq!(read_cache(&cache).get("etag"), None);
    age(&cache);
    load(Some(&card_url(&server)), &cache).await.expect("loads");

    assert_eq!(if_none_match(&server).await, [Some(ETAG.to_string()), None]);
}

#[tokio::test]
async fn an_etag_from_another_url_or_an_unreadable_card_is_not_sent() {
    let server = MockServer::start().await;
    serve(&server, serving_card()).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);

    write_stale_cache(
        &cache,
        "http://127.0.0.1:1",
        ETAG,
        &card_dated("2026-01-01"),
    );
    load(Some(&card_url(&server)), &cache).await.expect("loads");
    let mut unreadable = card_dated("2026-01-01");
    unreadable["format_version"] = json!(99);
    write_stale_cache(&cache, &card_url(&server), ETAG, &unreadable);
    load(Some(&card_url(&server)), &cache).await.expect("loads");

    assert_eq!(if_none_match(&server).await, [None, None]);
}

#[tokio::test]
async fn a_304_to_a_request_without_an_etag_is_a_fetch_failure() {
    let server = MockServer::start().await;
    serve(&server, ResponseTemplate::new(304)).await;
    let dir = TempDir::new().expect("tempdir");

    let unavailable = load(Some(&card_url(&server)), &cache_in(&dir))
        .await
        .expect_err("no card");

    assert_eq!(unavailable.reason, UnavailableReason::FetchFailed);
    assert!(
        unavailable.message.contains("304"),
        "{}",
        unavailable.message
    );
}

#[tokio::test]
async fn a_failed_refresh_keeps_the_etag_for_the_next_one() {
    let server = MockServer::start().await;
    serve(&server, ResponseTemplate::new(500)).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);
    write_stale_cache(&cache, &card_url(&server), ETAG, &card_dated("2026-01-01"));

    load(Some(&card_url(&server)), &cache)
        .await
        .expect("stale card");
    assert_eq!(read_cache(&cache)["etag"], ETAG);
    let mut file = read_cache(&cache);
    file["failure"]["at"] = json!(now() - 61 * 60);
    std::fs::write(&cache, file.to_string()).expect("write cache");
    load(Some(&card_url(&server)), &cache)
        .await
        .expect("stale card");

    assert_eq!(
        if_none_match(&server).await,
        [Some(ETAG.to_string()), Some(ETAG.to_string())]
    );
}

#[tokio::test]
async fn an_etag_that_is_not_visible_ascii_is_not_kept() {
    let server = MockServer::start().await;
    let opaque = reqwest::header::HeaderValue::from_bytes(b"\"v\xff\"").expect("obs-text");
    serve(&server, serving_card().insert_header("etag", opaque)).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);

    load(Some(&card_url(&server)), &cache).await.expect("loads");
    assert_eq!(read_cache(&cache).get("etag"), None);
    age(&cache);
    let loaded = load(Some(&card_url(&server)), &cache).await.expect("loads");

    assert!(!loaded.stale, "a fresh card, not a failed request");
    assert_eq!(if_none_match(&server).await, [None, None]);
}

#[tokio::test]
async fn a_cached_etag_no_header_can_carry_is_dropped_and_the_card_refreshes() {
    let server = MockServer::start().await;
    serve(&server, serving_card()).await;
    let dir = TempDir::new().expect("tempdir");
    let cache = cache_in(&dir);
    let held = card_dated("2026-01-01");
    write_stale_cache(&cache, &card_url(&server), "\"v\u{1}\"", &held);

    let loaded = load(Some(&card_url(&server)), &cache).await.expect("loads");

    assert!(
        !loaded.stale,
        "a fresh card, not a request that fails to build"
    );
    assert_eq!(read_cache(&cache).get("etag"), None);
    assert_eq!(if_none_match(&server).await, [None]);
}
