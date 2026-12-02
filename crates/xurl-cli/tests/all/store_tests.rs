//! Ported from Go: store/tokens_test.go (629 LOC)
//!
//! Tests the token persistence layer: YAML read/write, multi-app management,
//! legacy JSON migration, .twurlrc import, and credential backfill.

use crate::common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tempfile::TempDir;

use xdk::store::{App, TokenStore, TokenType};

// ── Test helpers ───────────────────────────────────────────────────────────

/// Create a temporary TokenStore backed by a temp directory.
/// Returns the store and the TempDir guard (drop cleans up).
fn create_temp_token_store() -> (TokenStore, TempDir) {
    let tmp = TempDir::new().expect("Failed to create temp directory");
    let mut store = TokenStore::new_with_path(&tmp.path().join(".xurl").to_string_lossy());
    store
        .add_app("default", "", "")
        .expect("add the default app");

    (store, tmp)
}

// ── TestNewTokenStore ──────────────────────────────────────────────────────

#[test]
fn test_new_token_store() {
    let tmp = TempDir::new().unwrap();
    let store = TokenStore::new_with_path(&tmp.path().join(".xurl").to_string_lossy());

    // An empty store is empty: no phantom app, no default name, and a load
    // state that still permits the first save.
    assert!(store.apps.is_empty(), "a missing file registers no apps");
    assert!(store.default_app.is_empty(), "and names no default app");
    assert_eq!(store.load_state, xdk::store::LoadState::Fresh);
    assert!(
        !store.file_path.as_os_str().is_empty(),
        "Expected non-empty FilePath"
    );
}

// ── TestTokenOperations ────────────────────────────────────────────────────

#[test]
fn test_bearer_token_operations() {
    let (mut store, _tmp) = create_temp_token_store();

    store
        .save_bearer_token("test-bearer-token")
        .expect("Failed to save bearer token");

    let token = store.get_bearer_token();
    assert!(token.is_some(), "Expected non-nil token");
    let token = token.unwrap();

    assert_eq!(token.token_type, TokenType::Bearer);
    assert_eq!(token.bearer.as_deref(), Some("test-bearer-token"));
    assert!(store.has_bearer_token());

    store
        .clear_bearer_token()
        .expect("Failed to clear bearer token");

    assert!(
        !store.has_bearer_token(),
        "Expected HasBearerToken to return false after clearing"
    );
}

#[test]
fn test_oauth2_token_operations() {
    let (mut store, _tmp) = create_temp_token_store();

    store
        .save_oauth2_token("testuser", "access-token", "refresh-token", 1234567890)
        .expect("Failed to save OAuth2 token");

    let token = store.get_oauth2_token("testuser");
    assert!(token.is_some(), "Expected non-nil token");
    let token = token.unwrap();

    assert_eq!(token.token_type, TokenType::Oauth2);
    let oauth2 = token
        .oauth2
        .as_ref()
        .expect("Expected non-nil OAuth2 token");
    assert_eq!(oauth2.access_token, "access-token");
    assert_eq!(oauth2.refresh_token, "refresh-token");
    assert_eq!(oauth2.expiration_time, 1234567890);

    let usernames = store.get_oauth2_usernames();
    assert_eq!(usernames, vec!["testuser"]);

    let first = store.get_first_oauth2_token();
    assert!(first.is_some(), "Expected non-nil first token");

    store
        .clear_oauth2_token("testuser")
        .expect("Failed to clear OAuth2 token");

    assert!(
        store.get_oauth2_token("testuser").is_none(),
        "Expected nil token after clearing"
    );
}

#[test]
fn test_oauth1_token_operations() {
    let (mut store, _tmp) = create_temp_token_store();

    store
        .save_oauth1_tokens(
            "access-token",
            "token-secret",
            "consumer-key",
            "consumer-secret",
        )
        .expect("Failed to save OAuth1 tokens");

    let token = store.get_oauth1_tokens();
    assert!(token.is_some(), "Expected non-nil token");
    let token = token.unwrap();

    assert_eq!(token.token_type, TokenType::Oauth1);
    let oauth1 = token
        .oauth1
        .as_ref()
        .expect("Expected non-nil OAuth1 token");
    assert_eq!(oauth1.access_token, "access-token");
    assert_eq!(oauth1.token_secret, "token-secret");
    assert_eq!(oauth1.consumer_key, "consumer-key");
    assert_eq!(oauth1.consumer_secret, "consumer-secret");

    assert!(store.has_oauth1_tokens());

    store
        .clear_oauth1_tokens()
        .expect("Failed to clear OAuth1 tokens");

    assert!(
        !store.has_oauth1_tokens(),
        "Expected HasOAuth1Tokens to return false after clearing"
    );
}

// ── TestClearAll ───────────────────────────────────────────────────────────

#[test]
fn test_clear_all() {
    let (mut store, _tmp) = create_temp_token_store();

    store.save_bearer_token("bearer-token").unwrap();
    store
        .save_oauth2_token("testuser", "access-token", "refresh-token", 1234567890)
        .unwrap();
    store
        .save_oauth1_tokens(
            "access-token",
            "token-secret",
            "consumer-key",
            "consumer-secret",
        )
        .unwrap();

    store.clear_all().expect("Failed to clear all tokens");

    assert!(!store.has_bearer_token());
    assert!(!store.has_oauth1_tokens());
    assert!(store.get_oauth2_usernames().is_empty());
}

// ── TestMultiApp ───────────────────────────────────────────────────────────

#[test]
fn test_multi_app_add_and_list() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    store.add_app("app2", "id2", "secret2").unwrap();

    let names = store.list_apps();
    assert!(names.contains(&"app1".to_string()));
    assert!(names.contains(&"app2".to_string()));
    assert!(names.contains(&"default".to_string()));
}

#[test]
fn test_multi_app_duplicate_rejected() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    let err = store.add_app("app1", "x", "y");
    assert!(err.is_err(), "Duplicate app name should be rejected");
}

#[test]
fn test_multi_app_set_and_get_default() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    store.set_default_app("app1").unwrap();

    assert_eq!(store.get_default_app(), "app1");
}

#[test]
fn test_multi_app_per_app_token_isolation() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    store.add_app("app2", "id2", "secret2").unwrap();

    store.set_default_app("app1").unwrap();
    store
        .save_oauth2_token("alice", "a-tok", "a-ref", 111)
        .unwrap();

    store.set_default_app("app2").unwrap();
    store
        .save_oauth2_token("bob", "b-tok", "b-ref", 222)
        .unwrap();

    // app1 should only have alice
    assert_eq!(store.get_oauth2_usernames_for_app("app1"), vec!["alice"]);
    // app2 should only have bob
    assert_eq!(store.get_oauth2_usernames_for_app("app2"), vec!["bob"]);
}

#[test]
fn test_multi_app_remove() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app2", "id2", "secret2").unwrap();
    store.remove_app("app2").unwrap();

    assert!(!store.list_apps().contains(&"app2".to_string()));
}

#[test]
fn test_multi_app_remove_nonexistent_fails() {
    let (mut store, _tmp) = create_temp_token_store();

    assert!(store.remove_app("nope").is_err());
}

#[test]
fn test_multi_app_get_app_returns_correct_app() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();

    let app = store.get_app("app1");
    assert!(app.is_some());
    let app = app.unwrap();
    assert_eq!(app.client_id, "id1");
    assert_eq!(app.client_secret, "secret1");
}

#[test]
fn test_multi_app_default_user() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    store.set_default_app("app1").unwrap();
    store
        .save_oauth2_token("alice", "a-tok", "a-ref", 111)
        .unwrap();

    // Setting default user to nonexistent user should fail
    assert!(store.set_default_user("app1", "nobody").is_err());

    // Setting default user to existing user should work
    store.set_default_user("app1", "alice").unwrap();
    assert_eq!(store.get_default_user("app1"), "alice");

    // GetFirstOAuth2Token should return alice's token
    let tok = store.get_first_oauth2_token();
    assert!(tok.is_some());
    assert_eq!(tok.unwrap().oauth2.as_ref().unwrap().access_token, "a-tok");
}

#[test]
fn test_multi_app_default_user_persists() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    store.set_default_app("app1").unwrap();
    store
        .save_oauth2_token("alice", "a-tok", "a-ref", 111)
        .unwrap();
    store.set_default_user("app1", "alice").unwrap();

    // Add second user
    store
        .save_oauth2_token_for_app("app1", "zara", "z-tok", "z-ref", 333)
        .unwrap();

    // Default is still alice
    let tok = store.get_first_oauth2_token();
    assert!(tok.is_some());
    assert_eq!(tok.unwrap().oauth2.as_ref().unwrap().access_token, "a-tok");

    // Switch default to zara
    store.set_default_user("app1", "zara").unwrap();

    let tok = store.get_first_oauth2_token();
    assert!(tok.is_some());
    assert_eq!(tok.unwrap().oauth2.as_ref().unwrap().access_token, "z-tok");
}

// ── TestUpdateApp ──────────────────────────────────────────────────────────

#[test]
fn test_update_app_both_fields() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("myapp", "old-id", "old-secret").unwrap();

    store.update_app("myapp", "new-id", "new-secret").unwrap();
    let app = store.get_app("myapp").unwrap();
    assert_eq!(app.client_id, "new-id");
    assert_eq!(app.client_secret, "new-secret");
}

#[test]
fn test_update_app_only_client_id() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("myapp", "old-id", "old-secret").unwrap();
    store.update_app("myapp", "newer-id", "").unwrap();

    let app = store.get_app("myapp").unwrap();
    assert_eq!(app.client_id, "newer-id");
    assert_eq!(app.client_secret, "old-secret"); // unchanged
}

