//! A command that names a test target cargo does not have fails for whoever
//! copies it, and one that filters `all` or `isolated` by a module the binary
//! does not declare runs none of the tests it means to. This holds every
//! `cargo test` and `cargo nextest run` on the live surfaces to the targets and
//! modules on disk. Plans, learnings, and changelogs record history and are not
//! read.

use crate::common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use common::modules;
use regex::Regex;
use rstest::rstest;
use tempfile::TempDir;
use toml::{Table, Value};

const UNKNOWN: &str = "test-invocation/unknown-target";
const THIS_FILE: &str = "crates/xurl-cli/tests/all/test_invocation_guard.rs";
/// The binaries a module filter selects within.
const MERGED: [&str; 2] = ["all", "isolated"];
/// Each document is spelled out so `scripts/cargo-inputs.sh` sees the read and
/// runs these tests for a change to it; a file found by listing a directory
/// would change without them.
const DOCUMENTS: [&str; 10] = [
    ".config/nextest.toml",
    "AGENTS.md",
    "CONCEPTS.md",
    "CONTRIBUTING.md",
    "KNOWN_DIFFERENCES.md",
    "README.md",
    "RELEASES-POSTFLIGHT.md",
    "RELEASES-PREFLIGHT.md",
    "RELEASES-RATIONALE.md",
    "RELEASES.md",
];
/// The flags of `cargo test` and `cargo nextest run` whose value is the next
/// word, so that word is not read as a test-name filter.
const VALUE_FLAGS: [&str; 15] = [
    "-E",
    "-F",
    "-P",
    "-j",
    "-p",
    "--color",
    "--features",
    "--filterset",
    "--manifest-path",
    "--package",
    "--partition",
    "--profile",
    "--run-ignored",
    "--target",
    "--target-dir",
];

/// A package's test targets, each with the modules its root declares.
struct Package {
    name: String,
    /// The member's directory, from the workspace root.
    dir: String,
    targets: BTreeMap<String, BTreeSet<String>>,
}

/// One `--test` flag of a command, with what the command says around it.
struct Invocation {
    line: usize,
    runner: &'static str,
    package: Option<String>,
    target: String,
    filtered: Option<String>,
}

fn modules_of(root: &Path) -> BTreeSet<String> {
    let source = std::fs::read_to_string(root).unwrap_or_default();
    modules::declared(&source)
        .into_iter()
        .map(|module| module.name)
        .collect()
}

/// Every member under `crates/`, with the test targets cargo finds in it.
fn packages(root: &Path) -> Vec<Package> {
    let mut packages = Vec::new();
    for member in std::fs::read_dir(root.join("crates")).expect("crates/ is readable") {
        let member = member.expect("dir entry").path();
        let Ok(manifest) = std::fs::read_to_string(member.join("Cargo.toml")) else {
            continue;
        };
        let manifest: Table = manifest.parse().expect("a member manifest is TOML");
        let name = manifest["package"]["name"]
            .as_str()
            .expect("a package name")
            .to_string();
        let mut targets = BTreeMap::new();
        for entry in std::fs::read_dir(member.join("tests"))
            .into_iter()
            .flatten()
        {
            let path = entry.expect("dir entry").path();
            let main = path.join("main.rs");
            let stem = path.file_stem().expect("a file name").to_string_lossy();
            if main.is_file() {
                targets.insert(stem.into_owned(), modules_of(&main));
            } else if path.extension().is_some_and(|e| e == "rs") {
                targets.insert(stem.into_owned(), modules_of(&path));
            }
        }
        let listed = manifest.get("test").and_then(Value::as_array);
        for entry in listed.into_iter().flatten() {
            if let Some(target) = entry.get("name").and_then(Value::as_str) {
                targets.entry(target.to_string()).or_default();
            }
        }
        let dir = format!(
            "crates/{}",
            member.file_name().expect("a member name").to_string_lossy()
        );
        packages.push(Package { name, dir, targets });
    }
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    packages
}

/// `text` with its comment markers and line continuations gone and each
/// paragraph on one line, so a wrapped command reads as one; with the offset
/// each source line starts at.
fn unwrapped(text: &str) -> (String, Vec<usize>) {
    let mut joined = String::new();
    let mut starts = Vec::new();
    for line in text.lines() {
        starts.push(joined.len());
        let mut line = line.trim();
        for marker in ["//!", "///", "//", "#"] {
            if let Some(rest) = line.strip_prefix(marker) {
                line = rest.trim_start();
                break;
            }
        }
        let line = line.strip_suffix('\\').unwrap_or(line);
        if line.is_empty() {
            joined.push('\n');
        } else {
            joined.push_str(line);
            joined.push(' ');
        }
    }
    (joined, starts)
}

