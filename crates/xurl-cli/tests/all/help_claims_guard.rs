//! What help says about which commands a flag reaches, or which credentials
//! a command takes, held to what each command does.
//!
//! Each command's `--auth` help lists the schemes it accepts. Every command
//! that takes `--auth` is dry-run once per scheme over a store holding every
//! kind of credential, and the schemes its dry run does not refuse with
//! `auth-method-mismatch` must be the ones its help lists.
//!
//! `--limit` is the page size of every command with `-n/--max-results`, and
//! `--cursor` reaches every command whose endpoint declares a page token in
//! the vendored spec. Every command that takes `--auth` runs for real, in
//! process, against a server that answers every endpoint, with both flags
//! set; each request it sends is matched to the spec's path template for its
//! endpoint. The command list and each command's arguments are read from
//! clap, so a command added later is checked without an edit here.
//!
//! A dry run's `max_results` is the page size its request sends. Each
//! command with `-n/--max-results` runs for real and as a dry run with sizes
//! its bounds move, and the two must agree.

use crate::common;

use std::collections::BTreeSet;

use clap::CommandFactory;
use serde_json::Value;
use xdk::testing::{MockX, Received};

use common::invoke::{
    Ran, SAMPLE, Seed, answering_mock, arguments_for, bearer_only, command_at, live_oauth2_only,
    oauth1_only, run_xr, runnable_paths, takes_a_credential, walk,
};

/// The page size the walk asks for: inside every `-n` range the CLI
/// declares (1-50, 5-100, 10-100, 1-100), so no clamp moves it.
const PAGE_SIZE: &str = "37";
const CURSOR: &str = "CURSOR-TOKEN";

/// The spec parameters that carry a page token.
const PAGE_TOKEN_PARAMS: &[&str] = &["pagination_token", "next_token"];

/// One spec operation: its method, path template, and the query parameters
/// that size a page and carry its token.
struct Operation {
    method: String,
    template: String,
    pattern: regex::Regex,
    size_params: Vec<String>,
    token_params: Vec<String>,
}

/// Every operation in the vendored spec.
fn operations() -> Vec<Operation> {
    let path = common::workspace_root().join("crates/xdk/vendor/x-api-openapi.json");
    let spec: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("the vendored spec"))
            .expect("the vendored spec is JSON");
    let shared = &spec["components"]["parameters"];
    let parameter = regex::Regex::new(r"\{[^}]+\}").expect("a pattern");
    let mut out = Vec::new();
    for (template, item) in spec["paths"].as_object().expect("paths") {
        for (method, operation) in item.as_object().expect("a path item") {
            let parameters = operation
                .get("parameters")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let names: Vec<String> = parameters
                .iter()
                .filter_map(|parameter| {
                    let parameter = match parameter["$ref"].as_str() {
                        Some(reference) => &shared[reference.rsplit('/').next()?],
                        None => parameter,
                    };
                    parameter["name"].as_str().map(str::to_string)
                })
                .collect();
            let widened = parameter.replace_all(template, "[^/]+");
            out.push(Operation {
                method: method.to_uppercase(),
                template: template.clone(),
                pattern: regex::Regex::new(&format!("^{widened}$")).expect("a template pattern"),
                size_params: names
                    .iter()
                    .filter(|name| name.starts_with("max_"))
                    .cloned()
                    .collect(),
                token_params: names
                    .iter()
                    .filter(|name| PAGE_TOKEN_PARAMS.contains(&name.as_str()))
                    .cloned()
                    .collect(),
            });
        }
    }
    out
}

/// The operation a request reached: the matching template with the fewest
/// parameters, so `/2/users/me/followers` wins over `/2/users/{id}/followers`.
fn operation_of<'a>(operations: &'a [Operation], request: &Received) -> Option<&'a Operation> {
    operations
        .iter()
        .filter(|op| op.method == request.method && op.pattern.is_match(&request.path))
        .min_by_key(|op| op.template.matches('{').count())
}

