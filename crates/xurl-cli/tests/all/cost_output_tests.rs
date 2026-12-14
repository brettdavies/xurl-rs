//! The `cost` a run reports: on the documents that close stderr, on a dry
//! run's envelope, and as text output's one line. Every request and every rate
//! card fetch goes to a local mock.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use assert_cmd::Command;
use serde_json::{Value, json};
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xdk::store::TokenStore;
use xurl::cli::envelope::envelope_schema;

use crate::common;
use crate::envelope_schema_tests::{variant, violation};

const CARD: &str = include_str!("../../../xdk/tests/fixtures/x-api-rates.json");
const APP: &str = "cost-app";
const DOCS: &str =
    "https://github.com/brettdavies/xurl-rs/blob/main/crates/xurl-cli/README.md#cost-estimates";

/// A mock X API, a mock rates origin, and a store holding one live `OAuth2`
/// login whose account id is not yet known.
struct World {
    api: MockServer,
    rates: MockServer,
    dir: TempDir,
}

impl World {
    async fn serving(card: ResponseTemplate) -> Self {
        let world = Self {
            api: MockServer::start().await,
            rates: MockServer::start().await,
            dir: TempDir::new().expect("tempdir"),
        };
        Mock::given(method("GET"))
            .and(path("/card.json"))
            .respond_with(card)
            .mount(&world.rates)
            .await;
        let mut store = TokenStore::new_with_path(&world.store().to_string_lossy());
        store
            .add_app(APP, "CLIENT-ID", "CLIENT-SECRET")
            .expect("add app");
        store
            .save_oauth2_token_for_app(APP, "alice", "ACCESS", "REFRESH", now() + 3600)
            .expect("save the login");
        world
    }

    async fn priced() -> Self {
        Self::serving(ResponseTemplate::new(200).set_body_string(CARD)).await
    }

    fn store(&self) -> PathBuf {
        self.dir.path().join("auth.yml")
    }

    fn card_url(&self) -> String {
        format!("{}/card.json", self.rates.uri())
    }

    /// The card cached as a fetch from [`Self::card_url`] `age` seconds ago
    /// left it.
    fn cache_card(&self, age: u64) {
        let card: Value = serde_json::from_str(CARD).expect("the fixture card");
        let file = json!({"url": self.card_url(), "fetched_at": now() - age, "card": card});
        std::fs::write(self.dir.path().join("x-api-rates.json"), file.to_string())
            .expect("write the cache");
    }

    async fn answer(&self, verb: &str, route: &str, status: u16, body: Value) {
        Mock::given(method(verb))
            .and(path(route))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(&self.api)
            .await;
    }

    async fn answer_new_post(&self) {
        let body = json!({"data": {"id": "1", "text": "hello"}});
        self.answer("POST", "/2/tweets", 201, body).await;
    }

    async fn answer_me(&self) {
        let body = json!({"data": {"id": "42", "name": "Alice", "username": "alice"}});
        self.answer("GET", "/2/users/me", 200, body).await;
    }

    /// `xr` against the mock API, fetching the card from `rates_url`.
    fn xr_fetching(&self, rates_url: &str) -> Command {
        let mut cmd = common::xr_with_store(&self.store());
        cmd.env("API_BASE_URL", self.api.uri())
            .env("XURL_RATES_URL", rates_url);
        cmd
    }

    fn xr(&self) -> Command {
        self.xr_fetching(&self.card_url())
    }

    async fn rate_fetches(&self) -> usize {
        received(&self.rates).await
    }
}

