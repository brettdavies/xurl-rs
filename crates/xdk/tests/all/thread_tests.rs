//! `Client::thread` reads a post, its conversation's root, and the recent
//! search pages of the replies, and builds the reply tree.

use serde_json::{Value, json};
use wiremock::matchers::{method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};
use xdk::api::auth_matrix::WireScheme;
use xdk::api::pricing::RequestUnits;
use xdk::api::{Client, Thread, ThreadPost};

const SEARCH: &str = "/2/tweets/search/recent";
const NOT_FOUND: &str = "https://api.twitter.com/2/problems/resource-not-found";

fn client(server: &MockServer) -> Client {
    Client::builder()
        .base_url(server.uri())
        .bearer("app-only-token")
        .build()
        .expect("client builds")
}

/// A post of conversation 100, created `minute` minutes into an hour long
/// before the search window, replying to `parent`.
fn post(id: &str, minute: u32, parent: Option<&str>) -> Value {
    let mut post = json!({
        "id": id,
        "text": format!("post {id}"),
        "conversation_id": "100",
        "created_at": format!("2021-01-06T10:{minute:02}:00.000Z"),
    });
    if let Some(parent) = parent {
        post["referenced_posts"] = json!([{"type": "replied_to", "id": parent}]);
    }
    post
}

fn refusal(id: &str) -> Value {
    json!({"errors": [{"type": NOT_FOUND, "title": "Not Found Error", "resource_id": id}]})
}

/// Each request's endpoint and the pricing rows it bills, with their counts.
fn billed(requests: &[RequestUnits]) -> Vec<(&str, Vec<(&str, u64)>)> {
    requests
        .iter()
        .map(|request| {
            let lines = request.lines.iter().flatten();
            let rows = lines.map(|line| (line.row, line.count)).collect();
            (request.endpoint.as_str(), rows)
        })
        .collect()
}

async fn mount_failing_post(server: &MockServer, id: &str, status: u16) {
    Mock::given(method("GET"))
        .and(path(format!("/2/tweets/{id}")))
        .respond_with(ResponseTemplate::new(status))
        .mount(server)
        .await;
}

