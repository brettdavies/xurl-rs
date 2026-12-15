//! The answers X gives a request to an endpoint it documents and its API does
//! not route.

use crate::api::auth_matrix::{Endpoint, endpoints};
use crate::error::Error;

use super::{RequestOptions, RequestTarget};

/// [`Error::PostDraftsNotServed`] for the answer X gives a post drafts request
/// while its API routes no drafts endpoint, and `error` unchanged for every
/// other answer, so a refusal a drafts service sends keeps its own.
///
/// `GET /2/posts/drafts` reaches post lookup, which refuses `drafts` as the
/// post id with a 400. `POST /2/posts/drafts` and `DELETE /2/posts/drafts/{id}`
/// meet a 404 with an empty body, which [`Error::Api`] carries as `{}`.
pub(super) fn drafts(request: &RequestOptions, error: Error) -> Error {
    let RequestTarget::Template { path, .. } = &request.target else {
        return error;
    };
    let sent_to = |endpoint: Endpoint| request.method == endpoint.method && *path == endpoint.path;
    match error {
        Error::Api {
            status: 400, body, ..
        } if sent_to(endpoints::GET_POST_DRAFTS) && names_drafts_as_the_post_id(&body) => {
            Error::PostDraftsNotServed { status: 400, body }
        }
        Error::Api {
            status: 404, body, ..
        } if body == "{}"
            && (sent_to(endpoints::CREATE_POST_DRAFT) || sent_to(endpoints::DELETE_POST_DRAFT)) =>
        {
            Error::PostDraftsNotServed { status: 404, body }
        }
        error => error,
    }
}

/// Whether one of a refusal's `errors` names `drafts` as the value of the `id`
/// parameter.
fn names_drafts_as_the_post_id(body: &str) -> bool {
    let Ok(answer) = serde_json::from_str::<serde_json::Value>(body) else {
        return false;
    };
    let drafts = serde_json::json!(["drafts"]);
    answer
        .get("errors")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|errors| {
            errors
                .iter()
                .any(|error| error.pointer("/parameters/id") == Some(&drafts))
        })
}