async fn received(server: &MockServer) -> usize {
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

struct Ran {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Ran {
    /// The one document on stderr.
    fn closing(&self) -> Value {
        declared(
            serde_json::from_str(&self.stderr)
                .unwrap_or_else(|e| panic!("stderr is one document: {e}: {:?}", self.stderr)),
        )
    }

    /// The one document on stdout.
    fn document(&self) -> Value {
        declared(
            serde_json::from_str(&self.stdout)
                .unwrap_or_else(|e| panic!("stdout is one document: {e}: {:?}", self.stdout)),
        )
    }
}

/// `document`, held to the variant of the envelope schema its `status` names.
/// X's own response has no `status` and passes through.
fn declared(document: Value) -> Value {
    if let Some(status) = document["status"].as_str() {
        let schema = envelope_schema();
        let problem = violation(&document, variant(&schema, status), &schema);
        assert_eq!(problem, None, "{document}");
    }
    document
}

fn run(mut cmd: Command, args: &[&str]) -> Ran {
    let output = cmd.args(args).output().expect("xr runs");
    Ran {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// Each billed line of `cost` as `(row, count, amount)`, request by request.
fn lines(cost: &Value) -> Vec<Vec<(String, u64, Option<String>)>> {
    cost["requests"]
        .as_array()
        .expect("requests")
        .iter()
        .map(|request| {
            request["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|line| {
                    (
                        line["row"].as_str().expect("row").to_string(),
                        line["count"].as_u64().expect("count"),
                        line["amount"].as_str().map(str::to_string),
                    )
                })
                .collect()
        })
        .collect()
}

fn line(row: &str, count: u64, amount: &str) -> (String, u64, Option<String>) {
    (row.to_string(), count, Some(amount.to_string()))
}

#[tokio::test]
async fn a_post_with_a_link_closes_stderr_with_its_cost_and_leaves_stdout_alone() {
    let world = World::priced().await;
    world.answer_new_post().await;

    let ran = run(world.xr(), &["--output", "json", "post", "see example.com"]);

    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(ran.document()["data"]["id"], "1");
    assert_eq!(ran.document().get("cost"), None, "stdout is X's response");
    let closing = ran.closing();
    assert_eq!(closing["status"], "ok");
    let cost = &closing["cost"];
    assert_eq!(cost["basis"], "estimate");
    assert_eq!(cost["currency"], "USD");
    assert_eq!(cost["total"], "0.200");
    assert_eq!(cost["requests"][0]["method"], "POST");
    assert_eq!(cost["requests"][0]["endpoint"], "/2/tweets");
    assert_eq!(cost["requests"][0]["lines"][0]["unit"], "request");
    assert_eq!(lines(cost), [[line("Post: Create (with URL)", 1, "0.200")]]);
    assert_eq!(cost["rates"]["as_of"], "2026-12-12");
    assert!(cost["rates"]["age_secs"].as_u64().is_some(), "{cost}");
    assert_eq!(cost["rates"].get("stale"), None);
    assert_eq!(cost.get("unavailable"), None);
}

#[tokio::test]
async fn a_run_with_no_reachable_card_succeeds_and_says_why() {
    let world = World::priced().await;
    world.answer_me().await;

    let ran = run(
        world.xr_fetching("http://127.0.0.1:1/card.json"),
        &["--output", "json", "whoami"],
    );

    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    let cost = &ran.closing()["cost"];
    assert_eq!(cost.get("total"), None);
    assert_eq!(cost.get("rates"), None);
    assert_eq!(cost["unavailable"]["reason"], "fetch-failed");
    assert_eq!(cost["unavailable"]["docs"], DOCS);
    assert!(
        cost["unavailable"]["message"]
            .as_str()
            .is_some_and(|m| !m.is_empty())
    );
    assert_eq!(cost["requests"][0]["lines"][0]["row"], "User: Read");
    assert_eq!(cost["requests"][0]["lines"][0].get("amount"), None);
}

#[tokio::test]
async fn each_way_of_having_no_card_names_its_reason() {
    let world =
        World::serving(ResponseTemplate::new(200).set_body_json(json!({"format_version": 99})))
            .await;
    world.answer_me().await;

    let off = run(world.xr_fetching("off"), &["--output", "json", "whoami"]);
    assert_eq!(
        off.closing()["cost"]["unavailable"]["reason"],
        "fetching-off"
    );
    assert_eq!(world.rate_fetches().await, 0);

    let invalid = run(world.xr(), &["--output", "json", "whoami"]);
    assert_eq!(
        invalid.closing()["cost"]["unavailable"]["reason"],
        "card-invalid"
    );

    let uncached = run(
        world.xr_fetching("http://127.0.0.1:1/card.json"),
        &["--dry-run", "--output", "json", "whoami"],
    );
    assert_eq!(
        uncached.document()["cost"]["unavailable"]["reason"],
        "not-cached"
    );
}

#[tokio::test]
async fn a_command_that_looks_up_a_handle_first_reports_both_requests() {
    let world = World::priced().await;
    world.answer_me().await;
    let bob = json!({"data": [{"id": "7", "name": "Bob", "username": "bob"}]});
    world.answer("GET", "/2/users/by", 200, bob).await;
    let following = json!({"data": {"following": true, "pending_follow": false}});
    world
        .answer("POST", "/2/users/42/following", 200, following)
        .await;
    // Stores the caller's id, so the follow sends no lookup of its own.
    assert_eq!(run(world.xr(), &["whoami"]).code, Some(0));

    let ran = run(world.xr(), &["--output", "json", "follow", "@bob"]);

    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    let cost = &ran.closing()["cost"];
    assert_eq!(
        lines(cost),
        [
            [line("User: Read", 1, "0.010")],
            [line("User Interaction: Create", 1, "0.015")],
        ]
    );
    assert_eq!(cost["total"], "0.025");
}

#[tokio::test]
async fn a_run_failing_on_its_second_request_carries_the_cost_of_the_first() {
    let world = World::priced().await;
    world.answer_me().await;
    let bob = json!({"data": [{"id": "7", "name": "Bob", "username": "bob"}]});
    world.answer("GET", "/2/users/by", 200, bob).await;
    let refused = json!({"title": "Forbidden", "detail": "no", "type": "about:blank"});
    world
        .answer("POST", "/2/users/42/following", 403, refused)
        .await;
    assert_eq!(run(world.xr(), &["whoami"]).code, Some(0));

    let ran = run(world.xr(), &["--output", "json", "follow", "@bob"]);

    assert_eq!(ran.code, Some(1), "{}", ran.stderr);
    let envelope = ran.closing();
    assert_eq!(envelope["reason"], "forbidden");
    let cost = &envelope["cost"];
    assert_eq!(cost["total"], "0.010");
    assert_eq!(cost["requests"].as_array().map(Vec::len), Some(2));
    assert_eq!(cost["requests"][1]["lines"], json!([]));
}

#[tokio::test]
async fn a_run_whose_only_request_was_refused_carries_no_cost() {
    let world = World::priced().await;
    let refused = json!({"title": "Forbidden", "detail": "no", "type": "about:blank"});
    world.answer("POST", "/2/tweets", 403, refused).await;

    let ran = run(world.xr(), &["--output", "json", "post", "hello"]);

    assert_eq!(ran.code, Some(1), "{}", ran.stderr);
    assert_eq!(ran.closing().get("cost"), None, "nothing was billed");
    assert_eq!(world.rate_fetches().await, 0);
}

#[tokio::test]
async fn text_output_prints_one_cost_line_and_quiet_prints_none() {
    let world = World::priced().await;
    world.answer_new_post().await;

    let spoken = run(world.xr(), &["post", "hello"]);
    let quiet = run(world.xr(), &["--quiet", "post", "hello"]);
    let off = run(world.xr_fetching("off"), &["post", "hello"]);
    // The cache records its URL, so the card the first run fetched is not
    // reused for this one.
    let unpriced = run(
        world.xr_fetching("http://127.0.0.1:1/card.json"),
        &["post", "hello"],
    );

    assert_eq!(
        spoken.stderr,
        "cost: ~$0.015 for 1 request (est., X rates as of 2026-12-12)\n"
    );
    assert_eq!(quiet.stderr, "");
    assert_eq!(off.stderr, "");
    assert!(
        unpriced
            .stderr
            .starts_with("cost: not priced, 1 request (rate card unavailable: "),
        "{}",
        unpriced.stderr
    );
}

#[tokio::test]
async fn a_card_past_its_age_serves_as_stale_and_the_line_says_how_old() {
    let world = World::serving(ResponseTemplate::new(500)).await;
    world.cache_card(2 * 86_400 + 60);
    world.answer_new_post().await;

    let structured = run(world.xr(), &["--output", "json", "post", "hello"]);
    let spoken = run(world.xr(), &["post", "hello"]);

    let rates = &structured.closing()["cost"]["rates"];
    assert_eq!(rates["stale"], true);
    assert!(rates["age_secs"].as_u64() >= Some(2 * 86_400), "{rates}");
    assert!(
        spoken.stderr.ends_with(", rates 2 days old\n"),
        "{}",
        spoken.stderr
    );
}

#[tokio::test]
async fn a_card_lacking_the_requests_row_leaves_it_unpriced() {
    let mut card: Value = serde_json::from_str(CARD).expect("the fixture card");
    card["writes"]
        .as_array_mut()
        .expect("writes")
        .retain(|row| row["row"] != "Post: Create");
    let world = World::serving(ResponseTemplate::new(200).set_body_json(card)).await;
    world.answer_new_post().await;

    let structured = run(world.xr(), &["--output", "json", "post", "hello"]);
    let spoken = run(world.xr(), &["post", "hello"]);

    let cost = &structured.closing()["cost"];
    assert_eq!(cost["total"], "0.000");
    assert_eq!(cost["requests"][0]["unpriced"], "row-not-in-card");
    assert_eq!(
        cost["requests"][0]["lines"],
        json!([{"row": "Post: Create", "unit": "request", "count": 1, "unpriced": "row-not-in-card"}])
    );
    assert_eq!(
        spoken.stderr,
        "cost: not priced, 1 request (no price in X rates as of 2026-12-12)\n"
    );
}

#[tokio::test]
async fn a_dry_run_quotes_from_the_cached_card_and_sends_nothing() {
    let world = World::priced().await;
    world.cache_card(60);

    let structured = run(
        world.xr(),
        &["--dry-run", "--output", "json", "post", "hello"],
    );
    let spoken = run(world.xr(), &["--dry-run", "post", "hello"]);

    let cost = &structured.document()["cost"];
    assert_eq!(cost["basis"], "quote");
    assert_eq!(cost["total"], "0.015");
    assert_eq!(lines(cost), [[line("Post: Create", 1, "0.015")]]);
    assert!(
        spoken
            .stdout
            .contains("Would cost at most ~$0.015 for 1 request."),
        "{}",
        spoken.stdout
    );
    assert_eq!(received(&world.api).await, 0);
    assert_eq!(world.rate_fetches().await, 0);
}

#[tokio::test]
async fn a_dry_run_with_no_cached_card_quotes_nothing_and_fetches_nothing() {
    let world = World::priced().await;

    let ran = run(
        world.xr(),
        &["--dry-run", "--output", "json", "post", "hello"],
    );

    let cost = &ran.document()["cost"];
    assert_eq!(cost.get("total"), None);
    assert_eq!(cost["unavailable"]["reason"], "not-cached");
    assert_eq!(cost["requests"].as_array().map(Vec::len), Some(1));
    assert_eq!(world.rate_fetches().await, 0);
}

#[tokio::test]
async fn a_stream_and_a_command_that_stays_local_report_no_cost() {
    let world = World::priced().await;
    let event = "{\"data\":{\"id\":\"1\",\"text\":\"x\"}}\r\n";
    Mock::given(method("GET"))
        .and(path("/2/tweets/search/stream"))
        .respond_with(ResponseTemplate::new(200).set_body_string(event))
        .mount(&world.api)
        .await;

    let stream = run(
        world.xr(),
        &["--output", "jsonl", "-s", "/2/tweets/search/stream"],
    );
    let listing = run(world.xr(), &["--output", "json", "schema", "--list"]);
    let status = run(world.xr(), &["--output", "json", "auth", "status"]);

    for ran in [stream, listing, status] {
        assert_eq!(ran.code, Some(0), "{}", ran.stderr);
        assert_eq!(ran.stderr, "");
    }
    assert_eq!(world.rate_fetches().await, 0);
}

#[tokio::test]
async fn an_in_process_run_given_no_rates_url_fetches_nothing() {
    let world = World::priced().await;
    world.answer_me().await;
    let overrides = xdk::config::EnvOverrides {
        api_base_url: Some(world.api.uri()),
        ..common::offline()
    };
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());

    let code = xurl::cli::runner::run_with_overrides(
        ["xr", "--output", "json", "whoami"],
        &mut stdout,
        &mut stderr,
        Path::new(&world.store()),
        &overrides,
    )
    .await;

    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&stderr));
    let closing: Value = serde_json::from_slice(&stderr).expect("one document");
    assert_eq!(closing["cost"]["unavailable"]["reason"], "fetching-off");
    assert_eq!(world.rate_fetches().await, 0);
}

