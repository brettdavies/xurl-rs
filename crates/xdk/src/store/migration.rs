//! Legacy format migration — JSON and `.twurlrc` import.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::TokenStore;
use super::types::{App, OAuth1Token, StoreFile, Token, TokenType};
use crate::error::{Error, Result};

// ── Legacy JSON structure (for migration) ────────────────────────────

#[derive(Debug, Deserialize)]
struct LegacyStore {
    oauth2_tokens: Option<BTreeMap<String, Token>>,
    #[serde(rename = "oauth1_tokens")]
    oauth1_token: Option<Token>,
    bearer_token: Option<Token>,
}

// ── Twurlrc structures ──────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct TwurlrcProfile {
    consumer_secret: Option<String>,
    token: Option<String>,
    secret: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TwurlrcConfig {
    profiles: Option<BTreeMap<String, BTreeMap<String, TwurlrcProfile>>>,
    bearer_tokens: Option<BTreeMap<String, String>>,
}

// ── Migration methods ───────────────────────────────────────────────

impl TokenStore {
    /// Tries YAML first, then falls back to legacy JSON migration.
    ///
    /// Returns whether a parser accepted the data. A YAML document that
    /// parsed but carried no apps is an accepted empty store; bytes neither
    /// parser understands return `false` so the caller can record the store
    /// as unparseable and refuse to overwrite it.
    pub(crate) fn load_from_data(&mut self, data: &[u8]) -> bool {
        // Legacy JSON is also valid YAML, so a YAML parse that yields no apps
        // must still fall through to the JSON path.
        let yaml_parsed = match serde_saphyr::from_slice::<StoreFile>(data) {
            Ok(sf) => {
                if !sf.apps.is_empty() {
                    self.apps = sf.apps;
                    self.default_app = sf.default_app;
                    return true;
                }
                true
            }
            Err(_) => false,
        };

        // Fall back to legacy JSON. Every field on `LegacyStore` is optional,
        // so any JSON object deserializes; requiring at least one token key
        // keeps an unrelated JSON file at the store path from being adopted
        // and rewritten as a store.
        if let Ok(legacy) = serde_json::from_slice::<LegacyStore>(data)
            && (legacy.oauth2_tokens.is_some()
                || legacy.oauth1_token.is_some()
                || legacy.bearer_token.is_some())
        {
            let app = App {
                client_id: String::new(),
                client_secret: String::new(),
                default_user: String::new(),
                redirect_uri: String::new(),
                oauth2_tokens: legacy.oauth2_tokens.unwrap_or_default(),
                oauth1_token: legacy.oauth1_token,
                bearer_token: legacy.bearer_token,
                unnamed_oauth2_token: None,
            };
            self.apps.insert("default".to_string(), app);
            self.default_app = "default".to_string();
            // The migrated form is written at once, under the same lock every
            // other write takes, so a second process opening the same legacy
            // file cannot interleave its copy with this one.
            if let Err(e) = self.save_locked() {
                tracing::warn!(
                    target: super::STORE_TARGET,
                    "legacy token store migrated in memory but not saved: {e}"
                );
            }
            return true;
        }

        yaml_parsed
    }

    /// Imports tokens from a `.twurlrc` file into the active app: its first
    /// OAuth1 profile and its first bearer token, each only where the app
    /// holds none.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be read, parsed, or the store cannot be saved.
    pub fn import_from_twurlrc(&mut self, file_path: &std::path::Path) -> Result<()> {
        let data = std::fs::read(file_path)?;
        let twurlrc: TwurlrcConfig =
            crate::yaml::from_slice_without_snippet(&data).map_err(|e| {
                Error::token_store(format!(
                    "cannot parse {}",
                    crate::yaml::failure_site(file_path, &e)
                ))
                .with_source(e)
            })?;

        self.update(|store| {
            store.import_twurlrc_tokens(&twurlrc);
            Ok(())
        })
    }

    /// [`TokenStore::import_from_twurlrc`] on a parsed `.twurlrc`, in memory.
    fn import_twurlrc_tokens(&mut self, twurlrc: &TwurlrcConfig) {
        let app = self.active_app_or_create();

        if let Some(profiles) = &twurlrc.profiles {
            'outer: for consumer_keys in profiles.values() {
                if let Some((consumer_key, profile)) = consumer_keys.iter().next() {
                    if app.oauth1_token.is_none() {
                        app.oauth1_token = Some(Token {
                            token_type: TokenType::Oauth1,
                            bearer: None,
                            oauth2: None,
                            oauth1: Some(OAuth1Token {
                                access_token: profile.token.clone().unwrap_or_default(),
                                token_secret: profile.secret.clone().unwrap_or_default(),
                                consumer_key: consumer_key.clone(),
                                consumer_secret: profile
                                    .consumer_secret
                                    .clone()
                                    .unwrap_or_default(),
                                user_id: None,
                                account_username: None,
                                display_name: None,
                            }),
                        });
                    }
                    break 'outer;
                }
            }
        }

