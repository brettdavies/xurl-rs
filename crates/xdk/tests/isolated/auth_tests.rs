//! The `Auth` tests that export a variable, to prove the process read itself.

use tempfile::TempDir;
use xdk::auth::Auth;

use crate::common::auth_stores::{
    create_temp_token_store, empty_config, write_store_with_redirect_uri,
};

#[test]
#[serial_test::serial]
fn test_redirect_uri_env_wins_via_new_with_store_path() {
    let tmp = TempDir::new().expect("temp dir");
    let store_path = tmp.path().join(".xurl");
    write_store_with_redirect_uri(&store_path, "default", "http://localhost:7777/cb");

    let cfg = empty_config();
    // ALLOWLISTED ENV MUTATION (see
    // crates/xurl-cli/tests/common/env_allowlist.rs).
    //
    // This is the proof that `new_with_store_path` reads the process at all.
    // Every other redirect-URI test injects through
    // `new_with_store_path_and_overrides`; if this one injected too, nothing
    // would cover the shim.
    unsafe {
        std::env::set_var("REDIRECT_URI", "https://example.com/cb");
    }
    let auth = Auth::new_with_store_path(&cfg, &store_path);
    unsafe {
        std::env::remove_var("REDIRECT_URI");
    }

    assert_eq!(auth.redirect_uri(), "https://example.com/cb");
}

#[serial_test::serial]
#[test]
fn get_bearer_token_header_reads_real_env() {
    // Production wrapper covers the path that pulls from `std::env`, so this
    // test exports the variable. Every test in this binary sets or reads the
    // process and is `#[serial]`, so no other test sees the export.
    let cfg = empty_config();
    let (token_store, _tmp) = create_temp_token_store();

    // The process read happens when `Auth` is constructed, not when the
    // header is requested, so the variable is exported first. A run resolves
    // its environment once at the entrypoint and carries it, which is what
    // makes every other `Auth` test able to inject instead of export.
    unsafe {
        std::env::set_var("XURL_BEARER_TOKEN", "integration-env-bearer");
    }
    let store_path = token_store.file_path.clone();
    let auth = Auth::new_with_store_path(&cfg, &store_path).with_token_store(token_store);
    let header_with_env = auth.get_bearer_token_header();
    unsafe {
        std::env::remove_var("XURL_BEARER_TOKEN");
    }

    let header = header_with_env.expect("env-supplied bearer should resolve");
    assert_eq!(header, "Bearer integration-env-bearer");
}
