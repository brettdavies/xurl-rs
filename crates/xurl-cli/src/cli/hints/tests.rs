//! Unit tests for the recovery hints.

use super::*;

#[test]
fn only_a_redirect_is_said_not_to_be_followed() {
    assert!(unread_answer(302).contains("does not follow a redirect"));
    assert!(!unread_answer(401).contains("redirect"));
}

#[test]
fn a_resumed_wait_quotes_each_word_a_shell_would_split() {
    let credential = MediaCredential {
        app: Some("work".to_string()),
        auth: Some("oauth2".to_string()),
        username: Some("al ice".to_string()),
        headers: vec!["no colon here".to_string()],
        rate_limit_max_wait: None,
    };
    let step = NextStep::resume_wait("777", 30, &credential);
    assert_eq!(step.action, NextAction::ResumeWait);
    assert_eq!(step.command, None, "a hidden header makes it a template");
    assert_eq!(
        step.template.as_deref(),
        Some("xr --app work media status 777 --wait=30 --auth oauth2 -u 'al ice' -H '<value>'")
    );
}

#[test]
fn each_failure_of_the_read_after_an_upload_gets_the_step_that_fits_it() {
    let waited = std::time::Duration::from_secs(90);
    let none = MediaCredential::default();
    for error in [
        Error::http("connection reset"),
        Error::api(503, "{}"),
        Error::api(408, "{}"),
    ] {
        let hint = resume_after_upload_hint(&error, "777", waited, &none).expect("a resume hint");
        assert_eq!(hint.next_step.action, NextAction::ResumeWait, "{error}");
        assert_eq!(
            hint.next_step.command.as_deref(),
            Some("xr media status 777 --wait=90"),
            "{error}"
        );
        assert_eq!(hint.next_step.docs.as_deref(), error.docs_url(), "{error}");
    }
    let limited = resume_after_upload_hint(&Error::api(429, "{}"), "777", waited, &none)
        .expect("a step for a 429");
    assert_eq!(limited.next_step.action, NextAction::WaitAndRetry);
    assert_eq!(
        limited.next_step.command, None,
        "no reset says when the window passes"
    );
    assert_eq!(
        limited.next_step.template.as_deref(),
        Some("xr media status 777 --wait=90")
    );
    let waiting = MediaCredential {
        rate_limit_max_wait: Some(5),
        ..MediaCredential::default()
    };
    assert_eq!(
        resume_after_upload_hint(&Error::api(429, "{}"), "777", waited, &waiting)
            .expect("a step for a 429")
            .next_step
            .template
            .as_deref(),
        Some("xr --wait-on-rate-limit --rate-limit-max-wait=5 media status 777 --wait=90"),
        "the upload's own rate-limit wait carries over"
    );
    let refused = resume_after_upload_hint(&Error::api(401, "{}"), "777", waited, &none)
        .expect("a step for a 401");
    assert_eq!(refused.next_step.action, NextAction::FixInput);
    assert_eq!(refused.next_step.command, None, "never a command");
    assert_eq!(
        refused.next_step.template.as_deref(),
        Some("xr media status 777 --wait=90")
    );
    let forbidden = Error::TokenEndpointForbidden {
        body: "<html>Forbidden</html>".into(),
    };
    let refresh = resume_after_upload_hint(&forbidden, "777", waited, &none)
        .expect("a step for the token endpoint's 403, which a refresh during the wait meets");
    assert_eq!(refresh.next_step.action, NextAction::FixInput);
    assert_eq!(refresh.next_step.command, None, "never a command");
    assert_eq!(
        refresh.next_step.template.as_deref(),
        Some("xr media status 777 --wait=90"),
        "the upload is not sent again"
    );
    assert_eq!(refresh.next_step.docs.as_deref(), forbidden.docs_url());
    assert!(
        refresh.text_lines[0].contains("TOKEN_URL")
            && refresh.text_lines[0].contains("proxy")
            && refresh.text_lines[0].contains("xr media status 777 --wait=90"),
        "{:?}",
        refresh.text_lines
    );
    let unexpected = Error::TokenEndpointUnexpected {
        status: 401,
        body: "<html>Unauthorized</html>".into(),
    };
    let refresh = resume_after_upload_hint(&unexpected, "777", waited, &none)
        .expect("a step for a token endpoint 401 that is no OAuth refusal");
    assert_eq!(refresh.next_step.action, NextAction::FixInput);
    assert_eq!(refresh.next_step.command, None, "never a command");
    assert_eq!(
        refresh.next_step.template.as_deref(),
        Some("xr media status 777 --wait=90"),
        "the upload is not sent again"
    );
    assert_eq!(refresh.next_step.docs.as_deref(), unexpected.docs_url());
    assert!(
        refresh.text_lines[0].contains("answered 401")
            && refresh.text_lines[0].contains("TOKEN_URL"),
        "{:?}",
        refresh.text_lines
    );
    assert!(
        resume_after_upload_hint(&Error::api(404, "{}"), "777", waited, &none).is_none(),
        "a 404 keeps its own step"
    );
    assert!(
        resume_after_upload_hint(&Error::api(403, "{}"), "777", waited, &none).is_none(),
        "an API 403 keeps its own step"
    );
}