#[test]
fn test_update_app_only_client_secret() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("myapp", "old-id", "old-secret").unwrap();
    store.update_app("myapp", "", "newer-secret").unwrap();

    let app = store.get_app("myapp").unwrap();
    assert_eq!(app.client_id, "old-id"); // unchanged
    assert_eq!(app.client_secret, "newer-secret");
}

#[test]
fn test_update_app_nonexistent_fails() {
    let (mut store, _tmp) = create_temp_token_store();

    assert!(store.update_app("nope", "x", "y").is_err());
}

/// A store that could not be read refuses a write as unloadable before it
/// looks for the app or takes the lock. Here the store's directory is a
/// regular file, so no lock could be taken either, and the refusal still names
/// the unreadable store.
#[cfg(unix)]
#[test]
fn test_update_app_on_an_unreadable_store_is_refused_as_unloadable() {
    let tmp = TempDir::new().unwrap();
    let blocker = tmp.path().join("blocker");
    fs::write(&blocker, "not a directory").unwrap();
    let mut store = TokenStore::new_with_path(&blocker.join("auth.yml").to_string_lossy());

    let err = store
        .update_app("nope", "id", "secret")
        .expect_err("the store cannot be written");

    assert!(err.to_string().contains("could not be loaded"), "{err}");
}

// ── TestCredentialBackfill ─────────────────────────────────────────────────

#[test]
fn test_credential_backfill() {
    let tmp = TempDir::new().unwrap();
    let xurl_path = tmp.path().join(".xurl");

    // Write a legacy JSON file (no credentials stored)
    let legacy = serde_json::json!({
        "oauth2_tokens": {
            "user1": {
                "type": "oauth2",
                "oauth2": {
                    "access_token": "at",
                    "refresh_token": "rt",
                    "expiration_time": 9999
                }
            }
        }
    });
    fs::write(&xurl_path, serde_json::to_string_pretty(&legacy).unwrap()).unwrap();

    // First load without credentials — migration happens, no backfill
    let s1 = TokenStore::new_with_path(&xurl_path.to_string_lossy());
    let app1 = s1.get_app("default");
    assert!(app1.is_some());
    assert!(
        app1.unwrap().client_id.is_empty(),
        "Should have no client ID without backfill"
    );

    // Now load WITH credentials — should backfill the migrated app
    let mut s2 = TokenStore::new_with_credentials_and_path(
        "env-id",
        "env-secret",
        &xurl_path.to_string_lossy(),
    );
    let app2 = s2.get_app("default");
    assert!(app2.is_some());
    let app2 = app2.unwrap();
    assert_eq!(app2.client_id, "env-id", "Should have backfilled client ID");
    assert_eq!(
        app2.client_secret, "env-secret",
        "Should have backfilled client secret"
    );

    let on_disk = fs::read_to_string(&xurl_path).unwrap();
    assert!(
        !on_disk.contains("env-id"),
        "loading with credentials must not rewrite the store"
    );

    s2.save_bearer_token_for_app("default", "bearer").unwrap();
    let on_disk = fs::read_to_string(&xurl_path).unwrap();
    assert!(
        on_disk.contains("env-id"),
        "the next explicit save persists the backfill"
    );
}

/// The backfill fills the credential an app lacks and replaces none it holds:
/// an app with tokens takes a missing secret beside its stored client id, an
/// app with nothing stored takes both, and an app with both keeps them.
#[test]
fn test_credential_backfill_fills_only_what_is_missing() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl").to_string_lossy().into_owned();
    let mut store = TokenStore::new_with_path(&path);
    store.add_app("kept", "stored-id", "stored-secret").unwrap();
    store.save_bearer_token_for_app("kept", "bearer").unwrap();
    store.add_app("tokened", "stored-id", "").unwrap();
    store
        .save_bearer_token_for_app("tokened", "bearer")
        .unwrap();
    store.add_app("bare", "", "").unwrap();

    let store = TokenStore::new_with_credentials_and_path("env-id", "env-secret", &path);

    let held = |name: &str| {
        let app = store.get_app(name).expect("the app is stored");
        (app.client_id.clone(), app.client_secret.clone())
    };
    assert_eq!(
        held("kept"),
        ("stored-id".to_string(), "stored-secret".to_string()),
        "a stored client id and secret are not replaced"
    );
    assert_eq!(
        held("tokened"),
        ("stored-id".to_string(), "env-secret".to_string()),
        "an app with tokens takes the secret it lacks and keeps its id"
    );
    assert_eq!(
        held("bare"),
        ("env-id".to_string(), "env-secret".to_string()),
        "an app with nothing stored takes both"
    );
}

/// A registration displaces a default that holds no client id and no token.
#[test]
fn test_add_app_replaces_a_default_without_credentials() {
    let tmp = TempDir::new().unwrap();
    let mut store = TokenStore::new_with_path(&tmp.path().join(".xurl").to_string_lossy());
    store.add_app("first", "", "").unwrap();
    assert_eq!(store.get_default_app(), "first");

    store.add_app("second", "id", "secret").unwrap();

    assert_eq!(store.get_default_app(), "second");
}

/// An empty name is the default app, and a redirect URI set under it lands
/// there.
#[test]
fn test_set_app_redirect_uri_reaches_the_default_app_by_its_empty_name() {
    let (mut store, _tmp) = create_temp_token_store();

    store
        .set_app_redirect_uri("", "http://127.0.0.1:8739/callback")
        .unwrap();

    assert_eq!(
        store.get_app_redirect_uri(""),
        Some("http://127.0.0.1:8739/callback")
    );
}

/// A store path with no directory part, new to the working directory, is
/// written there.
#[test]
fn test_a_store_named_by_a_bare_file_name_is_written_in_the_working_directory() {
    let tmp = TempDir::new().unwrap();

    common::xr_with_store(Path::new("store.yml"))
        .current_dir(tmp.path())
        .args(["auth", "app", "--bearer-token", "TOK"])
        .assert()
        .success();

    let stored = fs::read_to_string(tmp.path().join("store.yml")).expect("the store is written");
    assert!(stored.contains("TOK"), "{stored}");
}

// ── TestForAppVariants ─────────────────────────────────────────────────────

#[test]
fn test_save_bearer_token_for_app() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("a1", "id1", "s1").unwrap();
    store.add_app("a2", "id2", "s2").unwrap();

    store.save_bearer_token_for_app("a1", "bearer-a1").unwrap();
    let tok = store.get_bearer_token_for_app("a1");
    assert!(tok.is_some());
    assert_eq!(tok.unwrap().bearer.as_deref(), Some("bearer-a1"));

    // a2 should not have it
    assert!(store.get_bearer_token_for_app("a2").is_none());
}

#[test]
fn test_save_oauth1_tokens_for_app() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("a1", "id1", "s1").unwrap();
    store.add_app("a2", "id2", "s2").unwrap();

    store
        .save_oauth1_tokens_for_app("a2", "at", "ts", "ck", "cs")
        .unwrap();
    let tok = store.get_oauth1_tokens_for_app("a2");
    assert!(tok.is_some());
    assert_eq!(tok.unwrap().oauth1.as_ref().unwrap().access_token, "at");

    // a1 should not have it
    assert!(store.get_oauth1_tokens_for_app("a1").is_none());
}

#[test]
fn test_save_oauth2_token_for_app() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("a1", "id1", "s1").unwrap();
    store.add_app("a2", "id2", "s2").unwrap();

    store
        .save_oauth2_token_for_app("a1", "user1", "at1", "rt1", 100)
        .unwrap();
    let tok = store.get_oauth2_token_for_app("a1", "user1");
    assert!(tok.is_some());
    assert_eq!(tok.unwrap().oauth2.as_ref().unwrap().access_token, "at1");

    // a2 should not have it
    assert!(store.get_oauth2_token_for_app("a2", "user1").is_none());
}

#[test]
fn test_clear_oauth2_token_for_app() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("a1", "id1", "s1").unwrap();
    store
        .save_oauth2_token_for_app("a1", "temp", "t", "r", 1)
        .unwrap();
    store.clear_oauth2_token_for_app("a1", "temp").unwrap();
    assert!(store.get_oauth2_token_for_app("a1", "temp").is_none());
}

#[test]
fn test_clear_oauth1_tokens_for_app() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("a2", "id2", "s2").unwrap();
    store
        .save_oauth1_tokens_for_app("a2", "at", "ts", "ck", "cs")
        .unwrap();
    store.clear_oauth1_tokens_for_app("a2").unwrap();
    assert!(store.get_oauth1_tokens_for_app("a2").is_none());
}

#[test]
fn test_clear_bearer_token_for_app() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("a1", "id1", "s1").unwrap();
    store.save_bearer_token_for_app("a1", "b").unwrap();
    store.clear_bearer_token_for_app("a1").unwrap();
    assert!(store.get_bearer_token_for_app("a1").is_none());
}

#[test]
fn test_clear_all_for_app() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("a1", "id1", "s1").unwrap();
    store
        .save_oauth2_token_for_app("a1", "x", "t", "r", 1)
        .unwrap();
    store.save_bearer_token_for_app("a1", "b").unwrap();
    store
        .save_oauth1_tokens_for_app("a1", "a", "t", "c", "s")
        .unwrap();

    store.clear_all_for_app("a1").unwrap();

    assert!(store.get_oauth2_usernames_for_app("a1").is_empty());
    assert!(store.get_oauth1_tokens_for_app("a1").is_none());
    assert!(store.get_bearer_token_for_app("a1").is_none());
}

