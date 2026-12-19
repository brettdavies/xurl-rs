//! Which row of X's pricing page each declared endpoint bills.
//!
//! X publishes no mapping from endpoints to rows, so where two rows plausibly
//! apply the endpoint takes the dearer one, and where none does it is
//! [`Bills::Nothing`]: an estimate then says the request is unpriced.

use crate::api::auth_matrix::{Endpoint, endpoints as e};

use super::card::RateUnit;

const POSTS: &str = "Posts: Read";
const USERS: &str = "User: Read";
const MEDIA: &str = "Media: Read";
const POLLS: &str = "Poll: Read";
const PLACES: &str = "Place: Read";
const FOLLOWS: &str = "Following/Followers: Read";
const MUTES: &str = "Mute: Read";
const BLOCKS: &str = "Block: Read";
const LISTS: &str = "List: Read";
const SPACES: &str = "Space: Read";
const COMMUNITIES: &str = "Community: Read";
const NOTES: &str = "Note: Read";
const DM_EVENTS: &str = "DM Event: Read";
const COUNTS: &str = "Counts: Recent";
const TRENDS: &str = "Trends";
const CONTENT: &str = "Content: Manage";
const POST_CREATE: &str = "Post: Create";
const POST_WITH_URL: &str = "Post: Create (with URL)";
const POST_SUMMONED: &str = "Post: Create (summoned)";
const LIST_CREATE: &str = "List: Create";
const LIST_MANAGE: &str = "List: Manage";
const USER_ACTION: &str = "User Interaction: Create";
const UNDO: &str = "Interaction: Delete";
const BOOKMARK: &str = "Bookmark";
const UNMUTE: &str = "Mute: Delete";
const DM_CREATE: &str = "DM Interaction: Create";
const PRIVACY: &str = "Privacy: Update";
const MEDIA_METADATA: &str = "Media Metadata";

/// The reads whose expanded objects X bills at the owned rate along with their
/// data, when the signed-in account owns the developer app (X staff,
/// devcommunity.x.com topic 279443). The pricing page states no such rule, so
/// no rate card carries it.
const OWNED_INCLUDES: [Endpoint; 3] = [e::GET_USER_POSTS, e::GET_MENTIONS, e::GET_LIKED_POSTS];

/// Whether `endpoint`'s expanded objects take the owned rate when its data
/// does.
pub(super) fn includes_take_owned_rate(endpoint: &str) -> bool {
    OWNED_INCLUDES.iter().any(|owned| owned.path == endpoint)
}

/// The reads whose expanded objects take the owned rate.
// The coverage walk in `tests/all/pricing_coverage.rs` holds each to the
// card's Owned Reads.
#[doc(hidden)]
#[must_use]
pub fn owned_include_endpoints() -> &'static [Endpoint] {
    &OWNED_INCLUDES
}

/// The rows the owned price is compared with in `xr`'s sign-in question.
#[doc(hidden)]
#[must_use]
pub fn owned_comparison_rows() -> [&'static str; 2] {
    [POSTS, USERS]
}