async fn mount_post(server: &MockServer, id: &str, body: Value) {
    Mock::given(method("GET"))
        .and(path(format!("/2/tweets/{id}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

/// The search page a request carrying `token` as its cursor gets.
async fn mount_page(server: &MockServer, token: Option<&str>, body: Value) {
    let page = Mock::given(method("GET")).and(path(SEARCH));
    let page = match token {
        Some(token) => page.and(query_param("pagination_token", token)),
        None => page.and(query_param_is_missing("pagination_token")),
    };
    page.respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn requests(server: &MockServer) -> Vec<Request> {
    server.received_requests().await.expect("requests recorded")
}

fn query(request: &Request, name: &str) -> Option<String> {
    request
        .url
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

fn shape(posts: &[ThreadPost]) -> Vec<(&str, u32)> {
    posts
        .iter()
        .map(|entry| (entry.post.id.as_str(), entry.depth))
        .collect()
}

/// Every post of `thread`, the tree's and the orphans'.
fn ids(thread: &Thread) -> Vec<&str> {
    thread
        .data
        .iter()
        .chain(thread.orphans.iter().flat_map(|orphan| &orphan.data))
        .map(|entry| entry.post.id.as_str())
        .collect()
}

#[tokio::test]
async fn a_given_reply_comes_back_in_its_whole_conversation_beside_the_orphans() {
    let server = MockServer::start().await;
    mount_post(&server, "102", json!({"data": post("102", 2, Some("101"))})).await;
    mount_post(&server, "100", json!({"data": post("100", 0, None)})).await;
    mount_page(
        &server,
        None,
        json!({
            "data": [
                post("103", 3, Some("50")),
                post("102", 2, Some("101")),
                post("101", 1, Some("100")),
                post("100", 0, None),
            ],
            "includes": {"posts": [{"id": "50", "text": "older than the window"}]},
            "meta": {"result_count": 4},
        }),
    )
    .await;

    let thread = client(&server)
        .thread("https://x.com/someone/status/102")
        .send()
        .await
        .expect("the thread is read");

    assert_eq!(shape(&thread.data), [("100", 0), ("101", 1), ("102", 2)]);
    assert_eq!(thread.orphans.len(), 1);
    let orphan = &thread.orphans[0];
    assert_eq!(shape(&orphan.data), [("103", 0)]);
    assert_eq!(orphan.parent_id.as_deref(), Some("50"));
    assert_eq!(
        orphan.parent.as_ref().map(|parent| parent.text.as_str()),
        Some("older than the window")
    );
    assert_eq!(thread.meta.given_post_id, "102");
    assert_eq!(thread.meta.root_id, "100");
    assert_eq!(thread.meta.conversation_id, "100");
    assert_eq!(thread.meta.total_posts, 4);
    assert_eq!(thread.meta.pages_fetched, 1);
    assert!(thread.meta.complete);
    assert_eq!(thread.meta.next_token, None);
    assert_eq!(thread.meta.stopped_by, None);
    assert_eq!(thread.meta.root_older_than_window, Some(true));
}

#[tokio::test]
async fn a_thread_serializes_each_post_flat_beside_its_depth_and_omits_what_it_lacks() {
    let server = MockServer::start().await;
    mount_post(&server, "101", json!({"data": post("101", 1, Some("100"))})).await;
    mount_post(&server, "100", json!({"data": post("100", 0, None)})).await;
    mount_page(&server, None, json!({"data": [post("103", 3, Some("50"))]})).await;

    let thread = client(&server)
        .thread("101")
        .send()
        .await
        .expect("the thread is read");

    let at = |depth: u32, mut post: Value| {
        post["depth"] = json!(depth);
        post
    };
    assert_eq!(
        serde_json::to_value(&thread).expect("a thread serializes"),
        json!({
            "data": [
                at(0, post("100", 0, None)),
                at(1, post("101", 1, Some("100"))),
            ],
            "orphans": [{"parent_id": "50", "data": [at(0, post("103", 3, Some("50")))]}],
            "meta": {
                "conversation_id": "100",
                "root_id": "100",
                "given_post_id": "101",
                "total_posts": 3,
                "pages_fetched": 1,
                "complete": true,
                "root_older_than_window": true,
            },
        })
    );
}

#[tokio::test]
async fn a_root_post_takes_one_lookup_and_one_search() {
    let server = MockServer::start().await;
    mount_post(&server, "100", json!({"data": post("100", 0, None)})).await;
    mount_page(&server, None, json!({"meta": {"result_count": 0}})).await;

    // A spawned task, which the read's future has to be `Send` to move into.
    let thread = tokio::spawn(client(&server).thread("100").send())
        .await
        .expect("the task finishes")
        .expect("the thread is read");

    assert_eq!(shape(&thread.data), [("100", 0)]);
    let sent = requests(&server).await;
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].url.path(), SEARCH);
    assert_eq!(
        query(&sent[1], "query").as_deref(),
        Some("conversation_id:100")
    );
    assert_eq!(query(&sent[1], "max_results").as_deref(), Some("100"));
    assert_eq!(query(&sent[1], "sort_order").as_deref(), Some("recency"));
}

#[tokio::test]
async fn a_page_cap_stops_the_search_and_says_where_to_continue() {
    let server = MockServer::start().await;
    mount_post(&server, "100", json!({"data": post("100", 0, None)})).await;
    mount_page(
        &server,
        None,
        json!({"data": [post("103", 3, Some("100"))], "meta": {"next_token": "p2"}}),
    )
    .await;
    mount_page(
        &server,
        Some("p2"),
        json!({"data": [post("102", 2, Some("100"))], "meta": {"next_token": "p3"}}),
    )
    .await;
    mount_page(
        &server,
        Some("p3"),
        json!({"data": [post("101", 1, Some("100"))], "meta": {}}),
    )
    .await;

    let capped = client(&server)
        .thread("100")
        .max_pages(2)
        .send()
        .await
        .expect("the thread is read");

    assert_eq!(capped.meta.pages_fetched, 2);
    assert!(!capped.meta.complete);
    assert_eq!(capped.meta.next_token.as_deref(), Some("p3"));
    assert_eq!(capped.meta.stopped_by, None);
    assert_eq!(ids(&capped), ["100", "102", "103"]);
    assert_eq!(requests(&server).await.len(), 3);

    let resumed = client(&server)
        .thread("100")
        .pagination_token("p3")
        .send()
        .await
        .expect("the thread is resumed");

    assert!(resumed.meta.complete);
    assert_eq!(ids(&resumed), ["100", "101"]);
}

#[tokio::test]
async fn authors_are_asked_for_only_when_the_caller_wants_them() {
    let server = MockServer::start().await;
    let ann = json!({"id": "7", "username": "ann", "name": "Ann"});
    mount_post(
        &server,
        "101",
        json!({"data": post("101", 1, Some("100")), "includes": {"users": [ann]}}),
    )
    .await;
    mount_post(
        &server,
        "100",
        json!({"data": post("100", 0, None), "includes": {"users": [ann]}}),
    )
    .await;
    mount_page(
        &server,
        None,
        json!({"data": [post("101", 1, Some("100"))], "includes": {"users": [ann]}}),
    )
    .await;

    let without = client(&server)
        .thread("101")
        .send()
        .await
        .expect("the thread is read");

    assert!(without.includes.is_none());
    for sent in requests(&server).await {
        assert_eq!(
            query(&sent, "post.fields").as_deref(),
            Some("conversation_id,created_at")
        );
        assert_eq!(
            query(&sent, "expansions").as_deref(),
            Some("referenced_posts")
        );
        assert_eq!(query(&sent, "user.fields"), None);
    }
    server.reset().await;
    mount_post(
        &server,
        "101",
        json!({"data": post("101", 1, Some("100")), "includes": {"users": [ann]}}),
    )
    .await;
    mount_post(
        &server,
        "100",
        json!({"data": post("100", 0, None), "includes": {"users": [ann]}}),
    )
    .await;
    mount_page(
        &server,
        None,
        json!({"data": [post("101", 1, Some("100"))], "includes": {"users": [ann]}}),
    )
    .await;

    let with = client(&server)
        .thread("101")
        .authors(true)
        .send()
        .await
        .expect("the thread is read");

    let users = with.includes.and_then(|includes| includes.users);
    let names: Vec<_> = users
        .iter()
        .flatten()
        .map(|user| user.username.as_str())
        .collect();
    assert_eq!(names, ["ann"], "one author, named once");
    let sent = requests(&server).await;
    assert_eq!(sent.len(), 3);
    for sent in sent {
        assert_eq!(
            query(&sent, "expansions").as_deref(),
            Some("referenced_posts,author_id")
        );
        assert_eq!(
            query(&sent, "user.fields").as_deref(),
            Some("username,name")
        );
    }
}

#[tokio::test]
async fn a_search_page_that_carries_errors_keeps_its_posts_and_passes_them_on() {
    let server = MockServer::start().await;
    mount_post(&server, "100", json!({"data": post("100", 0, None)})).await;
    let mut page = refusal("77");
    page["data"] = json!([post("101", 1, Some("100"))]);
    mount_page(&server, None, page).await;

    let thread = client(&server)
        .thread("100")
        .send()
        .await
        .expect("the thread is read");

    assert_eq!(ids(&thread), ["100", "101"]);
    let errors = thread.errors.expect("the page's errors");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].extra["resource_id"], "77");
}

#[tokio::test]
async fn a_search_page_that_fails_keeps_the_pages_read_and_says_why() {
    let server = MockServer::start().await;
    mount_post(&server, "100", json!({"data": post("100", 0, None)})).await;
    mount_page(
        &server,
        None,
        json!({"data": [post("103", 3, Some("100"))], "meta": {"next_token": "p2"}}),
    )
    .await;
    Mock::given(method("GET"))
        .and(path(SEARCH))
        .and(query_param("pagination_token", "p2"))
        .respond_with(ResponseTemplate::new(429).insert_header("x-rate-limit-reset", "1900000000"))
        .mount(&server)
        .await;

    let thread = client(&server)
        .thread("100")
        .send()
        .await
        .expect("the posts already read are kept");

    assert_eq!(ids(&thread), ["100", "103"]);
    assert_eq!(thread.meta.pages_fetched, 1);
    assert!(!thread.meta.complete);
    assert_eq!(thread.meta.next_token.as_deref(), Some("p2"));
    assert_eq!(thread.meta.stopped_by.as_deref(), Some("rate-limited"));
    assert_eq!(thread.meta.reset_at, Some(1_900_000_000));
    assert_eq!(requests(&server).await.len(), 3);
}

#[tokio::test]
async fn a_root_read_that_fails_ends_the_read_before_any_search() {
    let server = MockServer::start().await;
    mount_post(&server, "102", json!({"data": post("102", 2, Some("101"))})).await;
    mount_failing_post(&server, "100", 503).await;

    let thread = client(&server)
        .thread("102")
        .pagination_token("p3")
        .send()
        .await
        .expect("the given post is kept");

    assert_eq!(ids(&thread), ["102"]);
    assert_eq!(thread.meta.pages_fetched, 0);
    assert!(!thread.meta.complete);
    assert_eq!(thread.meta.next_token.as_deref(), Some("p3"));
    assert_eq!(thread.meta.stopped_by.as_deref(), Some("server-error"));
    assert_eq!(thread.meta.reset_at, None);
    assert_eq!(requests(&server).await.len(), 2);
}

#[tokio::test]
async fn a_search_page_x_refuses_passes_its_errors_on() {
    let server = MockServer::start().await;
    mount_post(&server, "100", json!({"data": post("100", 0, None)})).await;
    mount_page(&server, None, refusal("77")).await;

    let thread = client(&server)
        .thread("100")
        .send()
        .await
        .expect("the given post is kept");

    assert_eq!(ids(&thread), ["100"]);
    let errors = thread.errors.expect("the page's errors");
    assert_eq!(errors[0].extra["resource_id"], "77");
    assert!(!thread.meta.complete);
    assert_eq!(thread.meta.next_token, None);
    assert_eq!(thread.meta.stopped_by.as_deref(), Some("not-found"));
}

#[tokio::test]
async fn a_given_post_x_cannot_return_fails_before_any_search() {
    let server = MockServer::start().await;
    mount_post(&server, "102", refusal("102")).await;

    let error = client(&server)
        .thread("102")
        .send()
        .await
        .expect_err("the post does not exist");

    assert_eq!(error.kind(), "not-found");
    assert_eq!(requests(&server).await.len(), 1);
}

#[tokio::test]
async fn a_root_x_cannot_return_leaves_its_replies_as_orphans() {
    let server = MockServer::start().await;
    mount_post(&server, "102", json!({"data": post("102", 2, Some("101"))})).await;
    mount_post(&server, "100", refusal("100")).await;
    mount_page(
        &server,
        None,
        json!({"data": [post("102", 2, Some("101")), post("101", 1, Some("100"))]}),
    )
    .await;

    let thread = client(&server)
        .thread("102")
        .send()
        .await
        .expect("the replies are still read");

    assert!(thread.data.is_empty());
    assert_eq!(thread.orphans.len(), 1);
    assert_eq!(thread.orphans[0].parent_id.as_deref(), Some("100"));
    assert_eq!(shape(&thread.orphans[0].data), [("101", 0), ("102", 1)]);
    let errors = thread.errors.expect("the root's refusal");
    assert_eq!(errors[0].r#type.as_deref(), Some(NOT_FOUND));
    assert_eq!(thread.meta.root_id, "100");
    assert_eq!(thread.meta.root_older_than_window, None);
}

#[tokio::test]
async fn a_conversation_id_that_is_no_post_id_stays_out_of_the_search_query() {
    let server = MockServer::start().await;
    let mut hostile = post("102", 2, None);
    hostile["conversation_id"] = json!("1 OR from:someone");
    mount_post(&server, "102", json!({ "data": hostile })).await;
    mount_page(&server, None, json!({"meta": {"result_count": 0}})).await;

    let thread = client(&server)
        .thread("102")
        .send()
        .await
        .expect("the thread is read");

    assert_eq!(thread.meta.root_id, "102");
    let sent = requests(&server).await;
    assert_eq!(sent.len(), 2);
    assert_eq!(
        query(&sent[1], "query").as_deref(),
        Some("conversation_id:102")
    );
}

#[tokio::test]
async fn a_threads_options_reach_every_request() {
    let server = MockServer::start().await;
    mount_post(&server, "101", json!({"data": post("101", 1, Some("100"))})).await;
    mount_post(&server, "100", json!({"data": post("100", 0, None)})).await;
    mount_page(&server, None, json!({"meta": {"result_count": 0}})).await;

    client(&server)
        .thread("101")
        .trace(true)
        .header("x-embedder", "yes")
        .send()
        .await
        .expect("the thread is read");

    let sent = requests(&server).await;
    assert_eq!(sent.len(), 3);
    for sent in sent {
        assert_eq!(sent.headers["x-b3-flags"], "1");
        assert_eq!(sent.headers["x-embedder"], "yes");
    }
}

#[tokio::test]
async fn a_threads_preflight_names_the_credential_and_sends_nothing() {
    let server = MockServer::start().await;

    let preflight = client(&server)
        .thread("100")
        .auth_preflight()
        .await
        .expect("the bearer serves a read")
        .expect("a credential is attached");

    assert_eq!(preflight.scheme, WireScheme::App);
    assert!(requests(&server).await.is_empty());
}

#[tokio::test]
async fn a_quote_counts_two_lookups_and_each_search_page_at_its_most_and_sends_nothing() {
    let server = MockServer::start().await;
    let thread = || client(&server).thread("101");

    let quoted = thread().max_pages(2).quote().await.expect("a quote");

    let lookup = ("/2/tweets/{id}", vec![("Posts: Read", 3)]);
    let page = (SEARCH, vec![("Posts: Read", 300)]);
    assert_eq!(
        billed(&quoted),
        [lookup.clone(), lookup, page.clone(), page]
    );

    let quoted = thread()
        .max_pages(1)
        .authors(true)
        .quote()
        .await
        .expect("a quote");

    let lookup = (
        "/2/tweets/{id}",
        vec![("Posts: Read", 3), ("User: Read", 1)],
    );
    let page = (SEARCH, vec![("Posts: Read", 300), ("User: Read", 100)]);
    assert_eq!(billed(&quoted), [lookup.clone(), lookup, page]);
    assert!(requests(&server).await.is_empty(), "a quote sends nothing");
}

#[tokio::test]
async fn a_cap_no_conversation_reaches_is_held_to_65535_pages() {
    let server = MockServer::start().await;

    let quoted = client(&server)
        .thread("101")
        .max_pages(100_000)
        .quote()
        .await
        .expect("a quote");

    assert_eq!(quoted.len(), 2 + 65_535);
}

#[cfg(feature = "testing")]
#[tokio::test]
async fn the_testing_mock_answers_a_thread_with_a_tree() {
    let mock = xdk::testing::MockX::start().await;

    let thread = mock
        .app_client()
        .expect("client builds")
        .thread("1346889436626259968")
        .send()
        .await
        .expect("the mock answers");

    assert_eq!(
        shape(&thread.data),
        [
            ("1346889436626259968", 0),
            ("1346889436626259969", 1),
            ("1346889436626259970", 2),
        ]
    );
    assert!(thread.orphans.is_empty());
    assert!(thread.meta.complete);
    assert_eq!(thread.meta.pages_fetched, 1);
}
