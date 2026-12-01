//! The config and token-store builders the `Auth` tests of both binaries use.

use tempfile::TempDir;
use xdk::config::{Config, EnvOverrides};
use xdk::store::TokenStore;

pub fn empty_config() -> Config {
    let mut cfg = Config::from_overrides(&EnvOverrides::default());
    cfg.client_id = String::new();
    cfg.client_secret = String::new();
    cfg.redirect_uri = String::new();
    cfg.auth_url = String::new();
    cfg.token_url = String::new();
    cfg.api_base_url = String::new();
    cfg.info_url = String::new();
    cfg.app_name = String::new();
    cfg
}

pub fn create_temp_token_store() -> (TokenStore, TempDir) {
    let tmp = TempDir::new().expect("Failed to create temp directory");
    let mut store = TokenStore::new_with_path(&tmp.path().join(".xurl").to_string_lossy());
    store
        .add_app("default", "", "")
        .expect("add the default app");

    (store, tmp)
}

pub fn write_store_with_redirect_uri(path: &std::path::Path, app: &str, uri: &str) {
    let yaml = format!(
        "apps:\n  {app}:\n    client_id: ''\n    client_secret: ''\n    redirect_uri: '{uri}'\n    oauth2_tokens: {{}}\ndefault_app: {app}\n"
    );
    std::fs::write(path, yaml).expect("write tempdir store");
}