/// Every `--test <name>` of a `cargo test` or `cargo nextest run` in `text`. A
/// command ends at a backtick, a shell operator, a blank line, or the next
/// `cargo`.
fn invocations(text: &str) -> Vec<Invocation> {
    let flag = Regex::new(r"--test(?:\s*=\s*|\s+)([A-Za-z0-9_][A-Za-z0-9_-]*)").expect("flag");
    let cargo = Regex::new(r"\bcargo\b").expect("cargo");
    let nextest = Regex::new(r"\bnextest\s+run\b").expect("nextest");
    let test = Regex::new(r"\stest\s").expect("test");
    let package = Regex::new(r"\s(?:-p|--package)(?:\s*=\s*|\s+)([A-Za-z0-9_-]+)").expect("-p");
    let ends = ['`', ';', '&', '|', '\n'];

    let (joined, starts) = unwrapped(text);
    let mut found = Vec::new();
    for captures in flag.captures_iter(&joined) {
        let whole = captures.get(0).expect("the match");
        let before = &joined[..whole.start()];
        let segment = before.rfind(ends).map_or(0, |at| at + 1);
        let Some(command) = cargo.find_iter(&before[segment..]).last() else {
            continue;
        };
        let start = segment + command.start();
        let head = &joined[start..whole.start()];
        let runner = if nextest.is_match(head) {
            "cargo nextest run"
        } else if test.is_match(&format!("{head} ")) {
            "cargo test"
        } else {
            continue;
        };
        let after = &joined[whole.end()..];
        let mut end = after.find(ends).unwrap_or(after.len());
        if let Some(next) = cargo.find(after) {
            end = end.min(next.start());
        }
        let command = &joined[start..whole.end() + end];
        let mut words = after[..end].split_whitespace();
        let mut filtered = None;
        while let Some(word) = words.next() {
            if word == "--" {
                break;
            }
            if VALUE_FLAGS.contains(&word) {
                words.next();
            } else if !word.starts_with('-') {
                filtered = word.split_once("::").map(|(module, _)| module.to_string());
                break;
            }
        }
        let offset = whole.start();
        found.push(Invocation {
            line: starts.partition_point(|start| *start <= offset),
            runner,
            package: package.captures(command).map(|p| p[1].to_string()),
            target: captures[1].to_string(),
            filtered,
        });
    }
    found
}

/// The package and merged binary that declare `module`, looking in `first`
/// before the rest of `all`.
fn home_of<'a>(
    module: &str,
    first: &[&'a Package],
    all: &'a [Package],
) -> Option<(&'a str, &'static str)> {
    first
        .iter()
        .copied()
        .chain(all)
        .flat_map(|package| MERGED.map(|binary| (package, binary)))
        .find(|(package, binary)| {
            package
                .targets
                .get(*binary)
                .is_some_and(|modules| modules.contains(module))
        })
        .map(|(package, binary)| (package.name.as_str(), binary))
}

/// Why `invocation` names nothing cargo has, or `None` when it does.
fn problem(invocation: &Invocation, packages: &[Package]) -> Option<String> {
    let named: Vec<&Package> = packages
        .iter()
        .filter(|package| invocation.package.as_ref() == Some(&package.name))
        .collect();
    let considered = if named.is_empty() {
        packages.iter().collect()
    } else {
        named
    };
    let whose = invocation.package.as_deref().unwrap_or("the workspace");
    let Invocation { runner, target, .. } = invocation;

    if !considered.iter().any(|p| p.targets.contains_key(target)) {
        return Some(match home_of(target, &considered, packages) {
            Some((owner, binary)) => format!(
                "{runner} --test {target} names no test target of {}; its tests are module \
                 {target} of target {binary}: -p {owner} --test {binary} {target}::",
                invocation.package.as_deref().unwrap_or(owner),
            ),
            None => {
                let targets: BTreeSet<&str> = considered
                    .iter()
                    .flat_map(|package| package.targets.keys().map(String::as_str))
                    .collect();
                format!(
                    "{runner} --test {target} names no test target of {whose}; its test targets \
                     are {}",
                    targets.into_iter().collect::<Vec<_>>().join(", "),
                )
            }
        });
    }

    let module = invocation.filtered.as_deref()?;
    if !MERGED.contains(&target.as_str())
        || considered
            .iter()
            .filter_map(|package| package.targets.get(target))
            .any(|modules| modules.contains(module))
    {
        return None;
    }
    let fix = match home_of(module, &considered, packages) {
        Some((owner, binary)) => format!("use -p {owner} --test {binary} {module}::"),
        None => {
            let roots: Vec<String> = considered
                .iter()
                .filter(|package| package.targets.contains_key(target))
                .map(|package| format!("{}/tests/{target}/main.rs", package.dir))
                .collect();
            format!("name a module that {} declares", roots.join(" or "))
        }
    };
    Some(format!(
        "{runner} --test {target} {module}:: names no module of the {target} target of {whose}; \
         {fix}"
    ))
}

