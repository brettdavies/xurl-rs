//! Fails when a test can send to X's production hosts.
//!
//! A config that names no endpoint falls back to `DEFAULT_API_BASE_URL` and
//! `DEFAULT_TOKEN_URL`, so a test that builds one and gets a request past its
//! own refusal reaches X, carrying whatever credential it holds. The seam keeps
//! every test on a closed loopback address instead (`common::offline`):
//!
//! - An in-process test builds `EnvOverrides` on `..common::offline()`, and
//!   names a mock's URL on top of it. Every `EnvOverrides` literal is read: one
//!   that takes its rest from a `default()` call, or names no rest and leaves
//!   out `api_base_url` or `token_url`, falls back to X, and one that takes its
//!   rest from another value is as complete as the literal that value came
//!   from.
//! - A `Client::builder()` chain names `.base_url(`, and a statement that gives
//!   a client an OAuth2 credential names `.token_url(`, unless it writes the
//!   credential inline with no refresh token.
//! - A test names no production origin or default constant as an endpoint, and
//!   builds no config from the process, which carries the production defaults
//!   when its variables are unset.
//! - A spawned `xr` comes from `common::xr()` and its siblings, whose
//!   environment carries the closed address for each endpoint variable and
//!   `off` for `XURL_RATES_URL`. A test that sets a variable to a mock
//!   overrides it, and none removes one or sets one to a host outside the
//!   loopback; `XURL_RATES_URL` may also be `off`.
//! - `run` and `run_with_store_path` read the process environment, which a
//!   test cannot point offline, so a test goes through `run_with_overrides`.
//! - A test names no default rate card URL, which is on GitHub.
//!
//! The allowlist names the tests that build a config with a production default
//! because the default is what they check, and send nothing. The live list names
//! the `#[ignore]`d tests that send to X on purpose. Adding an entry to either
//! is a deliberate, reviewable act.

use crate::common;

use std::ffi::OsStr;

use common::scan::{Scanned, closing_brace, expression_end, test_sources, top_level_items};
use common::{Allowed, enclosing_test, offline, stale_allowlist_entries};
use regex::Regex;

/// Tests that build a config with a production default or run an entrypoint
/// that reads the process, and send nothing.
const ALLOWLIST: &[Allowed] = &[
    Allowed {
        file: "crates/xurl-cli/tests/all/cli_run_tests.rs",
        test: "run_isolated",
        reason: "the helper every test in this file runs `run_with_store_path` through, since the file tests that entrypoint; every command it runs answers locally (help, completions, schema)",
    },
    Allowed {
        file: "crates/xurl-cli/tests/all/panic_hook_tests.rs",
        test: "running_in_process_installs_no_hook",
        reason: "tests `run_with_store_path`, which reads the process; `version` answers locally",
    },
    Allowed {
        file: "crates/xurl-cli/src/cli/env.rs",
        test: "the_rates_url_is_the_default_unless_named_or_turned_off",
        reason: "checks that an unset variable resolves to the default rate card URL, and loads nothing",
    },
];

/// A test that sends to X on purpose. It is `#[ignore]`d, so neither nextest
/// nor cargo-mutants runs it unless `--run-ignored` asks for it by hand.
struct Live {
    file: &'static str,
    /// The `#[ignore]`d test.
    test: &'static str,
    /// The function the way to X sits in: the test, or a helper only it calls.
    site: &'static str,
    reason: &'static str,
}

const LIVE: &[Live] = &[
    Live {
        file: "crates/xdk/tests/all/tls_backend.rs",
        test: "the_selected_backend_completes_a_handshake_with_x",
        site: "the_selected_backend_completes_a_handshake_with_x",
        reason: "checks a TLS backend's root store against X's real certificate chain, with a bearer X rejects",
    },
    Live {
        file: "crates/xdk/tests/all/live_smoke.rs",
        test: "live_wire_vocabulary_matches_typed_structs",
        site: "live_client",
        reason: "reads the live X API under the login of the store `XURL_TOKEN_STORE` names, and refuses to run without `XURL_LIVE_SMOKE=1`; `live_client` takes its config from the process",
    },
];