/// The value of `name` in a request's query string.
fn query_value(request: &Received, name: &str) -> Option<String> {
    url::form_urlencoded::parse(request.query.as_deref().unwrap_or_default().as_bytes())
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

/// Whether the command at `path` declares `-n/--max-results`.
fn takes_a_page_size(path: &str) -> bool {
    command_at(path)
        .get_arguments()
        .any(|arg| arg.get_id() == "max_results")
}

fn every_kind(ts: &mut xdk::store::TokenStore) {
    live_oauth2_only(ts);
    oauth1_only(ts);
    bearer_only(ts);
}

/// What the command at `path` sent with both paging flags set, held to what
/// their help says.
async fn paging_faults(
    mock: &MockX,
    seed: &Seed,
    operations: &[Operation],
    path: &str,
) -> Vec<String> {
    let origin = mock.base_url();
    let mut found = Vec::new();
    let mut args = arguments_for(path);
    args.extend(["--limit", PAGE_SIZE, "--cursor", CURSOR].map(str::to_string));
    let seen = mock.requests().await.len();
    let ran = run_xr(&origin, seed, path, &args, false).await;
    let sent = mock.requests().await.split_off(seen);
    if sent.is_empty() {
        found.push(format!(
            "{path}: sent no request (exit {:?}): {}\n  \
             Cause: the synthesized arguments stop the command before it sends.\n  \
             Fix: give it an OVERRIDES row in crates/xurl-cli/tests/common/invoke.rs.",
            ran.code,
            String::from_utf8_lossy(&ran.stderr).trim()
        ));
        return found;
    }

    let mut sized = false;
    let mut paged = false;
    let mut carried_cursor = false;
    for request in &sent {
        let Some(operation) = operation_of(operations, request) else {
            found.push(format!(
                "{path}: {} {} matches no operation in the vendored spec",
                request.method, request.path
            ));
            continue;
        };
        sized |= operation
            .size_params
            .iter()
            .any(|name| query_value(request, name).as_deref() == Some(PAGE_SIZE));
        paged |= !operation.token_params.is_empty();
        carried_cursor |= operation
            .token_params
            .iter()
            .any(|name| query_value(request, name).as_deref() == Some(CURSOR));
    }
    if takes_a_page_size(path) && !sized {
        found.push(format!(
            "{path}: takes -n/--max-results, but --limit {PAGE_SIZE} did not reach its page size.\n  \
             Cause: its arm reads -n alone, so the global --limit never applies.\n  \
             Fix: resolve the size from -n, then --limit, in its arm under \
             crates/xurl-cli/src/cli/commands/, as list_paged does with effective_limit."
        ));
    }
    if paged && !carried_cursor {
        found.push(format!(
            "{path}: its endpoint declares a page token, but --cursor did not reach it.\n  \
             Cause: its arm builds the request without the cursor (send_validated drops it).\n  \
             Fix: route it through list_paged or list_owned_by in \
             crates/xurl-cli/src/cli/commands/paging.rs."
        ));
    }
    if !paged && carried_cursor {
        found.push(format!(
            "{path}: sent --cursor to an endpoint whose spec declares no page token.\n  \
             Cause: its arm threads the cursor into a request that does not page.\n  \
             Fix: send that request without the cursor."
        ));
    }
    found
}

/// What a raw request carried of the paging flags, which only a command reads.
async fn raw_paging_faults(mock: &MockX, seed: &Seed) -> Vec<String> {
    let origin = mock.base_url();
    let mut found = Vec::new();
    let seen = mock.requests().await.len();
    let raw: Vec<String> = [
        "--limit",
        PAGE_SIZE,
        "--cursor",
        CURSOR,
        "/2/users/me/followers",
    ]
    .map(str::to_string)
    .to_vec();
    run_xr(&origin, seed, "raw GET", &raw, false).await;
    for request in mock.requests().await.split_off(seen) {
        let query = request.query.unwrap_or_default();
        if query.contains(PAGE_SIZE) || query.contains(CURSOR) {
            found.push(format!(
                "raw GET: a raw request carried a paging flag: {} {}?{query}",
                request.method, request.path
            ));
        }
    }
    found
}

#[test]
fn the_paging_flags_reach_exactly_the_commands_their_help_names() {
    let operations = operations();
    let seed = Seed::of(every_kind);

    let paths: Vec<String> = runnable_paths()
        .into_iter()
        .filter(|path| takes_a_credential(path))
        .collect();
    assert!(!paths.is_empty(), "no command takes --auth");
    let commands = walk(&paths, answering_mock, async |mock, path: &String| {
        paging_faults(mock, &seed, &operations, path).await
    });
    let raw = walk(&[()], answering_mock, async |mock, (): &()| {
        raw_paging_faults(mock, &seed).await
    });
    let found: Vec<String> = commands.into_iter().chain(raw).flatten().collect();

    assert!(
        found.is_empty(),
        "the --limit and --cursor help no longer describes what these commands send:\n{}",
        found.join("\n")
    );
}

/// The largest page size a command's `-n/--max-results` help states, read
/// from its `(min-max` range; `None` for a command without `-n`.
fn stated_page_size_max(path: &str) -> Option<u32> {
    let help = command_at(path)
        .get_arguments()
        .find(|arg| arg.get_id() == "max_results")?
        .get_help()?
        .to_string();
    let range = regex::Regex::new(r"\((\d+)-(\d+)").expect("a pattern");
    let found = range.captures(&help)?;
    found[2].parse().ok()
}

/// What the command at `path` sent for the largest page size its help
/// states, when that is not the size the help states.
async fn page_size_fault(
    mock: &MockX,
    seed: &Seed,
    operations: &[Operation],
    path: &str,
    max: u32,
) -> Option<String> {
    let origin = mock.base_url();
    let mut args = arguments_for(path);
    args.extend(["-n".to_string(), max.to_string()]);
    let seen = mock.requests().await.len();
    let ran = run_xr(&origin, seed, path, &args, false).await;
    let sent = mock.requests().await.split_off(seen);
    let sizes: Vec<String> = sent
        .iter()
        .filter_map(|request| {
            let operation = operation_of(operations, request)?;
            operation
                .size_params
                .iter()
                .find_map(|name| query_value(request, name))
        })
        .collect();
    (sizes != [max.to_string()]).then(|| {
        format!(
            "{path}: its -n help states sizes up to {max}, but -n {max} sent {sizes:?} \
             (exit {:?}).\n  \
             Cause: the command clamps the size below the range its help states.\n  \
             Fix: state the range the command sends in its -n help, in crates/xurl-cli/src/cli/mod.rs \
             for a leaf command or the family's file under crates/xurl-cli/src/cli/families/, or \
             lift the clamp.",
            ran.code
        )
    })
}

#[test]
fn each_page_size_help_states_the_largest_size_the_command_sends() {
    let operations = operations();
    let seed = Seed::of(every_kind);

    let sized: Vec<(String, u32)> = runnable_paths()
        .into_iter()
        .filter(|path| takes_a_credential(path))
        .filter_map(|path| {
            let max = stated_page_size_max(&path)?;
            Some((path, max))
        })
        .collect();
    let found: Vec<String> = walk(
        &sized,
        answering_mock,
        async |mock, (path, max): &(String, u32)| {
            page_size_fault(mock, &seed, &operations, path, *max).await
        },
    )
    .into_iter()
    .flatten()
    .collect();

    assert!(
        found.is_empty(),
        "the -n/--max-results help states a range the command does not send:\n{}",
        found.join("\n")
    );
}

/// The page sizes a dry run is asked to report: below every `-n` range,
/// above every one, from `--limit` alone, and the default.
const ASKED_SIZES: &[&[&str]] = &[&["-n", "0"], &["-n", "101"], &["--limit", "500"], &[]];

/// Where the dry run of the command at `path` reports a `max_results` other
/// than the one its real run sends.
async fn reported_size_faults(mock: &MockX, seed: &Seed, path: &str) -> Vec<String> {
    let origin = mock.base_url();
    let mut found = Vec::new();
    for asked in ASKED_SIZES {
        let mut args = arguments_for(path);
        args.extend(asked.iter().map(ToString::to_string));
        let seen = mock.requests().await.len();
        run_xr(&origin, seed, path, &args, false).await;
        let sent = mock.requests().await.split_off(seen);
        let Some(size) = sent
            .iter()
            .rev()
            .find_map(|request| query_value(request, "max_results"))
        else {
            continue;
        };
        let dry = run_xr(&origin, seed, path, &args, true).await;
        let reported = &Ran::document(&dry.stdout)["max_results"];
        if reported.as_i64().map(|reported| reported.to_string()) != Some(size.clone()) {
            found.push(format!(
                "{path} {}: its dry run reports max_results {reported}, and its request sends \
                 {size}\n  \
                 Cause: the dry run reports the size it was asked for, not the one the request \
                 carries.\n  \
                 Fix: answer the dry run through DryRun::sending in \
                 crates/xurl-cli/src/cli/commands/sending.rs, as send_or_report does.",
                asked.join(" ")
            ));
        }
    }
    found
}

#[test]
fn each_dry_run_reports_the_page_size_its_request_sends() {
    let seed = Seed::of(every_kind);
    let paths: Vec<String> = runnable_paths()
        .into_iter()
        .filter(|path| takes_a_credential(path) && takes_a_page_size(path))
        .collect();
    let found: Vec<String> = walk(&paths, answering_mock, async |mock, path: &String| {
        reported_size_faults(mock, &seed, path).await
    })
    .into_iter()
    .flatten()
    .collect();

    assert!(
        found.is_empty(),
        "these dry runs report a page size their request does not send:\n{}",
        found.join("\n")
    );
}

/// Each paging flag's first line, the only line `-h` prints, states its rule;
/// neither help names a command, since a list of names is what went stale.
#[test]
fn the_paging_flag_help_states_its_rule_on_its_first_line() {
    let root = xurl::cli::Cli::command();
    let subcommands: BTreeSet<&str> = root
        .get_subcommands()
        .map(clap::Command::get_name)
        .collect();
    for (flag, rule) in [("limit", "-n/--max-results"), ("cursor", "meta.next_token")] {
        let arg = root
            .get_arguments()
            .find(|arg| arg.get_id() == flag)
            .unwrap_or_else(|| panic!("--{flag} is declared"));
        let short = arg.get_help().map(ToString::to_string).unwrap_or_default();
        assert!(
            short.contains(rule),
            "--{flag} -h does not state its rule: {short}"
        );
        assert!(
            short.contains("raw"),
            "--{flag} -h does not mention raw requests: {short}"
        );
        let long = arg
            .get_long_help()
            .map(ToString::to_string)
            .unwrap_or_default();
        let named: Vec<&str> = long
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|word| subcommands.contains(word))
            .collect();
        assert!(
            named.is_empty(),
            "--{flag} help names commands {named:?}: {long}"
        );
    }
}

