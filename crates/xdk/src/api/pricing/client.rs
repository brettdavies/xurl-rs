//! What a [`Client`]'s requests bill: recorded once answered, or quoted
//! before they are sent.

use serde_json::Value;

use crate::api::auth_matrix::{Endpoint, endpoints};
use crate::api::request::{Client, RequestOptions, RequestTarget};
use crate::error::{Error, Result};
use crate::store::AppOwner;

use super::log::{Answer, OwnData, RequestUnits, UnconfirmedOwner, UnconfirmedReason};
use super::quote::quote_units;
use super::target::Target;

impl Client {
    /// What sending `options` would bill, without sending it: exact for a
    /// write, and the most a read could return.
    ///
    /// # Errors
    ///
    /// The errors a send returns before it reaches the network: an invalid
    /// method or URL, or a path parameter the template lacks.
    pub async fn quote(&self, options: &RequestOptions) -> Result<RequestUnits> {
        let method = options.method.to_uppercase();
        let method = if method.is_empty() { "GET" } else { &method };
        reqwest::Method::from_bytes(method.as_bytes())
            .map_err(|_| Error::InvalidMethod(method.to_string()))?;
        self.build_url_public(&options.target)?;
        let target = Target::of(method, &options.target, self.base_url());
        let own_data = self.own_data(options, target.user.as_deref()).await;
        Ok(quote_units(method, target, &options.data, own_data))
    }

    /// The quote of a request to `endpoint` that sends no body or query.
    pub(crate) fn quote_endpoint(&self, endpoint: Endpoint) -> RequestUnits {
        let target = Target::of(endpoint.method, &bare(endpoint), self.base_url());
        quote_units(endpoint.method, target, "", OwnData::No)
    }

    /// Records what an answered request billed, when the client was handed a
    /// log.
    pub(crate) async fn record_units(
        &self,
        method: &str,
        options: &RequestOptions,
        succeeded: bool,
        body: Option<&Value>,
    ) {
        let Some(log) = self.request_log() else {
            return;
        };
        let target = Target::of(method, &options.target, self.base_url());
        let user = target.user.as_deref().filter(|_| succeeded);
        let own_data = self.own_data(options, user).await;
        log.record(
            method,
            target,
            &options.data,
            own_data,
            &Answer { succeeded, body },
        );
    }

    /// Whose data a read under `/2/users/{user}/` returns, from the request's
    /// stored credential and the record of its developer app's owner.
    async fn own_data(&self, options: &RequestOptions, user: Option<&str>) -> OwnData {
        let Some(user) = user else {
            return OwnData::No;
        };
        let Ok(Some(credential)) = self.stored_credential(options).await else {
            return OwnData::No;
        };
        if credential.user_id.as_deref() != Some(user) {
            return OwnData::No;
        }
        let reason = match credential.app_owner {
            AppOwner::Confirmed => return OwnData::Owned,
            AppOwner::Unknown => UnconfirmedReason::OwnerUnknown,
            AppOwner::Another => UnconfirmedReason::NotOwner,
        };
        let me = RequestOptions {
            target: bare(endpoints::GET_ME),
            ..RequestOptions::default()
        };
        let me_resolves = matches!(
            self.stored_credential(&me).await,
            Ok(Some(me)) if me.user_id.as_deref() == Some(user)
        );
        OwnData::Unconfirmed(UnconfirmedOwner {
            reason,
            app: credential.app,
            account_id: user.to_string(),
            account_username: credential.account_username,
            me_resolves,
        })
    }
}

/// The target of `endpoint` with no path parameter and no query.
fn bare(endpoint: Endpoint) -> RequestTarget {
    RequestTarget::Template {
        path: endpoint.path.to_string(),
        path_params: std::collections::HashMap::new(),
        query: Vec::new(),
    }
}