/// A place a test can reach the production hosts.
struct Violation {
    file: String,
    line: usize,
    test: String,
    what: String,
}

impl Violation {
    fn new(source: &Scanned, offset: usize, what: impl Into<String>) -> Self {
        Self {
            file: source.file.clone(),
            line: source.line_of(offset),
            test: enclosing_test(&source.text, offset),
            what: what.into(),
        }
    }

    fn allowed(&self) -> bool {
        ALLOWLIST
            .iter()
            .any(|a| a.file == self.file && a.test == self.test)
            || LIVE
                .iter()
                .any(|l| l.file == self.file && l.site == self.test)
    }

    fn render(&self) -> String {
        format!("{}:{}: {} {}", self.file, self.line, self.test, self.what)
    }
}

/// Files the guard leaves out: itself and the guard of the process environment,
/// whose patterns are strings, and the definition of the seam.
fn skipped(file: &str) -> bool {
    [
        "tests/all/offline_guard.rs",
        "tests/all/env_mutation_guard.rs",
        "tests/support/offline.rs",
    ]
    .iter()
    .any(|guard| file.ends_with(guard))
}

/// Whether the line `offset` falls on is a comment, which may name a pattern
/// without building anything.
fn in_comment(text: &str, offset: usize) -> bool {
    let start = text[..offset].rfind('\n').map_or(0, |n| n + 1);
    text[start..offset].trim_start().starts_with("//")
}

fn config_violations(source: &Scanned) -> Vec<Violation> {
    let text = &source.text;
    let mut found = Vec::new();

    for (offset, _) in text.match_indices("EnvOverrides::default()") {
        let as_base = text[..offset].trim_end().ends_with("..");
        if !as_base && !in_comment(text, offset) {
            found.push(Violation::new(
                source,
                offset,
                "builds `EnvOverrides` with every endpoint unset; use `common::offline()`",
            ));
        }
    }

    let literal = Regex::new(r"\bEnvOverrides\s*\{").expect("the literal pattern");
    let declaration = Regex::new(r"(?:\bstruct|\bimpl|\bfor|\blet)\s+(?:\w+::)*$")
        .expect("the declaration pattern");
    for m in literal.find_iter(text) {
        let before = &text[..m.start()];
        let path_start = before
            .rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
            .map_or(0, |n| n + 1);
        let ahead = before[..path_start].trim_end();
        let names_a_type = ahead.ends_with("->") || declaration.is_match(&before[..path_start]);
        if in_comment(text, m.start()) || names_a_type {
            continue;
        }
        let open = m.end() - 1;
        let Some(close) = closing_brace(text, open) else {
            found.push(Violation::new(
                source,
                m.start(),
                "has an `EnvOverrides` literal the guard cannot read to its closing brace",
            ));
            continue;
        };
        let items = top_level_items(&text[open + 1..close]);
        let rest = items.iter().find_map(|item| item.strip_prefix(".."));
        let names = |field: &str| {
            items.iter().any(|item| {
                item.strip_prefix(field).is_some_and(|after| {
                    after.trim_start().starts_with([':', ',']) || after.is_empty()
                })
            })
        };
        let complete = match rest {
            Some(rest) => !rest.contains("default()"),
            None => names("api_base_url") && names("token_url"),
        };
        if !complete {
            found.push(Violation::new(
                source,
                m.start(),
                "builds `EnvOverrides` on a default, so an endpoint it leaves unset falls back to X's \
                 production host; build it `..common::offline()`",
            ));
        }
    }

    let spelled = Regex::new(
        r"(?:_overrides\s*\([^;{}]*?&\s*Default::default\(\)|\bEnvOverrides\s*=\s*Default::default\(\))",
    )
    .expect("the spelling pattern");
    for m in spelled.find_iter(text) {
        if !in_comment(text, m.start()) {
            found.push(Violation::new(
                source,
                m.start(),
                "hands over `Default::default()` as `EnvOverrides`, which leaves every endpoint unset; \
                 use `common::offline()`",
            ));
        }
    }
    let returns = Regex::new(r"->\s*(?:\w+::)*EnvOverrides\s*\{").expect("the return pattern");
    for m in returns.find_iter(text) {
        let open = m.end() - 1;
        let built_on_default = closing_brace(text, open)
            .is_some_and(|close| text[open..close].contains("Default::default()"));
        if built_on_default && !in_comment(text, m.start()) {
            found.push(Violation::new(
                source,
                m.start(),
                "returns `EnvOverrides` built on `Default::default()`; build it on `common::offline()`",
            ));
        }
    }
    found
}

