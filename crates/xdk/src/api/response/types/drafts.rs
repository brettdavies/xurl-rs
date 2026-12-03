//! Post drafts.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The media a draft carries.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct PostDraftMedia {
    /// Media IDs attached to the post, in order.
    pub media_ids: Vec<String>,
    /// IDs of the users tagged in any of the media.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tagged_user_ids: Option<Vec<String>>,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The post a draft replies to.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct PostDraftReply {
    /// The ID of the post the draft replies to.
    pub in_reply_to_tweet_id: String,
    /// IDs of the users the reply does not mention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_reply_user_ids: Option<Vec<String>>,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A post after the first in a draft thread.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct PostDraftThreadPost {
    /// The text of the post; empty when it only has media.
    pub text: String,
    /// Media attached to the post.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<PostDraftMedia>,
    /// The ID of the post this post quotes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_tweet_id: Option<String>,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A post draft saved to the caller's account.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct PostDraft {
    /// Draft ID.
    pub id: String,
    /// The text of the draft; empty for a draft that only has media.
    pub text: String,
    /// When the draft was saved (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    /// When the draft last changed (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    /// Media attached to the post.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<PostDraftMedia>,
    /// Present when the draft is a reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<PostDraftReply>,
    /// The ID of the post the draft quotes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_tweet_id: Option<String>,
    /// For a draft that is a thread, the posts after the first, in order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<Vec<PostDraftThreadPost>>,
    /// Whether the draft discloses AI-generated media.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_with_ai: Option<bool>,
    /// Whether the draft discloses a paid partnership.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_partnership: Option<bool>,
    /// Parts of the draft the other fields do not carry, such as
    /// `text_formatting` or `inline_media`. Present only when the draft
    /// holds more than is listed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsupported_content: Option<Vec<String>>,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// What X answers when a post draft is saved.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct PostDraftCreated {
    /// Draft ID.
    pub id: String,
    /// The text of the saved draft.
    pub text: String,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