/// A store with the flow `--step 1` would have saved for the app, and the
/// redirect URL that completes it.
fn saved_sign_in(world: &World) -> &'static str {
    let flow = xdk::auth::pending::PendingOAuth2State {
        code_verifier: "test-code-verifier-01234567890123456789012345678901234567".to_string(),
        state: "STATE".to_string(),
        client_id: "CLIENT-ID".to_string(),
        app_name: APP.to_string(),
        created_at: now(),
        scopes: Vec::new(),
    };
    let path = xdk::auth::pending::pending_path_for_store(&world.store());
    xdk::auth::pending::save(&flow, &path).expect("seed the saved flow");
    "http://localhost:8080/callback?code=abc&state=STATE"
}

/// The envelope a dry run of `xr auth oauth2` with `args` answers with.
fn dry_sign_in(world: &World, args: &[&str]) -> Value {
    let assert = world
        .xr()
        .args(["--output", "json", "--dry-run", "auth", "oauth2"])
        .args(args)
        .assert()
        .success();
    let out = String::from_utf8_lossy(&assert.get_output().stdout).into_owned();
    let envelope: Value = serde_json::from_str(&out).expect("one document");
    assert_eq!(envelope["would_succeed"], true, "{out}");
    envelope
}

#[tokio::test]
async fn a_sign_in_dry_run_quotes_the_lookup_only_when_the_sign_in_would_send_it() {
    let world = World::priced().await;
    world.cache_card(0);
    let redirect = saved_sign_in(&world);
    let step2 = ["--no-browser", "--step", "2", "--auth-url", redirect];

    let quoted = dry_sign_in(&world, &step2);
    let requests = quoted["cost"]["requests"].as_array().expect("requests");
    assert_eq!(requests.len(), 1, "{quoted}");
    assert_eq!(requests[0]["endpoint"], "/2/users/me", "{quoted}");

    let named = dry_sign_in(&world, &[&["alice"][..], &step2[..]].concat());
    assert!(
        named.get("cost").is_none(),
        "a named login asks nothing: {named}"
    );
    let step1 = dry_sign_in(&world, &["--no-browser", "--step", "1"]);
    assert!(step1.get("cost").is_none(), "step 1 sends nothing: {step1}");
    assert_eq!(received(&world.api).await, 0, "a dry run sends nothing");
}

