//! CLI integration tests using the library entrypoint
//! `xurl::cli::runner::run_with_overrides`.
//!
//! Parallel-safe by construction: every test creates its own `TempDir` for
//! token-store isolation and supplies its environment as `EnvOverrides`, so
//! nothing here reads or writes the process environment. The single exception
//! proves a clap `env =` binding that injection cannot reach, and
//! `tests/common/env_allowlist.rs` is the allowlist keeping that set from
//! growing by accident. The binary's exit-code contract is pinned separately
//! by `tests/all/binary_contract_tests.rs`.

use crate::common;

use std::path::Path;

use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use xurl::cli;

mod auth;
mod engagement;
mod graph;
mod media;
mod posts;
mod raw;
mod reads;
mod root;
mod skill;
mod validate;

// ═══════════════════════════════════════════════════════════════════════════
// Test helper
// ═══════════════════════════════════════════════════════════════════════════

/// Run the library entrypoint with a fresh tempdir-rooted store path.
///
/// Returns `(exit_code, stdout, stderr)`. Each call gets its own `TempDir`,
/// dropped at the end of the call — the `.xurl` path passed to the runner
/// never collides across parallel tests.
async fn run_isolated(args: &[&str]) -> (i32, String, String) {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let code =
        cli::runner::run_with_overrides(args, &mut stdout, &mut stderr, &store, &common::offline())
            .await;
    (
        code,
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

/// Run the entrypoint against an existing store path with explicit
/// environment values, reading nothing from the process.
async fn run_at_with(
    store_path: &Path,
    overrides: &xdk::config::EnvOverrides,
    args: &[&str],
) -> (i32, String, String) {
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let code =
        cli::runner::run_with_overrides(args, &mut stdout, &mut stderr, store_path, overrides)
            .await;
    (
        code,
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

/// Overrides pointing the client at a stubbed server.
fn api_env(base_url: &str) -> xdk::config::EnvOverrides {
    xdk::config::EnvOverrides {
        api_base_url: Some(base_url.to_string()),
        ..common::offline()
    }
}

/// Run the entrypoint against an existing `TempDir`-rooted store path.
///
/// Lets a single test issue multiple invocations against the same `.xurl`
/// so a setup invocation (e.g., `auth apps add`) and an assertion invocation
/// (e.g., `auth apps redirect-uri get`) observe the same state.
async fn run_at(store_path: &Path, args: &[&str]) -> (i32, String, String) {
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let code = cli::runner::run_with_overrides(
        args,
        &mut stdout,
        &mut stderr,
        store_path,
        &common::offline(),
    )
    .await;
    (
        code,
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

/// Asserts `stderr` parses as the canonical `invalid-args` envelope at
/// `exit_code` 2.
fn assert_invalid_args_envelope(stderr: &str) {
    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("clap-error envelope is valid JSON");
    assert_eq!(v["status"], "error", "envelope status: {stderr}");
    assert_eq!(v["reason"], "invalid-args", "envelope reason: {stderr}");
    assert_eq!(v["exit_code"], 2, "envelope exit_code: {stderr}");
    assert!(
        v["message"].is_string(),
        "envelope message must be present: {stderr}"
    );
}

fn parse_json(stdout: &str) -> serde_json::Value {
    // `print_response` emits a single pretty-printed JSON document followed
    // by a trailing newline; parsing the whole buffer is sufficient.
    serde_json::from_str(stdout.trim()).expect("stdout is valid JSON")
}

/// Wiremock harness mirroring `tests/all/auth_remote_tests.rs::TestServer`.
///
/// Owns the runtime so the `MockServer` (started inside it) outlives every
/// async mount call. The leaked `&'static MockServer` keeps the server alive
/// for the duration of the test without a manual `Arc` dance.
struct CliMockServer {
    server: MockServer,
    uri: String,
}

impl CliMockServer {
    async fn new() -> Self {
        let server = MockServer::start().await;
        let uri = server.uri();
        Self { server, uri }
    }

    async fn mount(&self, mock: Mock) {
        mock.mount(&self.server).await;
    }

    fn uri(&self) -> &str {
        &self.uri
    }
}

/// Seeds a tempdir-rooted store with a single app carrying a bearer token.
///
/// `--auth app` resolves through `get_bearer_token_header` which reads the
/// bearer slot on the active app, so this is the minimal credential shape
/// the `like` POST needs to leave the resolver and reach the mocked endpoint.
fn populate_bearer_store(store_path: &Path) {
    let mut ts = populate_app_store(store_path);
    ts.save_bearer_token_for_app("myapp", "BEARER-TOKEN-VALUE")
        .expect("save_bearer");
}

/// Seeds a tempdir-rooted store with `myapp` as the only app and the
/// default, carrying client credentials and no tokens.
fn populate_app_store(store_path: &Path) -> xdk::store::TokenStore {
    use xdk::store::TokenStore;
    let mut ts = TokenStore::new_with_path(store_path.to_str().expect("utf-8 path"));
    ts.add_app("myapp", "CLIENT-ID-VALUE", "SECRET-VALUE")
        .expect("add_app");
    ts.set_default_app("myapp").expect("set_default_app");
    let _ = ts.remove_app("default");
    ts
}

/// Seeds a tempdir-rooted store with a single app carrying an OAuth1 token.
///
/// Counterpart to [`populate_bearer_store`]: user-context endpoints like
/// `POST /2/users/{id}/likes` and `DELETE /2/tweets/{id}` accept OAuth1 (and
/// OAuth2) but NOT Bearer per the spec-derived matrix, so tests that drive
/// those endpoints under `--auth oauth1` need this fixture.
fn populate_oauth1_store(store_path: &Path) {
    use xdk::store::TokenStore;
    let mut ts = TokenStore::new_with_path(store_path.to_str().expect("utf-8 path"));
    ts.add_app("myapp", "CLIENT-ID-VALUE", "SECRET-VALUE")
        .expect("add_app");
    ts.save_oauth1_tokens_for_app(
        "myapp",
        "OA1-ACCESS-TOKEN",
        "TOKEN-SECRET",
        "OA1-CONSUMER-KEY",
        "CONSUMER-SECRET",
    )
    .expect("save_oauth1");
    ts.set_default_app("myapp").expect("set_default_app");
    let _ = ts.remove_app("default");
}

/// A store whose one app holds a live `OAuth2` login under `name`, with
/// `user_id` stored beside it when given.
fn populate_oauth2_login(store_path: &Path, name: Option<&str>, user_id: Option<&str>) {
    use xdk::store::TokenStore;
    let mut ts = TokenStore::new_with_path(store_path.to_str().expect("utf-8 path"));
    ts.add_app("myapp", "CLIENT-ID", "SECRET").expect("add app");
    match name {
        Some(name) => {
            ts.save_oauth2_token_for_app("myapp", name, "ACCESS", "REFRESH", 4_000_000_000)
                .expect("save the login");
            if let Some(id) = user_id {
                ts.set_oauth2_user_id_for_app("myapp", name, id)
                    .expect("store the id");
            }
        }
        None => ts
            .save_oauth2_token_unnamed_for_app("myapp", "ACCESS", "REFRESH", 4_000_000_000)
            .expect("save the unnamed login"),
    }
}

/// Mounts `/2/users/me` answering as `alice`, id 42, expecting `times` calls.
async fn mock_me_as_alice(ts: &CliMockServer, times: u64) {
    ts.mount(
        Mock::given(method("GET"))
            .and(path("/2/users/me"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": {"id": "42", "name": "Alice", "username": "alice"}
            })))
            .expect(times),
    )
    .await;
}

/// Stores the account `alice`, id 42, display name Alice, beside the
/// login `alice`.
fn store_alice_account(store_path: &Path) {
    use xdk::store::TokenStore;
    let mut ts = TokenStore::new_with_path(store_path.to_str().expect("utf-8 path"));
    ts.set_oauth2_account_for_app("myapp", "alice", "42", Some("alice"), Some("Alice"))
        .expect("store the account");
}

/// Overrides pointing the client at a stubbed server with an env bearer.
fn api_env_with_bearer(base_url: &str, token: &str) -> xdk::config::EnvOverrides {
    xdk::config::EnvOverrides {
        bearer_token: Some(token.to_string()),
        ..api_env(base_url)
    }
}

/// Spawns the built binary against `store` and the mocked API, with one env
/// binding set, and returns (exit code, stdout, stderr).
fn spawn_with_env(
    store: &Path,
    base_url: &str,
    env: &[(&str, &str)],
    args: &[&str],
) -> (i32, String, String) {
    let mut cmd = common::xr_with_store(store);
    cmd.env("API_BASE_URL", base_url)
        .env("XURL_BEARER_TOKEN", "env-bearer-value");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.args(args).output().expect("spawn xr");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Runs `xr <args>` with an environment bearer against `ts`.
async fn run(ts: &CliMockServer, args: &[&str]) -> (i32, String, String) {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut argv = vec!["xr"];
    argv.extend_from_slice(args);
    run_at_with(&store, &api_env_with_bearer(ts.uri(), "env-bearer"), &argv).await
}
