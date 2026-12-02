//! Tests for Config loading and environment variable handling.
//!
//! The tests here inject values through `EnvOverrides` and run in parallel,
//! except the one that reads the process through `Config::default`, which is
//! `#[serial]`. The tests that set or remove variables, to prove
//! `Config::new`'s own contract, are in `tests/isolated/config_tests.rs`, and
//! `crates/xurl-cli/tests/common/env_allowlist.rs` keeps that set from growing
//! by accident.

use serial_test::serial;
use xdk::config::{Config, EnvOverrides};

#[test]
#[serial]
fn test_config_default_trait() {
    // Config implements Default (which calls new())
    let cfg = Config::default();
    assert!(!cfg.redirect_uri.is_empty());
    assert!(!cfg.auth_url.is_empty());
}

// Resolver thin-wrapper precedence tests live inline in src/config/mod.rs,
// beside the doc-hidden internals they exercise. The validator-only tests
// below use the embedder-facing API.

// ── Config::from_overrides ──────────────────────────────────────────────────

#[test]
fn test_from_overrides_empty_yields_builtin_defaults() {
    let cfg = Config::from_overrides(&EnvOverrides::default());

    assert_eq!(cfg.client_id, "");
    assert_eq!(cfg.client_secret, "");
    assert_eq!(cfg.redirect_uri, "http://localhost:8080/callback");
    assert_eq!(cfg.auth_url, "https://x.com/i/oauth2/authorize");
    assert_eq!(cfg.token_url, "https://api.x.com/2/oauth2/token");
    assert_eq!(cfg.api_base_url, "https://api.x.com");
    assert_eq!(cfg.info_url, "https://api.x.com/2/users/me");
    assert_eq!(cfg.app_name, "");
}

#[test]
fn test_from_overrides_info_url_derives_from_supplied_api_base() {
    let cfg = Config::from_overrides(&EnvOverrides {
        api_base_url: Some("http://127.0.0.1:9999".into()),
        ..crate::common::offline()
    });

    assert_eq!(cfg.api_base_url, "http://127.0.0.1:9999");
    assert_eq!(
        cfg.info_url, "http://127.0.0.1:9999/2/users/me",
        "info_url derives from the supplied base when not set explicitly"
    );
}

#[test]
fn test_from_overrides_explicit_info_url_wins_over_derivation() {
    let cfg = Config::from_overrides(&EnvOverrides {
        api_base_url: Some("http://127.0.0.1:9999".into()),
        info_url: Some("http://elsewhere.test/me".into()),
        ..crate::common::offline()
    });

    assert_eq!(cfg.info_url, "http://elsewhere.test/me");
}

#[test]
fn test_from_overrides_carries_every_supplied_value() {
    let cfg = Config::from_overrides(&EnvOverrides {
        client_id: Some("CID".into()),
        client_secret: Some("SECRET".into()),
        redirect_uri: Some("https://example.com/cb".into()),
        auth_url: Some("https://auth.test/authorize".into()),
        token_url: Some("https://auth.test/token".into()),
        api_base_url: Some("https://api.test".into()),
        info_url: Some("https://api.test/me".into()),
        bearer_token: None,
        output: None,
        home: None,
        token_store: None,
        no_color: false,
    });

    assert_eq!(cfg.client_id, "CID");
    assert_eq!(cfg.client_secret, "SECRET");
    assert_eq!(cfg.redirect_uri, "https://example.com/cb");
    assert_eq!(cfg.auth_url, "https://auth.test/authorize");
    assert_eq!(cfg.token_url, "https://auth.test/token");
    assert_eq!(cfg.api_base_url, "https://api.test");
    assert_eq!(cfg.info_url, "https://api.test/me");
}

// ── validate_redirect_uri ───────────────────────────────────────────────────

#[test]
fn test_validate_redirect_uri_accepts_https() {
    let url = Config::validate_redirect_uri("https://example.com/cb").expect("https accepted");
    assert_eq!(url.scheme(), "https");
}

#[test]
fn test_validate_redirect_uri_accepts_http_localhost() {
    Config::validate_redirect_uri("http://localhost:9090/cb").expect("localhost accepted");
}

#[test]
fn test_validate_redirect_uri_accepts_http_127_0_0_1() {
    Config::validate_redirect_uri("http://127.0.0.1:9090/cb").expect("127.0.0.1 accepted");
}

#[test]
fn test_validate_redirect_uri_accepts_http_ipv6_loopback() {
    Config::validate_redirect_uri("http://[::1]:9090/cb").expect("[::1] accepted");
}

#[test]
fn test_validate_redirect_uri_rejects_http_remote() {
    let err = Config::validate_redirect_uri("http://example.com/cb");
    assert!(err.is_err(), "http+remote should be rejected");
}

#[test]
fn test_validate_redirect_uri_rejects_ftp() {
    let err = Config::validate_redirect_uri("ftp://localhost/cb");
    assert!(err.is_err(), "ftp scheme should be rejected");
}

#[test]
fn test_validate_redirect_uri_rejects_unparseable() {
    let err = Config::validate_redirect_uri("not-a-url");
    assert!(err.is_err(), "unparseable URI should be rejected");
}

#[test]
fn test_validate_redirect_uri_rejects_file_scheme() {
    let err = Config::validate_redirect_uri("file:///etc/passwd");
    assert!(err.is_err(), "file scheme should be rejected");
}
