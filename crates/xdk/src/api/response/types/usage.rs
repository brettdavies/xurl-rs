//! API usage and credits.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// API usage data from the /2/usage/tweets endpoint.
///
/// All fields are optional because the shape varies based on query params
/// and the data is deeply nested with mixed types (strings for numbers).
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct UsageData {
    /// Project post cap (string-encoded integer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_cap: Option<String>,
    /// Project identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    /// Project post usage so far this period (string-encoded integer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_usage: Option<String>,
    /// Day of month the cap resets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap_reset_day: Option<u64>,
    /// Per-day project usage breakdown — opaque JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_project_usage: Option<Value>,
    /// Per-day client-app usage breakdown — opaque JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_client_app_usage: Option<Value>,
    /// Forward-compatibility bucket — captures unknown usage fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Credits-based usage for the project, from `GET /2/usage/credits`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct UsageCreditsData {
    /// Remaining free credit balance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_balance: Option<f64>,
    /// Free credit grants applied to the project, opaque JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_grants: Option<Value>,
    /// Remaining prepaid credit balance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepaid_balance: Option<f64>,
    /// Total remaining credit balance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_balance: Option<f64>,
    /// Forward-compatibility bucket — captures unknown credits fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
