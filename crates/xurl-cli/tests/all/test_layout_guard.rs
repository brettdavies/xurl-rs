//! Each member's integration tests build as the binaries under `tests/all/` and
//! `tests/isolated/`. Cargo accepts three departures from that layout in silence,
//! and this refuses them: a file no `mod` line reaches is never compiled, so its
//! tests never run; a file directly under `tests/` is a binary of its own; and a
//! test that sets or removes a process variable reaches every test that shares
//! its binary.

use crate::common;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use common::env_allowlist::MUTATIONS;
use common::{Allowed, modules};
use rstest::rstest;
use tempfile::TempDir;

const TEST_DIRS: [&str; 2] = ["crates/xdk/tests", "crates/xurl-cli/tests"];
const BINARIES: [&str; 2] = ["all", "isolated"];
const ALLOWLIST: &str = "crates/xurl-cli/tests/common/env_allowlist.rs";
const UNDECLARED: &str = "test-layout/undeclared-module";
const STRAY: &str = "test-layout/stray-file";
const ISOLATION: &str = "test-layout/isolation";

/// `path` relative to `root`, its components joined with `/`.
fn name(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .expect("under the root")
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Every file cargo compiles into the binary whose root is `main`, followed
/// through its `mod` lines.
fn compiled(main: &Path) -> HashSet<PathBuf> {
    let mut seen = HashSet::new();
    let mut queue = vec![main.to_path_buf()];
    while let Some(file) = queue.pop() {
        let Ok(source) = std::fs::read_to_string(&file) else {
            continue;
        };
        if !seen.insert(file.clone()) {
            continue;
        }
        queue.extend(
            modules::declared(&source)
                .iter()
                .filter_map(|module| modules::file_of(&file, module)),
        );
    }
    seen
}

/// The `mod` line that would compile `file`, and the file it goes in.
fn missing_line(binary: &Path, file: &Path) -> (String, PathBuf) {
    let module = if file.ends_with("mod.rs") {
        file.parent().expect("a file has a directory")
    } else {
        file
    };
    let parent = module.parent().expect("a module has a directory");
    let declaring = if parent == binary {
        binary.join("main.rs")
    } else {
        let beside = parent.with_extension("rs");
        if beside.is_file() {
            beside
        } else {
            parent.join("mod.rs")
        }
    };
    let stem = module.file_stem().expect("a module name");
    (format!("mod {};", stem.to_string_lossy()), declaring)
}

fn undeclared(root: &Path, tests: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for binary in BINARIES.map(|binary| tests.join(binary)) {
        if !binary.is_dir() {
            continue;
        }
        let main = binary.join("main.rs");
        let compiled = compiled(&main);
        for file in common::rust_files(&binary) {
            if compiled.contains(&file) {
                continue;
            }
            let (line, declaring) = missing_line(&binary, &file);
            found.push(format!(
                "{UNDECLARED}: {}: no `mod` line reaches it from {}, so cargo never compiles it \
                 and its tests never run; add `{line}` to {} (AGENTS.md § {UNDECLARED})",
                name(root, &file),
                name(root, &main),
                name(root, &declaring),
            ));
        }
    }
    found
}

fn stray(root: &Path, tests: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for file in common::rust_files(tests) {
        if file.parent() != Some(tests) {
            continue;
        }
        let stem = file
            .file_stem()
            .expect("a file name")
            .to_string_lossy()
            .into_owned();
        let from = name(root, &file);
        let to = name(root, &tests.join("all").join(format!("{stem}.rs")));
        let main = name(root, &tests.join("all").join("main.rs"));
        found.push(format!(
            "{STRAY}: {from}: cargo builds a file directly under tests/ as a binary of its own; \
             run `git mv {from} {to}`, add `mod {stem};` to {main}, and change any `mod common;` \
             in it to `use crate::common;` (AGENTS.md § {STRAY})"
        ));
    }
    found
}

/// The entries of `allowlist` whose file is an integration test outside
/// `tests/isolated/`. A unit test in `src` is outside this rule.
fn isolation(allowlist: &[Allowed]) -> Vec<String> {
    let mut found = Vec::new();
    for entry in allowlist {
        let Some(tests) = TEST_DIRS
            .iter()
            .find(|tests| entry.file.starts_with(&format!("{tests}/")))
        else {
            continue;
        };
        if entry.file.starts_with(&format!("{tests}/isolated/")) {
            continue;
        }
        let stem = Path::new(entry.file)
            .file_stem()
            .expect("a file name")
            .to_string_lossy();
        found.push(format!(
            "{ISOLATION}: {}: {} sets or removes a process variable, which every test sharing its \
             binary sees; move it to {tests}/isolated/{stem}.rs, keeping its name, declare \
             `mod {stem};` in {tests}/isolated/main.rs, and point the file of its entry in \
             {ALLOWLIST} there. If the test uses `crate::common` and that main.rs declares no \
             `common`, add `#[path = \"../common/mod.rs\"] mod common;` to it \
             (AGENTS.md § {ISOLATION})",
            entry.file, entry.test,
        ));
    }
    found
}

/// What the layout rules find under `root`, one message per file or entry.
fn violations(root: &Path, allowlist: &[Allowed]) -> Vec<String> {
    let mut found = Vec::new();
    for tests in TEST_DIRS.map(|tests| root.join(tests)) {
        if tests.is_dir() {
            found.extend(undeclared(root, &tests));
            found.extend(stray(root, &tests));
        }
    }
    found.extend(isolation(allowlist));
    found.sort();
    found
}

#[test]
fn the_committed_tree_keeps_the_layout() {
    for tests in TEST_DIRS {
        let main = common::workspace_root().join(tests).join("all/main.rs");
        assert!(main.is_file(), "{tests} has no all/main.rs to check");
    }
    let found = violations(common::workspace_root(), MUTATIONS);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// A tree holding `files`, each with its contents.
fn tree(files: &[(&str, &str)]) -> TempDir {
    let root = TempDir::new().expect("a temp dir");
    for (file, contents) in files {
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().expect("a file has a directory")).expect("mkdir");
        std::fs::write(path, contents).expect("write");
    }
    root
}

#[rstest]
#[case::a_file_beside_main(
    &[
        ("crates/xdk/tests/all/main.rs", "mod kept;\n"),
        ("crates/xdk/tests/all/kept.rs", ""),
        ("crates/xdk/tests/all/lost.rs", ""),
    ],
    "crates/xdk/tests/all/lost.rs",
    "add `mod lost;` to crates/xdk/tests/all/main.rs"
)]
#[case::a_file_under_a_module(
    &[
        ("crates/xurl-cli/tests/all/main.rs", "mod family;\n"),
        ("crates/xurl-cli/tests/all/family.rs", "mod kept;\n"),
        ("crates/xurl-cli/tests/all/family/kept.rs", ""),
        ("crates/xurl-cli/tests/all/family/lost.rs", ""),
    ],
    "crates/xurl-cli/tests/all/family/lost.rs",
    "add `mod lost;` to crates/xurl-cli/tests/all/family.rs"
)]
#[case::a_file_in_the_isolated_binary(
    &[
        ("crates/xdk/tests/isolated/main.rs", "// mod lost;\n"),
        ("crates/xdk/tests/isolated/lost.rs", ""),
    ],
    "crates/xdk/tests/isolated/lost.rs",
    "add `mod lost;` to crates/xdk/tests/isolated/main.rs"
)]
fn a_file_no_mod_line_reaches_fails(
    #[case] files: &[(&str, &str)],
    #[case] file: &str,
    #[case] fix: &str,
) {
    let found = violations(tree(files).path(), &[]);
    let [message] = found.as_slice() else {
        panic!("one violation, for {file}: {found:#?}");
    };
    assert!(
        message.starts_with(&format!("{UNDECLARED}: {file}: ")),
        "{message}"
    );
    assert!(message.contains(fix), "{message}");
}