/// The schemes, in wire spelling, a command's `--auth` help lists by default
/// and with `--of`; `None` when the help names no set.
fn listed_schemes(help: &str) -> Option<(Vec<String>, Option<Vec<String>>)> {
    let pattern =
        regex::Regex::new(r"this command accepts: ([a-z0-9, ]+?)(?:; with --of: ([a-z0-9, ]+))?\)")
            .expect("a pattern");
    let found = pattern.captures(help)?;
    let split = |list: &str| list.split(", ").map(str::to_string).collect::<Vec<_>>();
    Some((split(&found[1]), found.get(2).map(|m| split(m.as_str()))))
}

/// The `--auth` help of the command at `path`.
fn auth_help(path: &str) -> String {
    command_at(path)
        .get_arguments()
        .find(|arg| arg.get_id() == "auth_type")
        .and_then(|arg| arg.get_help())
        .map(ToString::to_string)
        .unwrap_or_default()
}

/// Whether the command at `path` takes `--of`.
fn takes_of(path: &str) -> bool {
    command_at(path)
        .get_arguments()
        .any(|arg| arg.get_id() == "of")
}

/// The schemes a dry run of `path` with `args` accepts, in preference order,
/// and the endpoint that refused each other scheme.
async fn dry_run_accepts(
    origin: &str,
    seed: &Seed,
    path: &str,
    args: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut accepted = Vec::new();
    let mut refused = Vec::new();
    for scheme in ["oauth2", "oauth1", "app"] {
        let mut with_scheme = args.to_vec();
        with_scheme.extend(["--auth".to_string(), scheme.to_string()]);
        let ran = run_xr(origin, seed, path, &with_scheme, true).await;
        let document = Ran::document(&ran.stdout);
        if document["reason"] == "auth-method-mismatch" {
            refused.push(format!(
                "{scheme} at {} {}",
                document["method"].as_str().unwrap_or("?"),
                document["endpoint"].as_str().unwrap_or("?")
            ));
        } else {
            accepted.push(scheme.to_string());
        }
    }
    (accepted, refused)
}