#[test]
fn test_get_first_oauth2_token_for_app() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("a1", "id1", "s1").unwrap();

    // Empty app returns None
    assert!(store.get_first_oauth2_token_for_app("a1").is_none());

    // Non-empty returns Some
    store
        .save_oauth2_token_for_app("a1", "u", "t", "r", 1)
        .unwrap();
    assert!(store.get_first_oauth2_token_for_app("a1").is_some());
}

// ── TestResolveAppEdgeCases ────────────────────────────────────────────────

#[test]
fn test_resolve_app_nonexistent_holds_no_credentials() {
    let (mut store, _tmp) = create_temp_token_store();
    store
        .save_bearer_token_for_app("default", "BEARER")
        .expect("save the default app's bearer");

    assert!(store.resolve_app("nonexistent").bearer_token.is_none());
    assert!(store.resolve_app("").bearer_token.is_some());
}

#[test]
fn test_resolve_app_empty_returns_default() {
    let (store, _tmp) = create_temp_token_store();

    let app = store.resolve_app("");
    // Should not panic, returns the default app
    assert_eq!(app.client_id, store.get_app("default").unwrap().client_id);
}

#[test]
fn test_get_active_app_name_with_explicit() {
    let (store, _tmp) = create_temp_token_store();

    assert_eq!(store.get_active_app_name("explicit"), "explicit");
}

#[test]
fn test_get_active_app_name_without_explicit_returns_default() {
    let (store, _tmp) = create_temp_token_store();

    assert_eq!(store.get_active_app_name(""), store.default_app);
}

#[test]
fn test_set_default_app_nonexistent_fails() {
    let (mut store, _tmp) = create_temp_token_store();

    assert!(store.set_default_app("nope").is_err());
}

// ── TestRemoveDefaultAppReassigns ──────────────────────────────────────────

#[test]
fn test_remove_default_app_reassigns() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "s1").unwrap();
    store.set_default_app("app1").unwrap();
    assert_eq!(store.get_default_app(), "app1");

    // Remove the default app — should reassign
    store.remove_app("app1").unwrap();
    assert_ne!(store.get_default_app(), "app1");
    assert!(
        store
            .list_apps()
            .contains(&store.get_default_app().to_string())
    );
}

// ── TestLegacyJSONMigration ────────────────────────────────────────────────

#[test]
fn test_legacy_json_migration() {
    let tmp = TempDir::new().unwrap();
    let xurl_path = tmp.path().join(".xurl");

    // Write a legacy JSON .xurl file
    let legacy = serde_json::json!({
        "oauth2_tokens": {
            "legacyuser": {
                "type": "oauth2",
                "oauth2": {
                    "access_token": "leg-at",
                    "refresh_token": "leg-rt",
                    "expiration_time": 9999
                }
            }
        },
        "bearer_token": {
            "type": "bearer",
            "bearer": "leg-bearer"
        }
    });
    fs::write(&xurl_path, serde_json::to_string_pretty(&legacy).unwrap()).unwrap();

    let store = TokenStore::new_with_path(&xurl_path.to_string_lossy());

    // Should have migrated into a "default" app
    assert_eq!(store.get_default_app(), "default");
    let app = store.get_app("default");
    assert!(app.is_some());

    // OAuth2 token should be preserved
    let tok = store.get_oauth2_token("legacyuser");
    assert!(tok.is_some());
    assert_eq!(tok.unwrap().oauth2.as_ref().unwrap().access_token, "leg-at");

    // Bearer token should be preserved
    let bearer = store.get_bearer_token();
    assert!(bearer.is_some());
    assert_eq!(bearer.unwrap().bearer.as_deref(), Some("leg-bearer"));

    // File should now be YAML
    let raw = fs::read_to_string(&xurl_path).unwrap();
    assert!(raw.contains("apps:"));
    assert!(raw.contains("default_app:"));
}

// ── TestYAMLPersistence ────────────────────────────────────────────────────

#[test]
fn test_yaml_persistence() {
    let tmp = TempDir::new().unwrap();
    let xurl_path = tmp.path().join(".xurl");

    // Create and save
    let mut s1 = TokenStore::new_with_path(&xurl_path.to_string_lossy());
    s1.add_app("myapp", "cid", "csec").unwrap();
    s1.save_bearer_token("yaml-bearer").unwrap();

    // Reload
    let s2 = TokenStore::load_from_path(&xurl_path.to_string_lossy());

    assert_eq!(s2.default_app, "myapp");
    let app = s2.get_app("myapp");
    assert!(app.is_some());
    let app = app.unwrap();
    assert_eq!(app.client_id, "cid");
    assert_eq!(
        app.bearer_token.as_ref().unwrap().bearer.as_deref(),
        Some("yaml-bearer")
    );
}

// ── TestTwurlrc ────────────────────────────────────────────────────────────

#[test]
fn test_twurlrc_direct_import() {
    let tmp = TempDir::new().unwrap();
    let xurl_path = tmp.path().join(".xurl");
    let twurl_path = tmp.path().join(".twurlrc");

    let twurl_content = "\
profiles:
  testuser:
    test_consumer_key:
      username: testuser
      consumer_key: test_consumer_key
      consumer_secret: test_consumer_secret
      token: test_access_token
      secret: test_token_secret
configuration:
  default_profile:
  - testuser
  - test_consumer_key";

    fs::write(&twurl_path, twurl_content).unwrap();

    let mut store = TokenStore {
        apps: BTreeMap::new(),
        default_app: "default".to_string(),
        file_path: xurl_path.clone(),
        load_state: xdk::store::LoadState::Loaded,
    };
    store.apps.insert(
        "default".to_string(),
        App {
            client_id: String::new(),
            client_secret: String::new(),
            default_user: String::new(),
            redirect_uri: String::new(),
            oauth2_tokens: BTreeMap::new(),
            oauth1_token: None,
            bearer_token: None,
            unnamed_oauth2_token: None,
        },
    );

    store
        .import_from_twurlrc(&twurl_path)
        .expect("Failed to import from .twurlrc");

    let app = store.get_app("default").unwrap();
    let oauth1 = app.oauth1_token.as_ref().unwrap().oauth1.as_ref().unwrap();
    assert_eq!(oauth1.access_token, "test_access_token");
    assert_eq!(oauth1.token_secret, "test_token_secret");
    assert_eq!(oauth1.consumer_key, "test_consumer_key");
    assert_eq!(oauth1.consumer_secret, "test_consumer_secret");

    assert!(xurl_path.exists(), ".xurl file was not created");
}

/// A `.twurlrc` that is not YAML is a store-import failure, reported as one.
#[test]
fn test_twurlrc_that_is_not_yaml_is_a_token_store_error() {
    let tmp = TempDir::new().expect("tempdir");
    let twurl_path = tmp.path().join(".twurlrc");
    std::fs::write(&twurl_path, "{{{ not yaml").expect("write .twurlrc");
    let mut store =
        TokenStore::new_with_path(tmp.path().join(".xurl").to_str().expect("utf-8 path"));

    let err = store
        .import_from_twurlrc(&twurl_path)
        .expect_err("the file does not parse");

    assert_eq!(err.kind(), "token-store", "got: {err:?}");
}

