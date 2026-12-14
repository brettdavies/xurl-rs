use crate::common;

use std::path::Path;

use tempfile::TempDir;

use super::{
    assert_invalid_args_envelope, parse_json, populate_app_store, populate_bearer_store,
    populate_oauth2_login, run_at, run_at_with, run_isolated, spawn_with_env, store_alice_account,
};

// ═══════════════════════════════════════════════════════════════════════════
// --redirect-uri on add/update + auth apps redirect-uri get/set
// ═══════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn test_apps_add_with_redirect_uri_persists() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
            "--redirect-uri",
            "https://example.com/cb",
        ],
    )
    .await;
    assert_eq!(code, 0, "add failed; stderr: {stderr}");

    let (code2, stdout2, stderr2) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "apps",
            "redirect-uri",
            "get",
            "myapp",
        ],
    )
    .await;
    assert_eq!(code2, 0, "get failed; stderr: {stderr2}");
    let v = parse_json(&stdout2);
    assert_eq!(v["app"], "myapp");
    assert_eq!(v["effective_redirect_uri"], "https://example.com/cb");
    assert_eq!(v["effective_source"], "app-config");
    assert_eq!(v["stored_redirect_uri"], "https://example.com/cb");
}

#[tokio::test]
async fn test_apps_add_without_redirect_uri_leaves_empty() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
        ],
    )
    .await;
    assert_eq!(code, 0, "add failed; stderr: {stderr}");

    let (code2, stdout2, stderr2) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "apps",
            "redirect-uri",
            "get",
            "myapp",
        ],
    )
    .await;
    assert_eq!(code2, 0, "get failed; stderr: {stderr2}");
    let v = parse_json(&stdout2);
    assert_eq!(v["stored_redirect_uri"], serde_json::Value::Null);
    assert_eq!(v["effective_source"], "built-in-default");
}

#[tokio::test]
async fn test_apps_add_with_invalid_redirect_uri_rejected() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
            "--redirect-uri",
            "http://attacker.example.com/cb",
        ],
    )
    .await;
    assert_ne!(code, 0, "expected non-zero exit for invalid redirect URI");
    assert!(
        stderr.to_lowercase().contains("redirect")
            || stderr.to_lowercase().contains("https")
            || stderr.to_lowercase().contains("loopback"),
        "stderr should mention validation failure: {stderr}"
    );
}

#[tokio::test]
async fn test_apps_update_with_redirect_uri_changes_value() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
        ],
    )
    .await;
    assert_eq!(code, 0, "add failed; stderr: {stderr}");

    let (code2, _, stderr2) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "update",
            "myapp",
            "--redirect-uri",
            "https://example.com/cb",
        ],
    )
    .await;
    assert_eq!(code2, 0, "update failed; stderr: {stderr2}");

    let (code3, stdout3, _) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "apps",
            "redirect-uri",
            "get",
            "myapp",
        ],
    )
    .await;
    assert_eq!(code3, 0);
    let v = parse_json(&stdout3);
    assert_eq!(v["stored_redirect_uri"], "https://example.com/cb");
}

#[tokio::test]
async fn test_apps_update_with_empty_redirect_uri_clears() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
            "--redirect-uri",
            "https://example.com/cb",
        ],
    )
    .await;
    assert_eq!(code, 0);

    let (code2, _, stderr2) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "update",
            "myapp",
            "--redirect-uri",
            "",
        ],
    )
    .await;
    assert_eq!(
        code2, 0,
        "update --redirect-uri \"\" failed; stderr: {stderr2}"
    );

    let (code3, stdout3, _) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "apps",
            "redirect-uri",
            "get",
            "myapp",
        ],
    )
    .await;
    assert_eq!(code3, 0);
    let v = parse_json(&stdout3);
    assert_eq!(v["stored_redirect_uri"], serde_json::Value::Null);
}

#[tokio::test]
async fn test_apps_update_no_fields_errors() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
        ],
    )
    .await;
    assert_eq!(code, 0);

    let (code2, _stdout, stderr2) =
        run_at(&store, &["xr", "auth", "apps", "update", "myapp"]).await;
    assert_ne!(code2, 0, "expected non-zero exit for empty update");
    assert!(
        stderr2.to_lowercase().contains("nothing to update"),
        "stderr should mention 'nothing to update': {stderr2}"
    );
}

#[tokio::test]
async fn test_redirect_uri_set_persists() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
        ],
    )
    .await;
    assert_eq!(code, 0);

    let (code2, _stdout, stderr2) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "redirect-uri",
            "set",
            "myapp",
            "https://example.com/cb",
        ],
    )
    .await;
    assert_eq!(code2, 0, "set failed; stderr: {stderr2}");

    let (code3, stdout3, _) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "apps",
            "redirect-uri",
            "get",
            "myapp",
        ],
    )
    .await;
    assert_eq!(code3, 0);
    let v = parse_json(&stdout3);
    assert_eq!(v["stored_redirect_uri"], "https://example.com/cb");
}

#[tokio::test]
async fn test_redirect_uri_set_invalid_rejected() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
        ],
    )
    .await;
    assert_eq!(code, 0);

    let (code2, _stdout, stderr2) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "redirect-uri",
            "set",
            "myapp",
            "http://attacker.example.com/cb",
        ],
    )
    .await;
    assert_ne!(code2, 0, "expected non-zero exit for invalid set");
    assert!(
        stderr2.to_lowercase().contains("redirect")
            || stderr2.to_lowercase().contains("https")
            || stderr2.to_lowercase().contains("loopback"),
        "stderr should mention validation failure: {stderr2}"
    );
}

#[tokio::test]
async fn test_redirect_uri_get_text_output() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
            "--redirect-uri",
            "https://example.com/cb",
        ],
    )
    .await;
    assert_eq!(code, 0);

    let (code2, stdout2, stderr2) = run_at(
        &store,
        &["xr", "auth", "apps", "redirect-uri", "get", "myapp"],
    )
    .await;
    assert_eq!(code2, 0, "get failed; stderr: {stderr2}");
    assert!(stdout2.contains("app:"), "missing app: line: {stdout2}");
    assert!(
        stdout2.contains("effective_redirect_uri:"),
        "missing effective_redirect_uri: line: {stdout2}"
    );
    assert!(
        stdout2.contains("effective_source:"),
        "missing effective_source: line: {stdout2}"
    );
    assert!(
        stdout2.contains("stored_redirect_uri:"),
        "missing stored_redirect_uri: line: {stdout2}"
    );
    assert!(
        stdout2.contains("https://example.com/cb"),
        "missing stored URI value: {stdout2}"
    );
}

#[tokio::test]
async fn test_redirect_uri_get_uses_default_app_when_name_omitted() {
    // `#[serial]` + env removal guards against `REDIRECT_URI` leakage that
    // would override the stored value and fail the URI assertion below.
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    // Add "myapp" and explicitly set it as the default so the no-NAME `get`
    // resolves through it. (TokenStore seeds a "default" placeholder on a
    // fresh tempdir, so add_app alone does not flip the default.)
    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
            "--redirect-uri",
            "https://example.com/cb",
        ],
    )
    .await;
    assert_eq!(code, 0);

    let (code_d, _, stderr_d) = run_at(&store, &["xr", "auth", "default", "myapp"]).await;
    assert_eq!(code_d, 0, "set-default failed; stderr: {stderr_d}");

    let (code2, stdout2, stderr2) =
        run_at(&store, &["xr", "auth", "apps", "redirect-uri", "get"]).await;
    assert_eq!(code2, 0, "get failed; stderr: {stderr2}");
    assert!(
        stdout2.contains("app: myapp"),
        "expected default app name in output: {stdout2}"
    );
    assert!(
        stdout2.contains("https://example.com/cb"),
        "expected stored URI in output: {stdout2}"
    );
}

#[tokio::test]
async fn test_redirect_uri_get_reports_no_default_app_when_store_empty() {
    // An empty store has no apps at all, so the omit-NAME `get` has nothing
    // to resolve and says so instead of reporting a placeholder's built-in URI.
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _stdout, stderr) =
        run_at(&store, &["xr", "auth", "apps", "redirect-uri", "get"]).await;
    assert_ne!(code, 0, "an empty store has no default app to report");
    assert!(
        stderr.contains("no default app set"),
        "expected the no-default-app error; got: {stderr}"
    );
}

#[tokio::test]
async fn test_redirect_uri_get_json_output_app_config_source() {
    // `#[serial]` + env removal guards against `REDIRECT_URI` leakage from
    // the env-override test in the same binary.
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
            "--redirect-uri",
            "https://example.com/cb",
        ],
    )
    .await;
    assert_eq!(code, 0);

    let (code2, stdout2, _) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "apps",
            "redirect-uri",
            "get",
            "myapp",
        ],
    )
    .await;
    assert_eq!(code2, 0);
    let v = parse_json(&stdout2);
    assert_eq!(v["app"], "myapp");
    assert_eq!(v["effective_redirect_uri"], "https://example.com/cb");
    assert_eq!(v["effective_source"], "app-config");
}