#[test]
fn register_app_offers_a_template_and_no_command() {
    let step = NextStep::register_app();
    assert_eq!(step.action, NextAction::RegisterApp);
    assert!(step.command.is_none(), "never both");
    let template = step.template.as_deref().unwrap();
    assert!(template.contains("<client-id>"));
    assert!(
        template.ends_with("--client-secret-file -"),
        "the secret is piped, never an argument: {template}"
    );
}

#[test]
fn sign_in_picks_the_form_the_caller_can_run() {
    assert_eq!(
        NextStep::sign_in(None, false).command.as_deref(),
        Some("xr auth oauth2")
    );
    assert_eq!(
        NextStep::sign_in(Some("work"), true).command.as_deref(),
        Some("xr auth oauth2 --no-browser --step 1 --app work")
    );
}

#[test]
fn enroll_app_carries_only_docs() {
    let step = NextStep::enroll_app("https://example.test/#enrollment".to_string());
    assert_eq!(step.action, NextAction::EnrollApp);
    assert!(step.command.is_none() && step.template.is_none());
    assert!(step.docs.is_some());
}

#[test]
fn inspect_store_and_select_app_carry_a_runnable_command() {
    assert_eq!(
        NextStep::inspect_store().command.as_deref(),
        Some("xr auth status")
    );
    assert_eq!(NextStep::inspect_store().docs.as_deref(), Some(STORE_DOCS));
    let page = NextStep::inspect_store_page();
    assert_eq!(page.action, NextAction::InspectStore);
    assert!(page.command.is_none() && page.template.is_none());
    assert_eq!(page.docs.as_deref(), Some(STORE_DOCS));
    let step = NextStep::select_app("xr auth oauth2 --app work".to_string());
    assert_eq!(step.action, NextAction::SelectApp);
    assert_eq!(step.command.as_deref(), Some("xr auth oauth2 --app work"));
}

#[test]
fn a_name_the_shell_would_split_is_quoted() {
    assert_eq!(quote_app_name("work"), "work");
    assert_eq!(quote_app_name("my.app-2_x"), "my.app-2_x");
    assert_eq!(quote_app_name("my app"), "'my app'");
    assert_eq!(quote_app_name(""), "''");
    assert_eq!(quote_app_name("it's"), r"'it'\''s'");
}

fn argv(invocation: &str) -> Vec<String> {
    invocation.split(' ').map(str::to_string).collect()
}

#[test]
fn a_sign_in_that_ended_without_a_code_runs_again_as_given() {
    let invocation = argv("xurl-rs auth oauth2 work --app my.app --output json");
    for message in [
        CALLBACK_INVALID_STATE,
        CALLBACK_EMPTY_CODE,
        CALLBACK_TIMED_OUT,
    ] {
        let hint = sign_in_again_hint(&Error::auth(message), &invocation).expect("a hint");
        assert_eq!(hint.next_step.action, NextAction::SignIn, "{message}");
        assert_eq!(
            hint.next_step.command.as_deref(),
            Some("xr auth oauth2 work --app my.app --output json"),
            "{message}"
        );
        assert!(hint.next_step.template.is_none(), "never both");
    }
}

#[test]
fn a_sign_in_that_could_not_open_the_browser_runs_without_one() {
    let hint = sign_in_again_hint(
        &Error::auth(BROWSER_OPEN_FAILED),
        &argv("xr auth oauth2 --app work"),
    )
    .expect("a hint");
    assert_eq!(hint.next_step.action, NextAction::SignIn);
    assert_eq!(
        hint.next_step.command.as_deref(),
        Some("xr auth oauth2 --app work --no-browser")
    );
}

#[test]
fn a_sign_in_the_authorization_server_refused_runs_again() {
    let refused = format!("{CALLBACK_PROVIDER_REFUSED}: access_denied (The user denied access)");
    let hint = sign_in_again_hint(&Error::auth(refused), &argv("xr auth oauth2 --app work"))
        .expect("a hint");
    assert_eq!(hint.next_step.action, NextAction::SignIn);
    assert_eq!(
        hint.next_step.command.as_deref(),
        Some("xr auth oauth2 --app work")
    );
}