/// What one endpoint bills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Bills {
    /// One unit of the row per request.
    Request(&'static str),
    /// One unit per resource the request names.
    Lookup(&'static str),
    /// One unit per resource a list or search returns.
    List(&'static str),
    /// `POST /2/tweets`, whose row follows the post it creates.
    Post,
    /// X lists no row for it.
    Nothing,
}

/// The row a new post takes: a link sets its price whatever else it holds.
pub(super) const fn post_row(holds_link: bool, is_reply: bool) -> &'static str {
    if holds_link {
        POST_WITH_URL
    } else if is_reply {
        POST_SUMMONED
    } else {
        POST_CREATE
    }
}

/// The rows the resources under a response's `includes` take.
pub(super) const INCLUDED_USERS: &str = USERS;
pub(super) const INCLUDED_POSTS: &str = POSTS;
pub(super) const INCLUDED_MEDIA: &str = MEDIA;
pub(super) const INCLUDED_POLLS: &str = POLLS;
pub(super) const INCLUDED_PLACES: &str = PLACES;

use Bills::{List, Lookup, Nothing, Post, Request};

const TABLE: &[(Bills, &[Endpoint])] = &[
    (Lookup(POSTS), &[e::READ_POST, e::READ_POSTS]),
    (
        List(POSTS),
        &[
            e::SEARCH_POSTS,
            e::GET_QUOTE_POSTS,
            e::GET_TIMELINE,
            e::GET_MENTIONS,
            e::GET_USER_POSTS,
            e::GET_LIKED_POSTS,
            e::GET_BOOKMARKS,
            e::GET_BOOKMARK_FOLDER_POSTS,
            e::GET_LIST_POSTS,
            e::GET_SPACE_POSTS,
            e::GET_POSTS_ELIGIBLE_FOR_NOTES,
        ],
    ),
    (
        Lookup(USERS),
        &[
            e::GET_ME,
            e::LOOKUP_USER,
            e::LOOKUP_USERS,
            e::LOOKUP_USERS_BY_USERNAME,
        ],
    ),
    (
        List(USERS),
        &[
            e::SEARCH_USERS,
            e::GET_LIKING_USERS,
            e::GET_REPOSTED_BY,
            e::GET_LIST_MEMBERS,
            e::GET_LIST_FOLLOWERS,
        ],
    ),
    (
        List(FOLLOWS),
        &[
            e::GET_FOLLOWERS,
            e::GET_MY_FOLLOWERS,
            e::GET_FOLLOWING,
            e::GET_MY_FOLLOWING,
        ],
    ),
    (List(MUTES), &[e::GET_MUTED]),
    (List(BLOCKS), &[e::GET_BLOCKED]),
    (Lookup(LISTS), &[e::GET_LIST]),
    (
        List(LISTS),
        &[
            e::GET_OWNED_LISTS,
            e::GET_FOLLOWED_LISTS,
            e::GET_LIST_MEMBERSHIPS,
            e::GET_PINNED_LISTS,
        ],
    ),
    (Lookup(SPACES), &[e::GET_SPACES]),
    (List(SPACES), &[e::SEARCH_SPACES, e::GET_SPACES_BY_CREATOR]),
    (Lookup(COMMUNITIES), &[e::GET_COMMUNITY]),
    (List(COMMUNITIES), &[e::SEARCH_COMMUNITIES]),
    (List(NOTES), &[e::GET_NOTES_WRITTEN]),
    (Lookup(DM_EVENTS), &[e::GET_DM_EVENT]),
    (
        List(DM_EVENTS),
        &[
            e::GET_DM_EVENTS,
            e::GET_CONVERSATION_EVENTS,
            e::GET_DM_EVENTS_WITH,
        ],
    ),
    (Request(COUNTS), &[e::GET_POST_COUNTS]),
    (
        Request(TRENDS),
        &[
            e::GET_TRENDS,
            e::GET_TREND_LOCATIONS,
            e::GET_PERSONALIZED_TRENDS,
        ],
    ),
    (Post, &[e::CREATE_POST]),
    (Request(POST_CREATE), &[e::PUBLISH_ARTICLE]),
    (
        Request(CONTENT),
        &[
            e::DELETE_POST,
            e::HIDE_REPLY,
            e::CREATE_POST_DRAFT,
            e::DELETE_POST_DRAFT,
            e::CREATE_ARTICLE_DRAFT,
            e::CREATE_NOTE,
            e::EVALUATE_NOTE,
            e::DELETE_NOTE,
        ],
    ),
    (Request(LIST_CREATE), &[e::CREATE_LIST]),
    (
        Request(LIST_MANAGE),
        &[
            e::UPDATE_LIST,
            e::DELETE_LIST,
            e::ADD_LIST_MEMBER,
            e::REMOVE_LIST_MEMBER,
            e::FOLLOW_LIST,
            e::UNFOLLOW_LIST,
            e::PIN_LIST,
            e::UNPIN_LIST,
        ],
    ),
    (
        Request(USER_ACTION),
        &[
            e::LIKE_POST,
            e::REPOST,
            e::FOLLOW_USER,
            e::MUTE_USER,
            e::BLOCK_USER,
        ],
    ),
    (
        Request(UNDO),
        &[
            e::UNLIKE_POST,
            e::UNREPOST,
            e::UNBOOKMARK,
            e::UNFOLLOW_USER,
            e::UNBLOCK_USER,
            e::DELETE_DM_EVENT,
        ],
    ),
    (Request(BOOKMARK), &[e::BOOKMARK, e::CREATE_BOOKMARK_FOLDER]),
    (Request(UNMUTE), &[e::UNMUTE_USER]),
    (
        Request(DM_CREATE),
        &[
            e::SEND_DM,
            e::CREATE_DM_CONVERSATION,
            e::SEND_TO_CONVERSATION,
        ],
    ),
    (Request(PRIVACY), &[e::BLOCK_DMS, e::UNBLOCK_DMS]),
    (
        Request(MEDIA_METADATA),
        &[
            e::CREATE_MEDIA_METADATA,
            e::CREATE_MEDIA_SUBTITLES,
            e::DELETE_MEDIA_SUBTITLES,
        ],
    ),
    (
        Nothing,
        &[
            e::GET_POST_ANALYTICS,
            e::GET_POST_DRAFTS,
            e::SEARCH_NEWS,
            e::GET_NEWS,
            e::GET_MEDIA,
            e::GET_MEDIA_ANALYTICS,
            e::MEDIA_UPLOAD,
            e::MEDIA_UPLOAD_STATUS,
            e::MEDIA_UPLOAD_INITIALIZE,
            e::MEDIA_UPLOAD_APPEND,
            e::MEDIA_UPLOAD_FINALIZE,
            e::GET_STREAM_RULES,
            e::UPDATE_STREAM_RULES,
            e::GET_STREAM_RULE_COUNTS,
            e::GET_BOOKMARK_FOLDERS,
            e::GET_USAGE,
            e::GET_USAGE_CREDITS,
            e::GET_NOTES_QUOTA,
            e::GET_CHAT_MODERATORS,
            e::ADD_CHAT_MODERATOR,
            e::REMOVE_CHAT_MODERATOR,
            e::GET_CHAT_MUTES,
            e::ADD_CHAT_MUTE,
            e::REMOVE_CHAT_MUTE,
            e::LIST_BROADCASTS,
            e::GET_BROADCAST,
            e::UPDATE_BROADCAST,
            e::DELETE_BROADCAST,
            e::END_BROADCAST,
            e::LIST_SCHEDULED_BROADCASTS,
            e::CREATE_SCHEDULED_BROADCAST,
            e::GET_SCHEDULED_BROADCAST,
            e::UPDATE_SCHEDULED_BROADCAST,
            e::DELETE_SCHEDULED_BROADCAST,
            e::GO_LIVE,
            e::GET_BROADCAST_CHAT,
            e::SEND_BROADCAST_CHAT,
            e::GET_BROADCAST_COHOSTS,
            e::INVITE_BROADCAST_COHOST,
            e::REMOVE_BROADCAST_COHOST,
            e::SET_BROADCAST_COHOST_ON_AIR,
            e::MUTE_CHAT_USER,
            e::UNMUTE_CHAT_USER,
            e::DELETE_CHAT_MESSAGE,
            e::GET_STREAM_SOURCES,
            e::CREATE_STREAM_SOURCE,
            e::GET_STREAM_SOURCE,
            e::RENAME_STREAM_SOURCE,
            e::DELETE_STREAM_SOURCE,
            e::GET_STREAM_SOURCE_KEY,
            e::GET_REGION,
            e::GET_CALL,
            e::GET_SCHEDULED_CALLS,
            e::SCHEDULE_CALL,
            e::GET_SCHEDULED_CALL,
            e::UPDATE_SCHEDULED_CALL,
            e::CANCEL_SCHEDULED_CALL,
            e::RESPOND_TO_SCHEDULED_CALL,
            e::GET_WEBHOOKS,
            e::CREATE_WEBHOOK,
            e::VALIDATE_WEBHOOK,
            e::DELETE_WEBHOOK,
            e::CREATE_WEBHOOK_REPLAY,
            e::GET_ACCOUNT_ACTIVITY_SUBSCRIPTION_COUNT,
            e::GET_ACCOUNT_ACTIVITY_SUBSCRIPTIONS,
            e::CHECK_ACCOUNT_ACTIVITY_SUBSCRIPTION,
            e::CREATE_ACCOUNT_ACTIVITY_SUBSCRIPTION,
            e::DELETE_ACCOUNT_ACTIVITY_SUBSCRIPTION,
            e::GET_WEBHOOK_STREAM_LINKS,
            e::CREATE_WEBHOOK_STREAM_LINK,
            e::DELETE_WEBHOOK_STREAM_LINK,
        ],
    ),
];

/// What the declared endpoint `method` `template` bills; `None` when the
/// table does not list it.
pub(super) fn bills(method: &str, template: &str) -> Option<Bills> {
    TABLE
        .iter()
        .find(|(_, endpoints)| {
            endpoints
                .iter()
                .any(|endpoint| endpoint.method == method && endpoint.path == template)
        })
        .map(|(bills, _)| *bills)
}

/// The rows the endpoint `method` `template` can bill, each with its unit,
/// empty when X lists none; `None` when the table does not list the endpoint.
// The coverage walk, `tests/all/pricing_coverage.rs`, reads the table with it.
#[doc(hidden)]
#[must_use]
pub fn endpoint_rows(method: &str, template: &str) -> Option<Vec<(&'static str, RateUnit)>> {
    Some(match bills(method, template)? {
        Request(row) => vec![(row, RateUnit::Request)],
        Lookup(row) | List(row) => vec![(row, RateUnit::Resource)],
        Post => [POST_CREATE, POST_WITH_URL, POST_SUMMONED]
            .map(|row| (row, RateUnit::Request))
            .to_vec(),
        Nothing => Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::TABLE;

    #[test]
    fn no_endpoint_is_listed_twice() {
        let mut listed = std::collections::BTreeSet::new();
        for (_, endpoints) in TABLE {
            for endpoint in *endpoints {
                assert!(
                    listed.insert((endpoint.method, endpoint.path)),
                    "{} {} is listed twice",
                    endpoint.method,
                    endpoint.path
                );
            }
        }
    }
}
