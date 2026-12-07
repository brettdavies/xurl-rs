//! `xr broadcasts mutes` reaches the chat-mute endpoints that span every
//! chat of a broadcaster: `list` reads who is muted with each expiry, `add`
//! resolves the handle and sends the expiry in milliseconds, a moderator
//! names the other host by a live broadcast or by account, and inputs the
//! spec bounds are refused before any request.

use crate::common;

use tempfile::TempDir;
use wiremock::matchers::{body_json, method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

use common::{oauth2_store, run_in_process as run};

const BROADCAST: &str = "1YqKDqWqdPLGV";
const HOST: &str = "2244994945";
const END: &str = "2026-11-02T17:00:00Z";
const END_MS: &str = "1793638800000";

fn json_out(stdout: &str) -> serde_json::Value {
    serde_json::from_str(stdout.trim()).expect("JSON on stdout")
}

async fn run_json(server: &MockServer, args: &[&str]) -> (i32, String, String) {
    let tmp = TempDir::new().expect("tempdir");
    let store = oauth2_store(tmp.path());
    let mut argv = args.to_vec();
    argv.extend(["--output", "json"]);
    run(&store, &server.uri(), &argv).await
}

async fn mount_troll(server: &MockServer, times: u64) {
    Mock::given(method("GET"))
        .and(path("/2/users/by"))
        .and(query_param("usernames", "troll"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": [{"id": "99", "name": "troll", "username": "troll"}]
        })))
        .expect(times)
        .mount(server)
        .await;
}

