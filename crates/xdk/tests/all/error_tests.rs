//! Tests for the `Error` type: constructors, Display fragments, documentation
//! pointers, and the exit-code mapping.

use xdk::error::{EXIT_GENERAL_ERROR, Error, NextAction};

#[test]
fn test_xurl_error_validation_is_validation() {
    let err = Error::validation("bad input");
    assert!(
        err.is_validation(),
        "Validation error should be is_validation()"
    );
    assert!(!err.is_api(), "Validation error should not be is_api()");
}

#[test]
fn test_xurl_error_api_is_not_validation() {
    let err = Error::api(400, "bad request");
    assert!(
        !err.is_validation(),
        "Api error should not be is_validation()"
    );
}

#[test]
fn test_xurl_error_display_validation() {
    let err = Error::validation("bad input");
    let msg = format!("{err}");
    assert_eq!(msg, "bad input", "Expected message display, got: {msg}");
}

#[test]
fn test_xurl_error_display_auth() {
    let err = Error::auth("token expired");
    assert_eq!(format!("{err}"), "token expired");
}

fn mismatch(
    requested: Option<&str>,
    available_in_app: Option<&[&str]>,
    other_apps_with_creds: Option<&[&str]>,
) -> Error {
    let strings = |items: &[&str]| items.iter().map(ToString::to_string).collect::<Vec<_>>();
    Error::from(xdk::error::AuthMismatch {
        endpoint: "/2/users/{id}/likes".into(),
        rendered_url: Some("/2/users/12345/likes".into()),
        method: "GET".into(),
        requested: requested.map(str::to_string),
        supported: vec!["app".into(), "oauth2".into()],
        available_in_app: available_in_app.map(strings),
        app: Some("default".into()),
        other_apps_with_creds: other_apps_with_creds.map(strings),
    })
}

#[test]
fn auth_method_mismatch_display_names_the_request_and_the_accepted_methods() {
    assert_eq!(
        mismatch(Some("oauth1"), None, None).to_string(),
        "oauth1 auth is not accepted at GET /2/users/12345/likes (accepts app, oauth2)"
    );
    assert_eq!(
        mismatch(None, Some(&["oauth1"]), None).to_string(),
        "no stored auth method on app 'default' is accepted at GET /2/users/12345/likes (app has oauth1; endpoint accepts app, oauth2)"
    );
    assert_eq!(
        mismatch(None, Some(&[]), Some(&["prod", "staging"])).to_string(),
        "app 'default' holds no credentials for GET /2/users/12345/likes (other apps with credentials: prod, staging)"
    );
    assert_eq!(
        mismatch(None, None, None).to_string(),
        "auth method is not accepted at GET /2/users/12345/likes"
    );
    assert_eq!(
        mismatch(None, Some(&["oauth1"]), Some(&[])).to_string(),
        "no stored auth method on app 'default' is accepted at GET /2/users/12345/likes (app has oauth1; endpoint accepts app, oauth2)"
    );
    let mut nothing_listed = mismatch(Some("oauth1"), None, None);
    if let Error::AuthMethodMismatch(described) = &mut nothing_listed {
        described.supported.clear();
    }
    assert_eq!(
        nothing_listed.to_string(),
        "oauth1 auth is not accepted at GET /2/users/12345/likes"
    );
}

#[test]
fn test_xurl_error_auth_with_cause() {
    let err = Error::auth_with_cause("NetworkError", &"timeout");
    let msg = format!("{err}");
    assert!(msg.contains("NetworkError"));
    assert!(msg.contains("timeout"));
}

#[test]
fn credential_failures_point_at_the_authentication_overview() {
    let docs = Some("https://docs.x.com/resources/fundamentals/authentication");
    assert_eq!(Error::api(401, "unauthorized").docs_url(), docs);
    assert_eq!(Error::auth("token expired").docs_url(), docs);
    assert_eq!(mismatch(Some("oauth1"), None, None).docs_url(), docs);
}

#[test]
fn an_api_refusal_points_at_the_response_code_reference() {
    let docs = Some("https://docs.x.com/x-api/fundamentals/response-codes-and-errors");
    for status in [400, 404, 408, 422, 500, 503] {
        assert_eq!(Error::api(status, "refused").docs_url(), docs, "{status}");
    }
}

#[test]
fn errors_without_a_documented_recovery_carry_no_pointer() {
    let undocumented = [
        Error::api(403, "plain forbidden"),
        Error::http("connection refused"),
        Error::io("permission denied"),
        Error::validation("missing field"),
        Error::token_store("corrupt yaml"),
        Error::AppNotFound {
            name: "ghost".into(),
            held: Vec::new(),
        },
        Error::InvalidMethod("bad method".into()),
        Error::invalid_url("ftp://example"),
        Error::InvalidPathParam {
            name: "id".into(),
            value: "1/2".into(),
        },
    ];
    for err in undocumented {
        assert_eq!(err.docs_url(), None, "{err:?}");
    }
}

/// RFC 9110 section 15.5.9: a 408 says the server never received the whole
/// request, and the client may send it again. Its reason and exit code stay
/// those of any status with no reading of its own.
#[test]
fn a_request_timeout_is_retried() {
    let timeout = Error::api(408, "<html>Request Timeout</html>");
    assert_eq!(timeout.next_action(), Some(NextAction::Retry));
    assert_eq!(timeout.kind(), "api-error");
    assert_eq!(timeout.exit_code(), EXIT_GENERAL_ERROR);
}

/// Sending the same input again gets the same refusal, so the input is what
/// changes.
#[test]
fn a_refused_input_is_fixed_before_another_try() {
    let refused = [
        Error::api(400, "bad request"),
        Error::api(404, "not found"),
        Error::api(422, "unprocessable"),
        Error::io("permission denied"),
        Error::validation("missing field"),
        Error::InvalidMethod("bad method".into()),
        Error::invalid_url("ftp://example"),
        Error::InvalidPathParam {
            name: "id".into(),
            value: "1/2".into(),
        },
        Error::AppNotFound {
            name: "ghost".into(),
            held: vec!["work".into()],
        },
    ];
    let (mut store, _tmp) = crate::common::auth_stores::create_temp_token_store();
    let taken = store
        .add_app("default", "id", "secret")
        .expect_err("the app name is taken");
    let unheld = store
        .set_default_user("default", "ghost")
        .expect_err("the app holds no such login");
    for err in refused.into_iter().chain([taken, unheld]) {
        assert_eq!(err.next_action(), Some(NextAction::FixInput), "{err:?}");
    }
}

/// Which stored credential to use, and which app, is known to the caller
/// that holds the store.
#[test]
fn a_credential_failure_leaves_the_step_to_the_caller() {
    let callers = [
        Error::auth("token expired"),
        Error::api(401, "unauthorized"),
        Error::api(403, "plain forbidden"),
        Error::api(429, "slow down"),
        Error::token_store("corrupt yaml"),
        mismatch(Some("oauth1"), None, None),
    ];
    for err in callers {
        assert_eq!(err.next_action(), None, "{err:?}");
    }
}