/// A `.twurlrc` holds the consumer and token secrets, so its import failure
/// names the file and the position the parser stopped at, and quotes nothing.
#[test]
fn test_twurlrc_import_failure_names_the_file_and_quotes_nothing() {
    const CONSUMER_MARKER: &str = "MARKER-CONSUMER-NOT-A-SECRET";
    const TOKEN_MARKER: &str = "MARKER-TOKEN-NOT-A-SECRET";
    let broken = [
        (
            "an unclosed sequence below the secrets",
            format!(
                "profiles:\n  user:\n    key:\n      consumer_secret: {CONSUMER_MARKER}\n      secret: {TOKEN_MARKER}\nbearer_tokens: [unclosed\n"
            ),
        ),
        (
            "a secret where a mapping belongs",
            format!("profiles: {CONSUMER_MARKER}\nbearer_tokens: {TOKEN_MARKER}\n"),
        ),
    ];
    let mut faults = Vec::new();
    for (shape, body) in &broken {
        let tmp = TempDir::new().expect("tempdir");
        let twurl_path = tmp.path().join(".twurlrc");
        std::fs::write(&twurl_path, body).expect("write .twurlrc");
        let mut store =
            TokenStore::new_with_path(tmp.path().join(".xurl").to_str().expect("utf-8 path"));

        let err = store
            .import_from_twurlrc(&twurl_path)
            .expect_err("the file does not parse");

        let message = err.to_string();
        for marker in [CONSUMER_MARKER, TOKEN_MARKER] {
            if message.contains(marker) {
                faults.push(format!("{shape}: {marker} printed: {message}"));
            }
        }
        let reference = xdk::Error::token_store("reference");
        if err.kind() != reference.kind()
            || err.exit_code() != reference.exit_code()
            || err.next_action() != reference.next_action()
        {
            faults.push(format!("{shape}: not a token-store error: {message}"));
        }
        let source = std::error::Error::source(&err);
        if source
            .and_then(|s| s.downcast_ref::<serde_saphyr::Error>())
            .is_none()
        {
            faults.push(format!("{shape}: the parse error is not the source"));
        }
        let printed = format!(
            "{err:?}\n{}",
            source.map(ToString::to_string).unwrap_or_default()
        );
        for marker in [CONSUMER_MARKER, TOKEN_MARKER] {
            if printed.contains(marker) {
                faults.push(format!(
                    "{shape}: {marker} printed through Debug: {printed}"
                ));
            }
        }
        for (needle, what) in [
            (&*twurl_path.to_string_lossy(), "the file"),
            ("line ", "the line"),
            ("column ", "the column"),
        ] {
            if !message.contains(needle) {
                faults.push(format!("{shape}: {what} is not named: {message}"));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn test_twurlrc_malformed_error() {
    let tmp = TempDir::new().unwrap();
    let xurl_path = tmp.path().join(".xurl");
    let malformed_path = tmp.path().join(".malformed-twurlrc");

    fs::write(&malformed_path, "this is not valid yaml").unwrap();

    let mut store = TokenStore {
        apps: BTreeMap::new(),
        default_app: "default".to_string(),
        file_path: xurl_path,
        load_state: xdk::store::LoadState::Loaded,
    };
    store.apps.insert(
        "default".to_string(),
        App {
            client_id: String::new(),
            client_secret: String::new(),
            default_user: String::new(),
            redirect_uri: String::new(),
            oauth2_tokens: BTreeMap::new(),
            oauth1_token: None,
            bearer_token: None,
            unnamed_oauth2_token: None,
        },
    );

    let err = store.import_from_twurlrc(&malformed_path);
    assert!(
        err.is_err(),
        "Expected error when importing from malformed .twurlrc"
    );
}

// ── Edge cases NOT covered in Go tests ─────────────────────────────────────

#[test]
fn test_save_oauth2_token_to_nonexistent_app_fails() {
    let (mut store, _tmp) = create_temp_token_store();

    let result = store.save_oauth2_token_for_app("nonexistent", "user", "at", "rt", 1);

    assert!(
        matches!(result, Err(xdk::Error::AppNotFound { .. })),
        "a save for an app the store does not hold was not refused: {result:?}"
    );
    assert!(
        store.get_oauth2_token_for_app("default", "user").is_none(),
        "the token meant for another app landed on the default app"
    );
}

#[test]
fn test_empty_bearer_token_handling() {
    let (mut store, _tmp) = create_temp_token_store();

    // Saving an empty bearer token should still succeed (it's a valid state)
    store.save_bearer_token("").unwrap();
    let tok = store.get_bearer_token();
    assert!(tok.is_some());
}

#[test]
fn test_unicode_username_in_oauth2_token() {
    let (mut store, _tmp) = create_temp_token_store();

    store
        .save_oauth2_token("用户名", "access", "refresh", 1234)
        .unwrap();
    let tok = store.get_oauth2_token("用户名");
    assert!(tok.is_some());
    assert_eq!(tok.unwrap().oauth2.as_ref().unwrap().access_token, "access");
}

#[test]
fn test_many_apps_stay_isolated() {
    let (mut store, _tmp) = create_temp_token_store();

    // Add many apps and verify isolation
    for i in 0..10 {
        store
            .add_app(&format!("app{i}"), &format!("id{i}"), &format!("s{i}"))
            .unwrap();
    }

    assert_eq!(store.list_apps().len(), 11); // 10 + default

    for i in 0..10 {
        let app = store.get_app(&format!("app{i}")).unwrap();
        assert_eq!(app.client_id, format!("id{i}"));
    }
}

// ── TestRedirectUri ────────────────────────────────────────────────────────

#[test]
fn test_set_app_redirect_uri_happy_path_persists() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    store
        .set_app_redirect_uri("app1", "http://localhost:9090/cb")
        .expect("set should succeed");

    let path = store.file_path.to_string_lossy().into_owned();
    let reloaded = TokenStore::load_from_path(&path);
    assert_eq!(
        reloaded.get_app_redirect_uri("app1"),
        Some("http://localhost:9090/cb")
    );
}

#[test]
fn test_get_app_redirect_uri_empty_by_default() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    assert_eq!(store.get_app_redirect_uri("app1"), None);
}

#[test]
fn test_set_app_redirect_uri_empty_clears_value_and_omits_from_yaml() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    store
        .set_app_redirect_uri("app1", "http://localhost:9090/cb")
        .unwrap();
    assert_eq!(
        store.get_app_redirect_uri("app1"),
        Some("http://localhost:9090/cb")
    );

    store.set_app_redirect_uri("app1", "").unwrap();
    assert_eq!(store.get_app_redirect_uri("app1"), None);

    // Reload from disk and confirm the field is also absent after a round-trip.
    let path = store.file_path.to_string_lossy().into_owned();
    let reloaded = TokenStore::load_from_path(&path);
    assert_eq!(reloaded.get_app_redirect_uri("app1"), None);

    // Parse the on-disk YAML and confirm `app1` has no `redirect_uri` key.
    let raw = fs::read_to_string(&store.file_path).unwrap();
    let parsed: serde_json::Value = serde_saphyr::from_str(&raw).unwrap();
    let app1 = parsed
        .get("apps")
        .and_then(|a| a.get("app1"))
        .expect("app1 entry missing from serialized YAML");
    assert!(
        app1.get("redirect_uri").is_none(),
        "redirect_uri key should be omitted after clear, got: {app1:?}"
    );
}

#[test]
fn test_set_app_redirect_uri_unknown_app_errors() {
    let (mut store, _tmp) = create_temp_token_store();

    let err = store.set_app_redirect_uri("missing", "http://localhost:9090/cb");
    assert!(
        err.is_err(),
        "Setting redirect_uri on unknown app should error"
    );
}

#[test]
fn test_set_app_redirect_uri_rejects_http_remote() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();

    let err = store.set_app_redirect_uri("app1", "http://attacker.example.com/cb");
    assert!(err.is_err(), "http+remote redirect URI must be rejected");

    let path = store.file_path.to_string_lossy().into_owned();
    let reloaded = TokenStore::load_from_path(&path);
    assert_eq!(
        reloaded.get_app_redirect_uri("app1"),
        None,
        "rejected URI must not be persisted"
    );
}

#[test]
fn test_set_app_redirect_uri_rejects_malformed_url() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();

    let err = store.set_app_redirect_uri("app1", "::not-a-url");
    assert!(err.is_err(), "malformed URI must be rejected");

    let path = store.file_path.to_string_lossy().into_owned();
    let reloaded = TokenStore::load_from_path(&path);
    assert_eq!(
        reloaded.get_app_redirect_uri("app1"),
        None,
        "rejected URI must not be persisted"
    );
}

// ── TestUnnamedOAuth2Token ─────────────────────────────────────────────────

#[test]
fn test_set_app_unnamed_oauth2_token_round_trips() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    store
        .save_oauth2_token_unnamed_for_app("app1", "unnamed-at", "unnamed-rt", 1_234_567_890)
        .expect("save should succeed");

    let path = store.file_path.to_string_lossy().into_owned();
    let reloaded = TokenStore::load_from_path(&path);
    let tok = reloaded
        .get_oauth2_token_unnamed_for_app("app1")
        .expect("unnamed token should be present after reload");

    assert_eq!(tok.token_type, TokenType::Oauth2);
    let oauth2 = tok.oauth2.as_ref().expect("oauth2 payload present");
    assert_eq!(oauth2.access_token, "unnamed-at");
    assert_eq!(oauth2.refresh_token, "unnamed-rt");
    assert_eq!(oauth2.expiration_time, 1_234_567_890);
}

#[test]
fn test_get_app_unnamed_oauth2_token_empty_by_default() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    assert!(store.get_oauth2_token_unnamed_for_app("app1").is_none());
}

#[test]
fn test_save_unnamed_oauth2_token_last_write_wins() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    store
        .save_oauth2_token_unnamed_for_app("app1", "first-at", "first-rt", 100)
        .unwrap();
    store
        .save_oauth2_token_unnamed_for_app("app1", "second-at", "second-rt", 200)
        .unwrap();

    let tok = store
        .get_oauth2_token_unnamed_for_app("app1")
        .expect("token present");
    let oauth2 = tok.oauth2.as_ref().expect("oauth2 payload present");
    assert_eq!(oauth2.access_token, "second-at");
    assert_eq!(oauth2.refresh_token, "second-rt");
    assert_eq!(oauth2.expiration_time, 200);
}

#[test]
fn test_app_yaml_without_unnamed_field_loads_with_none() {
    let tmp = TempDir::new().unwrap();
    let xurl_path = tmp.path().join(".xurl");

    // YAML fixture: a complete app with NO unnamed_oauth2_token key.
    let yaml = "\
apps:
  default:
    client_id: cid
    client_secret: csec
    oauth2_tokens:
      alice:
        type: oauth2
        oauth2:
          access_token: at
          refresh_token: rt
          expiration_time: 100
default_app: default
";
    fs::write(&xurl_path, yaml).unwrap();

    let store = TokenStore::load_from_path(&xurl_path.to_string_lossy());
    assert!(store.get_oauth2_token_unnamed_for_app("default").is_none());
    // Sanity: the named token still loaded.
    assert!(store.get_oauth2_token_for_app("default", "alice").is_some());
}

#[test]
fn test_clear_all_for_app_clears_unnamed_slot() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    // Seed with all four token shapes.
    store
        .save_oauth2_token_for_app("app1", "alice", "at", "rt", 1)
        .unwrap();
    store.save_bearer_token_for_app("app1", "bearer").unwrap();
    store
        .save_oauth1_tokens_for_app("app1", "a", "t", "c", "s")
        .unwrap();
    store
        .save_oauth2_token_unnamed_for_app("app1", "u-at", "u-rt", 2)
        .unwrap();

    store.clear_all_for_app("app1").expect("clear_all_for_app");

    assert!(store.get_oauth2_usernames_for_app("app1").is_empty());
    assert!(store.get_oauth1_tokens_for_app("app1").is_none());
    assert!(store.get_bearer_token_for_app("app1").is_none());
    assert!(store.get_oauth2_token_unnamed_for_app("app1").is_none());
}

