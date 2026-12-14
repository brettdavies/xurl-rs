//! Where a client's credentials come from: a token store the binary
//! resolves apps and users against, or credentials an embedder holds in
//! code.

use crate::api::auth_matrix::WireScheme;
use crate::auth::{Auth, DirectCredentials, oauth2};
use crate::error::Result;
use crate::store::AppOwner;

// One per client, held behind its `Arc`, so the gap between the variants'
// sizes, which differs by target, costs nothing.
#[allow(clippy::large_enum_variant)]
pub(crate) enum CredentialSource {
    Store(Auth),
    Direct(DirectCredentials),
}

/// The `OAuth2` token a request would be sent with, as far as the
/// credentials at hand say without a refresh.
pub(crate) struct OAuth2State {
    /// The name the token is stored under; `None` for a token stored
    /// without one and for a client built from credentials.
    pub(crate) username: Option<String>,
    /// Whether the access token has passed its expiry.
    pub(crate) expired: bool,
    /// The account stored with the token.
    pub(crate) account: StoredAccount,
}

/// What the store holds about the account a user credential belongs to:
/// each field `None` until `/2/users/me` answered under that credential.
#[derive(Default)]
pub(crate) struct StoredAccount {
    pub(crate) user_id: Option<String>,
    pub(crate) account_username: Option<String>,
    pub(crate) display_name: Option<String>,
}

/// What scheme selection reads off the credentials at hand.
pub(crate) struct SchemeFacts {
    /// Schemes with a usable credential, in auto-detect preference order.
    pub(crate) available: Vec<WireScheme>,
    /// Schemes the active app stores; an env-supplied bearer is available
    /// without being stored.
    pub(crate) stored: Vec<WireScheme>,
    /// The active app's name, for a store-backed client.
    pub(crate) app: Option<String>,
}

impl CredentialSource {
    pub(crate) fn store(&mut self) -> Option<&mut Auth> {
        match self {
            Self::Store(auth) => Some(auth),
            Self::Direct(_) => None,
        }
    }

    /// The app the credentials are read from, for a store-backed client.
    ///
    /// An empty active app name is the "use default app" convention; the
    /// envelope names the store's actual default so the user has something
    /// to act on.
    pub(crate) fn active_app(&self) -> Option<String> {
        match self {
            Self::Direct(_) => None,
            Self::Store(auth) => {
                let raw_app = auth.app_name();
                Some(if raw_app.is_empty() {
                    auth.token_store.default_app.clone()
                } else {
                    raw_app.to_string()
                })
            }
        }
    }

    /// The refusal of a request whose app the store does not hold. A client
    /// built from credentials names no app.
    pub(crate) fn refuse_unheld_app(&self) -> Result<()> {
        match self {
            Self::Store(auth) => auth.refuse_if_app_missing(),
            Self::Direct(_) => Ok(()),
        }
    }

    pub(crate) fn scheme_facts(&self) -> SchemeFacts {
        match self {
            Self::Direct(direct) => {
                let available = direct.available();
                SchemeFacts {
                    stored: available.clone(),
                    available,
                    app: None,
                }
            }
            Self::Store(auth) => {
                let app_name = self.active_app().unwrap_or_default();
                let stored = stored_in_app(auth, &app_name);
                let mut available = stored.clone();
                if auth.env_bearer_token_present() && !available.contains(&WireScheme::App) {
                    available.push(WireScheme::App);
                }
                SchemeFacts {
                    available,
                    stored,
                    app: Some(app_name),
                }
            }
        }
    }

    /// Other apps in the store holding credentials. Only the wrong-app
    /// envelope reads this, so it walks the store on demand rather than on
    /// every request.
    pub(crate) fn other_apps_with_creds(&self, app_name: &str) -> Vec<String> {
        match self {
            Self::Store(auth) => auth
                .token_store
                .apps_with_credentials()
                .into_iter()
                .filter(|name| name != app_name)
                .collect(),
            Self::Direct(_) => Vec::new(),
        }
    }

    pub(crate) fn oauth1_header(
        &self,
        method: &str,
        url: &str,
        form_body: Option<&str>,
    ) -> Result<String> {
        match self {
            Self::Store(auth) => auth.oauth1_header_for_request(method, url, form_body),
            Self::Direct(direct) => direct.oauth1_header(method, url, form_body),
        }
    }

    pub(crate) fn bearer_header(&self) -> Result<String> {
        match self {
            Self::Store(auth) => auth.get_bearer_token_header(),
            Self::Direct(direct) => direct.bearer_header(),
        }
    }

