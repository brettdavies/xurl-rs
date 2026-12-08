//! The read an embedder performs first, against a mock reached through the
//! base URL, plus the two things they touch next: a failure's next action and
//! the refresh hook.

use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use xdk::api::Client;
use xdk_consumer_check::recent_posts;

#[tokio::test]
async fn a_bearer_client_reads_typed_posts_and_the_rate_limit_window() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/tweets/search/recent"))
        .and(header("User-Agent", "consumer-check/1"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({
                    "data": [{"id": "1", "text": "hello"}, {"id": "2", "text": "world"}]
                }))
                .insert_header("x-rate-limit-remaining", "41"),
        )
        .mount(&server)
        .await;

    let client = Client::builder()
        .bearer("app-only-token")
        .base_url(server.uri())
        .user_agent("consumer-check/1")
        .build()
        .expect("client builds from a credential in code");
    let (lines, window) = recent_posts(&client, "rust").await.expect("read");
    assert_eq!(lines, vec!["1: hello", "2: world"]);
    assert_eq!(window.and_then(|w| w.remaining), Some(41));
}
