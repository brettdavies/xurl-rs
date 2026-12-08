//! Properties of `split_special_url`, the cut of a URL around its authority
//! that `xr` and the webhook URL validator read a URL's userinfo from, each
//! checked against generated inputs.

use proptest::prelude::*;
use xdk::api::split_special_url;

/// The input as the WHATWG URL parser preprocesses it: C0 controls and spaces
/// trimmed from both ends, and every ASCII tab and newline removed.
fn preprocessed(input: &str) -> String {
    without_tabs_and_newlines(input.trim_matches(|c: char| c <= ' '))
}

fn without_tabs_and_newlines(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], "")
}

/// Arbitrary text, and text weighted toward the characters the cut reads.
fn url_text() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<String>(),
        "[\\x00-\\x20]{0,3}[a-zA-Z0-9+.\\-]{0,6}[:/\\\\?#@a-z0-9 \\t\\n\\r]{0,24}[\\x00-\\x20]{0,3}",
    ]
}

/// A special scheme that takes a userinfo, in either case, letter by letter.
/// `file` is special too, and the standard gives a file URL no userinfo.
fn special_scheme() -> impl Strategy<Value = String> {
    (
        prop::sample::select(vec!["http", "https", "ws", "wss", "ftp"]),
        any::<[bool; 5]>(),
    )
        .prop_map(|(scheme, upper)| {
            scheme
                .chars()
                .zip(upper)
                .map(|(c, up)| if up { c.to_ascii_uppercase() } else { c })
                .collect()
        })
}

proptest! {
    #[test]
    fn the_three_parts_are_the_input_as_a_url_parser_preprocesses_it(input in url_text()) {
        let parts = split_special_url(&input);
        prop_assert_eq!(
            format!("{}{}{}", parts.head, parts.authority, parts.tail),
            preprocessed(&input)
        );
    }

    /// Text whose prefix is no scheme is all authority up to its query or
    /// fragment, so no `@` can slip into `head`.
    #[test]
    fn text_whose_prefix_is_no_scheme_is_all_authority(
        prefix in "[a-z]{1,4}[ _%@!][a-z]{0,3}",
        rest in "//[a-z0-9@.]{0,8}(/[a-z]{0,4})?",
    ) {
        let input = format!("{prefix}:{rest}");
        let parts = split_special_url(&input);

        prop_assert_eq!(parts.head, "");
        prop_assert_eq!(parts.authority, input);
    }

    /// The userinfo holds every character an authority may, `@` included, so a
    /// caller that drops the userinfo from `authority` drops every part it
    /// could be.
    #[test]
    fn a_special_schemes_userinfo_lands_in_the_authority_alone(
        lead in "[\\x00-\\x20]{0,3}",
        scheme in special_scheme(),
        slashes in "[/\\\\\\t\\n\\r]{0,5}",
        userinfo in "[a-zA-Z0-9:@.%!$&'()*+,;= \\t\\n\\r\\-]{0,12}",
        tail in "([/\\\\?#][a-zA-Z0-9:/\\\\?#@. \\t\\n\\r\\-]{0,16})?",
        trail in "[\\x00-\\x20]{0,3}",
    ) {
        let input = format!("{lead}{scheme}:{slashes}{userinfo}@example.com{tail}{trail}");
        let parts = split_special_url(&input);

        prop_assert_eq!(
            parts.head,
            format!("{scheme}:{}", without_tabs_and_newlines(&slashes))
        );
        prop_assert_eq!(
            parts.authority,
            format!("{}@example.com", without_tabs_and_newlines(&userinfo))
        );
        prop_assert_eq!(
            parts.tail,
            without_tabs_and_newlines(format!("{tail}{trail}").trim_end_matches(|c: char| c <= ' '))
        );
    }
}
