//! Typed API response structs for X API v2 endpoints.
//!
//! Every response struct includes `#[serde(flatten)] extra: BTreeMap<String, Value>`
//! for forward compatibility — unknown API fields are captured during deserialization
//! and re-emitted during serialization.

mod articles;
mod bookmark_folders;
mod broadcasts;
mod calls;
mod communities;
mod dms;
mod drafts;
mod lists;
mod media;
mod news;
mod notes;
mod posts;
mod spaces;
mod stream_rules;
mod threads;
mod trends;
mod usage;
mod users;
mod webhooks;

pub use articles::*;
pub use bookmark_folders::*;
pub use broadcasts::*;
pub use calls::*;
pub use communities::*;
pub use dms::*;
pub use drafts::*;
pub use lists::*;
pub use media::*;
pub use news::*;
pub use notes::*;
pub use posts::*;
pub use spaces::*;
pub use stream_rules::*;
pub use threads::*;
pub use trends::*;
pub use usage::*;
pub use users::*;
pub use webhooks::*;

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

// ── Generic wrapper ─────────────────────────────────────────────────

/// Standard X API v2 response envelope.
///
/// Single-item endpoints use `ApiResponse<Post>`, list endpoints use
/// `ApiResponse<Vec<Post>>`. Serde handles both shapes transparently.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
#[schemars(
    description = "Standard X API v2 response envelope. `data` holds one object for single-item endpoints and an array for list endpoints."
)]
pub struct ApiResponse<T: Default> {
    /// Primary payload — a single object or a `Vec<T>` for list endpoints.
    #[schemars(description = "Primary payload: one object, or an array for list endpoints.")]
    pub data: T,
    /// Expanded objects referenced by `data` when the caller requested
    /// `expansions=...`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub includes: Option<Includes>,
    /// Pagination and result-count metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<ResponseMeta>,
    /// Partial errors returned alongside a 200 response.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<ApiError>>,
    /// Forward-compatibility bucket — captures unknown top-level fields so a
    /// new spec field round-trips through serialize/deserialize unchanged.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Expanded objects included alongside the primary data.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct Includes {
    /// User objects referenced by `author_id`, `sender_id`, etc.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<User>>,
    /// Post objects referenced by `referenced_posts`. Deserializing this type
    /// directly with serde also reads the legacy key `tweets`, and fails with
    /// serde's `duplicate field` error on an object carrying both spellings;
    /// responses read through this crate never hit that, because the legacy
    /// key is dropped first.
    #[serde(default, alias = "tweets", skip_serializing_if = "Option::is_none")]
    #[doc(alias = "tweets")]
    #[schemars(
        description = "Post objects referenced by `referenced_posts`. X may send this under its legacy name `tweets`; either name fills this field."
    )]
    pub posts: Option<Vec<Post>>,
    /// Forward-compatibility bucket — captures unknown include keys.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Pagination and result count metadata.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct ResponseMeta {
    /// Total items returned in `data` for list endpoints.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_count: Option<u64>,
    /// Opaque cursor for the next page; pass it back as the follow-up
    /// request's cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_token: Option<String>,
    /// Opaque cursor for the previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_token: Option<String>,
    /// Forward-compatibility bucket — captures unknown meta fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Partial error returned alongside valid data in 200 responses.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct ApiError {
    /// Short human-readable error description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Error category title (e.g. `"Not Found Error"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Longer human-readable detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// URI identifying the error type (problem-details style).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    /// Forward-compatibility bucket — captures unknown error fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

// ── Action confirmations ────────────────────────────────────────────

/// Confirmation for follow/unfollow actions.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct FollowingResult {
    /// Whether the target is now followed.
    pub following: bool,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Confirmation for delete actions.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct DeletedResult {
    /// Whether the resource was deleted.
    pub deleted: bool,
    /// Forward-compatibility bucket — captures unknown response fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

// ── Deserialization helper ──────────────────────────────────────────

/// Deserializes a `serde_json::Value` into `ApiResponse<T>`.
///
/// Guards against empty `{}` responses (the `send_request()` fallback for
/// non-JSON 2xx bodies) with a descriptive error instead of a cryptic
/// serde deserialization failure.
///
/// Keys X still sends in its legacy post vocabulary are read under the
/// names the spec uses now, at any depth: `edit_history_tweet_ids` arrives
/// as `edit_history_post_ids` with its value unchanged. When one object
/// carries both spellings, the current one is kept and the legacy one
/// dropped.
///
/// X answers a list with no results as `meta` with a `result_count` of zero
/// and no `data` key; a list type decodes that with an empty `data`.
///
/// # Errors
///
/// Returns `Error::Json` if the Value is an empty object, a string (the
/// transport's form for a body that was not JSON), or cannot be deserialized
/// into the target type.
pub fn deserialize_response<T: Default + serde::de::DeserializeOwned>(
    value: Value,
) -> crate::error::Result<ApiResponse<T>> {
    decode(value)
}

/// Decodes a response body into `T` with the empty-body and errors-only
/// checks of [`deserialize_response`], reading X's legacy post vocabulary
/// under the names the spec uses now.
pub(crate) fn decode<T: serde::de::DeserializeOwned>(mut value: Value) -> crate::error::Result<T> {
    if value.as_object().is_some_and(|m| m.is_empty()) {
        return Err(crate::error::Error::json(
            "empty response body — expected JSON with a \"data\" field",
        ));
    }
    if let Value::String(body) = &value {
        return Err(crate::error::Error::json(format!(
            "response body is not a JSON object — expected JSON with a \"data\" field, got: {body}"
        )));
    }
    // X answers a request it refuses with a 200 that carries `errors` and
    // no `data` (e.g., {"errors": [{"type": ".../resource-not-found", ...}]}).
    // That is X's refusal, classified by its problem type like any other.
    if let Some(obj) = value.as_object()
        && !obj.contains_key("data")
        && obj.contains_key("errors")
    {
        return Err(crate::error::Error::api(200, value.to_string()));
    }
    super::vocabulary::normalize(&mut value);
    if is_page_with_no_results(&value) {
        // Only a list type takes the empty array; a single item falls
        // through and reports the missing key.
        let mut page = value.clone();
        page["data"] = Value::Array(Vec::new());
        if let Ok(decoded) = serde_json::from_value(page) {
            return Ok(decoded);
        }
    }
    Ok(serde_json::from_value(value)?)
}

/// Whether `value` is X's answer for a list with no results: `meta` counting
/// zero and no `data` key.
fn is_page_with_no_results(value: &Value) -> bool {
    value.as_object().is_some_and(|body| {
        !body.contains_key("data")
            && body
                .get("meta")
                .and_then(|meta| meta.get("result_count"))
                .and_then(Value::as_u64)
                == Some(0)
    })
}

#[cfg(test)]
mod tests;