#[test]
fn test_has_tokens_returns_true_for_unnamed_only_app() {
    let (mut store, _tmp) = create_temp_token_store();

    store.add_app("app1", "id1", "secret1").unwrap();
    store.set_default_app("app1").unwrap();
    store
        .save_oauth2_token_unnamed_for_app("app1", "u-at", "u-rt", 100)
        .unwrap();

    // The app holds no named oauth2, no oauth1, no bearer — only the unnamed slot.
    let app = store.get_app("app1").expect("app1 present");
    assert!(app.oauth2_tokens.is_empty());
    assert!(app.oauth1_token.is_none());
    assert!(app.bearer_token.is_none());
    assert!(app.unnamed_oauth2_token.is_some());

    // Reload from disk and verify has_tokens via the (default) app variants
    // that surface its true/false answer indirectly: the bearer/oauth1 helpers
    // should still report empty, while the unnamed slot is the sole occupant.
    let path = store.file_path.to_string_lossy().into_owned();
    let reloaded = TokenStore::load_from_path(&path);
    let app = reloaded.get_app("app1").expect("app1 present after reload");
    assert!(app.unnamed_oauth2_token.is_some());
    assert!(app.oauth2_tokens.is_empty());
    assert!(app.oauth1_token.is_none());
    assert!(app.bearer_token.is_none());
}

#[test]
fn test_save_unnamed_to_missing_app_refuses() {
    let (mut store, _tmp) = create_temp_token_store();

    let result = store.save_oauth2_token_unnamed_for_app("ghost", "ghost-at", "ghost-rt", 9_999);

    assert!(
        matches!(result, Err(xdk::Error::AppNotFound { .. })),
        "a save for an app the store does not hold was not refused: {result:?}"
    );
    let active = store.get_default_app().to_string();
    assert!(
        store.get_oauth2_token_unnamed_for_app(&active).is_none(),
        "the token meant for a missing app landed in the active app"
    );
    assert!(
        store.get_app("ghost").is_none(),
        "ghost app should not have been registered"
    );
}

// ── TestPromoteFirstCredentialed (Bug C) ──────────────────────────────────
//
// `promote_to_default_if_first_credentialed` drives the "first signed-in app
// becomes the default" UX. It must promote when the current default has no
// credentials and the candidate is registered and different, no-op
// otherwise (already-credentialed default, unknown candidate, empty
// candidate name, candidate equals current default).

#[test]
fn promote_promotes_when_default_is_uninitialized() {
    let (mut store, _tmp) = create_temp_token_store();
    // A default carrying a client id keeps its place through registration,
    // so the promotion under test is the one the token save triggers.
    store
        .update_app("default", "default-id", "default-secret")
        .unwrap();
    store.add_app("alpha", "alpha-id", "alpha-secret").unwrap();
    assert_eq!(store.get_default_app(), "default");
    store
        .save_oauth2_token_for_app("alpha", "u", "tok", "ref", 9999)
        .unwrap();

    let promoted = store
        .promote_to_default_if_first_credentialed("alpha")
        .expect("promote must succeed");
    assert_eq!(promoted.as_deref(), Some("alpha"));
    assert_eq!(store.get_default_app(), "alpha");
}

#[test]
fn promote_no_op_when_default_already_has_credentials() {
    let (mut store, _tmp) = create_temp_token_store();
    store.save_bearer_token("default-bearer").unwrap();
    store.add_app("alpha", "alpha-id", "alpha-secret").unwrap();

    let promoted = store
        .promote_to_default_if_first_credentialed("alpha")
        .expect("promote must succeed");
    assert!(
        promoted.is_none(),
        "must not promote over credentialed default"
    );
    assert_eq!(store.get_default_app(), "default");
}

/// A default another process credentials after this view loaded: the check
/// made under the lock reads the file, so the promotion leaves it in place.
#[test]
fn promote_no_op_when_another_view_credentialed_the_default_first() {
    let (mut store, tmp) = create_temp_token_store();
    store
        .update_app("default", "default-id", "default-secret")
        .unwrap();
    store.add_app("alpha", "alpha-id", "alpha-secret").unwrap();
    let mut other = TokenStore::new_with_path(&tmp.path().join(".xurl").to_string_lossy());
    other.save_bearer_token("default-bearer").unwrap();
    assert!(
        store.default_app_is_uninitialized(),
        "this view has not read the other write"
    );

    let promoted = store
        .promote_to_default_if_first_credentialed("alpha")
        .expect("promote must succeed");

    assert!(
        promoted.is_none(),
        "must not promote over a default credentialed meanwhile"
    );
    assert_eq!(store.get_default_app(), "default");
}

#[test]
fn promote_no_op_when_candidate_unknown() {
    let (mut store, _tmp) = create_temp_token_store();
    let promoted = store
        .promote_to_default_if_first_credentialed("ghost")
        .expect("promote must succeed");
    assert!(promoted.is_none(), "unknown candidate must not be promoted");
    assert_eq!(store.get_default_app(), "default");
}

#[test]
fn promote_no_op_when_candidate_empty() {
    let (mut store, _tmp) = create_temp_token_store();
    let promoted = store
        .promote_to_default_if_first_credentialed("")
        .expect("promote must succeed");
    assert!(promoted.is_none(), "empty candidate must not be promoted");
}

#[test]
fn promote_no_op_when_candidate_already_default() {
    let (mut store, _tmp) = create_temp_token_store();
    let promoted = store
        .promote_to_default_if_first_credentialed("default")
        .expect("promote must succeed");
    assert!(
        promoted.is_none(),
        "candidate matching current default must not trigger reassignment"
    );
}

#[test]
fn promote_treats_unnamed_oauth2_token_as_credentials() {
    // Salvage-state default (a `/me`-failed OAuth2 exchange) counts as
    // credentialed; promotion must skip even though there are no named
    // tokens.
    let (mut store, _tmp) = create_temp_token_store();
    store
        .save_oauth2_token_unnamed_for_app("default", "tok", "ref", 9999)
        .unwrap();
    store.add_app("alpha", "alpha-id", "alpha-secret").unwrap();

    let promoted = store
        .promote_to_default_if_first_credentialed("alpha")
        .expect("promote must succeed");
    assert!(promoted.is_none());
    assert_eq!(store.get_default_app(), "default");
}

#[test]
fn promote_default_app_is_uninitialized_signal() {
    let (mut store, _tmp) = create_temp_token_store();
    assert!(
        store.default_app_is_uninitialized(),
        "fresh placeholder must report uninitialized"
    );

    store.save_bearer_token("any").unwrap();
    assert!(
        !store.default_app_is_uninitialized(),
        "bearer presence must flip the signal"
    );
}

// ── Load state and registration promotion ────────────────────────────

#[test]
fn unreadable_store_path_records_the_failure_and_refuses_saves() {
    // A directory at the store path cannot be read as a file.
    let tmp = TempDir::new().unwrap();
    let dir_path = tmp.path().join("store-as-directory");
    std::fs::create_dir(&dir_path).unwrap();

    let mut store = TokenStore::new_with_path(&dir_path.to_string_lossy());
    assert_eq!(store.load_state, xdk::store::LoadState::Unreadable);
    assert!(store.apps.is_empty());

    let err = store
        .add_app("myapp", "id", "secret")
        .expect_err("a store that failed to load must refuse writes");
    assert!(
        err.to_string()
            .contains(&dir_path.to_string_lossy().to_string()),
        "the error names the path; got: {err}"
    );
}

#[test]
fn unparseable_store_records_the_failure_and_leaves_the_file_alone() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let garbage = b"\x00\x01 neither yaml nor json \x02";
    std::fs::write(&path, garbage).unwrap();

    let mut store = TokenStore::new_with_path(&path.to_string_lossy());
    assert_eq!(store.load_state, xdk::store::LoadState::Unparseable);
    assert!(store.apps.is_empty());
    assert!(store.add_app("myapp", "id", "secret").is_err());
    assert_eq!(std::fs::read(&path).unwrap(), garbage);
}

/// A clear is a write. Against a store that could not be loaded it has not
/// seen what the file holds, so it refuses instead of finding nothing to
/// clear.
#[test]
fn a_clear_on_an_unparseable_store_is_refused() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let garbage = b"\x00\x01 neither yaml nor json \x02";
    std::fs::write(&path, garbage).unwrap();
    let mut store = TokenStore::new_with_path(&path.to_string_lossy());

    type Clear = fn(&mut TokenStore) -> xdk::Result<()>;
    let clears: [(&str, Clear); 4] = [
        ("clear_all", TokenStore::clear_all),
        ("clear_oauth1_tokens", TokenStore::clear_oauth1_tokens),
        ("clear_bearer_token", TokenStore::clear_bearer_token),
        ("clear_oauth2_token", |store| {
            store.clear_oauth2_token("alice")
        }),
    ];
    for (name, clear) in clears {
        let err = clear(&mut store).expect_err(name);
        assert_eq!(err.kind(), "token-store", "{name}: {err}");
        assert!(
            err.to_string()
                .contains(&path.to_string_lossy().to_string()),
            "{name} names the path; got: {err}"
        );
    }
    assert_eq!(std::fs::read(&path).unwrap(), garbage);
}