// ═══════════════════════════════════════════════════════════════════════════
// Status + Apps-List rendering — text mode, JSON mode, secret exclusion
// ═══════════════════════════════════════════════════════════════════════════

/// Populates a tempdir-rooted store with one app that carries every credential
/// kind (`client_secret`, `oauth2_tokens`, `oauth1_token`, `bearer_token`) so
/// the secret-exclusion assertions exercise every leak path.
fn populate_credentialed_store(store_path: &Path) {
    use xdk::store::TokenStore;
    let mut ts = TokenStore::new_with_path(store_path.to_str().unwrap());
    ts.add_app("myapp", "CLIENT-ID-VALUE", "SECRET-VALUE-AAA")
        .expect("add_app");
    ts.save_oauth2_token_for_app(
        "myapp",
        "alice",
        "ACCESS-TOKEN-BBB",
        "REFRESH-TOKEN-CCC",
        1_900_000_000,
    )
    .expect("save_oauth2");
    ts.save_oauth1_tokens_for_app(
        "myapp",
        "OA1-ACCESS-TOKEN",
        "TOKEN-SECRET-EEE",
        "OA1-CONSUMER-KEY",
        "CONSUMER-SECRET-DDD",
    )
    .expect("save_oauth1");
    ts.save_bearer_token_for_app("myapp", "BEARER-VALUE-FFF")
        .expect("save_bearer");
    // The unnamed slot carries OAuth2 credentials that must also
    // be excluded from rendered JSON. The banned-string list below grows to
    // match.
    ts.save_oauth2_token_unnamed_for_app(
        "myapp",
        "UNNAMED-AT-AAA",
        "UNNAMED-RT-BBB",
        1_900_000_000,
    )
    .expect("save_oauth2_unnamed");
    ts.set_default_app("myapp").expect("set_default_app");
    // `TokenStore::new_with_path` seeds an empty `"default"` placeholder app
    // on first load; drop it so the JSON array carries exactly one entry.
    let _ = ts.remove_app("default");
}

/// Asserts the JSON stdout from a status/list/get invocation does not contain
/// any of the credential field names or fixture credential values.
fn assert_no_credentials(stdout: &str, context: &str) {
    let banned: &[&str] = &[
        // Credential values from `populate_credentialed_store`.
        "SECRET-VALUE-AAA",
        "ACCESS-TOKEN-BBB",
        "REFRESH-TOKEN-CCC",
        "CONSUMER-SECRET-DDD",
        "TOKEN-SECRET-EEE",
        "BEARER-VALUE-FFF",
        // Unnamed (`/me`-failed salvage) slot credentials from
        // `populate_credentialed_store`; the JSON entry surfaces
        // only `oauth2_unnamed: true`, never the raw token strings.
        "UNNAMED-AT-AAA",
        "UNNAMED-RT-BBB",
        // Credential field names that would only appear if `App` were
        // serialized directly or via `From<&App>`.
        "client_secret",
        "access_token",
        "refresh_token",
        "consumer_secret",
        "token_secret",
    ];
    for needle in banned {
        assert!(
            !stdout.contains(needle),
            "[{context}] credential leak: stdout contains {needle:?}\n--- stdout ---\n{stdout}"
        );
    }
}

#[tokio::test]
async fn test_auth_status_json_excludes_all_credentials() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");
    populate_credentialed_store(&store);

    let (code, stdout, stderr) =
        run_at(&store, &["xr", "--output", "json", "auth", "status"]).await;
    assert_eq!(code, 0, "status failed; stderr: {stderr}");
    assert_no_credentials(&stdout, "auth status --output json");

    // Sanity: the JSON still carries the expected non-secret fields.
    let v = parse_json(&stdout);
    let arr = v["apps"]
        .as_array()
        .expect("status emits apps as a JSON array");
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["name"], "myapp");
    assert_eq!(arr[0]["client_id_hint"], "CLIENT-I");
    assert_eq!(arr[0]["default"], true);
    assert_eq!(arr[0]["oauth1"], true);
    assert_eq!(arr[0]["bearer"], true);
    assert_eq!(arr[0]["oauth2_users"], serde_json::json!(["alice"]));
}

#[tokio::test]
async fn test_auth_apps_list_json_excludes_all_credentials() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");
    populate_credentialed_store(&store);

    let (code, stdout, stderr) =
        run_at(&store, &["xr", "--output", "json", "auth", "apps", "list"]).await;
    assert_eq!(code, 0, "apps list failed; stderr: {stderr}");
    assert_no_credentials(&stdout, "auth apps list --output json");

    let v = parse_json(&stdout);
    let arr = v["apps"]
        .as_array()
        .expect("apps list emits apps as a JSON array");
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["name"], "myapp");
}

#[tokio::test]
async fn test_redirect_uri_get_json_excludes_all_credentials() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");
    populate_credentialed_store(&store);

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "apps",
            "redirect-uri",
            "get",
            "myapp",
        ],
    )
    .await;
    assert_eq!(code, 0, "redirect-uri get failed; stderr: {stderr}");
    assert_no_credentials(&stdout, "auth apps redirect-uri get --output json");
}

/// The text renderers for `auth status` and `auth apps list` build their own
/// lines rather than serializing `App`, so the banned-string sweep has to run
/// against them separately from the JSON path.
#[rstest::rstest]
#[case::status(&["xr", "auth", "status"])]
#[case::apps_list(&["xr", "auth", "apps", "list"])]
#[tokio::test]
async fn test_auth_text_renderers_exclude_all_credentials(#[case] args: &[&str]) {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");
    populate_credentialed_store(&store);

    // A sweep over output from a store with nothing in it would pass
    // vacuously; the on-disk file must carry the values being hunted for.
    let raw = std::fs::read_to_string(&store).expect("store file");
    for needle in ["SECRET-VALUE-AAA", "TOKEN-SECRET-EEE", "BEARER-VALUE-FFF"] {
        assert!(
            raw.contains(needle),
            "fixture must hold {needle:?} for the sweep to have something to catch"
        );
    }

    let (code, stdout, stderr) = run_at(&store, args).await;
    assert_eq!(code, 0, "args {args:?} failed; stderr: {stderr}");
    assert_no_credentials(&stdout, &format!("{args:?} text mode"));
    assert!(
        stdout.contains("myapp"),
        "args {args:?} must have rendered the app; got: {stdout}"
    );
    assert!(
        stdout.contains("client_id: CLIENT-I..."),
        "args {args:?} must render the client-id hint, not the value; got: {stdout}"
    );
}

#[tokio::test]
async fn test_auth_status_text_includes_redirect_uri_line() {
    // Status text output gains a `redirect_uri:` line per app.
    // `#[serial]` + env removal guards against `REDIRECT_URI` leakage from
    // another env-mutating test in the same binary.
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
            "--redirect-uri",
            "http://localhost:7777/cb",
        ],
    )
    .await;
    assert_eq!(code, 0);
    let (code_d, _, _) = run_at(&store, &["xr", "auth", "default", "myapp"]).await;
    assert_eq!(code_d, 0);

    let (code2, stdout2, stderr2) = run_at(&store, &["xr", "auth", "status"]).await;
    assert_eq!(code2, 0, "status failed; stderr: {stderr2}");
    assert!(
        stdout2.contains("redirect_uri: http://localhost:7777/cb [app config]"),
        "missing redirect_uri line with stored URI: {stdout2}"
    );
    assert!(
        !stdout2.contains("stored_redirect_uri:"),
        "stored_redirect_uri line should not appear without env override: {stdout2}"
    );
}

#[tokio::test]
async fn test_auth_status_text_default_built_in_when_no_stored_uri() {
    // Status text falls through to built-in default when no env, no stored.
    // `#[serial]` + explicit env removal guards against `REDIRECT_URI` leaking
    // from another env-mutating test in the same binary.
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
        ],
    )
    .await;
    assert_eq!(code, 0);

    let (code2, stdout2, _) = run_at(&store, &["xr", "auth", "status"]).await;
    assert_eq!(code2, 0);
    assert!(
        stdout2.contains("redirect_uri: http://localhost:8080/callback [built-in default]"),
        "expected built-in default redirect URI line: {stdout2}"
    );
}