/// The files that hand a reader or a job a command to run.
fn scanned(root: &Path) -> Vec<PathBuf> {
    let mut files: BTreeSet<PathBuf> = DOCUMENTS.iter().map(|file| root.join(file)).collect();
    for dir in [".github/workflows", "scripts"] {
        if root.join(dir).is_dir() {
            files.extend(common::files_under(&root.join(dir)));
        }
    }
    for file in common::files_under(&root.join("crates")) {
        let relative = file.strip_prefix(root).expect("under the root");
        let source = relative.extension().is_some_and(|e| e == "rs")
            && relative
                .components()
                .nth(2)
                .is_some_and(|part| part.as_os_str() == "src" || part.as_os_str() == "tests");
        if source || file.ends_with("README.md") {
            files.insert(file);
        }
    }
    files.remove(&root.join(THIS_FILE));
    files.into_iter().filter(|file| file.is_file()).collect()
}

/// What the rule finds under `root`, one message per command that names nothing.
fn violations(root: &Path) -> Vec<String> {
    let packages = packages(root);
    let mut found = Vec::new();
    for file in scanned(root) {
        let bytes = std::fs::read(&file)
            .unwrap_or_else(|e| panic!("{} must be readable: {e}", file.display()));
        let name = file
            .strip_prefix(root)
            .expect("under the root")
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        for invocation in invocations(&String::from_utf8_lossy(&bytes)) {
            if let Some(problem) = problem(&invocation, &packages) {
                found.push(format!(
                    "{UNKNOWN}: {name}:{}: {problem} (AGENTS.md § {UNKNOWN})",
                    invocation.line
                ));
            }
        }
    }
    found
}

#[test]
fn every_test_command_names_a_target_and_module_that_exist() {
    let root = common::workspace_root();
    assert!(
        scanned(root).contains(&root.join("AGENTS.md")),
        "the scan reads no AGENTS.md"
    );
    let found = violations(root);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// A two-member workspace with the merged layout, plus `file` holding
/// `contents`.
fn seeded(file: &str, contents: &str) -> TempDir {
    let root = TempDir::new().expect("a temp dir");
    for (path, contents) in [
        ("crates/xdk/Cargo.toml", "[package]\nname = \"xdk-rs\"\n"),
        ("crates/xdk/tests/all/main.rs", "mod live_smoke;\n"),
        (
            "crates/xurl-cli/Cargo.toml",
            "[package]\nname = \"xurl-rs\"\n",
        ),
        (
            "crates/xurl-cli/tests/all/main.rs",
            "mod cli_tests;\nmod golden_tests;\n",
        ),
        (
            "crates/xurl-cli/tests/isolated/main.rs",
            "mod parse_stack_tests;\n",
        ),
        (file, contents),
    ] {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a file has a directory")).expect("mkdir");
        std::fs::write(path, contents).expect("write");
    }
    root
}

const FLAG: &str = "--test";
const GOLDEN: &str = "-p xurl-rs --test all golden_tests::";

#[rstest]
#[case::in_a_document("AGENTS.md", "Run `cargo test {FLAG} golden_tests`.\n", 1, GOLDEN)]
#[case::in_a_rust_string(
    "crates/xurl-cli/tests/all/golden_tests.rs",
    "fn f() {\n    panic!(\"XURL_GOLDEN_BLESS=1 cargo test {FLAG} golden_tests\\n\\n\");\n}\n",
    2,
    GOLDEN
)]
#[case::wrapped_over_two_lines(
    "CONTRIBUTING.md",
    "with `cargo test -p\nxurl-rs {FLAG} golden_tests`; and\n",
    2,
    GOLDEN
)]
#[case::continued_in_a_script(
    "scripts/run.sh",
    "cargo nextest run -p xurl-rs \\\n  {FLAG}=golden_tests\n",
    2,
    "cargo nextest run --test golden_tests names no test target of xurl-rs"
)]
#[case::logged_by_a_stub(
    "scripts/release/tests/x.bats",
    "grep -q \"^cargo store=$T/auth.yml test {FLAG} live_smoke -- --ignored$\" log\n",
    1,
    "-p xdk-rs --test all live_smoke::"
)]
#[case::in_the_wrong_package(
    "README.md",
    "cargo test -p xurl-rs {FLAG} live_smoke\n",
    1,
    "-p xdk-rs --test all live_smoke::"
)]
#[case::a_target_with_no_module(
    ".github/workflows/ci.yml",
    "run: cargo test --locked -p xurl-rs {FLAG} gone_tests\n",
    1,
    "its test targets are all, isolated"
)]
#[case::a_module_the_binary_lacks(
    "AGENTS.md",
    "cargo test -p xurl-rs {FLAG} all no_such_module::\n",
    1,
    "all no_such_module:: names no module of the all target of xurl-rs; name a module that \
     crates/xurl-cli/tests/all/main.rs declares"
)]
#[case::a_module_after_a_flag_that_takes_a_value(
    "AGENTS.md",
    "cargo nextest run -p xdk-rs {FLAG} all --run-ignored only no_such_module::\n",
    1,
    "all no_such_module:: names no module of the all target of xdk-rs"
)]
#[case::a_module_of_the_other_binary(
    "AGENTS.md",
    "cargo test -p xurl-rs {FLAG} all --locked parse_stack_tests::\n",
    1,
    "use -p xurl-rs --test isolated parse_stack_tests::"
)]
fn a_command_naming_nothing_fails(
    #[case] file: &str,
    #[case] contents: &str,
    #[case] line: usize,
    #[case] named: &str,
) {
    let found = violations(seeded(file, &contents.replace("{FLAG}", FLAG)).path());
    let [message] = found.as_slice() else {
        panic!("one violation: {found:#?}");
    };
    assert!(
        message.starts_with(&format!("{UNKNOWN}: {file}:{line}: ")),
        "{message}"
    );
    assert!(message.contains(named), "{named}: {message}");
}

