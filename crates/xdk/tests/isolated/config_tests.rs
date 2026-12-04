//! The `Config` tests that set or remove variables, to prove `Config::new`'s
//! own contract reads the process.

use serial_test::serial;
use xdk::config::{Config, EnvOverrides};

#[test]
#[serial]
fn test_config_defaults() {
    // Clear any env vars that might interfere
    for key in &[
        "CLIENT_ID",
        "CLIENT_SECRET",
        "REDIRECT_URI",
        "AUTH_URL",
        "TOKEN_URL",
        "API_BASE_URL",
        "INFO_URL",
    ] {
        unsafe {
            std::env::remove_var(key);
        }
    }

    let cfg = Config::new();

    assert_eq!(cfg.client_id, "", "Default client_id should be empty");
    assert_eq!(
        cfg.client_secret, "",
        "Default client_secret should be empty"
    );
    assert_eq!(cfg.redirect_uri, "http://localhost:8080/callback");
    assert_eq!(cfg.auth_url, "https://x.com/i/oauth2/authorize");
    assert_eq!(cfg.token_url, "https://api.x.com/2/oauth2/token");
    assert_eq!(cfg.api_base_url, "https://api.x.com");
    assert!(cfg.info_url.contains("/2/users/me"));
    assert_eq!(cfg.app_name, "");
}

#[test]
#[serial]
fn test_config_from_env_all() {
    unsafe {
        std::env::set_var("CLIENT_ID", "all-id");
        std::env::set_var("CLIENT_SECRET", "all-secret");
        std::env::set_var("API_BASE_URL", "https://test.example.com");
    }

    let cfg = Config::new();
    assert_eq!(cfg.client_id, "all-id");
    assert_eq!(cfg.client_secret, "all-secret");
    assert_eq!(cfg.api_base_url, "https://test.example.com");

    unsafe {
        std::env::remove_var("CLIENT_ID");
        std::env::remove_var("CLIENT_SECRET");
        std::env::remove_var("API_BASE_URL");
    }
}

// Edge proof: the process-reading path and the injected path agree, which
// needs the process environment.
#[test]
#[serial]
fn test_new_matches_from_overrides_for_every_value() {
    for key in &[
        "CLIENT_ID",
        "CLIENT_SECRET",
        "REDIRECT_URI",
        "AUTH_URL",
        "TOKEN_URL",
        "API_BASE_URL",
        "INFO_URL",
    ] {
        unsafe {
            std::env::remove_var(key);
        }
    }
    unsafe {
        std::env::set_var("CLIENT_ID", "EDGE-CID");
        std::env::set_var("API_BASE_URL", "http://127.0.0.1:8123");
        std::env::set_var("REDIRECT_URI", "https://edge.example/cb");
    }

    let from_process = Config::new();
    let from_injection = Config::from_overrides(&EnvOverrides::from_env());

    unsafe {
        std::env::remove_var("CLIENT_ID");
        std::env::remove_var("API_BASE_URL");
        std::env::remove_var("REDIRECT_URI");
    }

    assert_eq!(from_process.client_id, from_injection.client_id);
    assert_eq!(from_process.client_secret, from_injection.client_secret);
    assert_eq!(from_process.redirect_uri, from_injection.redirect_uri);
    assert_eq!(from_process.auth_url, from_injection.auth_url);
    assert_eq!(from_process.token_url, from_injection.token_url);
    assert_eq!(from_process.api_base_url, from_injection.api_base_url);
    assert_eq!(from_process.info_url, from_injection.info_url);
    assert_eq!(from_process.client_id, "EDGE-CID");
    assert_eq!(from_process.info_url, "http://127.0.0.1:8123/2/users/me");
}