#[tokio::test]
async fn test_auth_status_json_emits_app_config_source_and_no_stored_field() {
    // Source serializes as kebab-case; `redirect_uri_stored` is absent
    // when the env does not override the stored value.
    // `#[serial]` + env removal guards against `REDIRECT_URI` leakage that
    // would flip the asserted source to `env-var`.
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abcdefgh1234",
            "--client-secret",
            "xyz",
            "--redirect-uri",
            "http://localhost:7777/cb",
        ],
    )
    .await;
    assert_eq!(code, 0);
    let (code_d, _, _) = run_at(&store, &["xr", "auth", "default", "myapp"]).await;
    assert_eq!(code_d, 0);

    let (code2, stdout2, _) = run_at(&store, &["xr", "--output", "json", "auth", "status"]).await;
    assert_eq!(code2, 0);
    let v = parse_json(&stdout2);
    let arr = v["apps"]
        .as_array()
        .expect("status emits apps as a JSON array");
    let entry = arr
        .iter()
        .find(|e| e["name"] == "myapp")
        .expect("myapp entry");
    assert_eq!(entry["redirect_uri"], "http://localhost:7777/cb");
    assert_eq!(entry["redirect_uri_source"], "app-config");
    assert_eq!(entry["client_id_hint"], "abcdefgh");
    assert_eq!(entry["default"], true);
    assert!(
        entry.get("redirect_uri_stored").is_none(),
        "redirect_uri_stored should be omitted when not env-overridden: {stdout2}"
    );
}

#[tokio::test]
async fn test_auth_status_json_env_override_surfaces_stored_field() {
    // When REDIRECT_URI overrides the stored value, the JSON entry
    // includes `redirect_uri_stored` and `redirect_uri_source == "env-var"`.
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
            "--redirect-uri",
            "http://localhost:7777/cb",
        ],
    )
    .await;
    assert_eq!(code, 0);
    let (code_d, _, _) = run_at(&store, &["xr", "auth", "default", "myapp"]).await;
    assert_eq!(code_d, 0);

    let overrides = xdk::config::EnvOverrides {
        redirect_uri: Some("https://override.example.com/cb".into()),
        ..common::offline()
    };
    let (code2, stdout2, _) = run_at_with(
        &store,
        &overrides,
        &["xr", "--output", "json", "auth", "status"],
    )
    .await;
    assert_eq!(code2, 0);
    let v = parse_json(&stdout2);
    let arr = v["apps"]
        .as_array()
        .expect("status emits apps as a JSON array");
    let entry = arr
        .iter()
        .find(|e| e["name"] == "myapp")
        .expect("myapp entry");
    assert_eq!(entry["redirect_uri"], "https://override.example.com/cb");
    assert_eq!(entry["redirect_uri_source"], "env-var");
    assert_eq!(entry["redirect_uri_stored"], "http://localhost:7777/cb");
}

#[tokio::test]
async fn test_auth_status_text_snapshot_two_apps_default_case() {
    // Text-output regression: locks in the new `redirect_uri:` line per app
    // for the no-env, no-stored-URI case across two user-added apps. A fresh
    // `TokenStore` also seeds a `"default"` placeholder app, so the iteration
    // emits a line for each of the three apps; the snapshot anchors them all.
    // `#[serial]` + env removal guards against `REDIRECT_URI` leaking across
    // tests in the same binary.
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (c1, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "alpha",
            "--client-id",
            "aaa11111",
            "--client-secret",
            "sa",
        ],
    )
    .await;
    assert_eq!(c1, 0);
    let (c2, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "beta",
            "--client-id",
            "bbb22222",
            "--client-secret",
            "sb",
        ],
    )
    .await;
    assert_eq!(c2, 0);
    let (cd, _, _) = run_at(&store, &["xr", "auth", "default", "alpha"]).await;
    assert_eq!(cd, 0);

    let (code, stdout, _) = run_at(&store, &["xr", "auth", "status"]).await;
    assert_eq!(code, 0);
    assert!(stdout.contains("alpha"), "missing alpha row: {stdout}");
    assert!(stdout.contains("beta"), "missing beta row: {stdout}");
    let redirect_lines: Vec<&str> = stdout
        .lines()
        .filter(|l| l.contains("redirect_uri:"))
        .collect();
    assert!(
        redirect_lines.len() >= 2,
        "expected at least one redirect_uri line per user app: {stdout}"
    );
    for line in &redirect_lines {
        assert!(
            line.contains("http://localhost:8080/callback"),
            "expected built-in default in line: {line}"
        );
        assert!(
            line.contains("[built-in default]"),
            "expected built-in default label: {line}"
        );
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// `resolve_my_user_id` and its --username fallback
//
// Drives the `like` shortcut through wiremock to verify the resolver picks
// `/2/users/by/username/<u>` when `-u` is non-empty and `/2/users/me` when
// empty. A single shortcut is representative because all 18 engagement
// handlers route through the same resolver.
// ═══════════════════════════════════════════════════════════════════════════

/// The text of `auth status` and `auth apps list` marks the default app, and
/// `auth status` marks the default login and puts one blank line between apps.
#[tokio::test]
async fn test_auth_text_marks_the_defaults_and_separates_the_apps() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut ts = TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    ts.add_app("first", "CLIENT-AAAAAAAA", "SECRET-A")
        .expect("add first");
    ts.add_app("second", "CLIENT-BBBBBBBB", "SECRET-B")
        .expect("add second");
    for user in ["alice", "bob"] {
        ts.save_oauth2_token_for_app("second", user, "ACCESS", "REFRESH", 4_000_000_000)
            .expect("save a login");
    }
    ts.set_default_app_and_user("second", "bob")
        .expect("set the defaults");
    let _ = ts.remove_app("default");

    let (code, status, stderr) = run_at(&store, &["xr", "auth", "status"]).await;
    assert_eq!(code, 0, "status failed; stderr: {stderr}");
    let starting =
        |text: &str, prefix: &str| text.lines().filter(|l| l.starts_with(prefix)).count();
    assert_eq!(starting(&status, "\u{25b8} second  ["), 1, "{status}");
    assert_eq!(starting(&status, "  first  ["), 1, "{status}");
    assert_eq!(starting(&status, "    \u{25b8} oauth2: bob"), 1, "{status}");
    assert_eq!(starting(&status, "      oauth2: alice"), 1, "{status}");
    assert_eq!(
        status.matches("\n\n").count(),
        1,
        "one blank line between the two apps: {status:?}"
    );
    assert!(!status.ends_with("\n\n"), "none after the last: {status:?}");

    let (code, list, stderr) = run_at(&store, &["xr", "auth", "apps", "list"]).await;
    assert_eq!(code, 0, "apps list failed; stderr: {stderr}");
    assert_eq!(starting(&list, "\u{25b8} second ("), 1, "{list}");
    assert_eq!(starting(&list, "  first ("), 1, "{list}");
}

/// `xr auth oauth1` hands its four credential flags down two layers as
/// adjacent positional `String` arguments, and `save_oauth1_tokens_for_app`
/// takes them in a different order than the CLI declares them. Each fixture
/// value names the slot it belongs in, so a transposition the compiler cannot
/// see surfaces as a value sitting in the wrong field.
#[tokio::test]
async fn test_auth_oauth1_cli_writes_each_flag_to_its_own_store_slot() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    drop(populate_app_store(&store));

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "oauth1",
            "--consumer-key",
            "BELONGS-IN-CONSUMER-KEY",
            "--consumer-secret",
            "BELONGS-IN-CONSUMER-SECRET",
            "--access-token",
            "BELONGS-IN-ACCESS-TOKEN",
            "--token-secret",
            "BELONGS-IN-TOKEN-SECRET",
        ],
    )
    .await;
    assert_eq!(code, 0, "auth oauth1 failed; stderr: {stderr}");
    assert!(
        stdout.contains("OAuth1 credentials saved successfully!"),
        "expected the success message; got: {stdout}"
    );

    let ts = TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    let app = ts.get_app("myapp").expect("myapp survives the save");
    let token = app
        .oauth1_token
        .as_ref()
        .expect("the OAuth1 slot on myapp is populated");
    let oauth1 = token
        .oauth1
        .as_ref()
        .expect("the OAuth1 payload is populated");
    assert_eq!(oauth1.consumer_key, "BELONGS-IN-CONSUMER-KEY");
    assert_eq!(oauth1.consumer_secret, "BELONGS-IN-CONSUMER-SECRET");
    assert_eq!(oauth1.access_token, "BELONGS-IN-ACCESS-TOKEN");
    assert_eq!(oauth1.token_secret, "BELONGS-IN-TOKEN-SECRET");
}

