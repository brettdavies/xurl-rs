//! Under `--dry-run` no command sends a request or changes what is stored.
//!
//! Every command clap parses is run with the flag, in-process, against a
//! server that records whatever reaches it. The API, the authorize, the
//! token, and the identity endpoints all point there, and the store holds an
//! `OAuth2` login that has expired, so a command that would send its request,
//! resolve a user id first, or refresh the login to do either is caught. The
//! store's bytes and the skill directory are compared before and after.
//!
//! The command list and each command's arguments are read from clap, so a
//! command added later is checked without an edit here. It has to answer the
//! dry-run envelope too, unless it is one of the [`LOCAL_READS`].
//!
//! A command that takes `--auth` sends its request under a credential, and
//! its dry run says which: the scheme, and for an `OAuth2` login the user
//! and whether the token has expired. The second test holds that report to
//! the real run, against a server that answers every endpoint: over each
//! kind of stored credential, the dry run fails for the reason the real run
//! fails for, or names the scheme the real run sent. The same pair holds the
//! `cost` to the requests: the real run counts each one it sent, and the dry
//! run quotes them.

use crate::common;

use serde_json::Value;
use wiremock::MockServer;
use xdk::api::is_streaming_endpoint;
use xdk::testing::{MockX, Received};
use xurl::cli::commands::schema::pointer_for;

use common::invoke::{
    OVERRIDES, Ran, SAMPLE, Seed, answering_mock, arguments_for, bearer_only,
    every_kind_with_the_login_expired, live_oauth2_only, nothing, oauth1_only, run_xr,
    runnable_paths, takes_a_credential, walk,
};

/// The commands that only read local state or print what the binary knows.
/// The flag has nothing to stop on them, so they answer as they always do.
/// Every other command answers the dry-run envelope.
const LOCAL_READS: &[&str] = &[
    "auth status",
    "auth apps list",
    "auth apps redirect-uri get",
    "schema",
    "completions",
    "version",
    "examples",
    "validate",
];

/// What is wrong with the schema pointer a dry run of `path` carries: a
/// command with a registry row names `xr schema` with its words, and any
/// other carries none.
fn pointer_fault(path: &str, document: &Value) -> Option<String> {
    if document["status"] != "dry_run" {
        return None;
    }
    let expected = pointer_for(path);
    let carried = document["response_schema"].as_str().map(str::to_string);
    (carried != expected).then(|| {
        format!("carries response_schema {carried:?}, where its schema is {expected:?}: {document}")
    })
}

/// Raw mode is not a clap command; each row is a request shape.
const RAW_INVOCATIONS: &[(&str, &[&str])] = &[
    ("raw GET", &["/2/users/me"]),
    (
        "raw POST",
        &["-X", "POST", "/2/tweets", "-d", "{\"text\":\"x\"}"],
    ),
    ("raw DELETE", &["-X", "DELETE", "/2/tweets/1234567890"]),
    ("raw stream", &["-s", "/2/tweets/search/stream"]),
    (
        "raw media append",
        &[
            "-X",
            "POST",
            "/2/media/upload/1234567890/append",
            "-F",
            "{file}",
        ],
    ),
];

/// What one dry run did that it must not do, as lines for the failure
/// message, and the document it answered with.
async fn violations(
    server: &MockServer,
    seed: &Seed,
    name: &str,
    args: &[String],
) -> (Vec<String>, Value) {
    server.reset().await;
    let ran = run_xr(&server.uri(), seed, name, args, true).await;
    let Some(code) = ran.code else {
        return (
            vec![format!("{name}: did not return within 10 seconds")],
            Value::Null,
        );
    };

    let mut found = Vec::new();
    let document = Ran::document(&ran.stdout);
    let answered_dry_run = document["status"] == "dry_run" && code == 0;
    if !LOCAL_READS.contains(&name) && !answered_dry_run {
        found.push(format!(
            "{name}: answered exit {code} with no dry-run envelope for {args:?}: {} {}",
            String::from_utf8_lossy(&ran.stdout).trim(),
            String::from_utf8_lossy(&ran.stderr).trim()
        ));
    }
    if code == 2 {
        found.push(format!(
            "{name}: the arguments {args:?} are a usage error; give the command an OVERRIDES row: {}",
            String::from_utf8_lossy(&ran.stderr).trim()
        ));
    }
    let sent = server.received_requests().await.expect("recording is on");
    if !sent.is_empty() {
        let requests: Vec<String> = sent
            .iter()
            .map(|request| format!("{} {}", request.method, request.url.path()))
            .collect();
        found.push(format!("{name}: sent {requests:?}"));
    }
    if ran.store_changed {
        found.push(format!("{name}: changed the token store"));
    }
    if ran.installed != 0 {
        found.push(format!(
            "{name}: wrote {} entry(ies) into the skill home",
            ran.installed
        ));
    }
    (found, document)
}