#[tokio::test]
async fn a_failed_run_reports_answered_requests_that_have_no_price() {
    let world = World::priced().await;
    let init = json!({"data": {"id": "710"}});
    world
        .answer("POST", "/2/media/upload/initialize", 200, init)
        .await;
    let refused = json!({"title": "Forbidden", "status": 403, "detail": "no"});
    world
        .answer("POST", "/2/media/upload/710/append", 403, refused)
        .await;
    let file = world.dir.path().join("a.png");
    std::fs::write(&file, b"png bytes").expect("write the media file");

    let assert = world
        .xr()
        .args(["--output", "json", "media", "upload"])
        .arg(&file)
        .assert()
        .failure();

    let err = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    let envelope: Value = serde_json::from_str(&err).expect("one document");
    let requests = envelope["cost"]["requests"].as_array().expect("requests");
    assert_eq!(requests[0]["unpriced"], "no-row", "{err}");
    assert_eq!(
        requests[0]["endpoint"], "/2/media/upload/initialize",
        "{err}"
    );
}

#[tokio::test]
async fn a_refused_request_with_no_price_row_reports_no_cost() {
    let world = World::priced().await;
    let refused = json!({"title": "Forbidden", "status": 403, "detail": "no"});
    world
        .answer("POST", "/2/media/upload/initialize", 403, refused)
        .await;
    let file = world.dir.path().join("a.png");
    std::fs::write(&file, b"png bytes").expect("write the media file");

    let assert = world
        .xr()
        .args(["--output", "json", "media", "upload"])
        .arg(&file)
        .assert()
        .failure();

    let err = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    let envelope: Value = serde_json::from_str(&err).expect("one document");
    assert!(envelope.get("cost").is_none(), "{err}");
}