#[tokio::test]
async fn test_oauth2_positional_invalid_extra_args() {
    // Two positionals on `auth oauth2` must fail with a clap usage error
    // (exit code 2 via the runner).
    let (code, _stdout, stderr) = run_isolated(&["xr", "auth", "oauth2", "alice", "bob"]).await;
    assert_eq!(
        code, 2,
        "expected clap usage exit code 2 for extra positional; stderr: {stderr}"
    );
    assert!(
        stderr.contains("Error: unexpected argument 'bob' found"),
        "stderr should name the extra positional: {stderr}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Status and list rendering: the unnamed OAuth2 slot
// ═══════════════════════════════════════════════════════════════════════════

/// Seeds a store with one app `myapp` carrying an unnamed OAuth2 token and
/// no named OAuth2 entries.
fn seed_app_with_unnamed_oauth2(store_path: &Path) {
    use xdk::store::TokenStore;
    let mut ts = TokenStore::new_with_path(store_path.to_str().expect("utf-8 path"));
    ts.add_app("myapp", "MYAPP-CLIENT-ID", "MYAPP-SECRET")
        .expect("add_app");
    ts.save_oauth2_token_unnamed_for_app(
        "myapp",
        "UNNAMED-AT-AAA",
        "UNNAMED-RT-BBB",
        1_900_000_000,
    )
    .expect("save_oauth2_unnamed");
    ts.set_default_app("myapp").expect("set_default_app");
    let _ = ts.remove_app("default");
}

#[tokio::test]
async fn test_status_text_shows_unnamed_oauth2() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");
    seed_app_with_unnamed_oauth2(&store);

    let (code, stdout, stderr) = run_at(&store, &["xr", "auth", "status"]).await;
    assert_eq!(code, 0, "auth status failed; stderr: {stderr}");
    assert!(
        stdout.contains("oauth2: (unknown user)"),
        "status text should render `oauth2: (unknown user)` for the unnamed slot; got:\n{stdout}"
    );
}

#[tokio::test]
async fn test_status_json_emits_oauth2_unnamed_true() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");
    seed_app_with_unnamed_oauth2(&store);

    let (code, stdout, stderr) =
        run_at(&store, &["xr", "--output", "json", "auth", "status"]).await;
    assert_eq!(
        code, 0,
        "auth status --output json failed; stderr: {stderr}"
    );
    let v = parse_json(&stdout);
    let arr = v["apps"]
        .as_array()
        .expect("status emits apps as a JSON array");
    let entry = arr
        .iter()
        .find(|e| e["name"] == "myapp")
        .expect("myapp entry present");
    assert_eq!(
        entry["oauth2_unnamed"],
        serde_json::Value::Bool(true),
        "oauth2_unnamed must be true; got entry: {entry}"
    );
}

#[tokio::test]
async fn test_status_json_omits_oauth2_unnamed_when_false() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");
    // Reuse the bearer-only fixture: no named OAuth2, no unnamed slot.
    populate_bearer_store(&store);

    let (code, stdout, stderr) =
        run_at(&store, &["xr", "--output", "json", "auth", "status"]).await;
    assert_eq!(
        code, 0,
        "auth status --output json failed; stderr: {stderr}"
    );
    let v = parse_json(&stdout);
    let arr = v["apps"]
        .as_array()
        .expect("status emits apps as a JSON array");
    let entry = arr
        .iter()
        .find(|e| e["name"] == "myapp")
        .expect("myapp entry present");
    assert!(
        entry.get("oauth2_unnamed").is_none(),
        "oauth2_unnamed must be omitted when false; got entry: {entry}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// --force, --dry-run, --limit mutation-safety envelopes
//
// The `wiremock::Mock::expect(0)` calls below double as no-HTTP guards: any
// stray API call would fail the test when the mock-server drop checks the
// expectation. The dry-run-only tests need no mounted endpoints because the
// envelope path short-circuits before HTTP.
// ═══════════════════════════════════════════════════════════════════════════

/// A selector clears its own credential and nothing else. The three slots hold
/// distinct values so a selector wired to the wrong `clear_*` call shows up as
/// a surviving credential that should be gone (or the reverse).
#[rstest::rstest]
#[case::oauth1(&["--oauth1"], false, true, true)]
#[case::bearer(&["--bearer"], true, true, false)]
#[case::oauth2_username(&["--oauth2-username", "alice"], true, false, true)]
#[tokio::test]
async fn test_auth_clear_selector_removes_only_its_own_credential(
    #[case] flags: &[&str],
    #[case] oauth1_kept: bool,
    #[case] oauth2_alice_kept: bool,
    #[case] bearer_kept: bool,
) {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_credentialed_store(&store);

    let mut argv = vec!["xr", "--no-interactive", "auth", "clear", "--force"];
    argv.extend_from_slice(flags);
    let (code, stdout, stderr) = run_at(&store, &argv).await;
    assert_eq!(code, 0, "flags {flags:?} failed; stderr: {stderr}");
    assert!(
        stdout.contains("cleared"),
        "flags {flags:?} must report what was cleared; got: {stdout}"
    );

    let ts = TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    let app = ts
        .get_app("myapp")
        .expect("myapp survives a selective clear");
    assert_eq!(
        app.oauth1_token.is_some(),
        oauth1_kept,
        "flags {flags:?}: oauth1 slot"
    );
    assert_eq!(
        app.oauth2_tokens.contains_key("alice"),
        oauth2_alice_kept,
        "flags {flags:?}: oauth2 slot for alice"
    );
    assert_eq!(
        app.bearer_token.is_some(),
        bearer_kept,
        "flags {flags:?}: bearer slot"
    );
}

/// `auth status` names the account each login belongs to, as far as the
/// store holds it, and the text form puts the id beside the login.
#[tokio::test]
async fn test_auth_status_names_each_logins_account() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth2_login(&store, Some("alice"), None);
    store_alice_account(&store);
    let mut ts = xdk::store::TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    ts.save_oauth2_token_for_app("myapp", "work", "ACCESS", "REFRESH", 4_000_000_000)
        .expect("save a second login");

    let (code, stdout, stderr) =
        run_at(&store, &["xr", "--output", "json", "auth", "status"]).await;
    assert_eq!(code, 0, "stderr: {stderr}");
    let body: serde_json::Value = serde_json::from_str(stdout.trim()).expect("JSON on stdout");
    assert_eq!(
        body["apps"][0]["oauth2_accounts"],
        serde_json::json!([
            {"login": "alice", "user_id": "42", "username": "alice", "display_name": "Alice"},
            {"login": "work"}
        ])
    );

    let (code, text, stderr) = run_at(&store, &["xr", "auth", "status"]).await;
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(text.contains("oauth2: alice (id 42, Alice)"), "{text}");
    assert!(text.contains("oauth2: work\n"), "{text}");
}

// ═══════════════════════════════════════════════════════════════════════════
// TTY-gated dialoguer + `--no-browser` env + headless auto-engage
// ═══════════════════════════════════════════════════════════════════════════

/// `xr auth default --no-interactive --output json` (no app_name supplied)
/// must emit the canonical `no-tty` envelope on stderr and skip any dialoguer
/// call.  Two apps are seeded so the picker would otherwise prompt.
#[tokio::test]
async fn test_auth_default_no_interactive_emits_no_tty_envelope() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut ts = TokenStore::new_with_path(store.to_str().expect("utf-8"));
    ts.add_app("alpha", "ALPHA-CID", "ALPHA-SECRET")
        .expect("add alpha");
    ts.add_app("beta", "BETA-CID", "BETA-SECRET")
        .expect("add beta");
    drop(ts);

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "default",
            "--no-interactive",
            "--output",
            "json",
        ],
    )
    .await;
    assert_ne!(code, 0, "expected non-zero exit; stdout: {stdout}");
    let trimmed = stderr.trim();
    assert!(
        !trimmed.is_empty(),
        "stderr envelope must be present; got empty stderr"
    );
    let v: serde_json::Value =
        serde_json::from_str(trimmed).unwrap_or_else(|_| panic!("envelope must parse: {trimmed}"));
    assert_eq!(v["status"], "error", "envelope status: {trimmed}");
    assert_eq!(v["reason"], "no-tty", "envelope reason: {trimmed}");
    assert!(
        v["message"]
            .as_str()
            .map(|s| s.contains("default app") || s.contains("interactively"))
            .unwrap_or(false),
        "envelope message: {trimmed}"
    );
}

/// The named-app branch of `auth default` skips the picker entirely and writes
/// both defaults. App name and username are adjacent optional positionals, so
/// the store read-back is what pins which argument reached which setter.
#[tokio::test]
async fn test_auth_default_named_app_sets_default_app_and_user() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_credentialed_store(&store);
    // `populate_credentialed_store` already makes myapp the default; adding a
    // second app leaves a store where the wrong branch has somewhere to land.
    let mut seed = TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    seed.add_app("other", "OTHER-CID", "OTHER-SECRET")
        .expect("add other");
    drop(seed);

    let (code, stdout, stderr) = run_at(&store, &["xr", "auth", "default", "other"]).await;
    assert_eq!(code, 0, "auth default other failed; stderr: {stderr}");
    assert!(
        stdout.contains("Default app set to \"other\""),
        "expected the named app in the message; got: {stdout}"
    );

    let (code2, stdout2, stderr2) =
        run_at(&store, &["xr", "auth", "default", "myapp", "alice"]).await;
    assert_eq!(
        code2, 0,
        "auth default myapp alice failed; stderr: {stderr2}"
    );
    assert!(
        stdout2.contains("Default app set to \"myapp\" and default user to \"alice\""),
        "expected one line naming the app and the user; got: {stdout2}"
    );

    let ts = TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    assert_eq!(ts.get_default_app(), "myapp");
    assert_eq!(ts.get_default_user("myapp"), "alice");
    assert_eq!(
        ts.get_default_user("other"),
        "",
        "the username positional must not have reached the other app"
    );
}

