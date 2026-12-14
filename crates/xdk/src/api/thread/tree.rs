//! The reply tree of a conversation, built from the posts its reads returned:
//! pure functions, so the ordering, the orphans, and the window flag are
//! settled without a request.

use std::collections::{HashMap, HashSet};

use crate::api::response::types::{Post, ThreadOrphan, ThreadPost};
use crate::api::shortcuts::rfc3339_instant;

/// How far back recent search reaches.
const SEARCH_WINDOW_SECS: i64 = 7 * 86_400;

/// The posts under `root_id` as a tree, depth first, and every other post in
/// an orphan subtree. `posts` holds each post once; `included` holds the
/// posts X sent only because another referenced them. The links are X's data,
/// so a post may name itself or a descendant as its parent.
pub(super) fn assemble(
    root_id: &str,
    mut posts: Vec<Post>,
    included: &HashMap<String, Post>,
) -> (Vec<ThreadPost>, Vec<ThreadOrphan>) {
    posts.sort_by(|a, b| age_order(a).cmp(&age_order(b)));
    // Each post's parent by position, `None` when it is not among the posts.
    let (root, parent) = {
        let index: HashMap<&str, usize> = posts
            .iter()
            .enumerate()
            .map(|(at, post)| (post.id.as_str(), at))
            .collect();
        let parent: Vec<Option<usize>> = posts
            .iter()
            .map(|post| parent_id(post).and_then(|id| index.get(id).copied()))
            .collect();
        (index.get(root_id).copied(), parent)
    };
    let mut children = vec![Vec::new(); posts.len()];
    for (at, parent) in parent.iter().enumerate() {
        if let Some(parent) = *parent
            && Some(at) != root
        {
            children[parent].push(at);
        }
    }

    let mut seen = vec![false; posts.len()];
    let tree = root.map_or_else(Vec::new, |root| walk(root, &children, &mut seen));
    let mut subtrees = Vec::new();
    for head in 0..posts.len() {
        if parent[head].is_none() && !seen[head] {
            subtrees.push(walk(head, &children, &mut seen));
        }
    }
    // What no walk has reached hangs from a reply cycle.
    for start in 0..posts.len() {
        if !seen[start] {
            let head = oldest_on_cycle(start, &parent);
            subtrees.push(walk(head, &children, &mut seen));
        }
    }

    let mut posts: Vec<Option<Post>> = posts.into_iter().map(Some).collect();
    let mut entries = |walked: Vec<(usize, u32)>| -> Vec<ThreadPost> {
        walked
            .into_iter()
            .filter_map(|(at, depth)| posts[at].take().map(|post| ThreadPost { depth, post }))
            .collect()
    };
    let tree = entries(tree);
    let orphans = subtrees
        .into_iter()
        .map(|walked| {
            let head = walked.first().map(|&(at, _)| at);
            let data = entries(walked);
            let parent_id = data.first().and_then(|head| parent_id(&head.post));
            let parent_id = parent_id.map(str::to_string);
            let parent = match (&parent_id, head.and_then(|head| parent[head])) {
                (Some(id), None) => included.get(id).cloned(),
                _ => None,
            };
            ThreadOrphan {
                parent_id,
                parent,
                data,
            }
        })
        .collect();
    (tree, orphans)
}

