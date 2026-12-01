//! Bookmark folders and the posts in them.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A folder the authenticated user sorts bookmarks into.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct BookmarkFolder {
    /// Folder identifier.
    pub id: String,
    /// The folder's display name.
    pub name: String,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A post in a bookmark folder. X lists a folder's posts by id alone.
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct BookmarkFolderPost {
    /// Post identifier.
    pub id: String,
    /// Forward-compatibility bucket for fields the spec adds later.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