#[test]
fn a_headless_step_two_starts_over_at_step_one() {
    for invocation in [
        "xr --output json auth oauth2 --no-browser --step 2 --auth-url http://localhost:8080/callback?error=access_denied --app work",
        "xr --output json auth oauth2 --no-browser --step=2 --auth-url=- --app work",
    ] {
        let step = NextStep::sign_in_again(&argv(invocation), false);
        let command = step.command.expect("a command");
        assert!(
            command == "xr --output json auth oauth2 --no-browser --step 1 --app work"
                || command == "xr --output json auth oauth2 --no-browser --step=1 --app work",
            "{invocation} -> {command}"
        );
    }
}

#[test]
fn a_step_two_that_refused_its_redirect_url_starts_over_at_step_one() {
    let invocation = argv(
        "xr --output json auth oauth2 --no-browser --step 2 --auth-url http://localhost:8080/callback?code=abc --app work",
    );
    for message in [
        REDIRECT_MISSING_STATE,
        REDIRECT_STATE_MISMATCH,
        REDIRECT_MISSING_CODE,
    ] {
        let hint = sign_in_again_hint(&Error::auth(message), &invocation).expect("a hint");
        assert_eq!(hint.next_step.action, NextAction::SignIn, "{message}");
        assert_eq!(
            hint.next_step.command.as_deref(),
            Some("xr --output json auth oauth2 --no-browser --step 1 --app work"),
            "{message}"
        );
    }
}

/// The refresh step names the app the run used, the default one included,
/// and the format it carries on the way out is the failed run's.
#[test]
fn a_refresh_step_names_the_app_and_takes_the_format_the_run_ran_in() {
    use crate::cli::output::OutputFormat;
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let store = two_signed_in_apps(&tmp);
    let refused = Error::auth(format!("{REFRESH_TOKEN_REFUSED}: HTTP 400"));
    for (format, headless, expected) in [
        (
            OutputFormat::Json,
            true,
            "xr --output json auth oauth2 bob --no-browser --step 1 --app work",
        ),
        (
            OutputFormat::Yaml,
            true,
            "xr --output yaml auth oauth2 bob --no-browser --step 1 --app work",
        ),
        (OutputFormat::Text, false, "xr auth oauth2 bob --app work"),
    ] {
        let hint =
            refresh_refused_hint(&snapshot_of(&store), &refused, &argv("xr whoami"), headless)
                .expect("a hint");
        let carried = crate::cli::rerun::carry(
            hint.next_step.clone(),
            &format,
            crate::cli::rerun::FormatSpelling::default(),
        );
        assert_eq!(carried.command.as_deref(), Some(expected), "{format:?}");
        assert!(
            hint.text_lines[0].ends_with(hint.next_step.command.as_deref().unwrap_or_default()),
            "the text names the step it carries: {:?}",
            hint.text_lines
        );
    }
}

#[test]
fn a_select_app_sign_in_keeps_the_invocation_under_the_other_app() {
    for (invocation, no_browser, app, expected) in [
        (
            "xr --app blank --output json auth oauth2 alice --no-browser --step 1 --scopes tweet.read",
            true,
            "myapp",
            "xr --output json auth oauth2 alice --no-browser --step 1 --scopes tweet.read --app myapp",
        ),
        (
            "xr --output json auth oauth2 --app=blank --no-browser --step=1",
            true,
            "my app",
            "xr --output json auth oauth2 --no-browser --step=1 --app 'my app'",
        ),
        (
            "xr --output json auth oauth2",
            true,
            "myapp",
            "xr --output json auth oauth2 --no-browser --app myapp",
        ),
        (
            "xr auth oauth2",
            false,
            "myapp",
            "xr auth oauth2 --app myapp",
        ),
        (
            "xr --output json auth oauth2 --no-browser=true --step 1",
            true,
            "myapp",
            "xr --output json auth oauth2 --step 1 --no-browser --app myapp",
        ),
        (
            "xr --output json auth oauth2 --no-browser=false --step 1",
            true,
            "myapp",
            "xr --output json auth oauth2 --step 1 --no-browser --app myapp",
        ),
        (
            "xr auth oauth2 --no-browser=true --step 1",
            false,
            "myapp",
            "xr auth oauth2 --no-browser=true --step 1 --app myapp",
        ),
    ] {
        let step = NextStep::select_app_sign_in(&argv(invocation), no_browser, app);
        assert_eq!(step.action, NextAction::SelectApp, "{invocation}");
        assert_eq!(step.command.as_deref(), Some(expected), "{invocation}");
    }
}

/// The redirect URL holds an authorization code, which no step carries.
#[test]
fn a_select_app_sign_in_from_step_two_starts_at_step_one_without_the_code() {
    let invocation = argv(
        "xr --output json auth oauth2 --no-browser --step 2 --auth-url http://localhost:8080/callback?code=SECRET&state=s --app blank",
    );
    let step = NextStep::select_app_sign_in(&invocation, true, "myapp");
    assert_eq!(
        step.command.as_deref(),
        Some("xr --output json auth oauth2 --no-browser --step 1 --app myapp")
    );
}

