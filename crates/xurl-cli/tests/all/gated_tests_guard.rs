//! `scripts/gated-tests` lists each group of tests that runs only when a path it
//! reads changes: the filterset that selects the group, a tab, and the regex of
//! those paths. CI's `Tests` jobs run the `ci` nextest profile, whose
//! `default-filter` leaves out the same groups. A group the list gains and the
//! profile does not leave out would run in every `Tests` job on every PR, whatever
//! the paths say, and a group the profile leaves out and the list lacks would run
//! nowhere.

use crate::common;

use toml::{Table, Value};

const CONFIG: &str = ".config/nextest.toml";
const GATES: &str = "scripts/gated-tests";

fn read(path: &str) -> String {
    std::fs::read_to_string(common::workspace_root().join(path))
        .unwrap_or_else(|e| panic!("read {path}: {e}"))
}

/// The filterset of each line of the list: the text before its first tab.
fn filtersets(list: &str) -> Vec<&str> {
    list.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            line.split_once('\t')
                .map_or(line, |(filterset, _)| filterset)
        })
        .collect()
}

/// The `default-filter` of the `ci` profile that leaves out each filterset in `list`.
fn expected_filter(list: &str) -> String {
    filtersets(list)
        .into_iter()
        .map(|filterset| format!("not ({filterset})"))
        .collect::<Vec<_>>()
        .join(" and ")
}

/// The `default-filter` of the `ci` profile in `config`, empty when it has none.
fn ci_filter(config: &str) -> String {
    let config: Table = config
        .parse()
        .unwrap_or_else(|e| panic!("{CONFIG} is not TOML: {e}"));
    config
        .get("profile")
        .and_then(|profiles| profiles.get("ci"))
        .and_then(|ci| ci.get("default-filter"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

#[test]
fn the_ci_profile_leaves_out_exactly_the_gated_filtersets() {
    let expected = expected_filter(&read(GATES));
    let found = ci_filter(&read(CONFIG));
    assert_eq!(
        found, expected,
        "{CONFIG} [profile.ci] default-filter must leave out exactly the filtersets {GATES} \
         lists, so the `Tests` jobs never run a gated test and every test they leave out runs \
         where its paths change; set default-filter to {expected:?}"
    );
}