/// `xr auth oauth2 --help` must advertise the new `XURL_NO_BROWSER` env var.
#[tokio::test]
async fn test_auth_oauth2_help_advertises_no_browser_env_var() {
    let (code, stdout, _stderr) = run_isolated(&["xr", "auth", "oauth2", "--help"]).await;
    assert_eq!(code, 0);
    assert!(
        stdout.contains("XURL_NO_BROWSER"),
        "auth oauth2 --help must advertise XURL_NO_BROWSER env var; got:\n{stdout}"
    );
}

/// Registers one credentialed app in `store` through the CLI, so a
/// sign-in has a client id to build its URL from.
async fn register_app_at(store: &Path) {
    let (code, _stdout, stderr) = run_at(
        store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "MYAPP-CLIENT-ID",
            "--client-secret",
            "MYAPP-SECRET",
        ],
    )
    .await;
    assert_eq!(code, 0, "apps add failed; stderr: {stderr}");
}

/// `xr auth oauth2 --no-browser --output json` (no `--step`) emits the
/// canonical `{"status":"awaiting_callback","url":"..."}` envelope on stdout
/// and exits 0; the user is expected to invoke step 2 separately: an
/// explicit `--no-browser` without `--step` promotes to step 1.
///
/// Uses a subprocess with `XURL_TOKEN_STORE` pointed at a tempdir store so
/// the OAuth2 step-1 pending state lands beside that store.
#[tokio::test]
async fn test_auth_oauth2_no_browser_emits_awaiting_callback_envelope() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    register_app_at(&store).await;
    let output = common::xr_with_store(&store)
        .args(["auth", "oauth2", "--no-browser", "--output", "json"])
        .output()
        .expect("spawn xr");
    assert!(
        output.status.success(),
        "expected 0 for --no-browser; stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let trimmed = stdout.trim();
    let v: serde_json::Value =
        serde_json::from_str(trimmed).unwrap_or_else(|_| panic!("envelope must parse: {trimmed}"));
    assert_eq!(v["status"], "awaiting_callback", "status: {trimmed}");
    assert!(v["url"].is_string(), "url present: {trimmed}");
    let url = v["url"].as_str().expect("url string");
    assert!(
        url.contains("oauth2/authorize"),
        "url must point at OAuth2 authorize endpoint: {url}"
    );
}

// ── Injected environment overrides ─────────────────────────────────────

#[tokio::test]
async fn test_injected_redirect_uri_takes_env_precedence_without_touching_process() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
            "--redirect-uri",
            "https://stored.example.com/cb",
        ],
    )
    .await;
    assert_eq!(code, 0, "setup failed; stderr: {stderr}");

    let overrides = xdk::config::EnvOverrides {
        redirect_uri: Some("https://injected.example.com/cb".into()),
        ..common::offline()
    };
    let (code2, stdout2, stderr2) = run_at_with(
        &store,
        &overrides,
        &["xr", "auth", "apps", "redirect-uri", "get", "myapp"],
    )
    .await;

    assert_eq!(code2, 0, "get failed; stderr: {stderr2}");
    assert!(
        stdout2.contains("https://injected.example.com/cb"),
        "injected value must win over the stored one: {stdout2}"
    );
    assert!(
        stdout2.contains("REDIRECT_URI environment variable"),
        "injected value carries env provenance: {stdout2}"
    );
    assert!(
        stdout2.contains("https://stored.example.com/cb"),
        "stored value is still reported alongside: {stdout2}"
    );
}

#[tokio::test]
async fn test_absent_redirect_uri_override_lets_stored_value_win() {
    let tmp = TempDir::new().unwrap();
    let store = tmp.path().join(".xurl");

    let (code, _, _) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "xyz",
            "--redirect-uri",
            "https://stored.example.com/cb",
        ],
    )
    .await;
    assert_eq!(code, 0);

    let (code2, stdout2, _) = run_at_with(
        &store,
        &common::offline(),
        &["xr", "auth", "apps", "redirect-uri", "get", "myapp"],
    )
    .await;

    assert_eq!(code2, 0);
    assert!(
        stdout2.contains("https://stored.example.com/cb"),
        "with no override the stored value wins: {stdout2}"
    );
    assert!(
        stdout2.contains("app config"),
        "and reports app-config provenance: {stdout2}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Env bearer token counts as the `app` scheme in shortcut auth resolution
// ═══════════════════════════════════════════════════════════════════════════

/// The text rendering of `auth status` names the env variable beside the
/// bearer mark for the active app.
#[tokio::test]
async fn test_status_text_reports_env_bearer_on_active_app() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_app_store(&store);

    let env = xdk::config::EnvOverrides {
        bearer_token: Some("env-bearer-value".to_string()),
        ..common::offline()
    };
    let (code, stdout, stderr) = run_at_with(&store, &env, &["xr", "auth", "status"]).await;
    assert_eq!(code, 0, "auth status failed; stderr: {stderr}");
    assert!(
        stdout.contains("bearer: \u{2713} [XURL_BEARER_TOKEN environment variable]"),
        "status text must mark the bearer as present from the environment; got:\n{stdout}"
    );
    assert!(
        !stdout.contains("env-bearer-value"),
        "the token value must never appear in status output"
    );
}

/// An app with no bearer anywhere omits `bearer_source` entirely.
#[tokio::test]
async fn test_status_json_omits_bearer_source_when_absent() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut ts = TokenStore::new_with_path(store.to_str().expect("utf-8"));
    ts.add_app("myapp", "CLIENT-ID-VALUE", "SECRET-VALUE")
        .expect("add_app");

    let (code, stdout, stderr) =
        run_at(&store, &["xr", "--output", "json", "auth", "status"]).await;
    assert_eq!(code, 0, "auth status failed; stderr: {stderr}");
    let v = parse_json(&stdout);
    let entry = v["apps"]
        .as_array()
        .expect("status emits apps as a JSON array")
        .iter()
        .find(|e| e["name"] == "myapp")
        .cloned()
        .expect("myapp entry present");
    assert_eq!(entry["bearer"], serde_json::Value::Bool(false));
    assert!(
        entry.get("bearer_source").is_none(),
        "bearer_source must be omitted when no bearer is present; got entry: {entry}"
    );
}

/// When both a stored bearer and the env bearer exist, the env value wins
/// the precedence chain and status reports it as the source.
#[tokio::test]
async fn test_status_json_env_bearer_wins_over_stored_bearer() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_bearer_store(&store);

    let env = xdk::config::EnvOverrides {
        bearer_token: Some("env-bearer-value".to_string()),
        ..common::offline()
    };
    let (code, stdout, stderr) =
        run_at_with(&store, &env, &["xr", "--output", "json", "auth", "status"]).await;
    assert_eq!(code, 0, "auth status failed; stderr: {stderr}");
    let v = parse_json(&stdout);
    let entry = v["apps"]
        .as_array()
        .expect("status emits apps as a JSON array")
        .iter()
        .find(|e| e["name"] == "myapp")
        .cloned()
        .expect("myapp entry present");
    assert_eq!(entry["bearer"], serde_json::Value::Bool(true));
    assert_eq!(
        entry["bearer_source"], "env",
        "env wins over the stored bearer; got entry: {entry}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// An empty store is empty; a store that failed to load is never
// overwritten; registration promotes past a credential-less default
// ═══════════════════════════════════════════════════════════════════════════

/// The README Quick Start on a fresh install: register an app, then start
/// the headless sign-in. The authorization URL must carry the registered
/// app's client id, which requires that app to be the default.
#[tokio::test]
async fn test_fresh_store_quick_start_uses_registered_client_id() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "MYAPP-CLIENT-ID",
            "--client-secret",
            "MYAPP-SECRET",
        ],
    )
    .await;
    assert_eq!(code, 0, "apps add failed; stderr: {stderr}");

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "oauth2",
            "--no-browser",
            "--step",
            "1",
        ],
    )
    .await;
    assert_eq!(code, 0, "step 1 failed; stderr: {stderr}");
    let v = parse_json(&stdout);
    let url = v["auth_url"].as_str().expect("auth_url present");
    assert!(
        url.contains("client_id=MYAPP-CLIENT-ID"),
        "the sign-in URL must carry the registered app's client id; got: {url}"
    );
}