/// The URL holds an authorization code, so no spelling of it survives,
/// and the template names the app once.
#[test]
fn step_two_again_leaves_the_url_to_the_caller_and_names_the_app_once() {
    let url = "http://localhost:8080/callback?code=SECRET&state=s";
    let again = |given: &str, app| NextStep::step_two_again(&argv(&given.replace("URL", url)), app);
    for given in [
        "xr auth oauth2 alice --no-browser --step 2 --auth-url URL",
        "xr auth oauth2 alice --no-browser --step 2 --auth-url=URL",
        "xr auth oauth2 alice --no-browser --step 2 --auth-url -",
    ] {
        let step = again(given, None);
        assert_eq!(step.action, NextAction::FixInput, "{given}");
        assert!(step.command.is_none(), "{given}");
        assert_eq!(
            step.template.as_deref(),
            Some("xr auth oauth2 alice --no-browser --step 2 --auth-url <redirect-url>"),
            "{given}"
        );
    }
    for given in [
        "xr --app here auth oauth2 --no-browser --step 2 --auth-url URL",
        "xr auth oauth2 --no-browser --step 2 --auth-url URL --app=here",
    ] {
        assert_eq!(
            again(given, Some("my app")).template.as_deref(),
            Some("xr --app 'my app' auth oauth2 --no-browser --step 2 --auth-url <redirect-url>"),
            "{given}"
        );
    }
    assert_eq!(
        again("xr --app here auth oauth2 --step 2 --auth-url URL", None)
            .template
            .as_deref(),
        Some("xr --app here auth oauth2 --step 2 --auth-url <redirect-url>"),
        "with no app to move to, the one given stays"
    );
}

/// A store holding `work` and `home`, on `active`, beside a flow step 1
/// saved for `saved_app`.
fn snapshot_with_saved_flow(
    tmp: &tempfile::TempDir,
    saved_app: &str,
    active: &str,
) -> StoreSnapshot {
    let path = tmp.path().join("auth.yml");
    let mut store = xdk::store::TokenStore::new_with_path(&path.to_string_lossy());
    store
        .add_app("work", "CLIENT-ID", "SECRET")
        .expect("add app");
    store
        .add_app("home", "CLIENT-ID", "SECRET")
        .expect("add app");
    let flow = xdk::auth::pending::PendingOAuth2State {
        code_verifier: "verifier".to_string(),
        state: "state".to_string(),
        client_id: "saved-client-id".to_string(),
        app_name: saved_app.to_string(),
        created_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after epoch")
            .as_secs(),
        scopes: Vec::new(),
    };
    xdk::auth::pending::save(&flow, &xdk::auth::pending::pending_path_for_store(&path))
        .expect("save the flow");
    StoreSnapshot::new(&store, active, false)
}

#[test]
fn another_apps_flow_finishes_there_when_the_store_holds_that_app() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let snapshot = snapshot_with_saved_flow(&tmp, "work", "home");
    let invocation = argv("xr auth oauth2 --no-browser --step 2 --auth-url URL");
    let refused = Error::auth(format!("{PENDING_APP_MISMATCH} \"work\" (client_id: x)"));

    let hint = pending_app_hint(&snapshot, &refused, &invocation).expect("a hint");

    assert_eq!(hint.next_step.action, NextAction::FixInput);
    assert_eq!(
        hint.next_step.template.as_deref(),
        Some("xr --app work auth oauth2 --no-browser --step 2 --auth-url <redirect-url>")
    );
    assert!(pending_app_hint(&snapshot, &Error::auth("something else"), &invocation).is_none());
}

/// `--app <saved>` would refuse the same way on this app, and name an
/// unknown app otherwise, so the only way on is a new flow.
#[test]
fn a_flow_no_stored_app_can_finish_starts_over_at_step_one() {
    for (saved_app, active) in [("home", "home"), ("gone", "home")] {
        let tmp = tempfile::TempDir::new().expect("tempdir");
        let snapshot = snapshot_with_saved_flow(&tmp, saved_app, active);
        let refused = Error::auth(format!("{PENDING_APP_MISMATCH} {saved_app:?}"));

        let hint = pending_app_hint(
            &snapshot,
            &refused,
            &argv("xr auth oauth2 --no-browser --step 2 --auth-url URL"),
        )
        .expect("a hint");

        assert_eq!(hint.next_step.action, NextAction::SignIn, "{saved_app}");
        assert_eq!(
            hint.next_step.command.as_deref(),
            Some("xr auth oauth2 --no-browser --step 1"),
            "{saved_app}"
        );
    }
}