/// What is wrong with the credential a dry run over
/// [`every_kind_with_the_login_expired`] reports, if anything.
fn credential_report_fault(document: &Value) -> Option<String> {
    let auth = &document["auth"];
    if auth["app"] != SAMPLE {
        return Some(format!(
            "does not name the app whose credential it would send: {document}"
        ));
    }
    match auth["scheme"].as_str() {
        Some("oauth2") if auth["username"] == SAMPLE && auth["token_expired"] == true => None,
        Some("oauth1" | "app") => None,
        _ => Some(format!(
            "names no credential, or not the stored login as expired: {document}"
        )),
    }
}

/// A row that names no command would silently stop applying.
#[test]
fn every_row_names_a_command() {
    let runnable = runnable_paths();
    let stale: Vec<&str> = OVERRIDES
        .iter()
        .map(|(name, _)| *name)
        .chain(LOCAL_READS.iter().copied())
        .filter(|name| !runnable.contains(*name))
        .collect();
    assert!(
        stale.is_empty(),
        "OVERRIDES or LOCAL_READS rows naming no command: {stale:?}"
    );
}

/// What a dry run of the command at `path` did wrong, with and without
/// `--force`.
async fn command_faults(server: &MockServer, seed: &Seed, path: &str) -> Vec<String> {
    let mut found = Vec::new();
    let args = arguments_for(path);
    let (violations_found, document) = violations(server, seed, path, &args).await;
    found.extend(violations_found);
    if takes_a_credential(path)
        && let Some(fault) = credential_report_fault(&document)
    {
        found.push(format!("{path}: {fault}"));
    }
    if let Some(fault) = pointer_fault(path, &document) {
        found.push(format!("{path}: {fault}"));
    }
    if !args.iter().any(|arg| arg == "--force") {
        return found;
    }
    // The flag wins over the confirmation a destructive command asks
    // for: without `--force` the dry run still answers, and says the
    // real run would stop for confirmation.
    if !document["confirmation_required"].is_null() {
        found.push(format!(
            "{path}: reports confirmation_required though --force was given: {document}"
        ));
    }
    let unforced: Vec<String> = args.into_iter().filter(|arg| arg != "--force").collect();
    let (violations_found, document) = violations(server, seed, path, &unforced).await;
    found.extend(violations_found);
    if document["confirmation_required"] != true {
        found.push(format!(
            "{path}: without --force the dry run does not report confirmation_required: {document}"
        ));
    }
    found
}

/// What a dry run of one raw request did wrong.
async fn raw_faults(server: &MockServer, seed: &Seed, name: &str, args: &[&str]) -> Vec<String> {
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
    let (mut found, document) = violations(server, seed, name, &args).await;
    if let Some(fault) = credential_report_fault(&document) {
        found.push(format!("{name}: {fault}"));
    }
    if document.get("response_schema").is_some() {
        found.push(format!("{name}: a raw request names a schema: {document}"));
    }
    found
}

#[test]
fn a_dry_run_sends_nothing_and_stores_nothing() {
    let seed = Seed::of(every_kind_with_the_login_expired);
    let paths: Vec<String> = runnable_paths().into_iter().collect();
    let commands = walk(&paths, MockServer::start, async |server, path: &String| {
        command_faults(server, &seed, path).await
    });
    let raw = walk(
        RAW_INVOCATIONS,
        MockServer::start,
        async |server, (name, args): &(&str, &[&str])| raw_faults(server, &seed, name, args).await,
    );
    let found: Vec<String> = commands.into_iter().chain(raw).flatten().collect();
    assert!(
        found.is_empty(),
        "under --dry-run a command reached the network, changed local state, or left its \
         credential unreported, or named the wrong schema:\n{}",
        found.join("\n")
    );
}

/// The guard's store check counts the owners file, so a dry run that wrote
/// only there would fail [`a_dry_run_sends_nothing_and_stores_nothing`].
#[tokio::test]
async fn the_guard_sees_a_run_that_writes_only_the_owners_file() {
    let seed = Seed::of(every_kind_with_the_login_expired);
    let server = MockServer::start().await;
    let args = [SAMPLE.to_string(), "--owner".to_string(), "42".to_string()];

    let ran = run_xr(&server.uri(), &seed, "auth apps update", &args, false).await;

    assert_eq!(
        ran.code,
        Some(0),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(ran.store_changed);
}

/// The scheme a request went out under, read from its `Authorization`
/// header and the token values the seeds store.
fn scheme_sent(headers: &[(String, String)]) -> Option<&'static str> {
    let (_, value) = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))?;
    match value.as_str() {
        "Bearer LIVE-ACCESS" => Some("oauth2"),
        "Bearer BEARER" => Some("app"),
        signed if signed.starts_with("OAuth ") => Some("oauth1"),
        _ => None,
    }
}

/// One command over one kind of stored credential.
struct CredentialCase<'a> {
    label: &'a str,
    seed: &'a Seed,
    name: &'a str,
    args: &'a [String],
}

