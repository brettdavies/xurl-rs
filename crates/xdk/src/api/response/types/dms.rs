//! Direct messages.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A direct message event from the X API v2.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct DmEvent {
    /// Event identifier.
    pub id: String,
    /// Message body, for text events.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Event kind (e.g. `"MessageCreate"`, `"ParticipantsJoin"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_type: Option<String>,
    /// ISO-8601 timestamp the event occurred.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    /// Conversation the event belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_conversation_id: Option<String>,
    /// Sender's user ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_id: Option<String>,
    /// Forward-compatibility bucket — captures unknown event fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Confirmation that a direct message was sent: the conversation it landed
/// in and the event it created, which is all the send endpoint returns.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct DmSentResult {
    /// The conversation the message was sent to.
    pub dm_conversation_id: String,
    /// The id of the created DM event.
    pub dm_event_id: String,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Whether a user's direct messages are blocked, as the block and unblock
/// endpoints each answer.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct DmBlockResult {
    /// Whether the user is blocked from sending you direct messages once the
    /// request has been served.
    pub blocked: bool,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