#[test]
fn a_flow_with_nothing_to_finish_or_other_scopes_starts_over_at_step_one() {
    let invocation = argv("xr auth oauth2 --no-browser --step 2 --auth-url URL --scopes dm.read");
    for message in [
        PENDING_NOT_FOUND.to_string(),
        PENDING_EXPIRED.to_string(),
        format!("{PENDING_SCOPE_MISMATCH} tweet.read, but this step names dm.read."),
    ] {
        let hint = sign_in_again_hint(&Error::auth(message.clone()), &invocation).expect("a hint");
        assert_eq!(hint.next_step.action, NextAction::SignIn, "{message}");
        assert_eq!(
            hint.next_step.command.as_deref(),
            Some("xr auth oauth2 --no-browser --step 1 --scopes dm.read"),
            "{message}"
        );
    }
}

#[test]
fn a_saved_file_that_does_not_parse_or_a_code_x_would_not_exchange_starts_over() {
    let invocation = argv("xr auth oauth2 --no-browser --step 2 --auth-url URL");
    for message in [
        format!("{PENDING_INVALID} (cause: bad yaml)"),
        format!("{TOKEN_EXCHANGE_CODE_REFUSED}: HTTP 400 Bad Request — invalid_grant: spent"),
        TOKEN_EXCHANGE_NO_TOKEN.to_string(),
        format!("{TOKEN_EXCHANGE_NO_TOKEN} (cause: not JSON)"),
    ] {
        let hint = sign_in_again_hint(&Error::auth(message.clone()), &invocation).expect("a hint");
        assert_eq!(hint.next_step.action, NextAction::SignIn, "{message}");
        assert_eq!(
            hint.next_step.command.as_deref(),
            Some("xr auth oauth2 --no-browser --step 1"),
            "{message}"
        );
    }
}

/// The message names what to change, and another sign-in would end at the
/// same refusal, so the step sends nobody back to the browser.
#[test]
fn a_refused_client_or_a_file_xr_will_not_read_is_fixed_with_no_invocation() {
    for message in [
        format!("{TOKEN_EXCHANGE_CLIENT_REFUSED}: HTTP 401 Unauthorized — invalid_client: no"),
        format!("{PENDING_PERMISSIONS}: /tmp/x.pending: expected mode 0600, got 0644"),
    ] {
        let hint = sign_in_fault_hint(&Error::auth(message.clone())).expect("a hint");
        assert_eq!(hint.next_step, NextStep::fix_input(None), "{message}");
        assert!(!hint.text_lines.is_empty(), "{message}");
        assert!(
            sign_in_again_hint(&Error::auth(message.clone()), &[]).is_none(),
            "{message}"
        );
    }
    assert!(sign_in_fault_hint(&Error::auth("something else")).is_none());
}

#[test]
fn a_url_that_does_not_parse_is_asked_for_again() {
    let refused = Error::auth_with_cause(REDIRECT_INVALID_URL, &"relative URL without a base");
    let hint = redirect_url_again_hint(
        &refused,
        &argv("xr auth oauth2 --no-browser --step 2 --auth-url nope"),
    )
    .expect("a hint");
    assert_eq!(hint.next_step.action, NextAction::FixInput);
    assert_eq!(
        hint.next_step.template.as_deref(),
        Some("xr auth oauth2 --no-browser --step 2 --auth-url <redirect-url>")
    );
    assert!(redirect_url_again_hint(&Error::auth("other"), &[]).is_none());
}

#[test]
fn another_auth_failure_gets_no_sign_in_again() {
    let invocation = argv("xr auth oauth2");
    assert!(
        sign_in_again_hint(
            &Error::auth("could not bind callback listener"),
            &invocation
        )
        .is_none()
    );
    assert!(sign_in_again_hint(&Error::http(CALLBACK_INVALID_STATE), &invocation).is_none());
}

fn step(error: &Error) -> Option<NextStep> {
    general_hint(error, "xr post --help").map(|hint| hint.next_step)
}

#[test]
fn a_failure_that_is_not_the_requests_fault_is_retried() {
    assert_eq!(
        step(&Error::http("connection refused")),
        Some(NextStep::retry(None))
    );
    let server = step(&Error::api(503, "unavailable")).expect("a step");
    assert_eq!(server.action, NextAction::Retry);
    assert!(server.command.is_none() && server.template.is_none());
    assert!(server.docs.is_some(), "X's page on response codes");
}

#[test]
fn a_refused_input_is_fixed_and_carries_no_invocation() {
    let not_found = step(&Error::api(404, "no such post")).expect("a step");
    assert_eq!(not_found.action, NextAction::FixInput);
    assert!(not_found.command.is_none() && not_found.template.is_none());
    assert!(not_found.docs.is_some(), "X's page on response codes");
    assert_eq!(
        step(&Error::io("permission denied")),
        Some(NextStep::fix_input(None))
    );
    assert_eq!(
        step(&Error::validation("media processing failed")),
        Some(NextStep::fix_input(None))
    );
}

