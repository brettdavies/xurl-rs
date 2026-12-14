//! What a request would bill, worked out before it is sent: exact for a
//! write, and the most a read could return.

use super::log::{OwnData, RequestUnits, add_resources, one_request, post_row_of};
use super::rows::{
    Bills, INCLUDED_MEDIA, INCLUDED_PLACES, INCLUDED_POLLS, INCLUDED_POSTS, INCLUDED_USERS,
};
use super::target::Target;

/// The page a list that names no `max_results` is taken to return.
const DEFAULT_PAGE: u64 = 100;

/// The accounts one list-valued expansion, such as a Space's hosts, is taken
/// to add per resource.
const LISTED_ACCOUNTS: u64 = 10;

pub(super) fn quote_units(
    method: &str,
    target: Target,
    sent: &str,
    own_data: OwnData,
) -> RequestUnits {
    let lines = match target.bills {
        Bills::Nothing => None,
        Bills::Request(row) => Some(vec![one_request(row)]),
        Bills::Post => Some(vec![one_request(post_row_of(sent))]),
        Bills::Lookup(row) | Bills::List(row) => {
            let resources = match target.bills {
                Bills::Lookup(_) => named(&target.query),
                _ => page(&target.query),
            };
            let mut lines = Vec::new();
            add_resources(&mut lines, row, resources, own_data.is_owned());
            let owned = own_data.covers_includes(&target.endpoint);
            for (included, each) in expansions(&target.query) {
                add_resources(&mut lines, included, resources.saturating_mul(each), owned);
            }
            Some(lines)
        }
    };
    RequestUnits {
        method: method.to_string(),
        endpoint: target.endpoint,
        lines,
        unconfirmed_owner: own_data.unconfirmed(),
    }
}

fn value<'a>(query: &'a [(String, String)], name: &str) -> Option<&'a str> {
    query
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// How many resources a lookup names.
fn named(query: &[(String, String)]) -> u64 {
    value(query, "ids")
        .or_else(|| value(query, "usernames"))
        .map_or(1, |listed| listed.split(',').count() as u64)
}

fn page(query: &[(String, String)]) -> u64 {
    value(query, "max_results")
        .and_then(|size| size.parse().ok())
        .unwrap_or(DEFAULT_PAGE)
}

/// The row and the most resources per returned one that each billed expansion
/// the request asks for can add.
fn expansions(query: &[(String, String)]) -> impl Iterator<Item = (&'static str, u64)> {
    value(query, "expansions")
        .unwrap_or_default()
        .split(',')
        .filter_map(|expansion| match expansion {
            // A post can reply to one post and quote another.
            "referenced_posts" | "referenced_tweets.id" => Some((INCLUDED_POSTS, 2)),
            "pinned_post_id" | "pinned_tweet_id" | "most_recent_post_id" | "liked_tweet_id" => {
                Some((INCLUDED_POSTS, 1))
            }
            // X keeps up to five edits of a post.
            "edit_history_post_ids" | "edit_history_tweet_ids" => Some((INCLUDED_POSTS, 5)),
            // A post carries at most four media.
            "attachments.media_source_tweet" => Some((INCLUDED_POSTS, 4)),
            "attachments.media_keys" => Some((INCLUDED_MEDIA, 4)),
            "attachments.poll_ids" => Some((INCLUDED_POLLS, 1)),
            "geo.place_id" => Some((INCLUDED_PLACES, 1)),
            "author_id"
            | "in_reply_to_user_id"
            | "sender_id"
            | "creator_id"
            | "host_id"
            | "user_id"
            | "owner_id"
            | "organizer_id"
            | "liked_tweet_author_id"
            | "username"
            | "affiliation" => Some((INCLUDED_USERS, 1)),
            "referenced_tweets.id.author_id" => Some((INCLUDED_USERS, 2)),
            "admin_ids"
            | "host_ids"
            | "invited_user_ids"
            | "speaker_ids"
            | "participant_ids"
            | "member_ids"
            | "invitees"
            | "entities.mentions.username"
            | "entities.note.mentions.username" => Some((INCLUDED_USERS, LISTED_ACCOUNTS)),
            _ => None,
        })
}
