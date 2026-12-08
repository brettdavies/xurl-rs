//! `update_broadcast` sends the request the spec gives `PUT /2/broadcasts/{id}`
//! and decodes the broadcast it answers; the offline validator holds the spec's
//! bounds on a change.

use xdk::api::shortcuts::{BroadcastChanges, CHAT_OPTION_MAX, validate_broadcast_changes};

#[test]
fn a_change_is_held_to_the_specs_bounds() {
    let change = |title: Option<&str>, chat: Option<u8>, category: Option<String>| {
        validate_broadcast_changes(&BroadcastChanges {
            title: title.map(str::to_string),
            chat_option: chat,
            live_category_id: category,
        })
    };

    assert_eq!(change(None, None, None), Err("no-broadcast-changes"));
    assert_eq!(change(Some(""), None, None), Err("empty-broadcast-title"));
    assert_eq!(change(Some("  "), None, None), Err("empty-broadcast-title"));
    assert_eq!(
        change(None, Some(CHAT_OPTION_MAX + 1), None),
        Err("invalid-chat-option")
    );
    assert_eq!(change(Some("Take two"), Some(0), None), Ok(()));
    assert_eq!(change(None, Some(CHAT_OPTION_MAX), None), Ok(()));
    assert_eq!(change(None, None, Some(String::new())), Ok(()));
}
