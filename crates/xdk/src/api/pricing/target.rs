//! Which endpoint a request names, for pricing it.

use url::Url;

use crate::api::auth_matrix::best_fitting;
use crate::api::request::RequestTarget;

use super::rows::{Bills, bills};

/// One request as pricing reads it.
pub(crate) struct Target {
    /// The declared path template, or the request's path without its query
    /// when no one template fits it.
    pub(super) endpoint: String,
    pub(super) bills: Bills,
    /// The `{id}` of a read under `/2/users/{id}/`.
    pub(super) user: Option<String>,
    pub(super) query: Vec<(String, String)>,
}

impl Target {
    /// Reads `method` (upper case) and `target`. A raw URL names an endpoint
    /// only under `base_url`: a request to any other host bills nothing this
    /// table knows.
    pub(crate) fn of(method: &str, target: &RequestTarget, base_url: &str) -> Self {
        match target {
            RequestTarget::Template {
                path,
                path_params,
                query,
            } => Self::at(method, path, path_params.get("id").cloned(), query.clone()),
            RequestTarget::RawUrl(raw) => {
                let Ok(url) = Url::parse(raw.trim_start()) else {
                    let path = raw.split('?').next().unwrap_or_default();
                    return Self::unknown(path.to_string(), Vec::new());
                };
                let query = url
                    .query_pairs()
                    .map(|(key, value)| (key.into_owned(), value.into_owned()))
                    .collect();
                match path_under(&url, base_url) {
                    Some(path) => Self::at(method, &path, None, query),
                    None => Self::unknown(url.path().to_string(), query),
                }
            }
        }
    }

    fn at(method: &str, path: &str, id: Option<String>, query: Vec<(String, String)>) -> Self {
        let fitting = best_fitting(method, path);
        let template = match fitting.as_slice() {
            [(template, _)] => Some(*template),
            _ => None,
        };
        let user = template
            .filter(|template| method == "GET" && template.starts_with("/2/users/{id}/"))
            .and_then(|_| {
                id.or_else(|| path.split('/').nth(3).map(str::to_string))
                    .filter(|id| !id.starts_with('{'))
            });
        Self {
            endpoint: template.unwrap_or(path).to_string(),
            bills: agreed(
                fitting
                    .iter()
                    .map(|(template, _)| bills(method, template).unwrap_or(Bills::Nothing)),
            ),
            user,
            query,
        }
    }

    fn unknown(endpoint: String, query: Vec<(String, String)>) -> Self {
        Self {
            endpoint,
            bills: Bills::Nothing,
            user: None,
            query,
        }
    }
}

/// `url`'s path below `base_url`'s, when both have one origin.
fn path_under(url: &Url, base_url: &str) -> Option<String> {
    let base = Url::parse(base_url).ok()?;
    if url.origin() != base.origin() {
        return None;
    }
    let rest = url.path().strip_prefix(base.path().trim_end_matches('/'))?;
    rest.starts_with('/').then(|| rest.to_string())
}

/// What tied templates bill: the one thing all of them say, else nothing.
fn agreed(mut all: impl Iterator<Item = Bills>) -> Bills {
    match all.next() {
        Some(first) if all.all(|other| other == first) => first,
        _ => Bills::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::{Bills, agreed};

    #[test]
    fn templates_that_tie_on_different_rows_bill_nothing() {
        let posts = Bills::List("Posts: Read");
        let users = Bills::List("User: Read");

        assert_eq!(agreed([posts, users].into_iter()), Bills::Nothing);
        assert_eq!(agreed([posts, posts].into_iter()), posts);
        assert_eq!(agreed(std::iter::empty()), Bills::Nothing);
    }
}