/// Where the two runs' `cost` misses a request: the real run counts each one
/// it sent and the dry run quotes them, and a stream reports none. A run that
/// failed before X billed anything reports none either.
fn cost_faults(
    case: &str,
    sent: &[Received],
    failed: bool,
    real: &Value,
    dry: &Value,
) -> Vec<String> {
    let counted = |document: &Value| document["cost"]["requests"].as_array().map_or(0, Vec::len);
    let mut found = Vec::new();
    if sent
        .iter()
        .any(|request| is_streaming_endpoint(&request.path))
    {
        if counted(real) + counted(dry) != 0 {
            found.push(format!("{case}: a stream reports a cost: {real} {dry}"));
        }
        return found;
    }
    if counted(real) != sent.len() && !(failed && real.get("cost").is_none()) {
        found.push(format!(
            "{case}: the real run sent {} request(s) and its cost counts {}: {real}",
            sent.len(),
            counted(real)
        ));
    }
    if counted(dry) == 0 {
        found.push(format!("{case}: the dry run quotes no request: {dry}"));
    }
    found
}

/// Where the dry run of `case` disagrees with its real run on the credential,
/// or either leaves a request out of its `cost`.
async fn credential_disagreements(mock: &MockX, case: &CredentialCase<'_>) -> Vec<String> {
    let CredentialCase {
        label,
        seed,
        name,
        args,
    } = *case;
    let origin = mock.base_url();
    let mut found = Vec::new();
    let case = format!("{name} with {label}");
    let seen = mock.requests().await.len();
    let real = run_xr(&origin, seed, name, args, false).await;
    let sent = mock.requests().await.split_off(seen);
    let dry = run_xr(&origin, seed, name, args, true).await;
    if mock.requests().await.len() != seen + sent.len() {
        found.push(format!("{case}: the dry run sent a request"));
    }
    let Some(real_code) = real.code else {
        found.push(format!("{case}: the real run did not return"));
        return found;
    };
    let refusal = Ran::document(&real.stderr);
    let document = Ran::document(&dry.stdout);
    let stopped_on_a_credential = matches!(
        refusal["reason"].as_str(),
        Some("auth-required" | "auth-method-mismatch")
    );
    if stopped_on_a_credential {
        if document["would_succeed"] != false
            || document["reason"] != refusal["reason"]
            || document["exit_code"] != real_code
        {
            found.push(format!(
                "{case}: the real run stopped on {} at exit {real_code}, and the dry run \
                 answered {document}",
                refusal["reason"]
            ));
        }
        return found;
    }
    let Some(scheme) = sent
        .last()
        .and_then(|request| scheme_sent(&request.headers))
    else {
        found.push(format!(
            "{case}: the real run exited {real_code} without stopping on a credential \
             and without sending one: {}",
            String::from_utf8_lossy(&real.stderr).trim()
        ));
        return found;
    };
    if document["would_succeed"] != true
        || document["auth"]["scheme"] != scheme
        || document["auth"]["app"] != SAMPLE
    {
        found.push(format!(
            "{case}: the real run sent {scheme} from app {SAMPLE}, and the dry run answered \
             {document}"
        ));
    }
    found.extend(cost_faults(
        &case,
        &sent,
        real_code != 0,
        &refusal,
        &document,
    ));
    found
}

#[test]
fn a_dry_run_reports_the_credential_the_real_run_uses() {
    let seeds: [(&str, Seed); 4] = [
        ("no credential", Seed::of(nothing)),
        ("an app-only bearer", Seed::of(bearer_only)),
        ("an OAuth1 token", Seed::of(oauth1_only)),
        ("a live OAuth2 login", Seed::of(live_oauth2_only)),
    ];
    let mut invocations: Vec<(String, Vec<String>)> = runnable_paths()
        .into_iter()
        .filter(|path| takes_a_credential(path))
        .map(|path| {
            let args = arguments_for(&path);
            (path, args)
        })
        .collect();
    invocations.extend(RAW_INVOCATIONS.iter().map(|(name, args)| {
        let args = args.iter().map(|arg| (*arg).to_string()).collect();
        ((*name).to_string(), args)
    }));
    assert!(
        invocations.len() > RAW_INVOCATIONS.len(),
        "no command takes --auth; the filter reads the wrong argument id"
    );

    let cases: Vec<CredentialCase> = seeds
        .iter()
        .flat_map(|(label, seed)| {
            invocations.iter().map(move |(name, args)| CredentialCase {
                label,
                seed,
                name,
                args,
            })
        })
        .collect();
    let found: Vec<String> = walk(&cases, answering_mock, credential_disagreements)
        .into_iter()
        .flatten()
        .collect();
    assert!(
        found.is_empty(),
        "a dry run and the real run disagree on the credential or the cost:\n{}",
        found.join("\n")
    );
}