#[test]
fn a_fault_of_xr_names_the_issue_tracker() {
    for error in [
        Error::Internal("missing {id}".into()),
        Error::json("expected value"),
        Error::api(418, "teapot"),
    ] {
        let step = step(&error).expect("a step");
        assert_eq!(step.action, NextAction::ReportIssue, "{error:?}");
        assert_eq!(
            step.docs.as_deref(),
            Some("https://github.com/brettdavies/xurl-rs/issues")
        );
    }
}

#[test]
fn a_refused_method_url_or_path_value_takes_the_commands_help() {
    for error in [
        Error::InvalidMethod("FETCH".into()),
        Error::invalid_url("ftp://example"),
        Error::InvalidPathParam {
            name: "id".into(),
            value: "1/2".into(),
        },
    ] {
        assert_eq!(
            step(&error),
            Some(NextStep::show_help("xr post --help".to_string())),
            "{error:?}"
        );
    }
}

#[test]
fn a_credential_failure_gets_no_general_step() {
    assert_eq!(step(&Error::auth("token expired")), None);
    assert_eq!(step(&Error::api(403, "plain forbidden")), None);
    assert_eq!(step(&Error::api(429, "slow down")), None);
}

/// The confirming invocation is a template, quoted so it runs as
/// printed, and it names the binary however it was started.
#[test]
fn confirm_is_the_invocation_with_force_and_never_a_command() {
    let invocation: Vec<String> = ["/usr/local/bin/xr", "auth", "apps", "remove", "my app"]
        .iter()
        .map(|arg| (*arg).to_string())
        .collect();
    let step = NextStep::confirm(&invocation, None);
    assert_eq!(step.action, NextAction::Confirm);
    assert!(
        step.command.is_none(),
        "running it destroys; the caller decides"
    );
    assert_eq!(
        step.template.as_deref(),
        Some("xr auth apps remove 'my app' --force")
    );
}

/// A refusal that names the app its command acts on pins it into the
/// template, once, whether or not the invocation named it.
#[test]
fn confirm_names_the_app_the_refusal_acts_on() {
    let words = |args: &[&str]| -> Vec<String> { args.iter().map(|a| (*a).to_string()).collect() };

    let from_the_environment =
        NextStep::confirm(&words(&["xr", "auth", "clear", "--all"]), Some("second"));
    assert_eq!(
        from_the_environment.template.as_deref(),
        Some("xr --app second auth clear --all --force")
    );
    let named = NextStep::confirm(
        &words(&["xr", "--app=second", "auth", "clear", "--all"]),
        Some("second"),
    );
    assert_eq!(
        named.template.as_deref(),
        Some("xr --app second auth clear --all --force")
    );
    let unnamed = NextStep::confirm(&words(&["xr", "auth", "clear", "--all"]), None);
    assert_eq!(
        unnamed.template.as_deref(),
        Some("xr auth clear --all --force")
    );
}

fn snapshot_of(store: &xdk::store::TokenStore) -> StoreSnapshot {
    StoreSnapshot::new(store, "work", false)
}

/// Two signed-in apps, `personal` (the default, holding `alice`) and
/// `work` (holding `bob`), each with a client id.
fn two_signed_in_apps(tmp: &tempfile::TempDir) -> xdk::store::TokenStore {
    let mut store =
        xdk::store::TokenStore::new_with_path(&tmp.path().join("auth.yml").to_string_lossy());
    for (app, login) in [("personal", "alice"), ("work", "bob")] {
        store.add_app(app, "CLIENT-ID", "SECRET").expect("add app");
        store
            .save_oauth2_token_for_app(app, login, "AT", "RT", u64::MAX)
            .expect("save token");
    }
    store.set_default_app("personal").expect("default");
    store
}

#[test]
fn a_login_another_app_holds_reruns_there() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let store = two_signed_in_apps(&tmp);
    let hint = choose_hint(
        &snapshot_of(&store),
        &words(&["xr", "--app", "work", "whoami", "-u", "alice"]),
        true,
    );
    assert_eq!(
        hint.next_step,
        NextStep::select_app("xr --app personal whoami -u alice".to_string())
    );
}