fn builder_violations(source: &Scanned) -> Vec<Violation> {
    let text = &source.text;
    let mut found = Vec::new();
    for (offset, _) in text.match_indices("Client::builder()") {
        if text[..offset].ends_with("reqwest::") || in_comment(text, offset) {
            continue;
        }
        let chain = &text[offset..expression_end(text, offset)];
        if !chain.contains(".base_url(") {
            found.push(Violation::new(
                source,
                offset,
                "builds a client with no `.base_url(`, so it sends to X's production host",
            ));
        }
    }
    for (offset, _) in text.match_indices(".oauth2(") {
        let before = &text[..offset];
        let start = before
            .rfind(';')
            .max(before.rfind("fn "))
            .map_or(0, |n| n + 1);
        let statement = &text[start..expression_end(text, offset)];
        if !in_comment(text, offset)
            && !statement.contains("refresh_token: None")
            && !statement.contains(".token_url(")
        {
            found.push(Violation::new(
                source,
                offset,
                "gives a client an OAuth2 credential and no `.token_url(` in its statement, so a refresh goes to X's token endpoint",
            ));
        }
    }
    found
}

fn entrypoint_violations(source: &Scanned) -> Vec<Violation> {
    let entrypoint =
        Regex::new(r"\brun_with_store_path\(|\b(?:cli|runner)::run\(").expect("the entrypoints");
    entrypoint
        .find_iter(&source.text)
        .filter(|m| !in_comment(&source.text, m.start()))
        .map(|m| {
            Violation::new(
                source,
                m.start(),
                format!(
                    "runs `{}`, which reads the process environment; use `run_with_overrides` on \
                     `common::offline()`",
                    m.as_str().trim_end_matches('(')
                ),
            )
        })
        .collect()
}

const URL_VARS: [&str; 5] = [
    "API_BASE_URL",
    "TOKEN_URL",
    "AUTH_URL",
    "INFO_URL",
    "XURL_RATES_URL",
];

fn spawn_violations(source: &Scanned) -> Vec<Violation> {
    let text = &source.text;
    let mut found = Vec::new();
    for var in URL_VARS {
        for (offset, _) in text.match_indices(&format!(".env_remove(\"{var}\"")) {
            found.push(Violation::new(
                source,
                offset,
                format!("removes `{var}` from a spawn, which sends it to the production default"),
            ));
        }
    }
    let set = Regex::new(&format!(
        r#"\.env\(\s*"({})"\s*,\s*"([^"]*)""#,
        URL_VARS.join("|")
    ))
    .expect("the set pattern");
    for captures in set.captures_iter(text) {
        let (var, url) = (&captures[1], &captures[2]);
        let loopback = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
            .iter()
            .any(|prefix| url.starts_with(prefix));
        let off = var == "XURL_RATES_URL" && url == "off";
        if !loopback && !off {
            let whole = captures.get(0).expect("the whole match");
            found.push(Violation::new(
                source,
                whole.start(),
                format!("points a spawn at `{url}`, which is not a loopback address"),
            ));
        }
    }
    found
}

const PRODUCTION_HOST: &str = r"https?://(?:[a-z0-9-]+\.)*(?:x|twitter)\.com";