#[tokio::test]
async fn a_run_with_no_listed_price_is_not_said_to_be_free() {
    let world = World::priced().await;
    let status = json!({"data": {"id": "710", "processing_info": {"state": "succeeded"}}});
    world.answer("GET", "/2/media/upload", 200, status).await;

    let ran = run(world.xr(), &["media", "status", "710"]);

    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(
        ran.stderr,
        "cost: not priced, 1 request (no price in X rates as of 2026-12-12)\n"
    );
}

#[tokio::test]
async fn an_unavailable_card_says_what_to_do_about_it() {
    let world = World::serving(ResponseTemplate::new(404)).await;
    world.answer_new_post().await;

    let dry = run(
        world.xr(),
        &["--output", "json", "--dry-run", "post", "hello"],
    );
    let sent = run(world.xr(), &["--output", "json", "post", "hello"]);

    let quoted: Value = serde_json::from_str(&dry.stdout).expect("one document");
    let said = |document: &Value| {
        let message = document["cost"]["unavailable"]["message"].as_str();
        message.unwrap_or_default().to_string()
    };
    assert!(
        said(&quoted).ends_with("; a run that sends a request fetches it"),
        "{quoted}"
    );
    assert!(
        said(&sent.closing()).ends_with("; XURL_RATES_URL names where it comes from"),
        "{}",
        sent.stderr
    );
}