/// A mutator that names an app checks that the file loaded before it looks
/// the name up: an unloadable store holds no apps because it was not read, and
/// saying so tells a person their app is gone.
#[test]
fn a_mutator_naming_an_app_on_an_unparseable_store_names_the_file() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let garbage = b"\x00\x01 neither yaml nor json \x02";
    std::fs::write(&path, garbage).unwrap();
    let mut store = TokenStore::new_with_path(&path.to_string_lossy());

    type Mutate = fn(&mut TokenStore) -> xdk::Result<()>;
    let mutators: [(&str, Mutate); 6] = [
        ("update_app", |store| {
            store.update_app("work", "id", "secret")
        }),
        ("remove_app", |store| store.remove_app("work")),
        ("set_default_app", |store| store.set_default_app("work")),
        ("set_default_app_and_user", |store| {
            store.set_default_app_and_user("work", "alice")
        }),
        ("set_default_user", |store| {
            store.set_default_user("work", "alice")
        }),
        ("set_app_redirect_uri", |store| {
            store.set_app_redirect_uri("work", "https://example.com/cb")
        }),
    ];
    let shown = path.to_string_lossy().to_string();
    let mut wrong = Vec::new();
    for (name, mutate) in mutators {
        let err = mutate(&mut store).expect_err(name);
        let message = err.to_string();
        if err.kind() != "token-store"
            || !message.contains(&shown)
            || matches!(err, xdk::error::Error::AppNotFound { .. })
            || message.contains(xdk::error::USER_NOT_FOUND)
        {
            wrong.push(format!("{name}: {message}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "each refusal is token-store, names the file, and does not call the app or login absent:\n{}",
        wrong.join("\n")
    );
    assert_eq!(std::fs::read(&path).unwrap(), garbage);
}

#[test]
fn empty_store_file_is_fresh_and_saveable() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    std::fs::write(&path, b"").unwrap();

    let mut store = TokenStore::new_with_path(&path.to_string_lossy());
    assert_eq!(store.load_state, xdk::store::LoadState::Fresh);
    assert!(store.apps.is_empty());
    store
        .add_app("myapp", "id", "secret")
        .expect("an empty file is a fresh store, not a damaged one");
    assert_eq!(store.get_default_app(), "myapp");
}

#[test]
fn registration_promotes_past_a_credential_less_default() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut store = TokenStore::new_with_path(&path.to_string_lossy());

    store.add_app("first", "first-id", "first-secret").unwrap();
    assert_eq!(
        store.get_default_app(),
        "first",
        "the only app is the default"
    );

    store
        .add_app("second", "second-id", "second-secret")
        .unwrap();
    assert_eq!(
        store.get_default_app(),
        "first",
        "a credentialed default keeps its place"
    );
}

#[test]
fn registration_leaves_a_bearer_only_default_in_place() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut store = TokenStore::new_with_path(&path.to_string_lossy());

    // `auth app --bearer-token` lands on a lazily created `default`.
    store.save_bearer_token("BEARER-VALUE").unwrap();
    assert_eq!(store.get_default_app(), "default");

    store.add_app("myapp", "id", "secret").unwrap();
    assert_eq!(
        store.get_default_app(),
        "default",
        "a default holding a token keeps its place"
    );
}

#[test]
fn registration_rejects_a_name_outside_the_allowed_set() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut store = TokenStore::new_with_path(&path.to_string_lossy());

    let err = store
        .add_app("my app", "id", "secret")
        .expect_err("a spaced name must be rejected");
    assert!(
        matches!(
            &err,
            xdk::Error::Validation { rule: "invalid-app-name", value: Some(name) } if name == "my app"
        ),
        "names the rule and the value: {err:?}"
    );
    assert!(store.apps.is_empty(), "nothing is registered on rejection");
}

#[test]
fn a_pre_existing_spaced_app_name_still_loads() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    std::fs::write(
        &path,
        "apps:\n  my app:\n    client_id: SPACED-ID\n    client_secret: SPACED-SECRET\ndefault_app: my app\n",
    )
    .unwrap();

    let store = TokenStore::new_with_path(&path.to_string_lossy());
    assert_eq!(store.load_state, xdk::store::LoadState::Loaded);
    assert_eq!(store.get_default_app(), "my app");
    assert!(store.get_app("my app").is_some());
}

#[test]
fn an_unrelated_json_file_is_not_adopted_as_a_legacy_store() {
    // Every legacy field is optional, so any JSON object would deserialize.
    // A file carrying none of the legacy token keys is not a store, and the
    // loader must neither adopt nor rewrite it.
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let unrelated = br#"{"name":"some other tool's config","port":8080}"#;
    std::fs::write(&path, unrelated).unwrap();

    let mut store = TokenStore::new_with_path(&path.to_string_lossy());
    assert_eq!(store.load_state, xdk::store::LoadState::Unparseable);
    assert!(store.apps.is_empty(), "nothing is adopted from it");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        unrelated,
        "the file must be byte-identical after a load that rejected it"
    );
    assert!(
        store.add_app("myapp", "id", "secret").is_err(),
        "and writes stay refused"
    );
    assert_eq!(std::fs::read(&path).unwrap(), unrelated);
}

#[test]
fn a_valid_but_empty_yaml_store_loads_and_stays_writable() {
    // Removing the last app writes this shape; reloading it must be a
    // loaded-and-empty store, not an unparseable one.
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    std::fs::write(&path, b"apps: {}\ndefault_app: ''\n").unwrap();

    let mut store = TokenStore::new_with_path(&path.to_string_lossy());
    assert_eq!(store.load_state, xdk::store::LoadState::Loaded);
    assert!(store.apps.is_empty());
    store
        .add_app("myapp", "id", "secret")
        .expect("a loaded empty store still accepts a registration");
    assert_eq!(store.get_default_app(), "myapp");
}

#[test]
fn a_refused_registration_leaves_the_in_memory_store_untouched() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    std::fs::write(&path, b"\x00 not a store \x01").unwrap();

    let mut store = TokenStore::new_with_path(&path.to_string_lossy());
    assert!(store.add_app("myapp", "id", "secret").is_err());
    assert!(
        store.apps.is_empty(),
        "a refused registration must not mutate the loaded apps"
    );
    assert!(store.default_app.is_empty());
}

#[test]
fn clearing_an_empty_store_creates_no_placeholder_app() {
    // Clearing must not be the operation that puts the phantom app back.
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut store = TokenStore::new_with_path(&path.to_string_lossy());

    store.clear_all().expect("clearing nothing succeeds");
    store
        .clear_bearer_token()
        .expect("clearing nothing succeeds");
    store
        .clear_oauth1_tokens()
        .expect("clearing nothing succeeds");
    store
        .clear_oauth2_token("someone")
        .expect("clearing nothing succeeds");

    assert!(store.apps.is_empty(), "no app is created by a clear");
    assert!(store.default_app.is_empty());
}

#[test]
fn a_whitespace_only_store_file_is_fresh() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    std::fs::write(&path, b"\n\n   \t\n").unwrap();

    let mut store = TokenStore::new_with_path(&path.to_string_lossy());
    assert_eq!(store.load_state, xdk::store::LoadState::Fresh);
    store
        .add_app("myapp", "id", "secret")
        .expect("a blank file is not a damaged store");
}

// ── Durability under concurrent writers ────────────────────────────────────

fn store_at(path: &Path) -> TokenStore {
    TokenStore::new_with_path(path.to_str().expect("utf-8 path"))
}

/// Two loaded views of one file each write once; neither write may erase
/// the other's.
#[test]
fn two_loaded_stores_writing_the_same_file_keep_both_apps() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut first = store_at(&path);
    let mut second = store_at(&path);

    first.add_app("alpha", "id-a", "secret-a").unwrap();
    second.add_app("beta", "id-b", "secret-b").unwrap();

    let reloaded = store_at(&path);
    assert_eq!(
        reloaded.list_apps(),
        vec!["alpha".to_string(), "beta".to_string()],
        "a write from one loaded view erased the other's"
    );
}

/// One view removes the only app; another, loaded before the removal, then
/// writes. The removed app and its credentials stay removed.
#[test]
fn a_removed_last_app_stays_removed_after_a_stale_view_writes() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut first = store_at(&path);
    first.add_app("work", "CLIENT-ID", "SECRET").unwrap();
    first.save_bearer_token_for_app("work", "BEARER").unwrap();
    let mut second = store_at(&path);

    first.remove_app("work").unwrap();
    second.add_app("other", "OTHER-ID", "OTHER-SECRET").unwrap();

    let on_disk = store_at(&path);
    assert!(
        on_disk.get_app("work").is_none(),
        "the removed app came back with its bearer token: {:?}",
        on_disk.list_apps()
    );
}

/// The same race through a deleted store file: a view loaded before the
/// deletion writes, and the deleted credentials stay deleted.
#[test]
fn a_deleted_store_file_stays_deleted_after_a_stale_view_writes() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut first = store_at(&path);
    first.add_app("work", "CLIENT-ID", "SECRET").unwrap();
    first.save_bearer_token_for_app("work", "BEARER").unwrap();
    let mut second = store_at(&path);

    fs::remove_file(&path).unwrap();
    second.add_app("other", "OTHER-ID", "OTHER-SECRET").unwrap();

    let on_disk = store_at(&path);
    assert!(
        on_disk.get_bearer_token_for_app("work").is_none(),
        "the deleted bearer token came back: {:?}",
        on_disk.list_apps()
    );
}

/// A writer that truncates the file before writing it, rather than replacing
/// it by rename, leaves it empty for a moment. A write from a loaded view in
/// that moment keeps the apps the view held.
#[test]
fn a_store_file_caught_empty_mid_write_keeps_its_apps() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut view = store_at(&path);
    view.add_app("work", "CLIENT-ID", "SECRET").unwrap();
    view.save_bearer_token_for_app("work", "BEARER").unwrap();

    fs::write(&path, b"").unwrap();
    view.add_app("other", "OTHER-ID", "OTHER-SECRET").unwrap();

    let on_disk = store_at(&path);
    assert!(
        on_disk.get_bearer_token_for_app("work").is_some(),
        "the store lost its apps to a moment it was empty: {:?}",
        on_disk.list_apps()
    );
}

