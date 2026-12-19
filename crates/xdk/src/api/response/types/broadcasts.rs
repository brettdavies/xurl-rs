//! Broadcasts, their chat, and their stream sources.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::auth::credentials::REDACTED;

/// A live broadcast on X.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct Broadcast {
    /// Broadcast ID.
    pub id: String,
    /// The broadcast's id on Periscope's side, when it differs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broadcast_id: Option<String>,
    /// The broadcast's title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Where the broadcast is, such as `RUNNING` or `ENDED`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// The stream source the broadcast takes video from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    /// When the broadcast was scheduled to start, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_start_ms: Option<String>,
    /// When the broadcast was scheduled to end, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_end_ms: Option<String>,
    /// When the broadcast started, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<String>,
    /// When the broadcast ended, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<String>,
    /// The link to watch the broadcast.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share_url: Option<String>,
    /// How many people are watching now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_watching: Option<String>,
    /// How many people have watched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_watched: Option<String>,
    /// The post that carries the broadcast.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tweet_id: Option<String>,
    /// The id of the account that broadcasts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twitter_user_id: Option<String>,
    /// Whether the broadcast can be watched after it ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_for_replay: Option<bool>,
    /// Who can chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_option: Option<i64>,
    /// When the broadcast was created, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at_ms: Option<String>,
    /// When the broadcast last changed, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_ms: Option<String>,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// What X answers a changed broadcast with.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct BroadcastUpdated {
    /// Broadcast ID.
    pub id: String,
    /// Broadcast ID, the same as `id`.
    pub broadcast_id: String,
    /// Where the broadcast is, such as `RUNNING` or `ENDED`.
    pub state: String,
    /// The link to watch the broadcast.
    pub share_url: String,
    /// The broadcast's title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Who can chat: 0 default, 1 chat off, 2 everyone, 3 verified accounts,
    /// 4 accounts the host follows, 5 the host's subscribers, 6 accounts
    /// followed by an account the host follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_option: Option<i64>,
    /// The broadcast's live category, absent when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_category_id: Option<String>,
    /// The broadcast's language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The broadcast's media key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_key: Option<String>,
    /// When the broadcast started, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<String>,
    /// The post that carries the broadcast.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tweet_id: Option<String>,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// What X answers an ended broadcast with.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct BroadcastEnded {
    /// Broadcast ID.
    pub id: String,
    /// The broadcast's state, always `ENDED`.
    pub state: String,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A broadcast scheduled to start later.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct ScheduledBroadcast {
    /// Scheduled broadcast ID.
    pub scheduled_broadcast_id: String,
    /// The broadcast the schedule becomes once it goes live.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broadcast_id: Option<String>,
    /// The broadcast's title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What the broadcast is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Where the schedule is, such as `Scheduled`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// The stream source the broadcast takes video from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    /// When the broadcast starts, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_start_ms: Option<String>,
    /// When the broadcast ends, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_end_ms: Option<String>,
    /// Whether the broadcast can be watched after it ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_for_replay: Option<bool>,
    /// Whether the broadcast waits for `go live` rather than starting on time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_publish: Option<bool>,
    /// Who can chat, as X's numeric string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_option: Option<String>,
    /// The broadcast's locale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// The media shown before the broadcast starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_media_id: Option<String>,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A message in a broadcast's chat.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct BroadcastChatMessage {
    /// Message ID, which X also uses as its timestamp.
    pub id: String,
    /// The message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The id of the account that wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_id: Option<String>,
    /// The handle of the account that wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_username: Option<String>,
    /// The display name of the account that wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_name: Option<String>,
    /// The broadcast the chat belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broadcast_id: Option<String>,
    /// When the message was sent, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at_ms: Option<String>,
    /// The message this one replies to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Confirmation that a message reached a broadcast's chat.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct ChatSentResult {
    /// Whether the message was sent.
    pub success: bool,
    /// The message's id, which X also uses as its timestamp.
    pub timestamp: String,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Whether a user is muted in a broadcast's chat, as muting and unmuting
/// each answer.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct ChatMutedResult {
    /// Whether the user is muted once the request has been served.
    pub muted: bool,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A user muted in every chat of the authenticated user's broadcasts.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct ChatMute {
    /// The muted user's id; `includes.users` carries the user when the
    /// request expands it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// When a timed mute ends, in milliseconds since the Unix epoch, as a
    /// decimal string. Absent for a mute with no end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_at_ms: Option<String>,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The moderator set after a broadcast chat moderator is added or removed.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct ChatModeratorsResult {
    /// Ids of every user who moderates the account's broadcast chats.
    pub moderator_user_ids: Vec<String>,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A user invited to co-host one of the caller's broadcasts. A removed
/// co-host is not listed.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct BroadcastCohost {
    /// The co-host's user id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// `invited` until the user accepts the invite, then `accepted`. Only an
    /// accepted co-host can go on air.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// Whether the co-host is on air; before the broadcast starts, whether
    /// they go on air when it starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_air: Option<bool>,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Whether a user is invited to co-host a broadcast.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct CohostInvitedResult {
    /// Whether the user is invited.
    pub invited: bool,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Whether a broadcast co-host is on air after it was put on or taken off.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct CohostOnAirResult {
    /// Whether the co-host is on air after the change.
    pub on_air: bool,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

// ── Broadcast stream sources ────────────────────────────────────────

/// A persistent RTMP and RTMPS ingest point for the account's broadcasts,
/// as `/2/sources` lists, reads, and renames one. It carries no stream key. The
/// answer to creating a source does, and `GET /2/sources/{id}/stream_key` reads
/// it again.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct StreamSource {
    /// Source identifier, 19 decimal digits: the `source_id` a broadcast
    /// binds to. It is not a credential.
    pub id: String,
    /// The label the account gave the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Ingest region, an AWS region name such as `us-east-1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// RTMP ingest URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtmp_url: Option<String>,
    /// RTMPS ingest URL, on port 443.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtmps_url: Option<String>,
    /// Whether an encoder is sending video to the source now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_stream_active: Option<bool>,
    /// When the source was created, in milliseconds since the Unix epoch,
    /// as a decimal string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at_ms: Option<String>,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// What X answers a new stream source with: the source and its stream key,
/// which no list, read, or rename of the source carries.
#[derive(Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct StreamSourceCreated {
    /// Source identifier, 19 decimal digits: the `source_id` a broadcast
    /// binds to. It is not a credential.
    pub id: String,
    /// The stream key an encoder sends, so whoever holds it can stream to
    /// the source.
    pub stream_key: String,
    /// The label the account gave the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Ingest region, an AWS region name such as `us-east-1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// RTMP ingest URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtmp_url: Option<String>,
    /// RTMPS ingest URL, on port 443.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtmps_url: Option<String>,
    /// Whether an encoder is sending video to the source now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_stream_active: Option<bool>,
    /// When the source was created, in milliseconds since the Unix epoch,
    /// as a decimal string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at_ms: Option<String>,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Prints `stream_key` as redacted, because it is a credential.
impl std::fmt::Debug for StreamSourceCreated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Every field is named, so one added to the struct fails to compile
        // here until it is printed or redacted.
        let Self {
            id,
            stream_key: _,
            name,
            region,
            rtmp_url,
            rtmps_url,
            is_stream_active,
            created_at_ms,
            extra,
        } = self;
        f.debug_struct("StreamSourceCreated")
            .field("id", id)
            .field("stream_key", &REDACTED)
            .field("name", name)
            .field("region", region)
            .field("rtmp_url", rtmp_url)
            .field("rtmps_url", rtmps_url)
            .field("is_stream_active", is_stream_active)
            .field("created_at_ms", created_at_ms)
            .field("extra", extra)
            .finish()
    }
}

/// What X answers a request for a stream source's key with. The key is a
/// credential: whoever holds it can stream to the source.
#[derive(Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct StreamSourceKey {
    /// Source identifier, 19 decimal digits: the `source_id` a broadcast
    /// binds to. It is not a credential.
    pub id: String,
    /// The stream key an encoder sends, so whoever holds it can stream to
    /// the source.
    pub stream_key: String,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Prints `stream_key` as redacted, because it is a credential.
impl std::fmt::Debug for StreamSourceKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Every field is named, so one added to the struct fails to compile
        // here until it is printed or redacted.
        let Self {
            id,
            stream_key: _,
            extra,
        } = self;
        f.debug_struct("StreamSourceKey")
            .field("id", id)
            .field("stream_key", &REDACTED)
            .field("extra", extra)
            .finish()
    }
}

/// What X answers a deleted stream source with.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct StreamSourceDeleted {
    /// Whether the source was deleted.
    pub deleted: bool,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The ingest region nearest the server that answered, which a new stream
/// source takes as its `region`. X sends it with no `data` envelope.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct IngestRegion {
    /// An AWS region name, such as `us-east-1`.
    pub region: String,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
