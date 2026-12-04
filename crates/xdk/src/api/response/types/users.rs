//! Users and the actions on them.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A user object from the X API v2.
///
/// Required fields: `id`, `name`, `username`.
/// Optional fields depend on which `user.fields` the caller requests.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct User {
    /// User identifier (X API snowflake string).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Handle without the leading `@`.
    pub username: String,
    /// ISO-8601 account creation timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    /// Bio / profile description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Whether the account carries a verified badge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
    /// Profile image URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_image_url: Option<String>,
    /// Engagement counts (followers, following, posts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_metrics: Option<UserPublicMetrics>,
    /// Followers active on X in the last 24 hours. X returns it only for the
    /// authenticated user with account analytics enabled, omits it for an
    /// account with 50 or fewer followers, and estimates it from 20,000 up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_follower_count: Option<u64>,
    /// Forward-compatibility bucket — captures unknown user fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Public engagement metrics for a user.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct UserPublicMetrics {
    /// Follower count.
    #[serde(default)]
    pub followers_count: u64,
    /// Following count.
    #[serde(default)]
    pub following_count: u64,
    /// Post count for the user. X sends this key as `tweet_count`; the
    /// 2.168 spec names it `post_count`. Deserializing this type directly
    /// with serde reads either key, and fails with serde's `duplicate field`
    /// error on an object carrying both; responses read through this crate
    /// never hit that, because `tweet_count` is dropped first.
    #[serde(default, alias = "tweet_count")]
    #[doc(alias = "tweet_count")]
    #[schemars(
        description = "Post count for the user. X sends this under its legacy name `tweet_count`; either name fills this field."
    )]
    pub post_count: u64,
    /// Number of public lists the user is on.
    #[serde(default)]
    pub listed_count: u64,
    /// Forward-compatibility bucket — captures unknown metric fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Confirmation for block/unblock actions.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct BlockingResult {
    /// Whether the target is now blocked.
    pub blocking: bool,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Confirmation for mute/unmute actions.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct MutingResult {
    /// Whether the target is now muted.
    pub muting: bool,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