/// The conversation of one post nothing replies to, read as a reply's: the
/// given post, its root, and an empty search page.
async fn answer_thread(world: &World) {
    let given = json!({"data": {"id": "101", "text": "reply", "conversation_id": "100"}});
    world.answer("GET", "/2/tweets/101", 200, given).await;
    let root = json!({"data": {"id": "100", "text": "root", "conversation_id": "100"}});
    world.answer("GET", "/2/tweets/100", 200, root).await;
    let page = json!({"data": [], "meta": {}});
    world
        .answer("GET", "/2/tweets/search/recent", 200, page)
        .await;
}

#[tokio::test]
async fn a_thread_dry_run_quotes_both_lookups_and_every_page_under_the_cap() {
    let world = World::priced().await;
    world.cache_card(0);

    let assert = world
        .xr()
        .args([
            "--output",
            "json",
            "--dry-run",
            "thread",
            "101",
            "--max-pages",
            "2",
        ])
        .assert()
        .success();

    let out = String::from_utf8_lossy(&assert.get_output().stdout).into_owned();
    let envelope: Value = serde_json::from_str(&out).expect("one document");
    let requests = envelope["cost"]["requests"].as_array().expect("requests");
    assert_eq!(requests.len(), 4, "{out}");
    let billed: u64 = requests
        .iter()
        .flat_map(|request| request["lines"].as_array().into_iter().flatten())
        .filter_map(|line| line["count"].as_u64())
        .sum();
    assert_eq!(billed, 606, "{out}");
    assert_eq!(envelope["cost"]["total"], "3.030", "{out}");
    assert_eq!(received(&world.api).await, 0, "a dry run sends nothing");
    assert_eq!(world.rate_fetches().await, 0, "the cached card answers it");
}

#[tokio::test]
async fn a_thread_reports_one_cost_entry_for_each_request_it_sent() {
    let world = World::priced().await;
    answer_thread(&world).await;

    let assert = world
        .xr()
        .args(["--output", "json", "thread", "101"])
        .assert()
        .success();

    let err = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    let closing: Value = serde_json::from_str(&err).expect("one closing document");
    let sent: Vec<&str> = closing["cost"]["requests"]
        .as_array()
        .expect("requests")
        .iter()
        .filter_map(|request| request["endpoint"].as_str())
        .collect();
    assert_eq!(
        sent,
        [
            "/2/tweets/{id}",
            "/2/tweets/{id}",
            "/2/tweets/search/recent"
        ],
        "{err}"
    );
    assert_eq!(received(&world.api).await, 3);
}

/// Ten posts with four media the fixture card prices no row for.
fn search_page_with_media() -> Value {
    let data: Vec<Value> = (0..10)
        .map(|post| json!({"id": format!("9{post}"), "text": "hello"}))
        .collect();
    let media: Vec<Value> = (0..4)
        .map(|item| json!({"media_key": format!("3_{item}"), "type": "photo"}))
        .collect();
    json!({"data": data, "includes": {"media": media}})
}