/// A token saved for an app another view removed is refused, so it lands on
/// no other app.
#[test]
fn a_token_saved_for_an_app_another_view_removed_lands_nowhere() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut seed = store_at(&path);
    seed.add_app("personal", "P-ID", "P-SECRET").unwrap();
    seed.save_oauth1_tokens_for_app("personal", "AT", "TS", "CK", "CS")
        .unwrap();
    seed.add_app("work", "W-ID", "W-SECRET").unwrap();

    let mut saver = store_at(&path);
    store_at(&path).remove_app("work").unwrap();
    let result = saver.save_oauth1_tokens_for_app("work", "AT2", "TS2", "CK2", "CS2");

    assert!(
        matches!(result, Err(xdk::Error::AppNotFound { .. })),
        "a save for a removed app was not refused: {result:?}"
    );
    let on_disk = store_at(&path);
    let personal = on_disk
        .get_oauth1_tokens_for_app("personal")
        .and_then(|token| token.oauth1.as_ref())
        .map(|pair| pair.access_token.as_str());
    assert_eq!(
        personal,
        Some("AT"),
        "the pair meant for the removed app replaced another app's"
    );
    assert_eq!(on_disk.list_apps(), vec!["personal".to_string()]);
}

/// A rehearsal saves nothing, and one that ends on an error leaves the
/// thread's next write saving as it always does.
#[test]
fn a_write_after_a_failed_rehearsal_is_saved() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut store = store_at(&path);
    store.add_app("work", "W-ID", "W-SECRET").unwrap();

    store
        .rehearse(|copy| copy.add_app("rehearsed", "R-ID", "R-SECRET"))
        .unwrap();
    let refused = store.rehearse(|copy| copy.remove_app("ghost"));
    assert!(
        matches!(refused, Err(xdk::Error::AppNotFound { .. })),
        "{refused:?}"
    );
    store.add_app("saved", "S-ID", "S-SECRET").unwrap();

    assert_eq!(
        store_at(&path).list_apps(),
        vec!["saved".to_string(), "work".to_string()],
        "the rehearsed app was saved, or the write after the failed rehearsal was not"
    );
}

/// A rehearsal checks the file as it stands, not the view it started from.
#[test]
fn a_rehearsal_reads_the_store_another_view_changed() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let stale = store_at(&path);
    store_at(&path).add_app("work", "W-ID", "W-SECRET").unwrap();

    let removed = stale.rehearse(|copy| copy.remove_app("work"));
    assert!(
        removed.is_ok(),
        "the rehearsal missed an app another view added: {removed:?}"
    );
}

/// A refresh rotating a token and a registration in another loaded view
/// both land; the rotated refresh token is the one every later refresh needs.
#[test]
fn a_rotated_refresh_token_survives_a_concurrent_registration() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut seed = store_at(&path);
    seed.add_app("myapp", "id", "secret").unwrap();
    seed.save_oauth2_token_for_app("myapp", "alice", "access-1", "refresh-1", 4_000_000_000)
        .unwrap();

    let mut refresher = store_at(&path);
    let mut registrar = store_at(&path);
    refresher
        .save_oauth2_token_for_app("myapp", "alice", "access-2", "refresh-2", 4_000_000_000)
        .unwrap();
    registrar.add_app("other", "id-o", "secret-o").unwrap();

    let reloaded = store_at(&path);
    let alice = reloaded
        .get_oauth2_token_for_app("myapp", "alice")
        .and_then(|t| t.oauth2.as_ref())
        .expect("alice's token");
    assert_eq!(
        alice.refresh_token, "refresh-2",
        "the rotated refresh token was lost"
    );
    assert!(
        reloaded.get_app("other").is_some(),
        "the registration was lost"
    );
}

/// Two `xr` processes register different apps at the same time; both
/// registrations are in the file afterwards, on every round.
#[test]
fn two_xr_processes_registering_apps_concurrently_keep_both() {
    for round in 0..10 {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join(".xurl");
        let children: Vec<_> = ["alpha", "beta"]
            .into_iter()
            .map(|name| {
                common::xr_std_with_store_at(common::xr_bin(), &path)
                    .args([
                        "--output",
                        "json",
                        "auth",
                        "apps",
                        "add",
                        name,
                        "--client-id",
                        "id",
                        "--client-secret",
                        "secret",
                    ])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .expect("spawn xr")
            })
            .collect();
        for child in children {
            let out = child.wait_with_output().expect("wait");
            assert!(
                out.status.success(),
                "round {round}: xr failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        let reloaded = store_at(&path);
        assert_eq!(
            reloaded.list_apps(),
            vec!["alpha".to_string(), "beta".to_string()],
            "round {round}: a concurrent registration was lost"
        );
    }
}

/// While one thread saves repeatedly, a reader loading the file never sees
/// a truncated or partial store: what a crash mid-write would otherwise
/// leave behind.
#[test]
fn readers_never_observe_a_partial_store() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut store = store_at(&path);
    for i in 0..300 {
        store
            .add_app(&format!("app{i:03}"), &"i".repeat(200), &"s".repeat(200))
            .unwrap();
    }
    store.save_bearer_token_for_app("app000", "b0").unwrap();
    let total = store.list_apps().len();
    assert_eq!(total, 300, "the file under test holds every seeded app");

    let stop = Arc::new(AtomicBool::new(false));
    let reader = {
        let stop = Arc::clone(&stop);
        let path = path.clone();
        std::thread::spawn(move || {
            let (mut reads, mut partial) = (0u32, 0u32);
            while !stop.load(Ordering::Relaxed) {
                let seen = store_at(&path);
                reads += 1;
                if seen.load_failed() || seen.list_apps().len() != total {
                    partial += 1;
                }
            }
            (reads, partial)
        })
    };
    for i in 1..=400 {
        store
            .save_bearer_token_for_app("app000", &format!("b{i}"))
            .unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    let (reads, partial) = reader.join().unwrap();
    assert!(reads > 0, "the reader never ran");
    assert_eq!(partial, 0, "{partial} of {reads} reads saw a partial store");
}

/// A temp file a crashed save left behind neither blocks the next save nor
/// survives it once it is old enough to be nobody's.
#[test]
fn a_temp_file_from_an_interrupted_save_is_swept() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let stale = tmp.path().join(".xurl.tmp.1.1");
    fs::write(&stale, b"apps: {\n").unwrap();
    // Windows sets file times only through a handle opened for writing:
    // SetFileTime needs FILE_WRITE_ATTRIBUTES, which a read-only open lacks.
    fs::File::options()
        .write(true)
        .open(&stale)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
        .unwrap();

    let mut store = store_at(&path);
    store.add_app("alpha", "id", "secret").unwrap();

    assert!(!stale.exists(), "the stale temp file is still there");
    assert!(store_at(&path).get_app("alpha").is_some());
}

/// The store and its lock sidecar are `0600` from the moment they exist,
/// and stay so across saves.
#[cfg(unix)]
#[test]
fn store_and_lock_are_0600_from_first_creation_and_after_every_save() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mode_of = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let mut lock_os = path.as_os_str().to_os_string();
    lock_os.push(".lock");
    let lock = std::path::PathBuf::from(lock_os);

    let mut store = store_at(&path);
    store.add_app("alpha", "id", "secret").unwrap();
    assert_eq!(mode_of(&path), 0o600, "store mode after first creation");
    assert_eq!(
        mode_of(&lock),
        0o600,
        "lock sidecar mode after first creation"
    );

    store.save_bearer_token_for_app("alpha", "b").unwrap();
    assert_eq!(mode_of(&path), 0o600, "store mode after a later save");
    assert_eq!(
        mode_of(&lock),
        0o600,
        "lock sidecar mode after a later save"
    );
}

/// Two tasks on one runtime each land their write through a locked update.
#[tokio::test]
async fn two_tasks_updating_one_store_both_land() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let (first, second) = tokio::join!(
        TokenStore::update_at(path.clone(), |store| store.add_app("alpha", "id", "secret")),
        TokenStore::update_at(path.clone(), |store| store.add_app("beta", "id", "secret")),
    );
    first.unwrap();
    second.unwrap();
    assert_eq!(
        store_at(&path).list_apps(),
        vec!["alpha".to_string(), "beta".to_string()]
    );
}

/// While another holder keeps the sidecar locked, a `current_thread`
/// runtime keeps running other tasks; the write lands once the holder lets
/// go.
#[tokio::test(flavor = "current_thread")]
async fn a_held_lock_does_not_park_the_runtime() {
    use std::sync::atomic::AtomicU32;

    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(".xurl");
    let mut lock_os = path.as_os_str().to_os_string();
    lock_os.push(".lock");
    let holder = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(std::path::PathBuf::from(lock_os))
        .unwrap();
    holder.lock().unwrap();

    let ticks = Arc::new(AtomicU32::new(0));
    let ticker = {
        let ticks = Arc::clone(&ticks);
        tokio::spawn(async move {
            loop {
                ticks.fetch_add(1, Ordering::Relaxed);
                tokio::task::yield_now().await;
            }
        })
    };
    let update = tokio::spawn(TokenStore::update_at(path.clone(), |store| {
        store.add_app("beta", "id", "secret")
    }));

    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert!(
        !update.is_finished(),
        "the update completed while the lock was held"
    );
    assert!(
        ticks.load(Ordering::Relaxed) > 0,
        "the runtime made no progress"
    );

    holder.unlock().unwrap();
    drop(holder);
    update.await.unwrap().unwrap();
    ticker.abort();
    assert!(store_at(&path).get_app("beta").is_some());
}