/// What the `--auth` help of the command at `path` says that its dry run does
/// not do, with and without `--of`.
async fn auth_help_faults(mock: &MockX, seed: &Seed, path: &str) -> Vec<String> {
    let origin = mock.base_url();
    let mut found = Vec::new();
    let help = auth_help(path);
    let Some((listed, listed_of)) = listed_schemes(&help) else {
        found.push(format!(
            "{path}: its --auth help names no accepted schemes: {help}\n  \
             Cause: the command takes --auth and has no row.\n  \
             Fix: add a row in crates/xurl-cli/src/cli/accepted_auth.rs naming the \
             endpoints its requests reach."
        ));
        return found;
    };
    let args = arguments_for(path);
    let (accepted, refused) = dry_run_accepts(&origin, seed, path, &args).await;
    if listed != accepted {
        found.push(format!(
            "{path}: --auth help lists {listed:?}, its dry run accepts {accepted:?} \
             (refused: {refused:?}).\n  \
             Cause: its row names endpoints other than the ones its requests reach.\n  \
             Fix: correct its row in crates/xurl-cli/src/cli/accepted_auth.rs."
        ));
    }
    if takes_of(path) {
        let mut with_of = args.clone();
        with_of.extend(["--of".to_string(), SAMPLE.to_string()]);
        let (accepted_of, refused_of) = dry_run_accepts(&origin, seed, path, &with_of).await;
        let expected = listed_of.clone().unwrap_or_else(|| listed.clone());
        if expected != accepted_of {
            found.push(format!(
                "{path} --of: --auth help lists {expected:?}, its dry run accepts \
                 {accepted_of:?} (refused: {refused_of:?}).\n  \
                 Cause: its row's --of endpoints are not the ones --of reaches.\n  \
                 Fix: correct the row's with_of endpoints in \
                 crates/xurl-cli/src/cli/accepted_auth.rs."
            ));
        }
    }
    found
}