/// A store file neither parser accepts is reported, never overwritten.
#[tokio::test]
async fn test_unparseable_store_is_never_overwritten() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let garbage = b"\x00\x01 this is not yaml or json \x02\x03";
    std::fs::write(&store, garbage).expect("seed the damaged store");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "MYAPP-CLIENT-ID",
            "--client-secret",
            "MYAPP-SECRET",
        ],
    )
    .await;
    assert_ne!(
        code, 0,
        "apps add must refuse a damaged store; stderr: {stderr}"
    );
    assert!(
        stderr.contains(store.to_str().expect("utf-8 path")),
        "the error must name the store path; stderr: {stderr}"
    );
    let after = std::fs::read(&store).expect("store still readable");
    assert_eq!(
        after, garbage,
        "a store that failed to load must be byte-identical afterward"
    );
}

/// `auth status` on an empty store prints the registration sentence and
/// exits 0; structured mode prints an empty array.
#[tokio::test]
async fn test_status_on_empty_store_names_the_registration_command() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let (code, stdout, stderr) = run_at(&store, &["xr", "auth", "status"]).await;
    assert_eq!(code, 0, "an empty store is not an error; stderr: {stderr}");
    assert!(
        stdout.contains(
            "No apps registered. Run: <secret-command> | xr auth apps add <name> --client-id <client-id> --client-secret-file -"
        ),
        "got:\n{stdout}"
    );

    let (code, stdout, _) = run_at(&store, &["xr", "--output", "json", "auth", "status"]).await;
    assert_eq!(code, 0);
    assert_eq!(
        parse_json(&stdout),
        serde_json::json!({"status": "ok", "apps": []}),
        "got: {stdout}"
    );
}

/// With `XURL_BEARER_TOKEN` set, the empty-store text adds the bearer line.
#[tokio::test]
async fn test_status_on_empty_store_reports_the_env_bearer() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let env = xdk::config::EnvOverrides {
        bearer_token: Some("env-bearer-value".to_string()),
        ..common::offline()
    };

    let (code, stdout, stderr) = run_at_with(&store, &env, &["xr", "auth", "status"]).await;
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("No apps registered"), "got:\n{stdout}");
    assert!(
        stdout.contains("bearer: \u{2713} [XURL_BEARER_TOKEN environment variable]"),
        "got:\n{stdout}"
    );
    assert!(!stdout.contains("env-bearer-value"));
}

/// The first registered app is the default and the message names the
/// plain sign-in; the second is not and its message names `--app`.
#[tokio::test]
async fn test_apps_add_message_names_the_next_command() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "A",
            "--client-secret",
            "B",
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("(default)"),
        "first app is the default: {stdout}"
    );
    assert!(stdout.contains("Next: xr auth oauth2"), "got: {stdout}");
    assert!(
        !stdout.contains("--app"),
        "no --app needed for the default: {stdout}"
    );

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "apps",
            "add",
            "second",
            "--client-id",
            "C",
            "--client-secret",
            "D",
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    let v = parse_json(&stdout);
    assert_eq!(v["default"], serde_json::Value::Bool(false), "got: {v}");
    assert_eq!(v["next_step"]["action"], "sign-in", "got: {v}");
    assert_eq!(
        v["next_step"]["command"],
        "xr --output json auth oauth2 --no-browser --step 1 --app second",
        "a structured caller gets the headless form naming the app; got: {v}"
    );
}

/// `apps add` rejects a name outside the allowed set.
#[tokio::test]
async fn test_apps_add_rejects_a_spaced_name() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "my app",
            "--client-id",
            "A",
            "--client-secret",
            "B",
        ],
    )
    .await;
    assert_ne!(code, 0, "a spaced name must be rejected");
    assert!(stderr.contains("my app"), "names the value; got: {stderr}");
}

/// Sign-in on an empty store refuses before building a URL or writing the
/// pending file, and hands an agent a registration template.
#[tokio::test]
async fn test_oauth2_on_empty_store_refuses_with_register_app() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "oauth2",
            "--no-browser",
            "--step",
            "1",
        ],
    )
    .await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert!(stdout.is_empty(), "no URL is printed; stdout: {stdout}");
    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr is a JSON envelope");
    assert_eq!(v["reason"], "client-credentials-missing", "got: {v}");
    assert_eq!(v["next_step"]["action"], "register-app", "got: {v}");
    assert!(v["next_step"]["template"].is_string(), "got: {v}");
    assert!(v["next_step"]["command"].is_null(), "never both; got: {v}");

    let pending = tmp.path().join(".xurl.pending");
    assert!(!pending.exists(), "no pending file is written");
}

/// With a credentialed app present but a credential-less one selected, the
/// refusal names the app to use.
#[tokio::test]
async fn test_oauth2_with_blank_target_names_the_credentialed_app() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut ts = TokenStore::new_with_path(store.to_str().expect("utf-8"));
    ts.add_app("myapp", "MYAPP-CLIENT-ID", "MYAPP-SECRET")
        .expect("add myapp");
    ts.add_app("blank", "", "").expect("add blank");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--app",
            "blank",
            "--output",
            "json",
            "auth",
            "oauth2",
            "--no-browser",
            "--step",
            "1",
        ],
    )
    .await;
    assert_eq!(code, 2, "stderr: {stderr}");
    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr is a JSON envelope");
    assert_eq!(v["reason"], "client-credentials-missing", "got: {v}");
    assert_eq!(v["app"], "blank", "got: {v}");
    assert_eq!(v["next_step"]["action"], "select-app", "got: {v}");
    assert_eq!(
        v["next_step"]["command"], "xr --output json auth oauth2 --no-browser --step 1 --app myapp",
        "got: {v}"
    );
}

/// `--app NAME` picks that app's client id for the sign-in URL.
#[tokio::test]
async fn test_oauth2_step1_uses_the_named_app_client_id() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut ts = TokenStore::new_with_path(store.to_str().expect("utf-8"));
    ts.add_app("first", "FIRST-CLIENT-ID", "FIRST-SECRET")
        .expect("add first");
    ts.add_app("myapp", "MYAPP-CLIENT-ID", "MYAPP-SECRET")
        .expect("add myapp");

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--app",
            "myapp",
            "--output",
            "json",
            "auth",
            "oauth2",
            "--no-browser",
            "--step",
            "1",
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    let url = parse_json(&stdout)["auth_url"]
        .as_str()
        .expect("auth_url present")
        .to_string();
    assert!(url.contains("client_id=MYAPP-CLIENT-ID"), "got: {url}");
}

/// Env credentials drive a sign-in on an empty store and the token lands on
/// a lazily created `default`.
#[tokio::test]
async fn test_env_client_id_signs_in_on_an_empty_store() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let env = xdk::config::EnvOverrides {
        client_id: Some("ENV-CLIENT-ID".to_string()),
        client_secret: Some("ENV-CLIENT-SECRET".to_string()),
        ..common::offline()
    };

    let (code, stdout, stderr) = run_at_with(
        &store,
        &env,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "oauth2",
            "--no-browser",
            "--step",
            "1",
        ],
    )
    .await;
    assert_eq!(
        code, 0,
        "env credentials must start the flow; stderr: {stderr}"
    );
    let url = parse_json(&stdout)["auth_url"]
        .as_str()
        .expect("auth_url present")
        .to_string();
    assert!(url.contains("client_id=ENV-CLIENT-ID"), "got: {url}");
}

/// Registering beside exported env credentials writes no env secret.
#[tokio::test]
async fn test_apps_add_with_env_credentials_writes_no_env_secret() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let env = xdk::config::EnvOverrides {
        client_id: Some("ENV-CLIENT-ID".to_string()),
        client_secret: Some("ENV-CLIENT-SECRET".to_string()),
        ..common::offline()
    };

    let (code, _stdout, stderr) = run_at_with(
        &store,
        &env,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "MYAPP-ID",
            "--client-secret",
            "MYAPP-SECRET",
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    let written = std::fs::read_to_string(&store).expect("store written");
    assert!(
        written.contains("myapp"),
        "the app is registered: {written}"
    );
    assert!(
        !written.contains("ENV-CLIENT-SECRET"),
        "no env secret is persisted: {written}"
    );
}

/// The text rendering of the sign-in refusal names the app and the fix, and
/// a structured caller is not required to read it.
#[tokio::test]
async fn test_oauth2_refusal_text_names_the_registration_command() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let (code, stdout, stderr) = run_at(
        &store,
        &["xr", "auth", "oauth2", "--no-browser", "--step", "1"],
    )
    .await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert!(stdout.is_empty(), "no URL is printed; stdout: {stdout}");
    assert!(
        stderr.contains("no app carries client credentials"),
        "got: {stderr}"
    );
}

