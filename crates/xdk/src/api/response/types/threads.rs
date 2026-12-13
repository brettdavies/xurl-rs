//! A conversation as a reply tree.
//!
//! [`Client::thread`](crate::api::Client::thread) builds these from several
//! reads, since X has no endpoint that returns a conversation. They are not
//! X's own shapes, so none keeps an `extra` bucket; each [`Post`] inside
//! keeps its own.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{ApiError, Includes, Post};

/// A conversation as a reply tree, rooted at the conversation's first post.
///
/// Every post the reads returned appears exactly once: in [`Thread::data`],
/// or in one of [`Thread::orphans`]. Replies come from recent search, which
/// reaches back 7 days.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
#[non_exhaustive]
pub struct Thread {
    /// The root and every reply reachable from it, depth first, the replies
    /// to one post oldest first. Empty when X did not return the root.
    pub data: Vec<ThreadPost>,
    /// The replies cut off from the root, each heading a subtree of its own.
    pub orphans: Vec<ThreadOrphan>,
    /// The authors, when the thread asked for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub includes: Option<Includes>,
    /// Partial errors X sent beside the posts, its refusal of the root, and
    /// its refusal of a search page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<ApiError>>,
    /// Which conversation this is and how much of it was read.
    pub meta: ThreadMeta,
}

/// One post of a thread and how deep it sits below the head of its tree.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
#[non_exhaustive]
pub struct ThreadPost {
    /// 0 for the root and for the head of an orphan subtree, and one more for
    /// each reply below.
    pub depth: u32,
    /// The post, its fields beside `depth`.
    #[serde(flatten)]
    pub post: Post,
}

/// A reply whose parent is not among the posts read, with the replies below
/// it.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
#[non_exhaustive]
pub struct ThreadOrphan {
    /// The id of the post the head replies to, when it names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// That parent, when X sent it as an included post and not as one of the
    /// conversation's posts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Post>,
    /// The head and the replies below it, depth first.
    pub data: Vec<ThreadPost>,
}

/// Which conversation a [`Thread`] holds and how much of it was read.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
#[non_exhaustive]
pub struct ThreadMeta {
    /// The conversation's id, which X takes from its first post.
    pub conversation_id: String,
    /// The id of the post the tree is rooted at.
    pub root_id: String,
    /// The id of the post the thread was asked for.
    pub given_post_id: String,
    /// How many posts the thread holds, the tree's and the orphans'.
    pub total_posts: u64,
    /// How many search pages were read.
    pub pages_fetched: u32,
    /// Whether the search ran out of pages: `false` when the page cap or a
    /// failed request stopped the read.
    pub complete: bool,
    /// Where to continue from: the page after the last one the cap allowed, or
    /// the page a failed request left unread. Absent when the search ran out
    /// of pages, and when the unread page is the first and takes no token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_token: Option<String>,
    /// Why the read stopped early, when a request after the given post's
    /// failed, as [`Error::kind`](crate::error::Error::kind) names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_by: Option<String>,
    /// When the rate-limit window resets, in seconds since the Unix epoch,
    /// when the request that failed was a 429 that named it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_at: Option<u64>,
    /// Whether the root is older than the 7 days recent search reaches, so
    /// that older replies are missing. Absent when the root's creation time
    /// is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_older_than_window: Option<bool>,
}
