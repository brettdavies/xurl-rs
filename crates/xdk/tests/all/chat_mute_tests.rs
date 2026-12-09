//! The mutes that span every chat of a broadcaster name whose chats they
//! apply in: the caller's own, or another host's, picked out by a live
//! broadcast of theirs or by their user id. Each request carries the one
//! field that names the other host, or neither.

use serde_json::{Value, json};
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xdk::api::Client;
use xdk::api::shortcuts::ChatMuteScope;
use xdk::auth::OAuth2Credential;

const BROADCAST: &str = "1YqKDqWqdPLGV";
const HOST: &str = "2244994945";

fn user_client(base_url: String) -> Client {
    Client::builder()
        .base_url(base_url)
        .token_url("http://127.0.0.1:1/2/oauth2/token")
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

/// Each scope a mute can name, with the body and the query it sends.
fn scopes() -> [(Option<ChatMuteScope<'static>>, Value, Option<String>); 3] {
    [
        (None, json!({"user_id": "99"}), None),
        (
            Some(ChatMuteScope::Broadcast(BROADCAST)),
            json!({"user_id": "99", "broadcast_id": BROADCAST}),
            Some(format!("broadcast_id={BROADCAST}")),
        ),
        (
            Some(ChatMuteScope::Host(HOST)),
            json!({"user_id": "99", "host_id": HOST}),
            Some(format!("host_id={HOST}")),
        ),
    ]
}

#[tokio::test]
async fn add_chat_mute_sends_the_scope_it_names_in_the_body() {
    for (scope, body, _) in scopes() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/2/broadcasts/chat/mutes"))
            .and(body_json(body))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": {"muted": true}
            })))
            .expect(1)
            .mount(&server)
            .await;

        let answer = user_client(server.uri())
            .add_chat_mute("99", scope, None, None)
            .send()
            .await
            .unwrap_or_else(|error| panic!("{scope:?}: {error}"));

        assert!(answer.data.muted, "{scope:?}");
    }
}

#[tokio::test]
async fn remove_chat_mute_sends_the_scope_it_names_in_the_query() {
    for (scope, _, query) in scopes() {
        let server = MockServer::start().await;
        Mock::given(method("DELETE"))
            .and(path("/2/broadcasts/chat/mutes/99"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": {"muted": false}
            })))
            .expect(1)
            .mount(&server)
            .await;

        user_client(server.uri())
            .remove_chat_mute("99", scope)
            .send()
            .await
            .unwrap_or_else(|error| panic!("{scope:?}: {error}"));

        let requests = server.received_requests().await.expect("recorded");
        assert_eq!(requests[0].url.query(), query.as_deref(), "{scope:?}");
    }
}