#[test]
fn each_auth_help_lists_the_schemes_its_dry_run_accepts() {
    let seed = Seed::of(every_kind);
    let mut found = Vec::new();

    let commands: BTreeSet<String> = runnable_paths()
        .into_iter()
        .filter(|path| takes_a_credential(path))
        .collect();
    let rows: BTreeSet<String> = xurl::cli::accepted_auth::ROWS
        .iter()
        .map(|row| row.path.to_string())
        .collect();
    for stale in rows.difference(&commands) {
        found.push(format!(
            "{stale}: a row names no command that takes --auth.\n  \
             Cause: the command was renamed or removed, or never took --auth.\n  \
             Fix: rename or remove its row in crates/xurl-cli/src/cli/accepted_auth.rs."
        ));
    }

    let paths: Vec<String> = commands.into_iter().collect();
    found.extend(
        walk(&paths, answering_mock, async |mock, path: &String| {
            auth_help_faults(mock, &seed, path).await
        })
        .into_iter()
        .flatten(),
    );

    assert!(
        found.is_empty(),
        "the --auth help no longer matches what these commands accept:\n{}",
        found.join("\n")
    );
}

/// Raw mode bypasses the auth matrix, so its `--auth` help lists every
/// scheme, in the order `xr` picks a stored credential in.
#[test]
fn raw_mode_auth_help_lists_every_scheme() {
    let root = xurl::cli::Cli::command();
    let help = root
        .get_arguments()
        .find(|arg| arg.get_id() == "auth_type")
        .and_then(|arg| arg.get_help())
        .map(ToString::to_string)
        .unwrap_or_default();
    assert_eq!(help, "Authentication type (oauth2, oauth1, app)");
}