fn production_url_violations(source: &Scanned) -> Vec<Violation> {
    let text = &source.text;
    let named = Regex::new(&format!(
        r#"\b(?:api_base_url|token_url|auth_url|info_url|base_url)\b\s*(?:=|:|\()\s*(?:Some\(\s*)?"({PRODUCTION_HOST}[^"]*)""#
    ))
    .expect("the production URL pattern");
    let origin = Regex::new(r#"[(,]\s*"(https?://(?:api\.)?(?:x|twitter)\.com/?)""#)
        .expect("the production origin pattern");
    let default_constant =
        Regex::new(r"\bDEFAULT_(?:API_BASE|TOKEN|RATES)_URL\b").expect("the constant pattern");
    let argument =
        Regex::new(&format!(r#""({PRODUCTION_HOST}[^"]*)""#)).expect("the argument pattern");

    let mut found = Vec::new();
    let mut push = |offset: usize, what: String| {
        if !in_comment(text, offset) {
            found.push(Violation::new(source, offset, what));
        }
    };
    for captures in named.captures_iter(text) {
        push(
            captures.get(0).expect("a match").start(),
            format!(
                "names X's production host `{}` as an endpoint; use `common::CLOSED` or a mock's URL",
                &captures[1]
            ),
        );
    }
    for captures in origin.captures_iter(text) {
        push(
            captures.get(0).expect("a match").start(),
            format!(
                "passes X's production origin `{}` as an argument, where a helper may take it for an \
                 endpoint; use `common::CLOSED` or a mock's URL",
                &captures[1]
            ),
        );
    }
    for m in default_constant.find_iter(text) {
        push(
            m.start(),
            format!(
                "names the production default `{}`; a test names no production endpoint",
                m.as_str()
            ),
        );
    }
    for (offset, call) in text
        .match_indices(".arg(")
        .chain(text.match_indices(".args("))
    {
        let open = offset + call.len();
        let end = expression_end(text, open);
        if let Some(captures) = argument.captures(&text[open..end]) {
            push(
                offset,
                format!(
                    "hands `xr` the absolute URL `{}`, which raw mode sends to whatever host it names",
                    &captures[1]
                ),
            );
        }
    }
    found
}

fn process_violations(source: &Scanned) -> Vec<Violation> {
    if source.file.contains("/tests/isolated/") {
        return Vec::new();
    }
    ["Config::new()", "EnvOverrides::from_env()"]
        .into_iter()
        .flat_map(|call| source.text.match_indices(call))
        .filter(|(offset, _)| !in_comment(&source.text, *offset))
        .map(|(offset, call)| {
            Violation::new(
                source,
                offset,
                format!(
                    "calls `{call}`, which reads the process environment and falls back to X's \
                     production host; a test that proves the read goes in `tests/isolated/`"
                ),
            )
        })
        .collect()
}

fn all_violations() -> Vec<Violation> {
    let mut all: Vec<Violation> = test_sources()
        .iter()
        .filter(|source| !skipped(&source.file))
        .flat_map(|source| {
            let mut found = config_violations(source);
            found.extend(builder_violations(source));
            found.extend(entrypoint_violations(source));
            found.extend(spawn_violations(source));
            found.extend(production_url_violations(source));
            found.extend(process_violations(source));
            found
        })
        .collect();
    all.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    all
}

#[test]
fn no_test_can_reach_the_production_hosts() {
    let violations: Vec<String> = all_violations()
        .iter()
        .filter(|v| !v.allowed())
        .map(Violation::render)
        .collect();

    assert!(
        violations.is_empty(),
        "tests that can send to X's production hosts:\n  {}\n\n\
         Build `EnvOverrides` on `..common::offline()` and name a mock's URL on top of it; give a \
         `Client::builder()` its `.base_url(`; leave a spawn's endpoint variables as `common::xr()` \
         sets them. A test that checks a production default and sends nothing goes on ALLOWLIST in \
         this file, with the reason.",
        violations.join("\n  ")
    );
}

#[test]
fn allowlist_entries_still_excuse_something() {
    let stale = stale_allowlist_entries(ALLOWLIST);
    assert!(
        stale.is_empty(),
        "ALLOWLIST names tests that no longer exist:\n  {}",
        stale.join("\n  ")
    );
    let live_functions: Vec<Allowed> = LIVE
        .iter()
        .flat_map(|l| {
            [l.test, l.site].map(|test| Allowed {
                file: l.file,
                test,
                reason: l.reason,
            })
        })
        .collect();
    let stale_live = stale_allowlist_entries(&live_functions);
    assert!(
        stale_live.is_empty(),
        "LIVE names tests that no longer exist:\n  {}",
        stale_live.join("\n  ")
    );

    let violations = all_violations();
    let unused: Vec<String> = ALLOWLIST
        .iter()
        .map(|a| (a.file, a.test, a.reason))
        .chain(LIVE.iter().map(|l| (l.file, l.site, l.reason)))
        .filter(|(file, test, _)| {
            !violations
                .iter()
                .any(|v| v.file == *file && v.test == *test)
        })
        .map(|(file, test, reason)| format!("{file}::{test} ({reason})"))
        .collect();
    assert!(
        unused.is_empty(),
        "ALLOWLIST excuses nothing for these tests, so the entries can go:\n  {}",
        unused.join("\n  ")
    );
}

#[test]
fn a_test_that_sends_to_x_on_purpose_is_ignored() {
    let attributes_of = |entry: &Live| {
        let path = common::workspace_root().join(entry.file);
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let declared = source
            .find(&format!("fn {}(", entry.test))
            .unwrap_or_else(|| panic!("{} declares no `{}`", entry.file, entry.test));
        let above = &source[..source[..declared].rfind('\n').map_or(0, |n| n + 1)];
        above
            .lines()
            .rev()
            .take_while(|line| line.trim_start().starts_with("#["))
            .map(|line| line.trim().to_string())
            .collect::<Vec<_>>()
    };
    let live: Vec<String> = LIVE
        .iter()
        .filter(|entry| {
            !attributes_of(entry)
                .iter()
                .any(|attribute| attribute.starts_with("#[ignore"))
        })
        .map(|entry| format!("{}::{}", entry.file, entry.test))
        .collect();

    assert!(
        live.is_empty(),
        "tests on LIVE send to X and are not `#[ignore]`d:\n  {}\n\n\
         Mark each `#[ignore = \"reaches X; run by hand\"]`, or take it off LIVE and point it at a mock.",
        live.join("\n  ")
    );
}

type Rule = fn(&Scanned) -> Vec<Violation>;

fn flagged(rule: Rule, file: &str, text: &str) -> bool {
    let source = Scanned {
        file: file.to_string(),
        text: format!("fn probe() {{\n{text}\n}}"),
        first_line: 1,
    };
    !rule(&source).is_empty()
}

#[test]
fn each_rule_flags_what_it_names_and_passes_what_it_does_not() {
    const IN_ALL: &str = "crates/xdk/tests/all/probe.rs";
    let bad_and_good: [(Rule, &str, &str); 17] = [
        (
            builder_violations,
            "Client::builder().oauth2(live_oauth2()).base_url(u).build()",
            "Client::builder().oauth2(live_oauth2()).base_url(u).token_url(t).build()",
        ),
        (
            builder_violations,
            "let b = Client::builder().base_url(u); let c = b.oauth2(live_oauth2()).build();",
            "let b = Client::builder().base_url(u); let c = b.oauth2(live_oauth2()).token_url(t).build();",
        ),
        (
            builder_violations,
            "let c = mock.builder().oauth2(live_oauth2()).build();",
            "let c = mock.builder().oauth2(live_oauth2()).token_url(t).build();",
        ),
        (
            builder_violations,
            "Client::builder().bearer(\"t\").build()",
            "Client::builder().oauth2(OAuth2Credential { refresh_token: None, ..c }).base_url(u).build()",
        ),
        (
            config_violations,
            "let o = EnvOverrides { token_url: Some(t), ..Default::default() };",
            "let o = EnvOverrides { token_url: Some(t), ..offline() };",
        ),
        (
            config_violations,
            "let c = Config::from_overrides(&Default::default());",
            "let c = Config::from_overrides(&offline());",
        ),
        (
            config_violations,
            "let o: EnvOverrides = Default::default();",
            "let o: EnvOverrides = offline();",
        ),
        (
            config_violations,
            "fn base() -> EnvOverrides { Default::default() }",
            "fn base() -> EnvOverrides { offline() }",
        ),
        (
            config_violations,
            "let o = EnvOverrides { token_url: Some(t) };",
            "let o = EnvOverrides { token_url: Some(t), ..offline() };",
        ),
        (
            production_url_violations,
            "let a = helper(\"https://api.x.com\");",
            "let a = helper(CLOSED); let d = fixture(\"https://docs.x.com/\");",
        ),
        (
            production_url_violations,
            "let u = DEFAULT_API_BASE_URL;",
            "let u = server.uri();",
        ),
        (
            production_url_violations,
            "xr().args([\"https://api.x.com/2/users/me\"]);",
            "xr().args([\"whoami\"]);",
        ),
        (
            entrypoint_violations,
            "xurl::cli::runner::run(args, o, e).await;",
            "xurl::cli::runner::run_with_overrides(args, o, e, s, &offline()).await;",
        ),
        (
            production_url_violations,
            "let u = DEFAULT_RATES_URL;",
            "let u = server.uri();",
        ),
        (
            spawn_violations,
            "cmd.env(\"XURL_RATES_URL\", \"\");",
            "cmd.env(\"XURL_RATES_URL\", \"off\");",
        ),
        (
            spawn_violations,
            "cmd.env_remove(\"API_BASE_URL\");",
            "cmd.env(\"API_BASE_URL\", \"http://127.0.0.1:9\");",
        ),
        (
            process_violations,
            "let c = Config::new();",
            "let c = Config::from_overrides(&offline());",
        ),
    ];
    for (rule, bad, good) in bad_and_good {
        assert!(flagged(rule, IN_ALL, bad), "a rule passed `{bad}`");
        assert!(!flagged(rule, IN_ALL, good), "a rule flagged `{good}`");
    }
    assert!(
        !flagged(
            process_violations,
            "crates/xdk/tests/isolated/probe.rs",
            "let c = Config::new();"
        ),
        "the isolated binary proves the process read"
    );
}

/// The environment of a spawn, as the variables it sets and the ones it removes.
fn endpoint_env<'a>(
    envs: impl Iterator<Item = (&'a OsStr, Option<&'a OsStr>)>,
) -> Vec<(String, Option<String>)> {
    envs.map(|(key, value)| {
        (
            key.to_string_lossy().into_owned(),
            value.map(|v| v.to_string_lossy().into_owned()),
        )
    })
    .filter(|(key, _)| URL_VARS.contains(&key.as_str()))
    .collect()
}

#[test]
fn every_spawn_the_seam_makes_points_xr_at_the_closed_origin() {
    let store = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("offline-guard-no-store");
    let xr = common::xr();
    let seams = [
        ("xr()", endpoint_env(xr.get_envs())),
        (
            "xr_with_store",
            endpoint_env(common::xr_with_store(&store).get_envs()),
        ),
        ("xr_std()", endpoint_env(common::xr_std().get_envs())),
        (
            "xr_std_at",
            endpoint_env(common::xr_std_at(common::xr_bin()).get_envs()),
        ),
        (
            "xr_std_with_store_at",
            endpoint_env(common::xr_std_with_store_at(common::xr_bin(), &store).get_envs()),
        ),
    ];

    let mut expected: Vec<(String, Option<String>)> = offline::ENDPOINT_VARS
        .iter()
        .map(|(var, url)| ((*var).to_string(), Some((*url).to_string())))
        .collect();
    expected.push(("INFO_URL".to_string(), None));
    expected.push(("XURL_RATES_URL".to_string(), Some("off".to_string())));
    expected.sort();

    for (seam, mut env) in seams {
        env.sort();
        assert_eq!(
            env, expected,
            "{seam} must set each endpoint variable to the closed origin, leave INFO_URL to derive, \
             and turn the rate card off"
        );
    }
}
