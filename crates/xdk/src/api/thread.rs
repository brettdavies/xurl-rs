//! One conversation that has not been read: the post it is read from, how
//! many search pages to fetch, and the per-call options, read and assembled
//! into a reply tree by [`ThreadRead::send`].

use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;

use crate::api::auth_matrix::WireScheme;
use crate::api::pricing::RequestUnits;
use crate::error::{Error, Result};

use super::request::{AuthPreflight, Call, Client};
use super::response::types::{ApiResponse, Includes, Post, Thread, ThreadMeta};
use super::shortcuts::is_numeric_id;
use found::{Found, refusal};
use tree::{assemble, older_than_window};

mod found;
mod tree;

/// How many search pages a [`ThreadRead`] reads unless
/// [`ThreadRead::max_pages`] sets it.
pub const DEFAULT_THREAD_PAGES: u32 = 5;

/// The most search pages one read takes, far past any conversation's replies,
/// so that a quote's list of requests stays small under any cap.
const PAGE_LIMIT: u32 = 65_535;

impl Client {
    /// Starts a read of the conversation that `post`, an id or a post URL,
    /// belongs to; [`ThreadRead::send`] reads it and builds the reply tree.
    ///
    /// ```rust,no_run
    /// # async fn run(client: xdk::api::Client) -> xdk::Result<()> {
    /// let thread = client.thread("1346889436626259968").send().await?;
    /// for entry in &thread.data {
    ///     let indent = "  ".repeat(entry.depth as usize);
    ///     println!("{indent}{}", entry.post.text);
    /// }
    /// # Ok(()) }
    /// ```
    pub fn thread(&self, post: impl Into<String>) -> ThreadRead {
        ThreadRead {
            client: self.clone(),
            post: post.into(),
            max_pages: DEFAULT_THREAD_PAGES,
            authors: false,
            pagination_token: String::new(),
            auth_type: String::new(),
            username: String::new(),
            trace: false,
            headers: Vec::new(),
        }
    }
}

/// A conversation that has not been read.
///
/// X has no endpoint that returns a conversation, so sending this reads the
/// post, reads the conversation's root when the post is a reply, then pages
/// recent search for the replies, 100 to a page and newest first, up to
/// [`ThreadRead::max_pages`]. Replies older than 7 days are not found.
#[must_use = "a ThreadRead does nothing until it is sent"]
pub struct ThreadRead {
    client: Client,
    post: String,
    max_pages: u32,
    authors: bool,
    pagination_token: String,
    auth_type: String,
    username: String,
    trace: bool,
    headers: Vec<(String, String)>,
}

crate::assert_send_sync!(ThreadRead);

impl std::fmt::Debug for ThreadRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ThreadRead")
            .field("post", &self.post)
            .field("max_pages", &self.max_pages)
            .field("authors", &self.authors)
            .field("pagination_token", &self.pagination_token)
            .finish_non_exhaustive()
    }
}

impl ThreadRead {
    /// The most search pages to read; [`DEFAULT_THREAD_PAGES`] unless set,
    /// and held between 1 and 65,535. A thread the cap stops carries
    /// [`next_token`](super::response::types::ThreadMeta::next_token), and
    /// lacks its oldest replies, since search pages run newest first.
    pub fn max_pages(mut self, pages: u32) -> Self {
        self.max_pages = pages.clamp(1, PAGE_LIMIT);
        self
    }

    /// Whether to ask for each post's author, which X bills once per
    /// distinct author; off by default.
    pub fn authors(mut self, authors: bool) -> Self {
        self.authors = authors;
        self
    }

    /// The search page to start from, as an earlier thread's
    /// [`next_token`](super::response::types::ThreadMeta::next_token) names
    /// it.
    pub fn pagination_token(mut self, token: impl Into<String>) -> Self {
        self.pagination_token = token.into();
        self
    }

    /// Sends every request under `scheme` instead of the auto-detected one.
    pub fn auth(self, scheme: WireScheme) -> Self {
        self.auth_wire_unchecked(scheme.as_wire())
    }

    /// Sets the scheme from its wire string without validating it: an unknown
    /// string reaches scheme selection as typed, which is what
    /// `xr --auth <value>` relies on to report the user's own text back.
    /// Prefer [`ThreadRead::auth`].
    #[doc(hidden)]
    pub fn auth_wire_unchecked(mut self, scheme: impl Into<String>) -> Self {
        self.auth_type = scheme.into();
        self
    }

    /// Selects which stored `OAuth2` user a store-backed client sends as. A
    /// client built from credentials holds one user and ignores it.
    pub fn username(mut self, username: impl Into<String>) -> Self {
        self.username = username.into();
        self
    }

    /// Sends the `X-B3-Flags: 1` header on every request.
    pub fn trace(mut self, on: bool) -> Self {
        self.trace = on;
        self
    }

