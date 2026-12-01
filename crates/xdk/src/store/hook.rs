//! The token store as a refresh hook: a rotated `OAuth2` pair lands in a
//! named app, in the login whose refresh token minted it.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

use crate::auth::oauth2::epoch_secs;
use crate::auth::{BoxError, OAuth2Credential, OnTokenRefreshed};
use crate::error::Error;

use super::{MintedFrom, OAuth2Token, TokenStore};

/// `credential` as the store keeps it. An unknown expiry is stored as already
/// expired, so the next load refreshes and learns the real one instead of
/// sending a token X may have stopped accepting.
fn stored_pair(credential: &OAuth2Credential) -> OAuth2Token {
    OAuth2Token {
        access_token: credential.access_token.clone(),
        refresh_token: credential.refresh_token.clone().unwrap_or_default(),
        expiration_time: credential.expires_at.map_or(0, epoch_secs),
        user_id: None,
        account_username: None,
        display_name: None,
    }
}

/// Persists rotated `OAuth2` pairs into one app of a token store.
///
/// Built by [`TokenStore::refresh_hook_for`]; the store itself implements
/// the hook for its default app.
#[derive(Clone, Debug)]
pub struct StoreRefreshHook {
    path: PathBuf,
    /// Empty means the store's default app at the time of the write.
    app: String,
}

impl OnTokenRefreshed for StoreRefreshHook {
    fn on_token_refreshed<'a>(
        &'a self,
        credential: &'a OAuth2Credential,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<(), BoxError>> + Send + 'a>> {
        let path = self.path.clone();
        let app = self.app.clone();
        let token = stored_pair(credential);
        Box::pin(async move {
            // The app and user are resolved against the store as re-read under
            // the lock, so a default changed by another process since this
            // hook was built still receives the write.
            TokenStore::update_at(path, move |store| {
                let app = store.hook_app(app);
                let username = store.refresh_target_user(&app);
                store.put_oauth2_token(&app, username.as_deref(), token, false)
            })
            .await
            .map_err(BoxError::from)
        })
    }

    /// Writes the pair over the login in the app that holds
    /// `spent_refresh_token`. An app that holds no `OAuth2` login takes it
    /// unnamed. Any other app refuses it with [`Error::TokenStore`]: the
    /// login that minted it is gone, and the write would replace another.
    fn on_token_rotated<'a>(
        &'a self,
        credential: &'a OAuth2Credential,
        spent_refresh_token: &'a str,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<(), BoxError>> + Send + 'a>> {
        let path = self.path.clone();
        let app = self.app.clone();
        let spent = spent_refresh_token.to_string();
        let token = stored_pair(credential);
        Box::pin(async move {
            TokenStore::update_at(path, move |store| {
                let app = store.hook_app(app);
                let from = MintedFrom {
                    slot: None,
                    refresh_token: &spent,
                };
                let target = store.resolve_app(&app);
                let minted_here = from.destination(target, None, false).is_some();
                let holds_a_login =
                    !target.oauth2_tokens.is_empty() || target.unnamed_oauth2_token.is_some();
                if minted_here {
                    store.put_refreshed_oauth2_token(&app, &from, None, token, false, false)
                } else if holds_a_login {
                    Err(Error::token_store(format!(
                        "app '{app}' holds no login with the refresh token the rotated pair was \
                         minted from; the pair is not written over another login"
                    )))
                } else {
                    store.put_oauth2_token(&app, None, token, false)
                }
            })
            .await
            .map_err(BoxError::from)
        })
    }
}

impl OnTokenRefreshed for TokenStore {
    /// Persists into the store's default app; [`TokenStore::refresh_hook_for`]
    /// targets another.
    fn on_token_refreshed<'a>(
        &'a self,
        credential: &'a OAuth2Credential,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<(), BoxError>> + Send + 'a>> {
        let hook = self.refresh_hook_for("");
        Box::pin(async move { hook.on_token_refreshed(credential).await })
    }

    /// Persists into the store's default app, over the login there that
    /// holds `spent_refresh_token`.
    fn on_token_rotated<'a>(
        &'a self,
        credential: &'a OAuth2Credential,
        spent_refresh_token: &'a str,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<(), BoxError>> + Send + 'a>> {
        let hook = self.refresh_hook_for("");
        Box::pin(async move { hook.on_token_rotated(credential, spent_refresh_token).await })
    }
}

impl TokenStore {
    /// A refresh hook that persists into `app_name`; an empty name means the
    /// store's default app at the time of each write.
    #[must_use]
    pub fn refresh_hook_for(&self, app_name: &str) -> StoreRefreshHook {
        StoreRefreshHook {
            path: self.file_path.clone(),
            app: app_name.to_string(),
        }
    }

    /// The app a hook built for `app` writes into: the store's default app
    /// when `app` is empty.
    fn hook_app(&self, app: String) -> String {
        if app.is_empty() {
            self.default_app.clone()
        } else {
            app
        }
    }

    /// The user a rotated pair is saved under: the app's default user, then
    /// its first stored `OAuth2` user. Mirrors the read precedence so the
    /// write lands where the next lookup looks.
    fn refresh_target_user(&self, app_name: &str) -> Option<String> {
        let app = self.resolve_app(app_name);
        if !app.default_user.is_empty() {
            return Some(app.default_user.clone());
        }
        app.oauth2_tokens.keys().next().cloned()
    }
}
