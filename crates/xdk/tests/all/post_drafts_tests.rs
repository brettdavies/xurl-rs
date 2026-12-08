//! The post draft shortcuts send the requests the spec gives their endpoints
//! and decode their responses.

use serde_json::json;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xdk::api::Client;
use xdk::api::shortcuts::validate_draft_id;
use xdk::auth::OAuth2Credential;

fn user_client(base_url: String) -> Client {
    Client::builder()
        .base_url(base_url)
        .oauth2(OAuth2Credential {
            client_id: "client-id".into(),
            client_secret: "client-secret".into(),
            access_token: "user-at".into(),
            refresh_token: None,
            expires_at: None,
        })
        .build()
        .expect("client builds")
}

#[tokio::test]
async fn create_post_draft_sends_its_media_and_the_post_it_replies_to() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/2/posts/drafts"))
        .and(body_json(json!({
            "text": "Photos from the launch",
            "media": {"media_ids": ["1850000000000000020", "1850000000000000021"]},
            "reply": {"in_reply_to_tweet_id": "1585341984679469056"}
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(
            json!({"data": {"id": "1850000000000000014", "text": "Photos from the launch"}}),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let resp = user_client(server.uri())
        .create_post_draft(
            "Photos from the launch",
            &[
                "1850000000000000020".to_string(),
                "1850000000000000021".to_string(),
            ],
            Some("https://x.com/jack/status/1585341984679469056"),
        )
        .send()
        .await
        .expect("saved");

    assert_eq!(resp.data.id, "1850000000000000014");
}

#[test]
fn a_draft_id_is_one_to_nineteen_digits() {
    assert_eq!(validate_draft_id("1850000000000000011"), Ok(()));
    assert_eq!(validate_draft_id("1"), Ok(()));
    for bad in ["", "draft-1", "12a", "18500000000000000110"] {
        assert_eq!(validate_draft_id(bad), Err("invalid-draft-id"), "{bad:?}");
    }
}