        if app.bearer_token.is_none()
            && let Some(bearer_tokens) = &twurlrc.bearer_tokens
            && let Some(bearer_token) = bearer_tokens.values().next()
        {
            app.bearer_token = Some(Token {
                token_type: TokenType::Bearer,
                bearer: Some(bearer_token.clone()),
                oauth2: None,
                oauth1: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::TokenStore;

    const TWURLRC: &str = "\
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

    #[test]
    fn test_twurlrc_auto_import() {
        let tmp = TempDir::new().unwrap();
        let xurl_path = tmp.path().join(".xurl");
        fs::write(tmp.path().join(".twurlrc"), TWURLRC).unwrap();

        let store = TokenStore::from_home(tmp.path(), "", "");

        let oauth1_token = store.get_oauth1_tokens();
        assert!(
            oauth1_token.is_some(),
            "OAuth1Token is nil after auto-import"
        );

        let oauth1 = oauth1_token.unwrap().oauth1.as_ref().unwrap();
        assert_eq!(oauth1.access_token, "test_access_token");

        assert!(xurl_path.exists(), ".xurl file was not created");
    }

    #[test]
    fn test_twurlrc_reimport_after_clear() {
        let tmp = TempDir::new().unwrap();
        fs::write(tmp.path().join(".twurlrc"), TWURLRC).unwrap();

        let mut store = TokenStore::from_home(tmp.path(), "", "");
        store.clear_oauth1_tokens().unwrap();

        let store = TokenStore::from_home(tmp.path(), "", "");

        let oauth1_token = store.get_oauth1_tokens();
        assert!(oauth1_token.is_some(), "OAuth1Token is nil after re-import");
        assert_eq!(
            oauth1_token.unwrap().oauth1.as_ref().unwrap().access_token,
            "test_access_token"
        );
    }

    /// The import fills what the default app lacks. A bearer token the store
    /// holds, stored by `xr auth app` or a caller, is the user's choice, so
    /// a `.twurlrc` that names another does not replace it.
    #[test]
    fn an_import_keeps_the_bearer_token_the_store_holds() {
        let tmp = TempDir::new().unwrap();
        fs::write(
            tmp.path().join(".twurlrc"),
            format!("{TWURLRC}\nbearer_tokens:\n  test_consumer_key: TWURLRC-BEARER\n"),
        )
        .unwrap();
        let mut seeded = TokenStore::new_with_path(
            &super::super::store_path_under(tmp.path()).to_string_lossy(),
        );
        seeded.save_bearer_token("STORED-BEARER").unwrap();

        let store = TokenStore::from_home(tmp.path(), "", "");

        assert_eq!(
            store
                .get_bearer_token()
                .and_then(|token| token.bearer.as_deref()),
            Some("STORED-BEARER")
        );
        assert!(
            store.get_oauth1_tokens().is_some(),
            "the OAuth1 pair the store lacked is imported"
        );
    }

    /// Only an app that holds tokens takes the passed credentials, and an
    /// empty passed value fills nothing.
    #[test]
    fn from_home_fills_the_credentials_of_an_app_with_tokens_and_none() {
        let tmp = TempDir::new().unwrap();
        let mut seeded = TokenStore::new_with_path(
            &super::super::store_path_under(tmp.path()).to_string_lossy(),
        );
        seeded.add_app("bare", "", "").unwrap();
        seeded
            .save_bearer_token_for_app("bare", "BARE-BEARER")
            .unwrap();
        seeded.add_app("tokenless", "", "").unwrap();

        let store = TokenStore::from_home(tmp.path(), "passed-id", "passed-secret");

        assert_eq!(store.apps["bare"].client_id, "passed-id");
        assert_eq!(store.apps["bare"].client_secret, "passed-secret");
        assert_eq!(store.apps["tokenless"].client_id, "");
        assert_eq!(store.apps["tokenless"].client_secret, "");

        let store = TokenStore::from_home(tmp.path(), "", "");

        assert_eq!(store.apps["bare"].client_id, "");
        assert_eq!(store.apps["bare"].client_secret, "");
    }

    #[test]
    fn from_home_keeps_the_credentials_an_app_holds() {
        let tmp = TempDir::new().unwrap();
        let mut seeded = TokenStore::new_with_path(
            &super::super::store_path_under(tmp.path()).to_string_lossy(),
        );
        seeded
            .add_app("held", "stored-id", "stored-secret")
            .unwrap();
        seeded
            .save_bearer_token_for_app("held", "HELD-BEARER")
            .unwrap();

        let store = TokenStore::from_home(tmp.path(), "passed-id", "passed-secret");

        assert_eq!(store.apps["held"].client_id, "stored-id");
        assert_eq!(store.apps["held"].client_secret, "stored-secret");
    }
}