    pub(crate) fn has_oauth2_token(&self, username: &str) -> bool {
        match self {
            Self::Store(auth) => auth.has_oauth2_token(username),
            Self::Direct(direct) => direct.has_oauth2(),
        }
    }

    pub(crate) fn unexpired_oauth2_access_token(&self, username: &str) -> Option<String> {
        match self {
            Self::Store(auth) => auth.unexpired_oauth2_access_token(username),
            Self::Direct(direct) => direct.unexpired_oauth2_access_token(),
        }
    }

    /// The app whose stored credential a request under `scheme` is sent
    /// with: the active app. `None` for a bearer token the environment
    /// supplied, which outranks every stored one and belongs to no stored
    /// app, and for a client built from credentials.
    pub(crate) fn credential_app(&self, scheme: WireScheme) -> Option<String> {
        match self {
            Self::Direct(_) => None,
            Self::Store(auth) if scheme == WireScheme::App && auth.env_bearer_token_present() => {
                None
            }
            Self::Store(_) => self.active_app().filter(|name| !name.is_empty()),
        }
    }

    /// Whether `user_id` owns the developer app a request under `scheme`
    /// goes out with. Direct credentials have no store, so no record.
    pub(crate) fn app_owner(&self, scheme: WireScheme, user_id: Option<&str>) -> AppOwner {
        match (self, user_id) {
            (Self::Store(auth), Some(user_id)) => auth.app_owner(scheme, user_id),
            _ => AppOwner::Unknown,
        }
    }

    /// The account stored with the active app's `OAuth1` access pair.
    pub(crate) fn oauth1_account(&self) -> StoredAccount {
        match self {
            Self::Store(auth) => auth
                .token_store
                .get_oauth1_tokens_for_app(auth.app_name())
                .and_then(|token| token.oauth1.as_ref())
                .map(|token| StoredAccount {
                    user_id: token.user_id.clone(),
                    account_username: token.account_username.clone(),
                    display_name: token.display_name.clone(),
                })
                .unwrap_or_default(),
            Self::Direct(_) => StoredAccount::default(),
        }
    }

    /// The refusal a refresh meets before its grant when the store cannot
    /// keep the refreshed pair. Direct credentials keep theirs in memory.
    pub(crate) fn refuse_unless_refresh_keeps(&self) -> Result<()> {
        match self {
            Self::Store(auth) => auth.token_store.refuse_unless_writable(),
            Self::Direct(_) => Ok(()),
        }
    }

    /// The token an `OAuth2` request for `username` would use, or `None`
    /// when the credentials hold none for it.
    pub(crate) fn oauth2_state(&self, username: &str) -> Option<OAuth2State> {
        match self {
            Self::Store(auth) => {
                oauth2::stored_oauth2_user(auth, username).map(|(username, token)| OAuth2State {
                    username,
                    expired: oauth2::is_expired(&token),
                    account: StoredAccount {
                        user_id: token.user_id,
                        account_username: token.account_username,
                        display_name: token.display_name,
                    },
                })
            }
            Self::Direct(direct) => direct.oauth2_expired().map(|expired| OAuth2State {
                username: None,
                expired,
                account: StoredAccount::default(),
            }),
        }
    }

    pub(crate) async fn refresh_oauth2_token(
        &mut self,
        http: &reqwest::Client,
        username: &str,
    ) -> Result<String> {
        match self {
            Self::Store(auth) => auth.refresh_oauth2_token(http, username).await,
            Self::Direct(direct) => direct.refresh_oauth2().await,
        }
    }
}

/// Schemes the active app stores, in preference order. An `OAuth2` token
/// stored without a name counts: a request that names no user is sent with
/// it when the app holds no named one.
fn stored_in_app(auth: &Auth, app_name: &str) -> Vec<WireScheme> {
    let store = &auth.token_store;
    WireScheme::ALL_BY_PREFERENCE
        .into_iter()
        .filter(|scheme| match scheme {
            WireScheme::OAuth2 => {
                store.get_first_oauth2_token_for_app(app_name).is_some()
                    || store.get_oauth2_token_unnamed_for_app(app_name).is_some()
            }
            WireScheme::OAuth1 => store.get_oauth1_tokens_for_app(app_name).is_some(),
            WireScheme::App => store.get_bearer_token_for_app(app_name).is_some(),
        })
        .collect()
}