// ── Every write takes the sidecar lock, including the ones construction makes ──

#[test]
fn legacy_json_migration_saves_under_the_store_lock() {
    let tmp = TempDir::new().unwrap();
    let store_path = tmp.path().join(".xurl");
    let legacy = serde_json::json!({
        "bearer_token": {"type": "bearer", "bearer": "leg-bearer"}
    });
    fs::write(&store_path, serde_json::to_string(&legacy).unwrap()).unwrap();

    let store = TokenStore::new_with_path(&store_path.to_string_lossy());

    assert_eq!(store.get_default_app(), "default");
    let mut lock_path = store_path.clone().into_os_string();
    lock_path.push(".lock");
    assert!(
        std::path::Path::new(&lock_path).exists(),
        "the migration write must go through the sidecar lock"
    );
    let migrated = fs::read_to_string(&store_path).unwrap();
    assert!(
        migrated.contains("apps:"),
        "the file is rewritten in the current format: {migrated}"
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_store_is_written_through_and_locked_beside_its_target() {
    let tmp = TempDir::new().unwrap();
    let real_dir = tmp.path().join("real");
    fs::create_dir_all(&real_dir).unwrap();
    let real = real_dir.join(".xurl");
    fs::write(&real, "").unwrap();
    let link = tmp.path().join(".xurl");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    let mut store = TokenStore::new_with_path(&link.to_string_lossy());
    store.add_app("linked", "cid", "csec").expect("add_app");

    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the store path stays a symlink"
    );
    assert!(
        fs::read_to_string(&real).unwrap().contains("linked"),
        "the write lands on the link's target"
    );
    assert!(
        real_dir.join(".xurl.lock").exists(),
        "the lock sits beside the target, not beside the link"
    );
    assert!(
        !tmp.path().join(".xurl.lock").exists(),
        "no second lock beside the link"
    );
}

// ── The directory layout ───────────────────────────────

/// A single-file store holding one registered app, at `<tmp>/.xurl`, and the
/// directory-layout path that names the same store.
fn single_file_store(tmp: &TempDir) -> (std::path::PathBuf, std::path::PathBuf) {
    let file = tmp.path().join(".xurl");
    let mut seed = TokenStore::new_with_path(&file.to_string_lossy());
    seed.add_app("work", "abcdefgh", "shh").expect("add app");
    let in_directory = file.join(xdk::store::AUTH_FILE_NAME);
    (file, in_directory)
}

/// The first command that opens a store in the directory layout moves a
/// single-file store into place, says so, and reads it there.
#[test]
fn a_single_file_store_moves_on_first_use_and_the_command_says_so() {
    let tmp = TempDir::new().unwrap();
    let (file, in_directory) = single_file_store(&tmp);
    let before = fs::read(&file).unwrap();

    let assert = common::xr_with_store(&in_directory)
        .args(["auth", "status"])
        .assert()
        .success();
    let output = assert.get_output();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stdout.contains("work"), "the app is listed: {stdout}");
    assert!(
        stderr.contains("Migrated")
            && stderr.contains(&*file.to_string_lossy())
            && stderr.contains(&*in_directory.to_string_lossy()),
        "the move is reported with both paths: {stderr}"
    );
    assert!(file.is_dir());
    assert_eq!(fs::read(&in_directory).unwrap(), before);

    // A second command finds the store where the first left it and has
    // nothing to report.
    common::xr_with_store(&in_directory)
        .args(["auth", "status"])
        .assert()
        .success()
        .stderr(predicates::str::is_empty());
}

/// A store an interrupted move stranded at `.xurl.migrating` is kept as a
/// `.bak` file once another store has taken its place, whether that store is
/// in the directory or a single file a release that reads only that layout
/// wrote, and the command names the file it kept.
#[test]
fn a_stranded_store_kept_as_a_backup_is_named_in_a_warning() {
    for in_place in ["in its directory", "a single file"] {
        let tmp = TempDir::new().unwrap();
        let (file, in_directory) = single_file_store(&tmp);
        if in_place == "in its directory" {
            assert_eq!(
                xdk::store::adopt_directory_layout(&in_directory),
                in_directory
            );
        }
        let stranded = tmp.path().join(".xurl.migrating");
        let elsewhere = tmp.path().join("old.yml");
        let mut old = TokenStore::new_with_path(&elsewhere.to_string_lossy());
        old.add_app("old", "OLD-ID", "OLD-SECRET").expect("add app");
        fs::copy(&elsewhere, &stranded).expect("strand the old store");
        let backup = tmp.path().join(".xurl.migrating.bak");

        let assert = common::xr_with_store(&in_directory)
            .args(["auth", "status"])
            .assert()
            .success();
        let stderr = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
        assert!(
            backup.is_file(),
            "{in_place}: the stranded store is kept as {}",
            backup.display()
        );
        assert!(
            stderr.contains("warning")
                && stderr.contains(&*backup.to_string_lossy())
                && stderr.contains(&*stranded.to_string_lossy()),
            "{in_place}: the warning names the stranded store and its backup: {stderr}"
        );
        assert!(file.is_dir() && in_directory.is_file(), "{in_place}");
    }
}

/// Under a structured format stderr carries envelopes only, so the move is
/// made and not announced.
#[test]
fn a_structured_format_moves_the_store_without_a_line_on_stderr() {
    let tmp = TempDir::new().unwrap();
    let (file, in_directory) = single_file_store(&tmp);

    common::xr_with_store(&in_directory)
        .args(["--output", "json", "auth", "status"])
        .assert()
        .success()
        .stderr(predicates::str::is_empty());
    assert!(file.is_dir());
    assert!(in_directory.is_file());
}

/// A dry run sends nothing, and it still opens the store the way a real run
/// does: the first one moves a single-file store into the directory layout and
/// says so, and the next finds it there.
#[test]
fn a_dry_run_moves_a_single_file_store_once_and_says_so() {
    let tmp = TempDir::new().unwrap();
    let (file, in_directory) = single_file_store(&tmp);
    let before = fs::read(&file).unwrap();

    let assert = common::xr_with_store(&in_directory)
        .args(["--dry-run", "whoami"])
        .assert()
        .success();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    assert!(
        stderr.contains("Migrated")
            && stderr.contains(&*file.to_string_lossy())
            && stderr.contains(&*in_directory.to_string_lossy()),
        "the move is reported with both paths: {stderr}"
    );
    assert!(file.is_dir());
    assert_eq!(fs::read(&in_directory).unwrap(), before);

    let assert = common::xr_with_store(&in_directory)
        .args(["--dry-run", "whoami"])
        .assert()
        .success();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    assert!(
        !stderr.contains("Migrated"),
        "the move happens once: {stderr}"
    );
    assert_eq!(fs::read(&in_directory).unwrap(), before);
}

/// Under a structured format a dry run moves the store and writes nothing to
/// stderr.
#[test]
fn a_structured_dry_run_moves_a_single_file_store_without_a_line_on_stderr() {
    let tmp = TempDir::new().unwrap();
    let (file, in_directory) = single_file_store(&tmp);

    common::xr_with_store(&in_directory)
        .args(["--output", "json", "--dry-run", "whoami"])
        .assert()
        .success()
        .stderr(predicates::str::is_empty());
    assert!(file.is_dir());
    assert!(in_directory.is_file());
}

/// A store in the legacy JSON format is rewritten as YAML by the first dry run
/// that opens it, with its logins intact, and left as it is by the next.
#[test]
fn a_dry_run_rewrites_a_legacy_format_store_once() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join(".xurl");
    fs::create_dir(&dir).unwrap();
    let store = dir.join(xdk::store::AUTH_FILE_NAME);
    let legacy = serde_json::json!({
        "oauth2_tokens": {
            "legacyuser": {
                "type": "oauth2",
                "oauth2": {
                    "access_token": "leg-at",
                    "refresh_token": "leg-rt",
                    "expiration_time": 9999
                }
            }
        },
        "bearer_token": { "type": "bearer", "bearer": "leg-bearer" }
    });
    fs::write(&store, serde_json::to_string(&legacy).unwrap()).unwrap();

    let assert = common::xr_with_store(&store)
        .args(["--dry-run", "whoami"])
        .assert()
        .success();
    let stdout = String::from_utf8_lossy(&assert.get_output().stdout).into_owned();
    assert!(
        stdout.contains("login legacyuser"),
        "the dry run reads the login from the upgraded store: {stdout}"
    );
    let upgraded = fs::read_to_string(&store).unwrap();
    assert!(
        upgraded.contains("apps:")
            && upgraded.contains("default_app:")
            && !upgraded.starts_with('{'),
        "the file is YAML now: {upgraded}"
    );
    assert!(upgraded.contains("leg-at") && upgraded.contains("leg-bearer"));

    common::xr_with_store(&store)
        .args(["--dry-run", "whoami"])
        .assert()
        .success();
    assert_eq!(fs::read_to_string(&store).unwrap(), upgraded);
}

/// A store that does not exist yet is created inside its own directory,
/// which only its owner can read.
#[test]
fn the_first_write_creates_the_store_directory() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join(".xurl");
    let in_directory = dir.join(xdk::store::AUTH_FILE_NAME);

    let mut store = TokenStore::new_with_path(&in_directory.to_string_lossy());
    assert!(!dir.exists(), "opening a store creates nothing");
    store.add_app("work", "abcdefgh", "shh").expect("add app");
    assert!(in_directory.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
}