/// The step never names an app that holds only other logins: rerunning
/// there refuses the same way, and the next step points back.
#[test]
fn a_login_no_app_holds_signs_in_under_that_name_where_the_rerun_looks() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let store = two_signed_in_apps(&tmp);
    let hint = choose_hint(
        &snapshot_of(&store),
        &words(&["xr", "--app", "work", "whoami", "-u", "nobody"]),
        true,
    );
    assert_eq!(
        hint.next_step,
        NextStep::sign_in_as(Some("nobody"), Some("work"), true)
    );
    assert_eq!(
        hint.next_step.command.as_deref(),
        Some("xr auth oauth2 nobody --no-browser --step 1 --app work")
    );
    assert_eq!(
        hint.text_lines[0],
        r#"No app holds the login "nobody". App "work" holds: bob."#
    );

    let on_default = StoreSnapshot::new(&store, "personal", false);
    let hint = choose_hint(
        &on_default,
        &words(&["xr", "whoami", "-u", "nobody"]),
        false,
    );
    assert_eq!(
        hint.next_step.command.as_deref(),
        Some("xr auth oauth2 nobody --app personal")
    );
}

/// An app that holds only a bearer token or OAuth1 keys is not signed
/// in: a rerun there finds no login either.
#[test]
fn an_app_holding_no_login_is_not_offered_as_signed_in() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let mut store =
        xdk::store::TokenStore::new_with_path(&tmp.path().join("auth.yml").to_string_lossy());
    for app in ["work", "other"] {
        store.add_app(app, "CLIENT-ID", "SECRET").expect("add app");
    }
    store.set_default_app("work").expect("default");
    store
        .save_bearer_token_for_app("other", "BEARER")
        .expect("save bearer");
    store
        .save_oauth1_tokens_for_app("other", "AT", "TS", "CK", "CS")
        .expect("save oauth1");

    let hint = choose_hint(&snapshot_of(&store), &words(&["xr", "whoami"]), true);

    assert_eq!(
        hint.next_step,
        NextStep::sign_in_as(None, Some("work"), true)
    );
}

/// A rerun never echoes a header value, whichever way the header is
/// spelled: its name stays, its value becomes `<value>`, and the step
/// is a template.
#[test]
fn a_rerun_hides_each_header_value() {
    let invocation: Vec<String> = [
        "xr",
        "-H",
        "X-Api-Key: SEKRET1",
        "--header=X-Other: SEKRET2",
        "-HX-Third: SEKRET3",
        "--header",
        "X-Fourth: SEKRET4",
        "/2/users/me",
    ]
    .iter()
    .map(|arg| (*arg).to_string())
    .collect();

    let rerun = rerun_command(&invocation, None, None);

    assert!(rerun.hid_a_value);
    assert!(!rerun.line.contains("SEKRET"), "{}", rerun.line);
    assert_eq!(
        rerun.line,
        "xr -H 'X-Api-Key: <value>' -H 'X-Other: <value>' -H 'X-Third: <value>' \
         -H 'X-Fourth: <value>' /2/users/me"
    );
    let step = rerun.select_app();
    assert_eq!(step.command, None);
    assert_eq!(step.template.as_deref(), Some(rerun.line.as_str()));
    let step = rerun.fix_input();
    assert_eq!(step.command, None);
    assert_eq!(step.template.as_deref(), Some(rerun.line.as_str()));
}

/// A rerun with no header is a command to run as it stands.
#[test]
fn a_rerun_without_a_header_is_a_command() {
    let invocation: Vec<String> = ["xr", "whoami"].iter().map(|a| (*a).to_string()).collect();

    let rerun = rerun_command(&invocation, Some("work"), None);

    assert!(!rerun.hid_a_value);
    assert_eq!(
        rerun.fix_input().command.as_deref(),
        Some("xr --app work whoami")
    );
    assert_eq!(
        rerun.select_app().command.as_deref(),
        Some("xr --app work whoami")
    );
}

/// A rerun against another app names that app once, under the name
/// every hint gives the binary: the `--app` the caller passed is
/// dropped in either spelling, since clap refuses the flag twice.
#[test]
fn a_rerun_replaces_the_app_the_invocation_named() {
    use clap::Parser as _;
    let rerun = |args: &[&str]| {
        let invocation: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        rerun_with_app(&invocation, "personal").line
    };
    assert!(
        crate::cli::Cli::try_parse_from(["xr", "--app", "a", "--app", "b", "whoami"]).is_err(),
        "clap takes --app once"
    );
    assert_eq!(
        rerun(&["xr", "--app", "work", "whoami"]),
        "xr --app personal whoami"
    );
    assert_eq!(
        rerun(&["xr", "--output", "json", "whoami", "--app=work"]),
        "xr --app personal --output json whoami"
    );
    assert_eq!(
        rerun(&["/usr/local/bin/xr", "whoami"]),
        "xr --app personal whoami"
    );
    assert_eq!(
        rerun(&["xr", "post", "--", "--app", "is text"]),
        "xr --app personal post -- --app 'is text'"
    );
}

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_string()).collect()
}