#[tokio::test]
async fn list_reads_the_muted_users_with_each_expiry() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/broadcasts/chat/mutes"))
        .and(query_param("max_results", "50"))
        .and(query_param("broadcast_chat_mute.fields", "end_at_ms"))
        .and(query_param("expansions", "user_id"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": [{"user_id": "99", "end_at_ms": END_MS}, {"user_id": "100"}],
            "includes": {"users": [{"id": "99", "name": "troll", "username": "troll"}]},
            "meta": {"result_count": 2}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let (code, stdout, stderr) =
        run_json(&server, &["broadcasts", "mutes", "list", "-n", "50"]).await;

    assert_eq!(code, 0, "stderr: {stderr}");
    let body = json_out(&stdout);
    assert_eq!(body["data"][0]["user_id"], "99");
    assert_eq!(body["data"][0]["end_at_ms"], END_MS);
    assert!(
        body["data"][1].get("end_at_ms").is_none(),
        "a mute with no end prints no expiry: {body}"
    );
    assert_eq!(body["includes"]["users"][0]["username"], "troll");
}

#[tokio::test]
async fn add_resolves_the_user_and_sends_the_expiry_in_milliseconds() {
    let server = MockServer::start().await;
    mount_troll(&server, 1).await;
    Mock::given(method("POST"))
        .and(path("/2/broadcasts/chat/mutes"))
        .and(body_json(
            serde_json::json!({"user_id": "99", "end_at_ms": END_MS}),
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": {"muted": true}})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let (code, stdout, stderr) = run_json(
        &server,
        &["broadcasts", "mutes", "add", "@troll", "--until", END],
    )
    .await;

    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(json_out(&stdout)["data"]["muted"], true);
}

#[tokio::test]
async fn a_moderator_names_the_hosts_broadcast() {
    let server = MockServer::start().await;
    mount_troll(&server, 2).await;
    Mock::given(method("POST"))
        .and(path("/2/broadcasts/chat/mutes"))
        .and(body_json(serde_json::json!({
            "user_id": "99",
            "broadcast_id": BROADCAST
        })))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": {"muted": true}})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/2/broadcasts/chat/mutes/99"))
        .and(query_param("broadcast_id", BROADCAST))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": {"muted": false}})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let (code, _stdout, stderr) = run_json(
        &server,
        &[
            "broadcasts",
            "mutes",
            "add",
            "@troll",
            "--broadcast",
            BROADCAST,
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");

    let (code, stdout, stderr) = run_json(
        &server,
        &[
            "broadcasts",
            "mutes",
            "remove",
            "@troll",
            "--broadcast",
            BROADCAST,
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(json_out(&stdout)["data"]["muted"], false);
}

#[tokio::test]
async fn a_moderator_names_the_host_by_user_id() {
    let server = MockServer::start().await;
    mount_troll(&server, 2).await;
    Mock::given(method("POST"))
        .and(path("/2/broadcasts/chat/mutes"))
        .and(body_json(
            serde_json::json!({"user_id": "99", "host_id": HOST}),
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": {"muted": true}})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/2/broadcasts/chat/mutes/99"))
        .and(query_param("host_id", HOST))
        .and(query_param_is_missing("broadcast_id"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": {"muted": false}})),
        )
        .expect(1)
        .mount(&server)
        .await;

    for verb in ["add", "remove"] {
        let (code, _stdout, stderr) = run_json(
            &server,
            &["broadcasts", "mutes", verb, "@troll", "--host", HOST],
        )
        .await;
        assert_eq!(code, 0, "{verb}: {stderr}");
    }
}

#[tokio::test]
async fn a_host_handle_is_looked_up_with_the_target_in_one_request() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/users/by"))
        .and(query_param("usernames", "troll,jack"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": [
                {"id": "12", "name": "jack", "username": "jack"},
                {"id": "99", "name": "troll", "username": "troll"}
            ]
        })))
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/2/broadcasts/chat/mutes"))
        .and(body_json(
            serde_json::json!({"user_id": "99", "host_id": "12"}),
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": {"muted": true}})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/2/broadcasts/chat/mutes/99"))
        .and(query_param("host_id", "12"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": {"muted": false}})),
        )
        .expect(1)
        .mount(&server)
        .await;

    for verb in ["add", "remove"] {
        let (code, _stdout, stderr) = run_json(
            &server,
            &["broadcasts", "mutes", verb, "@troll", "--host", "@jack"],
        )
        .await;
        assert_eq!(code, 0, "{verb}: {stderr}");
    }
    assert_eq!(server.received_requests().await.expect("recorded").len(), 4);
}

#[tokio::test]
async fn a_dry_run_names_the_host_as_it_was_given() {
    let server = MockServer::start().await;

    for verb in ["add", "remove"] {
        let (code, stdout, stderr) = run_json(
            &server,
            &[
                "--dry-run",
                "broadcasts",
                "mutes",
                verb,
                "@troll",
                "--host",
                "@jack",
            ],
        )
        .await;

        assert_eq!(code, 0, "{verb}: {stderr}");
        let body = json_out(&stdout);
        assert_eq!(body["would_succeed"], true, "{verb}: {body}");
        assert_eq!(body["target_username"], "@troll", "{verb}: {body}");
        assert_eq!(body["host_account"], "@jack", "{verb}: {body}");
        assert!(body.get("host").is_none(), "{verb}: {body}");
    }
    assert_eq!(server.received_requests().await.expect("recorded").len(), 0);
}

#[tokio::test]
async fn a_broadcast_and_a_host_cannot_be_named_together() {
    let server = MockServer::start().await;

    for verb in ["add", "remove"] {
        let (code, _stdout, stderr) = run_json(
            &server,
            &[
                "broadcasts",
                "mutes",
                verb,
                "@troll",
                "--broadcast",
                BROADCAST,
                "--host",
                HOST,
            ],
        )
        .await;

        assert_eq!(code, 2, "{verb}: {stderr}");
        let envelope: serde_json::Value =
            serde_json::from_str(stderr.trim()).expect("a JSON envelope on stderr");
        assert_eq!(envelope["reason"], "invalid-args", "{verb}: {stderr}");
        let message = envelope["message"].as_str().expect("a message");
        assert!(
            message.contains("--broadcast") && message.contains("--host"),
            "{verb}: {message}"
        );
    }
    assert_eq!(server.received_requests().await.expect("recorded").len(), 0);
}

#[tokio::test]
async fn remove_without_a_broadcast_unmutes_in_the_callers_own_chats() {
    let server = MockServer::start().await;
    mount_troll(&server, 1).await;
    Mock::given(method("DELETE"))
        .and(path("/2/broadcasts/chat/mutes/99"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": {"muted": false}})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let (code, _stdout, stderr) =
        run_json(&server, &["broadcasts", "mutes", "remove", "@troll"]).await;

    assert_eq!(code, 0, "stderr: {stderr}");
    let requests = server.received_requests().await.expect("recorded");
    let delete = requests
        .iter()
        .find(|r| r.method.as_str() == "DELETE")
        .expect("the unmute was sent");
    assert_eq!(delete.url.query(), None, "no broadcast_id: {}", delete.url);
}

#[tokio::test]
async fn inputs_outside_the_spec_bounds_are_refused_before_any_request() {
    let server = MockServer::start().await;

    for (args, rule, value) in [
        (
            vec![
                "broadcasts",
                "mutes",
                "add",
                "@troll",
                "--until",
                "tomorrow",
            ],
            "invalid-time-window",
            "tomorrow",
        ),
        (
            vec![
                "broadcasts",
                "mutes",
                "add",
                "@troll",
                "--broadcast",
                "not-an-id!",
            ],
            "invalid-broadcast-id",
            "not-an-id!",
        ),
        (
            vec![
                "broadcasts",
                "mutes",
                "remove",
                "@troll",
                "--broadcast",
                "not-an-id!",
            ],
            "invalid-broadcast-id",
            "not-an-id!",
        ),
        (
            vec!["broadcasts", "mutes", "add", "@troll", "--host", "0123"],
            "invalid-host-id",
            "0123",
        ),
        (
            vec![
                "broadcasts",
                "mutes",
                "remove",
                "@troll",
                "--host",
                "12345678901234567890",
            ],
            "invalid-host-id",
            "12345678901234567890",
        ),
        (
            vec!["broadcasts", "mutes", "add", "@troll", "--host", "no@t"],
            "invalid-username",
            "no@t",
        ),
    ] {
        let mut argv = vec!["--dry-run"];
        argv.extend(&args);
        let (code, stdout, stderr) = run_json(&server, &argv).await;

        assert_eq!(code, 0, "{args:?}: {stderr}");
        let body = json_out(&stdout);
        assert_eq!(body["would_succeed"], false, "{args:?}");
        assert_eq!(body["reason"], "validation", "{args:?}");
        assert_eq!(body["rule"], rule, "{args:?}");
        assert_eq!(body["value"], value, "{args:?}");
    }
    assert_eq!(server.received_requests().await.expect("recorded").len(), 0);
}

#[tokio::test]
async fn a_mute_removes_no_chat_message() {
    let server = MockServer::start().await;

    let (code, _stdout, stderr) = run_json(
        &server,
        &[
            "broadcasts",
            "mutes",
            "add",
            "@troll",
            "--broadcast",
            BROADCAST,
            "--message",
            "1850000000000000077",
        ],
    )
    .await;

    assert_eq!(code, 2, "stderr: {stderr}");
    let envelope: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("a JSON envelope on stderr");
    assert_eq!(envelope["reason"], "invalid-args", "stderr: {stderr}");
    assert_eq!(server.received_requests().await.expect("recorded").len(), 0);
}
