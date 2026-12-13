//! Whether a post's text holds a link X would shorten, which sets the price
//! of creating it.

/// Whether `text` holds a link: an `http` or `https` URL, or a bare domain.
///
/// X links only the domain suffixes it knows. Any run of two or more letters
/// counts here, so a doubtful text takes the dearer row.
pub(super) fn holds_link(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let has_url = ["http://", "https://"].iter().any(|scheme| {
        lower.match_indices(scheme).any(|(at, _)| {
            lower[at + scheme.len()..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric)
        })
    });
    has_url
        || text
            .split(|c: char| c.is_whitespace() || ",;:!?()[]{}<>\"'|".contains(c))
            .any(is_domain)
}

fn is_domain(word: &str) -> bool {
    let host = word.split(['/', '#']).next().unwrap_or_default();
    // An `@` makes it a mention or an email address, which X does not link.
    if host.contains('@') {
        return false;
    }
    let host = host.trim_matches(|c: char| !c.is_alphanumeric());
    let Some((name, suffix)) = host.rsplit_once('.') else {
        return false;
    };
    suffix.chars().count() >= 2
        && suffix.chars().all(char::is_alphabetic)
        && name.split('.').all(|label| {
            !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
}

#[cfg(test)]
mod tests {
    use super::holds_link;

    #[test]
    fn urls_and_bare_domains_are_links() {
        for text in [
            "https://a.example",
            "see http://10.0.0.1/x",
            "see example.com",
            "(www.example.org)",
            "read example.com/path?q=1.",
            "詳しくはexample.com",
        ] {
            assert!(holds_link(text), "{text:?} holds a link");
        }
    }

    #[test]
    fn prose_mentions_and_numbers_are_not_links() {
        for text in [
            "hello world",
            "version 3.5 is out.",
            "e.g. this",
            "write me@example.com",
            "@jack.example",
            "end of sentence. Next one",
            "http:// alone",
        ] {
            assert!(!holds_link(text), "{text:?} holds no link");
        }
    }
}
