//! Tests for the `Error` type: constructors, Display fragments, documentation
//! pointers, and the exit-code mapping.

use xdk::error::{
    EXIT_AUTH_MISMATCH, EXIT_AUTH_REQUIRED, EXIT_GENERAL_ERROR, EXIT_NETWORK_ERROR, EXIT_NOT_FOUND,
    EXIT_RATE_LIMITED, EXIT_USAGE_ERROR, Error, NextAction, exit_code_for_error,
};

#[test]
fn test_xurl_error_http_is_not_api() {
    let err = Error::http("connection refused");
    assert!(!err.is_api(), "Http error should not be is_api()");
}

#[test]
fn test_xurl_error_api_is_api() {
    let err = Error::api(404, r#"{"errors":[{"message":"Not Found"}]}"#);
    assert!(err.is_api(), "Api error should be is_api()");
}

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
fn test_xurl_error_auth_is_not_api() {
    let err = Error::auth("token expired");
    assert!(!err.is_api(), "Auth error should not be is_api()");
}

#[test]
fn test_xurl_error_io_is_not_api() {
    let err = Error::io("file not found");
    assert!(!err.is_api());
}

#[test]
fn test_xurl_error_json_is_not_api() {
    let err = Error::json("invalid json");
    assert!(!err.is_api());
}

#[test]
fn test_xurl_error_token_store_is_not_api() {
    let err = Error::token_store("store corrupted");
    assert!(!err.is_api());
}

#[test]
fn test_xurl_error_display_http() {
    let err = Error::http("connection refused");
    assert_eq!(format!("{err}"), "connection refused");
}

#[test]
fn test_xurl_error_display_api() {
    let err = Error::api(400, "bad request");
    let msg = format!("{err}");
    // Display shows body only, not status
    assert_eq!(msg, "bad request", "Expected body-only display, got: {msg}");
}

#[test]
fn test_xurl_error_display_validation() {
    let err = Error::validation("bad input");
    let msg = format!("{err}");
    assert_eq!(msg, "bad input", "Expected message display, got: {msg}");
}

#[test]
fn test_xurl_error_api_constructor() {
    let err = Error::api(401, "unauthorized");
    match &err {
        Error::Api { status, body, .. } => {
            assert_eq!(*status, 401);
            assert_eq!(body, "unauthorized");
        }
        _ => panic!("Expected Api variant, got: {err:?}"),
    }
}

#[test]
fn test_xurl_error_display_auth() {
    let err = Error::auth("token expired");
    assert_eq!(format!("{err}"), "token expired");
}

#[test]
fn test_xurl_error_display_io() {
    let err = Error::io("file not found");
    assert_eq!(format!("{err}"), "file not found");
}

#[test]
fn test_xurl_error_display_json() {
    let err = Error::json("unexpected token");
    assert_eq!(format!("{err}"), "unexpected token");
}

#[test]
fn test_xurl_error_display_invalid_method() {
    let err = Error::InvalidMethod("FROBNICATE".to_string());
    assert_eq!(format!("{err}"), "invalid HTTP method: FROBNICATE");
}

#[test]
fn test_xurl_error_display_token_store() {
    let err = Error::token_store("corrupt yaml");
    assert_eq!(format!("{err}"), "corrupt yaml");
}

/// A representative of every variant, with lowercase payloads so the check
/// reads the format strings rather than the data they carry.
fn one_of_each_variant() -> Vec<Error> {
    vec![
        Error::http("connection refused"),
        Error::io("permission denied"),
        Error::InvalidMethod("bad method".into()),
        Error::api(500, "server error"),
        Error::validation("missing field"),
        Error::invalid_url("ftp://example"),
        Error::InvalidPathParam {
            name: "id".into(),
            value: "1/2".into(),
        },
        Error::Internal("missing {id}".into()),
        Error::json("expected value"),
        Error::auth("token expired"),
        Error::token_store("corrupt yaml"),
        Error::AppNotFound {
            name: "ghost".into(),
            held: vec!["work".into()],
        },
        mismatch(Some("oauth1"), None, None),
        mismatch(None, Some(&["oauth1"]), None),
        mismatch(None, Some(&[]), Some(&["prod"])),
        mismatch(None, None, None),
    ]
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

/// Library convention: a Display string is a fragment an embedder can wrap,
/// so it starts lowercase, carries no `Error:` prefix, and ends without a
/// period.
#[test]
fn display_is_a_prefix_free_lowercase_fragment() {
    for err in one_of_each_variant() {
        let msg = err.to_string();
        let first = msg.chars().next().expect("non-empty display");
        assert!(
            !first.is_uppercase(),
            "{err:?} starts with an uppercase letter: {msg}"
        );
        assert!(!msg.contains("Error:"), "{err:?} carries a prefix: {msg}");
        assert!(!msg.ends_with('.'), "{err:?} ends with a period: {msg}");
    }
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

#[tokio::test]
async fn test_xurl_error_from_reqwest() {
    // A relative URL cannot be sent, so this fails before any connection.
    let result = reqwest::Client::new().get("not-a-url").send().await;
    let reqwest_err = result.expect_err("a relative URL is not sendable");
    let xurl_err: Error = reqwest_err.into();
    assert!(matches!(xurl_err, Error::Http { .. }));
}

#[test]
fn test_xurl_error_from_io() {
    let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "gone");
    let xurl_err: Error = io_err.into();
    assert!(matches!(xurl_err, Error::Io { .. }));
    assert!(format!("{xurl_err}").contains("gone"));
}

#[test]
fn test_xurl_error_from_serde_json() {
    let json_err = serde_json::from_str::<serde_json::Value>("not json").unwrap_err();
    let xurl_err: Error = json_err.into();
    assert!(matches!(xurl_err, Error::Json { .. }));
}

// ── docs_url tests ─────────────────────────────────────────────────

#[test]
fn an_enrollment_refusal_points_at_the_enrollment_recipe() {
    let refused = Error::api(403, r#"{"reason":"client-not-enrolled"}"#);
    assert_eq!(
        refused.docs_url(),
        Some("https://github.com/brettdavies/xurl-rs#x-platform-enrollment")
    );
}

#[test]
fn a_rate_limit_points_at_the_rate_limit_rules() {
    assert_eq!(
        Error::api(429, "slow down").docs_url(),
        Some("https://docs.x.com/resources/fundamentals/rate-limits")
    );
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
fn a_fault_of_the_library_points_at_the_issue_tracker() {
    let docs = Some("https://github.com/brettdavies/xurl-rs/issues");
    assert_eq!(Error::json("expected value").docs_url(), docs);
    assert_eq!(Error::Internal("missing {id}".into()).docs_url(), docs);
    assert_eq!(Error::api(418, "teapot").docs_url(), docs);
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

// ── next_action tests ──────────────────────────────────────────────

/// A failure that is not the request's fault is one to send again.
#[test]
fn a_transport_failure_and_a_server_error_are_retried() {
    assert_eq!(
        Error::http("connection refused").next_action(),
        Some(NextAction::Retry)
    );
    assert_eq!(
        Error::api(503, "unavailable").next_action(),
        Some(NextAction::Retry)
    );
}

/// The token endpoint's 403 that is no OAuth refusal means something other than
/// X's OAuth2 handler answered: a proxy or firewall in front of the endpoint, or
/// a token URL that names another service. The input to fix is the token URL
/// or the proxy, which the 403 of an API request never is, so it is its own
/// error.
#[test]
fn a_token_endpoint_403_is_a_forbidden_the_token_url_or_the_proxy_causes() {
    let forbidden = Error::TokenEndpointForbidden {
        body: "<html>Forbidden</html>".into(),
    };
    assert_eq!(forbidden.to_string(), "<html>Forbidden</html>");
    assert_eq!(forbidden.kind(), "forbidden");
    assert_eq!(forbidden.exit_code(), EXIT_GENERAL_ERROR);
    assert_eq!(forbidden.next_action(), Some(NextAction::FixInput));
    assert_eq!(
        forbidden.docs_url(),
        Some("https://github.com/brettdavies/xurl-rs#the-oauth2-token-endpoint")
    );
    assert!(forbidden.is_api(), "an HTTP error response is an API error");
    assert_eq!(
        Error::api(403, "plain forbidden").next_action(),
        None,
        "an API request's 403 keeps no step"
    );
}

/// A token endpoint answer that is no OAuth refusal and no 403, 404, 408, 429,
/// or 5xx came from the same kind of thing as the 403: the token URL or the
/// proxy is what to fix. Its reason follows its status, a 400 as
/// `invalid-request` and every other as `api-error`, and none of them is a
/// credential refusal.
#[test]
fn a_token_endpoint_status_with_no_reading_of_its_own_is_for_the_token_url_or_the_proxy() {
    for (status, kind) in [
        (400, "invalid-request"),
        (422, "invalid-request"),
        (401, "api-error"),
        (418, "api-error"),
        (302, "api-error"),
    ] {
        let unexpected = Error::TokenEndpointUnexpected {
            status,
            body: "<html>proxy</html>".into(),
        };
        assert_eq!(unexpected.to_string(), "<html>proxy</html>");
        assert_eq!(unexpected.kind(), kind, "{status}");
        assert_eq!(unexpected.exit_code(), EXIT_GENERAL_ERROR, "{status}");
        assert_eq!(
            unexpected.next_action(),
            Some(NextAction::FixInput),
            "{status}"
        );
        assert_eq!(
            unexpected.docs_url(),
            Some("https://github.com/brettdavies/xurl-rs#the-oauth2-token-endpoint"),
            "{status}"
        );
        assert!(unexpected.is_api(), "{status}");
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

/// A status the library has no reading of, a body it could not read, and a
/// broken invariant are the library's to fix.
#[test]
fn a_fault_of_the_library_is_reported() {
    let faults = [
        Error::api(418, "teapot"),
        Error::json("expected value"),
        Error::Internal("missing {id}".into()),
    ];
    for err in faults {
        assert_eq!(err.next_action(), Some(NextAction::ReportIssue), "{err:?}");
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

// ── exit_code_for_error tests ──────────────────────────────────────

#[test]
fn test_exit_code_api_401() {
    assert_eq!(
        exit_code_for_error(&Error::api(401, "unauthorized")),
        EXIT_AUTH_REQUIRED
    );
}

#[test]
fn test_exit_code_api_429() {
    assert_eq!(
        exit_code_for_error(&Error::api(429, "rate limited")),
        EXIT_RATE_LIMITED
    );
}

#[test]
fn test_exit_code_api_404() {
    assert_eq!(
        exit_code_for_error(&Error::api(404, "not found")),
        EXIT_NOT_FOUND
    );
}

#[test]
fn test_exit_code_api_500() {
    assert_eq!(
        exit_code_for_error(&Error::api(500, "server error")),
        EXIT_GENERAL_ERROR
    );
}

#[test]
fn test_exit_code_api_403() {
    assert_eq!(
        exit_code_for_error(&Error::api(403, "forbidden")),
        EXIT_GENERAL_ERROR
    );
}

#[test]
fn test_exit_code_validation() {
    assert_eq!(
        exit_code_for_error(&Error::validation("bad input")),
        EXIT_GENERAL_ERROR
    );
}

#[test]
fn test_exit_code_auth() {
    assert_eq!(
        exit_code_for_error(&Error::auth("expired")),
        EXIT_AUTH_REQUIRED
    );
}

#[test]
fn test_exit_code_token_store() {
    assert_eq!(
        exit_code_for_error(&Error::token_store("corrupt")),
        EXIT_AUTH_REQUIRED
    );
}

#[test]
fn test_exit_code_io() {
    assert_eq!(
        exit_code_for_error(&Error::io("timeout")),
        EXIT_NETWORK_ERROR
    );
}

#[test]
fn test_exit_code_http_is_network_error_whatever_the_message_says() {
    // A transport failure's message carries the URL, so digits in a path or
    // query must not be read as an HTTP status.
    for message in [
        "error sending request for url (http://127.0.0.1:1/2/tweets/search/recent?query=429)",
        "error sending request for url (http://127.0.0.1:1/2/tweets/1404)",
        "401 Unauthorized",
    ] {
        assert_eq!(
            exit_code_for_error(&Error::http(message)),
            EXIT_NETWORK_ERROR,
            "{message}"
        );
    }
}

#[test]
fn test_exit_code_json() {
    assert_eq!(
        exit_code_for_error(&Error::json("expected value")),
        EXIT_GENERAL_ERROR
    );
}

#[test]
fn test_exit_code_invalid_method() {
    assert_eq!(
        exit_code_for_error(&Error::InvalidMethod("BAD METHOD".into())),
        EXIT_GENERAL_ERROR
    );
}

#[test]
fn test_exit_code_http_generic() {
    assert_eq!(
        exit_code_for_error(&Error::http("connection refused")),
        EXIT_NETWORK_ERROR
    );
}

/// The usage code the runner returns for an invalid invocation and for a word
/// that names no command. It shares its number with the auth-mismatch code,
/// which the documented exit-code table states as one row.
#[test]
fn test_exit_usage_error_is_ex_usage() {
    assert_eq!(EXIT_USAGE_ERROR, 2);
    assert_eq!(EXIT_USAGE_ERROR, EXIT_AUTH_MISMATCH);
}

// ── source() chains ────────────────────────────────────────────────

/// The lower-level failure an error wraps, read the way an embedder would.
fn source_of(err: &Error) -> &(dyn std::error::Error + 'static) {
    std::error::Error::source(err).unwrap_or_else(|| panic!("{err:?} exposes no source"))
}

#[test]
fn an_io_failure_is_reachable_through_source() {
    let err: Error = std::io::Error::new(std::io::ErrorKind::NotFound, "no such file").into();

    let io = source_of(&err)
        .downcast_ref::<std::io::Error>()
        .expect("the source is the io::Error");
    assert_eq!(io.kind(), std::io::ErrorKind::NotFound);
    assert_eq!(err.to_string(), "no such file");
    assert_eq!(err.kind(), "io");
    assert_eq!(err.exit_code(), EXIT_NETWORK_ERROR);
}

#[tokio::test]
async fn a_transport_failure_is_reachable_through_source() {
    // A relative URL cannot be sent, so this fails before any connection.
    let reqwest_err = reqwest::Client::new()
        .get("not-a-url")
        .send()
        .await
        .expect_err("a relative URL is not sendable");
    let display = reqwest_err.to_string();

    let err: Error = reqwest_err.into();

    assert!(
        source_of(&err).downcast_ref::<reqwest::Error>().is_some(),
        "the source is the reqwest::Error"
    );
    assert_eq!(err.to_string(), display);
    assert_eq!(err.kind(), "network-error");
    assert_eq!(err.exit_code(), EXIT_NETWORK_ERROR);
}

#[test]
fn a_json_failure_is_reachable_through_source() {
    let json_err = serde_json::from_str::<serde_json::Value>("not json").unwrap_err();
    let display = json_err.to_string();

    let err: Error = json_err.into();

    assert!(
        source_of(&err)
            .downcast_ref::<serde_json::Error>()
            .is_some(),
        "the source is the serde_json::Error"
    );
    assert_eq!(err.to_string(), display);
    assert_eq!(err.kind(), "serialization");
    assert_eq!(err.exit_code(), EXIT_GENERAL_ERROR);
}

/// An error built from a message alone has nothing underneath it.
#[test]
fn an_error_with_no_lower_level_failure_has_no_source() {
    for err in [
        Error::auth("token expired"),
        Error::token_store("corrupt yaml"),
        Error::validation("bad input"),
        Error::api(500, "server error"),
    ] {
        assert!(
            std::error::Error::source(&err).is_none(),
            "{err:?} has no source"
        );
    }
}

/// Holding a cause does not cost the error its unwind safety: a `Result`
/// carrying one still crosses `catch_unwind`.
#[test]
fn an_error_is_unwind_safe() {
    fn unwind_safe<T: std::panic::UnwindSafe + std::panic::RefUnwindSafe>() {}
    unwind_safe::<Error>();
    unwind_safe::<xdk::api::MediaUploadOutcome>();
}

// ── URL and YAML classification ────────────────────────────────────

#[test]
fn a_url_parse_failure_is_an_invalid_url_with_the_parse_error_as_its_source() {
    let parse_err = url::Url::parse("http://[bad").expect_err("an unclosed IPv6 host");

    let err: Error = parse_err.into();

    assert_eq!(err.kind(), "invalid-url", "got: {err:?}");
    assert_eq!(err.exit_code(), EXIT_GENERAL_ERROR);
    assert_eq!(
        std::error::Error::source(&err).and_then(|s| s.downcast_ref::<url::ParseError>()),
        Some(&parse_err)
    );
}

#[test]
fn a_yaml_failure_is_a_token_store_error_with_the_yaml_error_as_its_source() {
    let yaml_err = serde_saphyr::from_str::<serde_json::Value>("{{{").expect_err("not YAML");
    let display = yaml_err.to_string();

    let err: Error = yaml_err.into();

    assert_eq!(err.kind(), "token-store", "got: {err:?}");
    assert_eq!(err.to_string(), display);
    assert!(
        std::error::Error::source(&err)
            .and_then(|s| s.downcast_ref::<serde_saphyr::Error>())
            .is_some(),
        "the source is the serde_saphyr::Error"
    );
}
