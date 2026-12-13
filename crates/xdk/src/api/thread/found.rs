//! What a thread's reads returned.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::api::response::types::{ApiError, Includes, Post, User};
use crate::error::Error;

/// What the reads returned, each post and each author once.
#[derive(Default)]
pub(super) struct Found {
    pub(super) posts: Vec<Post>,
    /// The posts X sent only because another referenced them.
    pub(super) included: HashMap<String, Post>,
    pub(super) users: Vec<User>,
    pub(super) errors: Vec<ApiError>,
    seen_posts: HashSet<String>,
    seen_users: HashSet<String>,
}

impl Found {
    pub(super) fn keep(
        &mut self,
        posts: impl IntoIterator<Item = Post>,
        includes: Option<Includes>,
        errors: Option<Vec<ApiError>>,
    ) {
        for post in posts {
            if self.seen_posts.insert(post.id.clone()) {
                self.posts.push(post);
            }
        }
        let includes = includes.unwrap_or_default();
        for post in includes.posts.into_iter().flatten() {
            self.included.entry(post.id.clone()).or_insert(post);
        }
        for user in includes.users.into_iter().flatten() {
            if self.seen_users.insert(user.id.clone()) {
                self.users.push(user);
            }
        }
        self.errors.extend(errors.into_iter().flatten());
    }
}

/// X's refusal of a post it was asked for, a 200 that carries `errors` and no
/// `data`; `None` for any other failure.
pub(super) fn refusal(error: &Error) -> Option<Vec<ApiError>> {
    let Error::Api {
        status: 200, body, ..
    } = error
    else {
        return None;
    };
    let mut body: Value = serde_json::from_str(body).ok()?;
    serde_json::from_value(body.get_mut("errors")?.take()).ok()
}