/// Every spelling of the port the caller gave is dropped and `--port 0`
/// takes its place, before a `--` when there is one, so a program's own
/// arguments are never read as `listen`'s.
#[test]
fn a_taken_port_reruns_listen_on_port_zero() {
    let rerun = |args: &[&str]| NextStep::listen_on_free_port(&words(args));
    for given in [
        &["--port", "8080"][..],
        &["--port=8080"],
        &["-p", "8080"],
        &["-p8080"],
        &["-p=8080"],
    ] {
        let mut args = vec!["/usr/local/bin/xr", "webhooks", "listen"];
        args.extend_from_slice(given);
        let step = rerun(&args);
        assert_eq!(step.action, NextAction::FixInput, "{given:?}");
        assert_eq!(
            step.command.as_deref(),
            Some("xr webhooks listen --port 0"),
            "{given:?}"
        );
        assert!(step.template.is_none(), "{given:?}");
    }
    assert_eq!(
        rerun(&[
            "xr",
            "webhooks",
            "listen",
            "--port",
            "8080",
            "--",
            "./handle.sh",
            "--port",
            "9"
        ])
        .command
        .as_deref(),
        Some("xr webhooks listen --port 0 -- ./handle.sh --port 9")
    );
}

/// A header often carries a credential, so with any `-H` the rerun is a
/// template that names each header and hides its value.
#[test]
fn a_taken_port_with_headers_reruns_as_a_template_that_hides_each_value() {
    let step = NextStep::listen_on_free_port(&words(&[
        "xr",
        "webhooks",
        "listen",
        "-H",
        "Authorization: Bearer abc",
        "--header=X-Team: blue",
        "-HX-Trace:zz9",
    ]));
    assert_eq!(step.action, NextAction::FixInput);
    assert!(step.command.is_none(), "{step:?}");
    let template = step.template.as_deref().expect("a template");
    assert_eq!(
        template,
        "xr webhooks listen -H 'Authorization: <value>' -H 'X-Team: <value>' \
         -H 'X-Trace: <value>' --port 0"
    );
    for secret in ["abc", "blue", "zz9"] {
        assert!(!template.contains(secret), "{template}");
    }
}

/// The window is the arrival minute and the minute after it, across an
/// hour, a day, a month, and a year.
#[test]
fn a_replay_window_spans_the_arrival_minute_and_the_next() {
    for (received_at, from, to) in [
        (1_792_681_470, "202610221504", "202610221505"),
        (1_792_684_770, "202610221559", "202610221600"),
        (1_793_491_199, "202610312359", "202611010000"),
        (1_798_761_540, "202612312359", "202701010000"),
    ] {
        let step = NextStep::replay_window(received_at);
        assert_eq!(step.action, NextAction::RunCommand);
        assert!(step.command.is_none(), "only the caller knows the id");
        assert_eq!(
            step.template.as_deref(),
            Some(format!("xr webhooks replay <WEBHOOK_ID> --from {from} --to {to}").as_str()),
            "received at {received_at}"
        );
    }
}

#[test]
fn display_invocation_prefers_the_runnable_form() {
    assert_eq!(
        NextStep::sign_in(None, false).display_invocation(),
        Some("xr auth oauth2")
    );
    assert!(
        NextStep::register_app()
            .display_invocation()
            .unwrap()
            .contains("<name>")
    );
    assert!(
        NextStep::enroll_app("https://example.test".to_string())
            .display_invocation()
            .is_none()
    );
}

#[test]
fn a_store_that_holds_no_app_says_so_and_one_that_holds_some_names_them() {
    let none = Error::AppNotFound {
        name: "ghost".to_string(),
        held: Vec::new(),
    };
    let some = Error::AppNotFound {
        name: "ghost".to_string(),
        held: vec!["a".to_string(), "b".to_string()],
    };

    assert_eq!(
        store_name_hint(&none).expect("a hint").text_lines,
        ["The store holds no apps. Run: xr auth status"]
    );
    assert_eq!(
        store_name_hint(&some).expect("a hint").text_lines,
        ["The store holds the apps a, b. Run: xr auth status"]
    );
}

#[test]
fn a_store_refusal_gets_the_hint_of_its_own_ending_or_none() {
    let taken = Error::token_store(format!("app \"a\" {APP_NAME_TAKEN}"));
    let missing = Error::token_store(format!("user \"u\" {USER_NOT_FOUND}"));
    let other = Error::token_store("the store could not be written");

    assert_eq!(
        store_name_hint(&taken).expect("a hint").text_lines,
        ["List the apps the store holds, and pick a name none of them has. Run: xr auth status"]
    );
    assert_eq!(
        store_name_hint(&missing).expect("a hint").text_lines,
        ["List the logins the app holds. Run: xr auth status"]
    );
    assert!(store_name_hint(&other).is_none());
}