/// The id of the post `post` replies to.
fn parent_id(post: &Post) -> Option<&str> {
    post.referenced_posts
        .iter()
        .flatten()
        .find(|reference| reference.r#type == "replied_to")
        .map(|reference| reference.id.as_str())
}

/// Oldest first, then by id as a number, a post with no readable creation
/// time last.
fn age_order(post: &Post) -> (bool, Option<(i64, u32)>, usize, &str) {
    let created = post
        .created_at
        .as_deref()
        .and_then(|at| rfc3339_instant(at.as_bytes()));
    (created.is_none(), created, post.id.len(), &post.id)
}

/// `head` and the replies below it, depth first and oldest first, each with
/// its depth below `head`, marking each in `seen`. Iterative, since a reply
/// chain is as deep as X makes it.
fn walk(head: usize, children: &[Vec<usize>], seen: &mut [bool]) -> Vec<(usize, u32)> {
    let mut walked = Vec::new();
    let mut stack = vec![(head, 0)];
    while let Some((at, depth)) = stack.pop() {
        if std::mem::replace(&mut seen[at], true) {
            continue;
        }
        walked.push((at, depth));
        stack.extend(children[at].iter().rev().map(|&reply| (reply, depth + 1)));
    }
    walked
}

/// The oldest post, which is the lowest index, of the reply cycle that
/// `start` hangs from. `start` is a post no walk reached, so it and every
/// post above it has a parent among the posts.
fn oldest_on_cycle(start: usize, parent: &[Option<usize>]) -> usize {
    let above = |at: usize| parent[at].unwrap_or(at);
    let mut trail = HashSet::new();
    let mut on_cycle = start;
    while trail.insert(on_cycle) {
        on_cycle = above(on_cycle);
    }
    let mut oldest = on_cycle;
    let mut next = above(on_cycle);
    while next != on_cycle {
        oldest = oldest.min(next);
        next = above(next);
    }
    oldest
}

/// Whether a post created at `created_at` is older, at `now` in seconds since
/// the Unix epoch, than recent search reaches. `None` for a time that does
/// not parse.
pub(super) fn older_than_window(created_at: Option<&str>, now: i64) -> Option<bool> {
    let (created, _) = rfc3339_instant(created_at?.as_bytes())?;
    Some(now - created > SEARCH_WINDOW_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::api::response::types::ReferencedPost;

    /// A post created `minute` minutes into an hour, replying to `parent`.
    fn post(id: &str, minute: u32, parent: Option<&str>) -> Post {
        Post {
            id: id.to_string(),
            created_at: Some(format!("2026-12-01T10:{minute:02}:00.000Z")),
            referenced_posts: parent.map(|parent| {
                vec![ReferencedPost {
                    id: parent.to_string(),
                    r#type: "replied_to".to_string(),
                    ..ReferencedPost::default()
                }]
            }),
            ..Post::default()
        }
    }

    fn shape(posts: &[ThreadPost]) -> Vec<(&str, u32)> {
        posts
            .iter()
            .map(|entry| (entry.post.id.as_str(), entry.depth))
            .collect()
    }

    #[test]
    fn replies_to_one_post_come_oldest_first_and_equal_times_by_id() {
        let posts = vec![
            post("10", 5, Some("1")),
            post("9", 5, Some("1")),
            post("1", 0, None),
            post("4", 2, Some("1")),
            post("3", 9, Some("4")),
        ];

        let (tree, orphans) = assemble("1", posts, &HashMap::new());

        assert_eq!(
            shape(&tree),
            [("1", 0), ("4", 1), ("3", 2), ("9", 1), ("10", 1)]
        );
        assert!(orphans.is_empty());
    }

    #[test]
    fn a_cycle_or_a_self_reply_heads_one_orphan_subtree_from_its_oldest_post() {
        let posts = vec![
            // The root's own parent link is ignored.
            post("1", 0, Some("2")),
            post("2", 1, Some("1")),
            // 20 and 21 reply to each other; 19, older than both, hangs off 21.
            post("21", 8, Some("20")),
            post("20", 7, Some("21")),
            post("19", 6, Some("21")),
            post("30", 9, Some("30")),
        ];

        let (tree, orphans) = assemble("1", posts, &HashMap::new());

        assert_eq!(shape(&tree), [("1", 0), ("2", 1)]);
        let subtrees: Vec<_> = orphans
            .iter()
            .map(|orphan| (orphan.parent_id.as_deref(), shape(&orphan.data)))
            .collect();
        assert_eq!(
            subtrees,
            [
                (Some("21"), vec![("20", 0), ("21", 1), ("19", 2)]),
                (Some("30"), vec![("30", 0)]),
            ]
        );
        assert!(orphans.iter().all(|orphan| orphan.parent.is_none()));
    }

    #[test]
    fn a_missing_root_leaves_its_replies_as_orphans() {
        let posts = vec![post("3", 2, Some("1")), post("2", 1, Some("1"))];

        let (tree, orphans) = assemble("1", posts, &HashMap::new());

        assert!(tree.is_empty());
        let heads: Vec<_> = orphans.iter().map(|orphan| shape(&orphan.data)).collect();
        assert_eq!(heads, [[("2", 0)], [("3", 0)]]);
    }

    #[test]
    fn the_window_flag_turns_after_seven_days_and_needs_a_readable_time() {
        let created = "2026-12-01T10:00:00.000Z";
        let (at, _) = rfc3339_instant(created.as_bytes()).expect("a time");

        let day = 86_400;
        assert_eq!(older_than_window(Some(created), at + 8 * day), Some(true));
        assert_eq!(
            older_than_window(Some(created), at + 7 * day - 3_600),
            Some(false)
        );
        assert_eq!(older_than_window(Some("yesterday"), at + 8 * day), None);
        assert_eq!(older_than_window(None, at + 8 * day), None);
    }
}
