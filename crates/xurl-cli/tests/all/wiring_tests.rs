//! Integration tests for --output, --quiet, --no-interactive, and exit code wiring.
//!
//! These tests verify that the flags actually change behavior (not just parse).

use crate::common;

use tempfile::TempDir;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

// ═══════════════════════════════════════════════════════════════════════════
// XURL_OUTPUT environment variable
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_explicit_output_overrides_env() {
    // --output text should override XURL_OUTPUT=json
    let output = common::xr()
        .args(["version", "--output", "text"])
        .env("XURL_OUTPUT", "json")
        .output()
        .unwrap();

    let stdout = String::from_utf8_lossy(&output.stdout);
    // Text mode: plain "xurl X.Y.Z" not JSON
    assert!(
        !stdout.starts_with('{'),
        "--output text should override XURL_OUTPUT=json"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// XURL_TOKEN_STORE environment variable
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_xurl_token_store_env_selects_store_file() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join("store.yaml");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_xr"))
        .args([
            "auth",
            "apps",
            "add",
            "probe",
            "--client-id",
            "id",
            "--client-secret",
            "secret",
        ])
        .env("XURL_TOKEN_STORE", &store)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let saved = std::fs::read_to_string(&store).unwrap();
    assert!(
        saved.contains("probe"),
        "the store named by XURL_TOKEN_STORE must hold the app: {saved}"
    );
}

#[test]
fn test_xr_seam_default_store_rejects_writes() {
    let output = common::xr()
        .args([
            "auth",
            "apps",
            "add",
            "probe",
            "--client-id",
            "id",
            "--client-secret",
            "secret",
        ])
        .output()
        .unwrap();

    assert!(
        !output.status.success(),
        "a spawn that never asked for a store must not be able to write one"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    // The wording of a missing directory is the platform's: Windows says
    // "The system cannot find the path specified." where Unix says "No
    // such file or directory".
    let scratch = TempDir::new().expect("tempdir");
    let missing = std::fs::File::create(scratch.path().join("absent").join(".xurl.lock"))
        .expect_err("the directory does not exist")
        .to_string();
    assert!(stderr.contains(&missing), "stderr: {stderr}");
}

// ═══════════════════════════════════════════════════════════════════════════
// Resolve-then-call verbs
// ═══════════════════════════════════════════════════════════════════════════

/// The response fixture the library's spec tests use for `key`.
fn fixture(key: &str) -> serde_json::Value {
    let all: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            common::workspace_root()
                .join("crates/xdk/tests/fixtures/openapi/example_responses.json"),
        )
        .expect("fixture file"),
    )
    .expect("fixture JSON");
    all[key].clone()
}

#[tokio::test]
async fn follow_resolves_the_caller_and_the_handle_before_calling_the_shortcut() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": {"id": "111", "name": "Me", "username": "me"}
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/2/users/by"))
        .and(query_param("usernames", "helper"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": [{"id": "222", "name": "Helper", "username": "helper"}]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/2/users/111/following"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("action_following")))
        .expect(1)
        .mount(&server)
        .await;
    let tmp = TempDir::new().expect("tempdir");
    let store = common::oauth1_store(tmp.path());

    let (code, stdout, stderr) = common::run_in_process(
        &store,
        &server.uri(),
        &["follow", "@helper", "--output", "json"],
    )
    .await;

    assert_eq!(code, 0, "stderr: {stderr}");
    let body: serde_json::Value = serde_json::from_str(stdout.trim()).expect("JSON on stdout");
    assert_eq!(body["data"]["following"], true);
    let sequence: Vec<String> = server
        .received_requests()
        .await
        .expect("recorded")
        .iter()
        .map(|req| format!("{} {}", req.method, req.url.path()))
        .collect();
    assert_eq!(
        sequence,
        [
            "GET /2/users/me",
            "GET /2/users/by",
            "POST /2/users/111/following",
        ],
        "the caller's id and the handle resolve before the one shortcut call"
    );
}

#[tokio::test]
async fn follow_takes_a_numeric_user_id_without_looking_it_up() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/2/users/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": {"id": "111", "name": "Me", "username": "me"}
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/2/users/111/following"))
        .and(body_json(serde_json::json!({"target_user_id": "222"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("action_following")))
        .expect(1)
        .mount(&server)
        .await;
    let tmp = TempDir::new().expect("tempdir");
    let store = common::oauth1_store(tmp.path());

    let (code, _stdout, stderr) = common::run_in_process(
        &store,
        &server.uri(),
        &["follow", "222", "--output", "json"],
    )
    .await;

    assert_eq!(code, 0, "stderr: {stderr}");
    let sequence: Vec<String> = server
        .received_requests()
        .await
        .expect("recorded")
        .iter()
        .map(|req| format!("{} {}", req.method, req.url.path()))
        .collect();
    assert_eq!(
        sequence,
        ["GET /2/users/me", "POST /2/users/111/following"],
        "an id needs no lookup"
    );
}
