//! Unit tests for the response types and their decoding.

use serde_json::json;

use super::*;

#[test]
fn a_page_with_no_results_decodes_as_an_empty_list() {
    let page: ApiResponse<Vec<Post>> =
        deserialize_response(json!({"meta": {"result_count": 0}})).expect("an empty page");
    assert!(page.data.is_empty());
    assert_eq!(page.meta.expect("meta").result_count, Some(0));
}

#[test]
fn a_list_without_data_that_counts_results_is_still_an_error() {
    let err = deserialize_response::<Vec<Post>>(json!({"meta": {"result_count": 3}}))
        .expect_err("three results and no data is not an empty page")
        .to_string();
    assert!(err.contains("missing field `data`"), "got: {err}");
}

#[test]
fn errors_only_response_is_x_refusing_the_request() {
    // X answers a lookup of a resource that does not exist with a 200 that
    // carries `errors` and no `data`; it reads by its problem type.
    let json = json!({
        "errors": [{
            "detail": "Could not find tweet with id: [123].",
            "title": "Not Found Error",
            "resource_type": "tweet",
            "type": "https://api.twitter.com/2/problems/resource-not-found"
        }]
    });
    let result = deserialize_response::<Post>(json);
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.is_api(), "Expected X's refusal, got: {err:?}");
    assert_eq!(err.kind(), "not-found", "{err}");
    assert_eq!(err.exit_code(), crate::error::EXIT_NOT_FOUND, "{err}");
    let msg = err.to_string();
    assert!(
        msg.contains("Not Found Error"),
        "Error should contain API message: {msg}"
    );
}