/// A damaged store is reported as damaged, not as an empty one, by the
/// read verbs as well as the write ones.
#[rstest::rstest]
#[case::status(&["xr", "auth", "status"])]
#[case::apps_list(&["xr", "auth", "apps", "list"])]
#[case::status_json(&["xr", "--output", "json", "auth", "status"])]
#[tokio::test]
async fn test_read_verbs_report_a_damaged_store(#[case] args: &[&str]) {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    std::fs::write(&store, b"\x00\x01 neither yaml nor json \x02").expect("seed");

    let (code, stdout, stderr) = run_at(&store, args).await;
    assert_ne!(
        code, 0,
        "a damaged store is not an empty one; args: {args:?}"
    );
    assert!(
        !stdout.contains("No apps registered"),
        "must not claim the store is empty; stdout: {stdout}"
    );
    let path = store.to_str().expect("utf-8 path");
    // A JSON envelope escapes the backslashes of a Windows path.
    let escaped = serde_json::to_string(path).expect("a string serializes");
    assert!(
        stderr.contains(path) || stderr.contains(escaped.trim_matches('"')),
        "the error names the path; stderr: {stderr}"
    );
}

/// `auth apps list` mirrors `auth status` on an empty store.
#[tokio::test]
async fn test_apps_list_on_empty_store_matches_status() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let (code, stdout, stderr) = run_at(&store, &["xr", "auth", "apps", "list"]).await;
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("No apps registered. Run: <secret-command> | xr auth apps add"),
        "got:\n{stdout}"
    );

    let (code, stdout, _) =
        run_at(&store, &["xr", "--output", "json", "auth", "apps", "list"]).await;
    assert_eq!(code, 0);
    assert_eq!(
        parse_json(&stdout),
        serde_json::json!({"status": "ok", "apps": []}),
        "got: {stdout}"
    );

    let env = xdk::config::EnvOverrides {
        bearer_token: Some("env-bearer-value".to_string()),
        ..common::offline()
    };
    let (code, stdout, _) = run_at_with(&store, &env, &["xr", "auth", "apps", "list"]).await;
    assert_eq!(code, 0);
    assert!(
        stdout.contains("bearer: \u{2713} [XURL_BEARER_TOKEN environment variable]"),
        "got:\n{stdout}"
    );
}

/// Naming a credential-less app explicitly, with no alternative available,
/// reports that app rather than the generic sentence.
#[tokio::test]
async fn test_oauth2_explicit_blank_app_names_that_app() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut ts = TokenStore::new_with_path(store.to_str().expect("utf-8"));
    ts.add_app("blank", "", "").expect("add blank");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--app",
            "blank",
            "auth",
            "oauth2",
            "--no-browser",
            "--step",
            "1",
        ],
    )
    .await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert!(stderr.contains("\"blank\""), "names the app; got: {stderr}");
}

// ═══════════════════════════════════════════════════════════════════════════
// Boolean flags with an optional value require `=` for that value; the
// parse-level cases live in `src/cli/parse_tests.rs`
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_env_true_then_equals_false_dry_run() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let env = [("XURL_DRY_RUN", "true")];
    let add = [
        "--output",
        "json",
        "auth",
        "apps",
        "add",
        "myapp",
        "--client-id",
        "a",
        "--client-secret",
        "b",
    ];

    let (code, stdout, stderr) = spawn_with_env(&store, "http://127.0.0.1:9", &env, &add);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("\"dry_run\""),
        "env dry-run must emit the dry-run envelope; stdout: {stdout}"
    );
    assert!(!store.exists(), "dry run must not write the store");

    let mut args = vec!["--dry-run=false"];
    args.extend_from_slice(&add);
    let (code, stdout, stderr) = spawn_with_env(&store, "http://127.0.0.1:9", &env, &args);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        !stdout.contains("\"dry_run\""),
        "--dry-run=false must register; stdout: {stdout}"
    );
    assert!(store.exists(), "the real run writes the store");
}

#[test]
fn test_env_true_then_equals_false_no_browser() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let env = [("XURL_NO_BROWSER", "true")];
    let base = ["--dry-run", "--output", "json", "auth", "oauth2"];

    let (code, stdout, stderr) = spawn_with_env(&store, "http://127.0.0.1:9", &env, &base);
    assert_eq!(code, 0, "stderr: {stderr}");
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).expect("dry-run envelope");
    assert_eq!(
        v["no_browser"], true,
        "env true must set no_browser; got {v}"
    );

    let mut args = base.to_vec();
    args.push("--no-browser=false");
    let (code, stdout, stderr) = spawn_with_env(&store, "http://127.0.0.1:9", &env, &args);
    assert_eq!(code, 0, "stderr: {stderr}");
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).expect("dry-run envelope");
    assert_eq!(
        v["no_browser"], false,
        "--no-browser=false must clear it; got {v}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// U12a: every message-shaped auth verb emits a status-ok envelope
// ═══════════════════════════════════════════════════════════════════════════

/// Seeds a store with one registered app and returns the store path guard.
fn seeded_store(tmp: &TempDir) -> std::path::PathBuf {
    let store = tmp.path().join(".xurl");
    populate_app_store(&store);
    store
}

/// Every auth verb whose structured success is a message object today must
/// carry `status: ok` so an agent branches on one field across the surface.
#[rstest::rstest]
#[case::apps_add(&["auth", "apps", "add", "fresh", "--client-id", "A", "--client-secret", "B"], &["message", "default", "next_step"])]
#[case::apps_update(&["auth", "apps", "update", "myapp", "--client-id", "NEW"], &["message"])]
#[case::apps_redirect_uri_set(&["auth", "apps", "redirect-uri", "set", "myapp", "https://example.test/cb"], &["app", "redirect_uri"])]
#[case::apps_redirect_uri_get(&["auth", "apps", "redirect-uri", "get", "myapp"], &["app", "effective_redirect_uri"])]
#[case::default(&["auth", "default", "myapp"], &["message"])]
#[case::app_bearer(&["auth", "app", "--bearer-token", "TOK"], &["message"])]
#[case::apps_remove(&["auth", "apps", "remove", "myapp", "--force"], &["message"])]
#[tokio::test]
async fn test_auth_verbs_emit_status_ok(#[case] args: &[&str], #[case] expected_keys: &[&str]) {
    let tmp = TempDir::new().expect("tempdir");
    let store = seeded_store(&tmp);

    let mut argv = vec!["xr", "--output", "json"];
    argv.extend_from_slice(args);
    let (code, stdout, stderr) = run_at(&store, &argv).await;
    assert_eq!(code, 0, "args {args:?} failed; stderr: {stderr}");

    let v = parse_json(&stdout);
    assert_eq!(v["status"], "ok", "args {args:?}; got: {v}");
    for key in expected_keys {
        assert!(
            v.get(*key).is_some(),
            "args {args:?} must keep the {key} key; got: {v}"
        );
    }
}

/// The headless step-1 object gains `status` and keeps its documented keys.
#[tokio::test]
async fn test_oauth2_step1_envelope_carries_status_ok() {
    let tmp = TempDir::new().expect("tempdir");
    let store = seeded_store(&tmp);

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "oauth2",
            "--no-browser",
            "--step",
            "1",
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    let v = parse_json(&stdout);
    assert_eq!(v["status"], "ok", "got: {v}");
    assert!(v["auth_url"].is_string(), "got: {v}");
    assert!(v["instructions"].is_string(), "got: {v}");
}

/// Text output is untouched by the envelope change.
#[rstest::rstest]
#[case::apps_update(&["auth", "apps", "update", "myapp", "--client-id", "NEW"], "updated")]
#[case::default(&["auth", "default", "myapp"], "Default app set to")]
#[case::app_bearer(&["auth", "app", "--bearer-token", "TOK"], "App authentication successful")]
#[tokio::test]
async fn test_text_output_is_unchanged(#[case] args: &[&str], #[case] expected: &str) {
    let tmp = TempDir::new().expect("tempdir");
    let store = seeded_store(&tmp);

    let mut argv = vec!["xr"];
    argv.extend_from_slice(args);
    let (code, stdout, stderr) = run_at(&store, &argv).await;
    assert_eq!(code, 0, "args {args:?} failed; stderr: {stderr}");
    assert!(stdout.contains(expected), "args {args:?}; got: {stdout}");
    assert!(
        !stdout.contains("status"),
        "text mode carries no envelope key; got: {stdout}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Secrets from a file or stdin
// ═══════════════════════════════════════════════════════════════════════════

/// The client secret stored for `app`.
fn stored_client_secret(store: &Path, app: &str) -> String {
    let ts = xdk::store::TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    ts.get_app(app).expect("app stored").client_secret.clone()
}

/// A secret file's contents are stored without their one trailing line ending.
#[rstest::rstest]
#[case::unix_line_ending("FILE-SECRET\n", "FILE-SECRET")]
#[case::windows_line_ending("FILE-SECRET\r\n", "FILE-SECRET")]
#[case::no_line_ending("FILE-SECRET", "FILE-SECRET")]
#[case::only_one_line_ending_is_trimmed("FILE-SECRET\n\n", "FILE-SECRET\n")]
#[tokio::test]
async fn test_apps_add_reads_the_client_secret_from_a_file(
    #[case] contents: &str,
    #[case] stored: &str,
) {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let secret_file = tmp.path().join("client-secret");
    std::fs::write(&secret_file, contents).expect("secret file");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret-file",
            secret_file.to_str().expect("utf-8 path"),
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stored_client_secret(&store, "myapp"), stored);
}

/// `-` reads the secret from stdin.
#[test]
fn test_apps_add_reads_the_client_secret_from_stdin() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    common::xr_with_store(&store)
        .args([
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret-file",
            "-",
        ])
        .write_stdin("PIPED-SECRET\n")
        .assert()
        .success();
    assert_eq!(stored_client_secret(&store, "myapp"), "PIPED-SECRET");
}

/// `apps update` rotates the secret from a file.
#[tokio::test]
async fn test_apps_update_reads_the_client_secret_from_a_file() {
    let tmp = TempDir::new().expect("tempdir");
    let store = seeded_store(&tmp);
    let secret_file = tmp.path().join("client-secret");
    std::fs::write(&secret_file, "ROTATED-SECRET\n").expect("secret file");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "update",
            "myapp",
            "--client-secret-file",
            secret_file.to_str().expect("utf-8 path"),
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stored_client_secret(&store, "myapp"), "ROTATED-SECRET");
}