#[test]
fn files_reached_through_nested_and_path_declared_modules_pass() {
    let root = tree(&[
        (
            "crates/xdk/tests/all/main.rs",
            "#[path = \"../common/mod.rs\"]\nmod common;\n#[path = \"moved/there.rs\"]\n\
             mod there;\n#[cfg(feature = \"testing\")]\nmod gated;\nmod family;\nmod directory;\n",
        ),
        ("crates/xdk/tests/common/mod.rs", ""),
        ("crates/xdk/tests/all/moved/there.rs", ""),
        ("crates/xdk/tests/all/gated.rs", ""),
        ("crates/xdk/tests/all/family.rs", "pub(crate) mod nested;\n"),
        ("crates/xdk/tests/all/family/nested.rs", ""),
        ("crates/xdk/tests/all/directory/mod.rs", "mod inner;\n"),
        ("crates/xdk/tests/all/directory/inner.rs", ""),
    ]);
    let found = violations(root.path(), &[]);
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_file_directly_under_tests_fails() {
    let root = tree(&[("crates/xdk/tests/stray.rs", "mod common;\n")]);
    let found = violations(root.path(), &[]);
    let [message] = found.as_slice() else {
        panic!("one violation: {found:#?}");
    };
    assert!(
        message.starts_with(&format!("{STRAY}: crates/xdk/tests/stray.rs: ")),
        "{message}"
    );
    for fix in [
        "git mv crates/xdk/tests/stray.rs crates/xdk/tests/all/stray.rs",
        "add `mod stray;` to crates/xdk/tests/all/main.rs",
        "`use crate::common;`",
    ] {
        assert!(message.contains(fix), "{fix}: {message}");
    }
}

#[test]
fn a_mutating_test_outside_the_isolated_binary_fails() {
    const SEEDED: &[Allowed] = &[
        Allowed {
            file: "crates/xdk/tests/all/auth_tests.rs",
            test: "sets_a_variable",
            reason: "seeded",
        },
        Allowed {
            file: "crates/xdk/tests/isolated/auth_tests.rs",
            test: "sets_another",
            reason: "seeded",
        },
        Allowed {
            file: "crates/xdk/src/config/mod.rs",
            test: "a_unit_test",
            reason: "seeded",
        },
    ];
    let found = violations(tree(&[]).path(), SEEDED);
    let [message] = found.as_slice() else {
        panic!("one violation: {found:#?}");
    };
    assert!(
        message.starts_with(&format!(
            "{ISOLATION}: crates/xdk/tests/all/auth_tests.rs: sets_a_variable "
        )),
        "{message}"
    );
    for fix in [
        "move it to crates/xdk/tests/isolated/auth_tests.rs, keeping its name",
        "declare `mod auth_tests;` in crates/xdk/tests/isolated/main.rs",
        "`#[path = \"../common/mod.rs\"] mod common;`",
        ALLOWLIST,
    ] {
        assert!(message.contains(fix), "{fix}: {message}");
    }
}

/// Each code the guard fails with has a heading in AGENTS.md, which its message
/// names.
#[test]
fn each_code_has_a_heading_in_agents_md() {
    let agents = std::fs::read_to_string(common::workspace_root().join("AGENTS.md"))
        .expect("AGENTS.md is readable");
    let root = tree(&[
        ("crates/xdk/tests/all/main.rs", ""),
        ("crates/xdk/tests/all/lost.rs", ""),
        ("crates/xdk/tests/stray.rs", ""),
    ]);
    let seeded = [Allowed {
        file: "crates/xdk/tests/all/lost.rs",
        test: "sets_a_variable",
        reason: "seeded",
    }];
    let sample = violations(root.path(), &seeded);
    for code in [UNDECLARED, STRAY, ISOLATION] {
        assert!(
            agents.contains(&format!("\n### `{code}`\n")),
            "this guard fails with {code}, and AGENTS.md has no `### `{code}`` heading"
        );
        assert!(
            sample.iter().any(|message| message.starts_with(code)
                && message.ends_with(&format!("(AGENTS.md § {code})"))),
            "a {code} message must end by naming its heading: {sample:#?}"
        );
    }
}