#[tokio::test]
async fn a_line_without_a_row_says_so_and_the_request_keeps_its_price() {
    let world = World::priced().await;
    world
        .answer(
            "GET",
            "/2/tweets/search/recent",
            200,
            search_page_with_media(),
        )
        .await;

    let structured = run(world.xr(), &["--output", "json", "search", "rust"]);
    let spoken = run(world.xr(), &["search", "rust"]);

    let cost = &structured.closing()["cost"];
    assert_eq!(cost["total"], "0.050");
    assert_eq!(cost["requests"][0].get("unpriced"), None, "{cost}");
    assert_eq!(
        lines(cost),
        [[
            line("Posts: Read", 10, "0.050"),
            ("Media: Read".to_string(), 4, None),
        ]]
    );
    assert_eq!(cost["requests"][0]["lines"][0].get("unpriced"), None);
    assert_eq!(
        cost["requests"][0]["lines"][1]["unpriced"],
        "row-not-in-card"
    );
    assert!(
        spoken.stderr.ends_with(", 4 resources unpriced\n"),
        "{}",
        spoken.stderr
    );
}

#[tokio::test]
async fn unpriced_requests_are_counted_before_unpriced_resources() {
    let mut card: Value = serde_json::from_str(CARD).expect("the fixture card");
    card["writes"]
        .as_array_mut()
        .expect("writes")
        .retain(|row| row["row"] != "User Interaction: Create");
    let world = World::serving(ResponseTemplate::new(200).set_body_json(card)).await;
    world.answer_me().await;
    let media: Vec<Value> = (0..4)
        .map(|item| json!({"media_key": format!("3_{item}"), "type": "photo"}))
        .collect();
    let bob = json!({
        "data": [{"id": "7", "name": "Bob", "username": "bob"}],
        "includes": {"media": media},
    });
    world.answer("GET", "/2/users/by", 200, bob).await;
    let following = json!({"data": {"following": true, "pending_follow": false}});
    world
        .answer("POST", "/2/users/42/following", 200, following)
        .await;
    assert_eq!(run(world.xr(), &["whoami"]).code, Some(0));

    let spoken = run(world.xr(), &["follow", "@bob"]);

    assert!(
        spoken
            .stderr
            .ends_with(", 1 request unpriced, 4 resources unpriced\n"),
        "{}",
        spoken.stderr
    );
}

#[tokio::test]
async fn the_resources_of_a_wholly_unpriced_request_are_counted() {
    let mut card: Value = serde_json::from_str(CARD).expect("the fixture card");
    card["reads"]
        .as_array_mut()
        .expect("reads")
        .retain(|row| row["row"] != "User: Read");
    let world = World::serving(ResponseTemplate::new(200).set_body_json(card)).await;
    world.answer_me().await;
    let media: Vec<Value> = (0..4)
        .map(|item| json!({"media_key": format!("3_{item}"), "type": "photo"}))
        .collect();
    let bob = json!({
        "data": [{"id": "7", "name": "Bob", "username": "bob"}],
        "includes": {"media": media},
    });
    world.answer("GET", "/2/users/by", 200, bob).await;
    let following = json!({"data": {"following": true, "pending_follow": false}});
    world
        .answer("POST", "/2/users/42/following", 200, following)
        .await;
    assert_eq!(run(world.xr(), &["whoami"]).code, Some(0));

    let spoken = run(world.xr(), &["follow", "@bob"]);

    assert!(
        spoken
            .stderr
            .ends_with(", 1 request unpriced, 5 resources unpriced\n"),
        "{}",
        spoken.stderr
    );
}

#[tokio::test]
async fn a_dry_runs_sentence_names_the_resources_it_could_not_price() {
    let world = World::priced().await;
    world.cache_card(0);

    let spoken = run(
        world.xr(),
        &[
            "--dry-run",
            "/2/tweets/search/recent?query=rust&max_results=10&expansions=attachments.media_keys",
        ],
    );

    assert!(
        spoken
            .stdout
            .contains("Would cost ~$0.050 for 1 request, 40 resources unpriced."),
        "{}",
        spoken.stdout
    );
}

#[tokio::test]
async fn a_quote_past_the_largest_count_saturates() {
    let world = World::priced().await;
    world.cache_card(0);

    let spoken = run(
        world.xr(),
        &[
            "--dry-run",
            "/2/tweets/search/recent?query=rust&max_results=18446744073709551615&expansions=attachments.media_keys,attachments.poll_ids",
        ],
    );

    assert_eq!(spoken.code, Some(0), "{}", spoken.stderr);
    assert!(
        spoken
            .stdout
            .contains("18446744073709551615 resources unpriced."),
        "{}",
        spoken.stdout
    );
}