/// Every `auth oauth1` secret has a file twin, and each lands in its own slot.
#[tokio::test]
async fn test_oauth1_reads_each_secret_from_its_file() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let file = |name: &str, contents: &str| {
        let path = tmp.path().join(name);
        std::fs::write(&path, contents).expect("secret file");
        path.to_str().expect("utf-8 path").to_string()
    };
    let consumer_secret = file("consumer-secret", "CS-FROM-FILE\n");
    let access_token = file("access-token", "AT-FROM-FILE\n");
    let token_secret = file("token-secret", "TS-FROM-FILE\n");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "oauth1",
            "--consumer-key",
            "CK",
            "--consumer-secret-file",
            &consumer_secret,
            "--access-token-file",
            &access_token,
            "--token-secret-file",
            &token_secret,
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");

    let ts = xdk::store::TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    let token = ts
        .get_oauth1_tokens()
        .and_then(|token| token.oauth1.clone())
        .expect("oauth1 token stored");
    assert_eq!(token.consumer_key, "CK");
    assert_eq!(token.consumer_secret, "CS-FROM-FILE");
    assert_eq!(token.access_token, "AT-FROM-FILE");
    assert_eq!(token.token_secret, "TS-FROM-FILE");
}

/// `auth app` reads the bearer token from a file.
#[tokio::test]
async fn test_auth_app_reads_the_bearer_token_from_a_file() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let bearer_file = tmp.path().join("bearer");
    std::fs::write(&bearer_file, "BEARER-FROM-FILE\n").expect("secret file");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "app",
            "--bearer-token-file",
            bearer_file.to_str().expect("utf-8 path"),
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");

    let ts = xdk::store::TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    let bearer = ts
        .get_bearer_token()
        .and_then(|token| token.bearer.clone())
        .expect("bearer stored");
    assert_eq!(bearer, "BEARER-FROM-FILE");
}

/// `auth app` for an app the store does not hold stores nothing, and the
/// refusal points at the command that lists the apps it holds.
#[tokio::test]
async fn test_auth_app_for_an_app_the_store_lacks_stores_nothing() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut seed = xdk::store::TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    seed.add_app("personal", "P-ID", "P-SECRET")
        .expect("add_app");
    seed.save_bearer_token_for_app("personal", "PERSONAL-BEARER")
        .expect("seed bearer");
    let bearer_file = tmp.path().join("bearer");
    std::fs::write(&bearer_file, "GHOST-BEARER\n").expect("secret file");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "--app",
            "ghost",
            "auth",
            "app",
            "--bearer-token-file",
            bearer_file.to_str().expect("utf-8 path"),
        ],
    )
    .await;

    assert_eq!(code, 77, "stderr: {stderr}");
    let envelope: serde_json::Value = serde_json::from_str(&stderr).expect("one JSON envelope");
    assert_eq!(envelope["reason"], "token-store", "{envelope}");
    assert_eq!(
        envelope["next_step"],
        serde_json::json!({"action": "fix-input", "command": "xr --output json auth status"}),
        "{envelope}"
    );
    let ts = xdk::store::TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    let bearer = ts
        .get_bearer_token_for_app("personal")
        .and_then(|token| token.bearer.clone());
    assert_eq!(bearer.as_deref(), Some("PERSONAL-BEARER"));
}

/// Stdin carries one value, so a second `-` is a usage error naming both flags.
#[test]
fn test_oauth1_rejects_a_second_stdin_secret() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let output = common::xr_with_store(&store)
        .args([
            "--output",
            "json",
            "auth",
            "oauth1",
            "--consumer-key",
            "CK",
            "--consumer-secret-file",
            "-",
            "--access-token",
            "AT",
            "--token-secret-file",
            "-",
        ])
        .write_stdin("ONE-VALUE\n")
        .output()
        .expect("xr runs");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let v: serde_json::Value = serde_json::from_str(stderr.trim()).expect("a JSON envelope");
    assert_eq!(v["reason"], "invalid-args", "got: {v}");
    let message = v["message"].as_str().expect("message");
    assert!(
        message.contains("--consumer-secret-file") && message.contains("--token-secret-file"),
        "the message names both flags: {message}"
    );
    assert!(!store.exists(), "nothing is stored");
}

/// A secret given both ways is a usage error.
#[tokio::test]
async fn test_apps_add_rejects_the_secret_given_twice() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let secret_file = tmp.path().join("client-secret");
    std::fs::write(&secret_file, "FILE-SECRET\n").expect("secret file");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "ARGV-SECRET",
            "--client-secret-file",
            secret_file.to_str().expect("utf-8 path"),
        ],
    )
    .await;
    assert_eq!(code, 2, "stderr: {stderr}");
    assert_invalid_args_envelope(&stderr);
    assert!(
        stderr.contains("cannot be used with") && stderr.contains("--client-secret-file"),
        "the two sources conflict: {stderr}"
    );
}

/// A secret file that cannot be read is an I/O failure naming the path.
#[tokio::test]
async fn test_apps_add_names_a_missing_secret_file() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let missing = tmp.path().join("no-such-secret");
    let missing = missing.to_str().expect("utf-8 path");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret-file",
            missing,
        ],
    )
    .await;
    assert_ne!(code, 0, "stderr: {stderr}");
    let v: serde_json::Value = serde_json::from_str(stderr.trim()).expect("a JSON envelope");
    assert_eq!(v["reason"], "io", "got: {v}");
    assert!(
        v["message"].as_str().expect("message").contains(missing),
        "the message names the path: {v}"
    );
    assert!(!store.exists(), "nothing is stored");
}

/// A secret source that holds nothing is refused. An empty value is what a
/// vault command leaves on stdout when it fails, and storing it would
/// register an app that cannot sign in.
#[rstest::rstest]
#[case::empty_file("")]
#[case::only_a_line_ending("\n")]
#[tokio::test]
async fn test_apps_add_refuses_an_empty_secret_file(#[case] contents: &str) {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let secret_file = tmp.path().join("client-secret");
    std::fs::write(&secret_file, contents).expect("secret file");
    let secret_path = secret_file.to_str().expect("utf-8 path");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--output",
            "json",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret-file",
            secret_path,
        ],
    )
    .await;
    assert_eq!(code, 2, "stderr: {stderr}");
    let v: serde_json::Value = serde_json::from_str(stderr.trim()).expect("a JSON envelope");
    assert_eq!(v["reason"], "invalid-args", "got: {v}");
    let message = v["message"].as_str().expect("message");
    assert!(
        message.contains("--client-secret-file") && message.contains(secret_path),
        "the message names the flag and the file: {v}"
    );
    assert!(!store.exists(), "nothing is stored");
}

/// The same refusal for a pipe that carried nothing.
#[test]
fn test_apps_add_refuses_an_empty_secret_from_stdin() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    common::xr_with_store(&store)
        .args([
            "--output",
            "json",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret-file",
            "-",
        ])
        .write_stdin("")
        .assert()
        .code(2)
        .stderr(predicates::str::contains("\"reason\": \"invalid-args\""))
        .stderr(predicates::str::contains("stdin"));
    assert!(!store.exists(), "nothing is stored");
}

/// The plain flag stores its value as given.
#[tokio::test]
async fn test_apps_add_plain_client_secret_is_stored_as_given() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");

    let (code, _stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "auth",
            "apps",
            "add",
            "myapp",
            "--client-id",
            "abc",
            "--client-secret",
            "ARGV-SECRET",
        ],
    )
    .await;
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stored_client_secret(&store, "myapp"), "ARGV-SECRET");
}