#[rstest]
#[case::a_module_filter("AGENTS.md", "cargo test -p xurl-rs {FLAG} all golden_tests::\n")]
#[case::a_test_in_a_module(
    ".github/workflows/ci.yml",
    "run: cargo test --locked -p xurl-rs {FLAG} all cli_tests::help ${{ env.X }}\n"
)]
#[case::the_isolated_binary("AGENTS.md", "cargo test {FLAG} isolated parse_stack_tests::\n")]
#[case::a_filterset(
    "AGENTS.md",
    "cargo nextest run -p xurl-rs {FLAG} all -E 'test(/^cli_tests::.*help/)'\n"
)]
#[case::prose_after_the_command(
    "AGENTS.md",
    "`cargo test {FLAG} all` runs both, and Client::from_env reads the process.\n"
)]
#[case::arguments_to_the_binary("AGENTS.md", "cargo test {FLAG} all -- no_such::\n")]
#[case::another_flag("AGENTS.md", "cargo test -- {FLAG}-threads=1\n")]
#[case::another_tool("scripts/run.sh", "node {FLAG} suite\n")]
#[case::a_variable("scripts/run.sh", "cargo test {FLAG} \"$target\"\n")]
#[case::a_plan("docs/plans/seeded.md", "cargo test {FLAG} golden_tests\n")]
#[case::a_changelog("crates/xurl-cli/CHANGES.md", "cargo test {FLAG} golden_tests\n")]
fn a_command_within_the_rule_passes(#[case] file: &str, #[case] contents: &str) {
    let found = violations(seeded(file, &contents.replace("{FLAG}", FLAG)).path());
    assert!(found.is_empty(), "{found:#?}");
}

/// The code the guard fails with has a heading in AGENTS.md, which its message
/// names.
#[test]
fn each_code_has_a_heading_in_agents_md() {
    let agents = std::fs::read_to_string(common::workspace_root().join("AGENTS.md"))
        .expect("AGENTS.md is readable");
    assert!(
        agents.contains(&format!("\n### `{UNKNOWN}`\n")),
        "this guard fails with {UNKNOWN}, and AGENTS.md has no `### `{UNKNOWN}`` heading"
    );
    let command = format!("cargo test {FLAG} golden_tests\n");
    let sample = violations(seeded("AGENTS.md", &command).path());
    assert!(
        sample.iter().any(|message| message.starts_with(UNKNOWN)
            && message.ends_with(&format!("(AGENTS.md § {UNKNOWN})"))),
        "a {UNKNOWN} message must end by naming its heading: {sample:#?}"
    );
}
