//! The shortcuts that act inside a live broadcast, which `xr` gives no
//! command: ending it and sending, removing, muting, and unmuting in its
//! chat. Each sends the request the spec defines and decodes its answer,
//! and the chat validators refuse what the spec bounds.

use serde_json::json;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xdk::api::Client;
use xdk::api::shortcuts::{
    BROADCAST_CHAT_MAX_CHARS, validate_chat_message, validate_chat_message_id,
};
use xdk::auth::OAuth2Credential;

const BROADCAST: &str = "1YqKDqWqdPLGV";
const MESSAGE: &str = "1700000000001";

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
async fn delete_chat_message_deletes_the_message_by_id() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(format!("/2/broadcasts/{BROADCAST}/chat/{MESSAGE}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": {"deleted": true}})))
        .expect(1)
        .mount(&server)
        .await;

    let deleted = user_client(server.uri())
        .delete_chat_message(BROADCAST, MESSAGE)
        .send()
        .await
        .expect("delete succeeds");

    assert!(deleted.data.deleted);
}

#[tokio::test]
async fn mute_chat_user_posts_the_user_the_expiry_in_milliseconds_and_the_message() {
    for (until, end_at_ms) in [
        ("2026-11-02T17:00:00Z", "1793638800000"),
        ("2026-01-31T01:02:03.4567+05:30", "1769801523456"),
        ("2026-02-28T23:59:59.5-03:45", "1772336699500"),
        ("2150-07-04T12:34:56Z", "5696224496000"),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(format!("/2/broadcasts/{BROADCAST}/chat/mutes")))
            .and(body_json(json!({
                "user_id": "99",
                "end_at_ms": end_at_ms,
                "message_id": MESSAGE
            })))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({"data": {"muted": true}})),
            )
            .expect(1)
            .mount(&server)
            .await;

        let muted = user_client(server.uri())
            .mute_chat_user(BROADCAST, "99", Some(until), Some(MESSAGE))
            .send()
            .await
            .unwrap_or_else(|error| panic!("a mute until {until}: {error}"));

        assert!(muted.data.muted);
    }
}

#[test]
fn a_chat_message_is_one_to_the_spec_limit_of_characters() {
    assert_eq!(validate_chat_message(""), Err("empty-body"));
    assert_eq!(
        validate_chat_message(&"é".repeat(BROADCAST_CHAT_MAX_CHARS)),
        Ok(())
    );
    assert_eq!(
        validate_chat_message(&"x".repeat(BROADCAST_CHAT_MAX_CHARS + 1)),
        Err("chat-message-too-long")
    );
}

#[test]
fn a_chat_message_id_is_one_to_nineteen_digits() {
    assert_eq!(validate_chat_message_id(MESSAGE), Ok(()));
    assert_eq!(validate_chat_message_id("1234567890123456789"), Ok(()));
    for id in ["", "msg-1", "12345678901234567890"] {
        assert_eq!(
            validate_chat_message_id(id),
            Err("invalid-chat-message-id"),
            "{id:?}"
        );
    }
}
