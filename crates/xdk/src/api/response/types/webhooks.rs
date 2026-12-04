//! Webhooks, Account Activity subscriptions, and filtered-stream links.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A webhook registered with X.
///
/// Every field is optional because the spec requires none of them on a
/// listed webhook; a newly registered one carries all four.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct Webhook {
    /// Webhook identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The URL X delivers events to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Whether the URL answered X's most recent CRC check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid: Option<bool>,
    /// When the webhook was registered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The outcome of asking X to send its CRC check to a webhook again.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct WebhookValidation {
    /// Whether the webhook's URL answered the check.
    pub valid: bool,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A job that delivers a past window of events to a webhook again.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct WebhookReplayJob {
    /// Replay job identifier.
    pub job_id: String,
    /// When the job was created.
    pub created_at: String,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// How many Account Activity subscriptions the app holds and may hold.
///
/// Every field is optional because the spec requires none, and each count is
/// a string-encoded integer, as X sends it.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct AccountActivitySubscriptionCount {
    /// The account the app's subscription allowance belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_name: Option<String>,
    /// How many subscriptions the app may hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provisioned_count: Option<String>,
    /// How many subscriptions to all of an account's activity the app holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscriptions_count_all: Option<String>,
    /// How many subscriptions to direct messages alone the app holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscriptions_count_direct_messages: Option<String>,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Whether an account's activity is subscribed to a webhook, as the
/// subscribe, check, and unsubscribe endpoints each answer.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct SubscribedResult {
    /// Whether the account is subscribed once the request has been served.
    pub subscribed: bool,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The accounts whose activity a webhook receives.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct AccountActivitySubscriptions {
    /// The app the webhook belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_id: Option<String>,
    /// The webhook the subscriptions deliver to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook_id: Option<String>,
    /// That webhook's URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook_url: Option<String>,
    /// One entry per subscribed account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscriptions: Option<Vec<AccountActivitySubscription>>,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// One account subscribed to a webhook.
///
/// The spec closes this object to further properties, so `user_id` is the
/// only key it carries.
// A closed object has nothing for a forward-compatibility bucket to capture.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct AccountActivitySubscription {
    /// The subscribed account's user id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}

/// A link that delivers the app's filtered stream to a webhook.
///
/// Every field is optional because the spec requires none.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct WebhookStreamLink {
    /// The app the link belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_id: Option<String>,
    /// The user the app's stream access belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub business_user_id: Option<String>,
    /// The stream instance the link delivers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<String>,
    /// The webhook the stream delivers to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook_id: Option<String>,
    /// The fields each delivered post carries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<String>>,
    /// When the link was created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Confirmation that the filtered stream is linked to a webhook.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct ProvisionedResult {
    /// Whether the link is in place.
    pub provisioned: bool,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
