//! What a [`Client`]'s requests bill: recorded once answered, or quoted
//! before they are sent.

use serde_json::Value;

use crate::api::auth_matrix::Endpoint;
use crate::api::request::{Client, RequestOptions, RequestTarget};
use crate::error::{Error, Result};

use super::log::{Answer, RequestUnits};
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
        let own_data = self.reads_own_data(options, target.user.as_deref()).await;
        Ok(quote_units(method, target, &options.data, own_data))
    }

    /// The quote of a request to `endpoint` that sends no body or query.
    pub(crate) fn quote_endpoint(&self, endpoint: Endpoint) -> RequestUnits {
        let target = RequestTarget::Template {
            path: endpoint.path.to_string(),
            path_params: std::collections::HashMap::new(),
            query: Vec::new(),
        };
        let target = Target::of(endpoint.method, &target, self.base_url());
        quote_units(endpoint.method, target, "", false)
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
        let own_data = succeeded && self.reads_own_data(options, target.user.as_deref()).await;
        log.record(
            method,
            target,
            &options.data,
            own_data,
            &Answer { succeeded, body },
        );
    }

    /// Whether `user` is the id the request's stored credential belongs to.
    async fn reads_own_data(&self, options: &RequestOptions, user: Option<&str>) -> bool {
        let Some(user) = user else {
            return false;
        };
        matches!(
            self.stored_credential(options).await,
            Ok(Some(credential)) if credential.user_id.as_deref() == Some(user)
        )
    }
}