    /// Adds a request header to every request. One the client would set
    /// itself (`Authorization`, `User-Agent`, `Content-Type`, `X-B3-Flags`)
    /// is replaced by yours.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Reports the credential the thread's first request would be sent with,
    /// without sending it.
    ///
    /// # Errors
    ///
    /// Everything [`Client::auth_preflight`] returns.
    pub async fn auth_preflight(&self) -> Result<Option<AuthPreflight>> {
        self.post_call(&self.post).auth_preflight().await
    }

    /// What [`ThreadRead::send`] could bill at most, one entry for each
    /// request it could send: the post, its conversation's root, and every
    /// search page up to the cap. Sends nothing.
    ///
    /// # Errors
    ///
    /// What [`Call::quote`] returns.
    pub async fn quote(&self) -> Result<Vec<RequestUnits>> {
        let lookup = self.post_call(&self.post).quote().await?;
        // A page is priced by its size and expansions, so the post id stands
        // in for the root's, which only the first read would name.
        let page = self.replies_call(&self.post).quote().await?;
        let mut requests = vec![lookup.clone(), lookup];
        requests.extend((0..self.max_pages).map(|_| page.clone()));
        Ok(requests)
    }

    /// Reads the conversation and builds its reply tree.
    ///
    /// # Errors
    ///
    /// Everything [`Call::send`] returns, for the read of the given post
    /// alone: when that fails, nothing more is sent.
    ///
    /// A later request that fails ends the read and is not an error, so what
    /// was already read is kept:
    /// [`complete`](super::response::types::ThreadMeta::complete) is false and
    /// [`stopped_by`](super::response::types::ThreadMeta::stopped_by) names
    /// the failure. X's refusal of the conversation's root does not end the
    /// read; the thread carries it in
    /// [`errors`](super::response::types::Thread::errors).
    pub async fn send(self) -> Result<Thread> {
        let mut found = Found::default();
        let given = self.post_call(&self.post).send().await?;
        let given_post_id = given.data.id.clone();
        let root_id = given
            .data
            .conversation_id
            .clone()
            .filter(|id| is_numeric_id(id))
            .unwrap_or_else(|| given_post_id.clone());
        found.keep([given.data], given.includes, given.errors);
        let mut stopped = None;
        if root_id != given_post_id {
            match self.post_call(&root_id).send().await {
                Ok(root) => found.keep([root.data], root.includes, root.errors),
                Err(error) => match refusal(&error) {
                    Some(errors) => found.errors.extend(errors),
                    None => stopped = Some(error),
                },
            }
        }

        // Where the search continues from: a failed request leaves it naming
        // the page that was not read.
        let mut cursor = self.pagination_token.clone();
        let mut pages_fetched = 0;
        while stopped.is_none() {
            let page = self
                .replies_call(&root_id)
                .pagination_token(cursor.clone())
                .send()
                .await;
            match page {
                Ok(page) => {
                    pages_fetched += 1;
                    found.keep(page.data, page.includes, page.errors);
                    cursor = page
                        .meta
                        .and_then(|meta| meta.next_token)
                        .unwrap_or_default();
                    if cursor.is_empty() || pages_fetched >= self.max_pages {
                        break;
                    }
                }
                Err(error) => {
                    found.errors.extend(refusal(&error).into_iter().flatten());
                    stopped = Some(error);
                }
            }
        }
        let next_token = (!cursor.is_empty()).then_some(cursor);

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|since| i64::try_from(since.as_secs()).ok())
            .unwrap_or_default();
        let root_older_than_window = found
            .posts
            .iter()
            .find(|post| post.id == root_id)
            .and_then(|root| older_than_window(root.created_at.as_deref(), now));
        let total_posts = u64::try_from(found.posts.len()).unwrap_or(u64::MAX);
        let (data, orphans) = assemble(&root_id, found.posts, &found.included);
        let includes = (self.authors && !found.users.is_empty()).then(|| Includes {
            users: Some(found.users),
            ..Includes::default()
        });
        Ok(Thread {
            data,
            orphans,
            includes,
            errors: (!found.errors.is_empty()).then_some(found.errors),
            meta: ThreadMeta {
                conversation_id: root_id.clone(),
                root_id,
                given_post_id,
                total_posts,
                pages_fetched,
                complete: stopped.is_none() && next_token.is_none(),
                next_token,
                stopped_by: stopped.as_ref().map(|error| error.kind().to_string()),
                reset_at: match stopped {
                    Some(Error::Api { reset_at, .. }) => reset_at,
                    _ => None,
                },
                root_older_than_window,
            },
        })
    }

    fn post_call(&self, post_id: &str) -> Call<ApiResponse<Post>> {
        self.with_options(self.client.thread_post(post_id, self.authors))
    }

    fn replies_call(&self, conversation_id: &str) -> Call<ApiResponse<Vec<Post>>> {
        self.with_options(self.client.thread_replies(conversation_id, self.authors))
    }

    /// `call` with this read's options.
    fn with_options<T: DeserializeOwned>(&self, call: Call<T>) -> Call<T> {
        let call = call
            .auth_wire_unchecked(self.auth_type.clone())
            .username(self.username.clone())
            .trace(self.trace);
        self.headers
            .iter()
            .fold(call, |call, (name, value)| call.header(name, value))
    }
}
