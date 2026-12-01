//! Input checks every command shares, and the refusal a broken rule becomes.

use xdk::api::shortcuts;
use xdk::error::Error;

/// An input a validator refused: the rule's kebab-case code and the input as
/// it was given. A refusal no single input caused carries no input.
#[derive(Debug)]
pub(super) struct Invalid {
    rule: &'static str,
    value: Option<String>,
}

/// What a command's validator answers: the inputs pass, or one is refused.
pub(super) type Checked = std::result::Result<(), Invalid>;

impl Invalid {
    /// A refusal of `value`, the input `rule` is about, as it was given.
    pub(super) fn naming(rule: &'static str, value: &str) -> Self {
        Self {
            rule,
            value: Some(value.to_string()),
        }
    }

    /// A refusal no single input caused: a count, a mix, or nothing given.
    pub(super) fn unnamed(rule: &'static str) -> Self {
        Self { rule, value: None }
    }

    /// A refusal of `input`, which names it unless it is blank: a blank
    /// input has nothing to name.
    pub(super) fn of_input(rule: &'static str, input: &str) -> Self {
        if input.trim().is_empty() {
            Self::unnamed(rule)
        } else {
            Self::naming(rule, input)
        }
    }

    /// A refusal of `url`, which names it unless it is blank or holds an `@`:
    /// a username or password in a URL is never repeated, and `@` is where
    /// one starts.
    pub(super) fn of_url(rule: &'static str, url: &str) -> Self {
        if url.contains('@') {
            Self::unnamed(rule)
        } else {
            Self::of_input(rule, url)
        }
    }
}

/// Checks `input` with `validator`; a refusal names `input`.
pub(super) fn checked(
    validator: impl FnOnce(&str) -> std::result::Result<(), &'static str>,
    input: &str,
) -> Checked {
    validator(input).map_err(|rule| Invalid::of_input(rule, input))
}

/// Checks `url` with `validator`; a refusal names `url` unless it may carry a
/// credential.
pub(super) fn checked_url(
    validator: impl FnOnce(&str) -> std::result::Result<(), &'static str>,
    url: &str,
) -> Checked {
    validator(url).map_err(|rule| Invalid::of_url(rule, url))
}

/// `url` without the username and password before its host, which is how a
/// dry run's context shows a URL the caller typed. The authority is the one
/// the validator reads, from `split_special_url`, so the two cannot disagree.
pub(super) fn without_userinfo(url: &str) -> String {
    let parts = xdk::api::split_special_url(url);
    let host = parts
        .authority
        .rsplit_once('@')
        .map_or(parts.authority.as_str(), |(_, host)| host);
    format!("{}{host}{}", parts.head, parts.tail)
}

/// Checks `inputs` with `validator`, which takes them all at once. A refusal
/// names the first input the validator refuses on its own, and one that
/// refuses the batch as a whole, such as too many ids or a mix of forms,
/// names none.
pub(super) fn checked_each<S: AsRef<str>>(
    validator: impl Fn(&[S]) -> std::result::Result<(), &'static str>,
    inputs: &[S],
) -> Checked {
    validator(inputs).map_err(|rule| {
        inputs
            .iter()
            .find(|input| validator(std::slice::from_ref(*input)) == Err(rule))
            .map_or_else(
                || Invalid::unnamed(rule),
                |input| Invalid::of_input(rule, input.as_ref()),
            )
    })
}

impl From<Invalid> for Error {
    fn from(invalid: Invalid) -> Self {
        match invalid.value {
            Some(value) => Error::validation_of(invalid.rule, value),
            None => Error::validation(invalid.rule),
        }
    }
}

/// The validator of a request whose inputs need no offline check.
pub(super) fn no_checks() -> Checked {
    Ok(())
}

/// Checks a post id or a post URL.
pub(super) fn valid_post_id(input: &str) -> Checked {
    checked(shortcuts::validate_post_id, input)
}

/// Checks a post's body and the media ids it attaches.
pub(super) fn valid_post(text: &str, media_ids: &[String]) -> Checked {
    checked(shortcuts::validate_post_body, text)?;
    shortcuts::validate_media_attachments(media_ids).map_err(Invalid::unnamed)
}

/// Checks a time window: each bound given is RFC 3339, and the start comes
/// before the end. A refusal names the first bound outside the form; a
/// window whose start is not before its end names neither bound.
pub(super) fn valid_window(start: Option<&str>, end: Option<&str>) -> Checked {
    shortcuts::validate_time_window(start, end).map_err(|rule| {
        [start, end]
            .into_iter()
            .flatten()
            .find(|bound| shortcuts::validate_time_window(Some(bound), None) == Err(rule))
            .map_or_else(
                || Invalid::unnamed(rule),
                |bound| Invalid::of_input(rule, bound),
            )
    })
}

/// Validates the one account a command names, a numeric user id or a
/// handle, each in its spec form; an empty handle is `empty-username`.
pub(super) fn validate_account(account: &str) -> Checked {
    checked(shortcuts::validate_target_username, account)?;
    checked(|account| shortcuts::validate_accounts(&[account]), account)
}
