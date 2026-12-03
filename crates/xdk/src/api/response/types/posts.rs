//! Posts, their counts and analytics, and the actions on them.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A post object from the X API v2.
///
/// Required fields: `id`, `text` (always present in API responses).
/// Optional fields depend on which `post.fields` the caller requests.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct Post {
    /// Post identifier (X API snowflake string).
    pub id: String,
    /// Post body text.
    pub text: String,
    /// ISO-8601 timestamp the post was created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    /// Author's user ID; resolve via `includes.users` when expanded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_id: Option<String>,
    /// Root post ID of the conversation thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    /// User ID this post replies to, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_reply_to_user_id: Option<String>,
    /// Engagement counts (likes, replies, reposts, etc).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_metrics: Option<PostPublicMetrics>,
    /// Posts this one references (reply, quote, repost). Deserializing this
    /// type directly with serde also reads the legacy key `referenced_tweets`,
    /// and fails with serde's `duplicate field` error on an object carrying
    /// both spellings; responses read through this crate never hit that,
    /// because the legacy key is dropped first.
    #[serde(
        default,
        alias = "referenced_tweets",
        skip_serializing_if = "Option::is_none"
    )]
    #[doc(alias = "referenced_tweets")]
    #[schemars(
        description = "Posts this one references (reply, quote, repost). X may send this under its legacy name `referenced_tweets`; either name fills this field."
    )]
    pub referenced_posts: Option<Vec<ReferencedPost>>,
    /// Parsed entities (URLs, mentions, hashtags) — opaque JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entities: Option<Value>,
    /// Media / poll attachment references — opaque JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Value>,
    /// Forward-compatibility bucket — captures unknown post fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Public engagement metrics for a post.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct PostPublicMetrics {
    /// Repost count. Deserializing this type directly with serde also reads
    /// the legacy key `retweet_count`, and fails with serde's `duplicate
    /// field` error on an object carrying both spellings; responses read
    /// through this crate never hit that, because the legacy key is dropped
    /// first.
    #[serde(default, alias = "retweet_count")]
    #[doc(alias = "retweet_count")]
    #[schemars(
        description = "Repost count. X may send this under its legacy name `retweet_count`; either name fills this field."
    )]
    pub repost_count: u64,
    /// Reply count.
    #[serde(default)]
    pub reply_count: u64,
    /// Like count.
    #[serde(default)]
    pub like_count: u64,
    /// Quote-post count.
    #[serde(default)]
    pub quote_count: u64,
    /// Bookmark count.
    #[serde(default)]
    pub bookmark_count: u64,
    /// View count.
    #[serde(default)]
    pub impression_count: u64,
    /// Forward-compatibility bucket — captures unknown metric fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A referenced post (reply-to, quote, repost).
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct ReferencedPost {
    /// Referenced post identifier.
    pub id: String,
    /// Reference kind — `"replied_to"`, `"quoted"`, or `"retweeted"`.
    pub r#type: String,
    /// Forward-compatibility bucket — captures unknown reference fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// How many posts matched a query in one time bucket.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct PostCount {
    /// Start of the bucket (inclusive), RFC 3339.
    pub start: String,
    /// End of the bucket (exclusive), RFC 3339.
    pub end: String,
    /// Posts in the bucket. X sends this as `tweet_count`, while the
    /// spec names it `post_count`; either key fills this field.
    #[serde(alias = "tweet_count")]
    #[doc(alias = "tweet_count")]
    #[schemars(
        description = "Posts in the bucket. X sends this under its legacy name `tweet_count`; either name fills this field."
    )]
    pub post_count: u64,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Impressions and engagement for one of the caller's posts over a time
/// window, under the names the spec gives them.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct PostAnalytics {
    /// Post ID.
    pub id: String,
    /// Moment the totals cover, when X names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    /// The totals over the window.
    #[serde(flatten)]
    pub metrics: AnalyticsMetrics,
    /// The metrics per bucket, one entry per granularity bucket.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamped_metrics: Option<Vec<AnalyticsBucket>>,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The metrics for one bucket of a post's analytics window.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct AnalyticsBucket {
    /// Start of the bucket, as an ISO 8601 date-time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    /// The counts in the bucket.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metrics: Option<AnalyticsMetrics>,
}

/// Engagement counts for a post; X sends only the ones it has.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct AnalyticsMetrics {
    /// App install attempts from the post.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_install_attempts: Option<u64>,
    /// App opens from the post.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_opens: Option<u64>,
    /// Times the post was bookmarked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bookmarks: Option<u64>,
    /// Times the post's details were expanded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_expands: Option<u64>,
    /// Times the post was shared by email.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_tweet: Option<u64>,
    /// Engagements of any kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engagements: Option<u64>,
    /// Follows gained from the post.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<u64>,
    /// Clicks on the post's hashtags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hashtag_clicks: Option<u64>,
    /// Times the post was seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impressions: Option<u64>,
    /// Likes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub likes: Option<u64>,
    /// Views of the post's media.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_views: Option<u64>,
    /// Clicks on the post's permalink.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permalink_clicks: Option<u64>,
    /// Quotes of the post.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_tweets: Option<u64>,
    /// Replies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replies: Option<u64>,
    /// Reposts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retweets: Option<u64>,
    /// Shares.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shares: Option<u64>,
    /// Unfollows after the post.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unfollows: Option<u64>,
    /// Likes withdrawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlikes: Option<u64>,
    /// Clicks on the post's links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_clicks: Option<u64>,
    /// Clicks on the author's profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_profile_clicks: Option<u64>,
}

/// Confirmation for like/unlike actions.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct LikedResult {
    /// Whether the target is now liked.
    pub liked: bool,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Confirmation for hiding or showing a reply.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct HiddenResult {
    /// Whether the reply is now hidden.
    pub hidden: bool,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Confirmation for repost/unrepost actions.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct RepostedResult {
    /// Whether the target is now reposted.
    pub retweeted: bool,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Confirmation for bookmark/unbookmark actions.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct BookmarkedResult {
    /// Whether the target is now bookmarked.
    pub bookmarked: bool,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
