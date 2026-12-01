//! Media: uploads, metadata, subtitles, processing, and analytics.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An uploaded image, video, or GIF, by media key.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct Media {
    /// Media key, two numbers joined by an underscore.
    pub media_key: String,
    /// `photo`, `video`, or `animated_gif`.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Where the image is served from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// A still image for a video or GIF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_image_url: Option<String>,
    /// The media's alt text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt_text: Option<String>,
    /// Width in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u64>,
    /// Height in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u64>,
    /// A video's length, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Public counts, such as a video's views, as X sends them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_metrics: Option<Value>,
    /// A video's renditions, as X sends them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variants: Option<Value>,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Video metrics for one uploaded media over a time window.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct MediaAnalytics {
    /// Media key.
    pub media_key: String,
    /// Moment the totals cover, when X names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    /// Clicks on the call-to-action link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cta_url_clicks: Option<u64>,
    /// Clicks on the call-to-action watch button.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cta_watch_clicks: Option<u64>,
    /// Plays started by a tap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_from_tap: Option<u64>,
    /// Views that reached a quarter of the video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback25: Option<u64>,
    /// Views that reached half of the video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback50: Option<u64>,
    /// Views that reached three quarters of the video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback75: Option<u64>,
    /// Views that reached the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback_complete: Option<u64>,
    /// Views that started playing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback_start: Option<u64>,
    /// Views of the video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_views: Option<u64>,
    /// Total time watched, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch_time_ms: Option<u64>,
    /// The metrics per bucket, one entry per granularity bucket. Each counter
    /// is a number, or the string X sent when it was not one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamped_metrics: Option<Vec<MediaAnalyticsBucket>>,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The video metrics for one bucket of a media analytics window.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct MediaAnalyticsBucket {
    /// Start of the bucket.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    /// The counters in the bucket, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metrics: Option<BTreeMap<String, Value>>,
}

/// Response from media upload INIT and FINALIZE steps.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct MediaUploadResponse {
    /// Media identifier — thread this into APPEND, FINALIZE, and STATUS calls.
    pub id: String,
    /// Stable media key surfaced once FINALIZE succeeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_key: Option<String>,
    /// Seconds until the upload session expires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_after_secs: Option<u64>,
    /// Server-side processing status for async media (video, GIF).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub processing_info: Option<MediaProcessingInfo>,
    /// Forward-compatibility bucket — captures unknown upload fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The metadata X holds for a media id after alt text is set on it.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
#[non_exhaustive]
pub struct MediaMetadataResult {
    /// The media id the metadata was attached to.
    pub id: String,
    /// The metadata now associated with the media, as X returns it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub associated_metadata: Option<Value>,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The subtitle tracks X holds for a video after one is added.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
#[non_exhaustive]
pub struct MediaSubtitlesResult {
    /// The media id of the video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The video's media category, in the form the subtitles endpoint
    /// takes (`AmplifyVideo`, `TweetVideo`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_category: Option<String>,
    /// The subtitle tracks now associated with the video, as X returns them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub associated_subtitles: Option<Value>,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Media processing status returned during upload polling.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct MediaProcessingInfo {
    /// Processing state — `"pending"`, `"in_progress"`, `"succeeded"`, `"failed"`.
    pub state: String,
    /// Recommended wait before polling again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_after_secs: Option<u64>,
    /// Server-reported processing progress (0..=100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_percent: Option<u64>,
    /// Error details when `state` is `"failed"` — opaque JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
    /// Forward-compatibility bucket — captures unknown status fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
