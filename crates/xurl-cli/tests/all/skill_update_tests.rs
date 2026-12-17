//! `xr skill update` replaces only a copy that holds nothing but what `xr`
//! installed, and refuses anything else.
//!
//! Every run points `XURL_SKILL_HOME` at a scratch directory and empties
//! `PATH`, so there is no `git` to run. Each old clone is built from files the
//! old repository's `main` held byte for byte, since that repository cannot be
//! fetched. The links, pipes, and modes make the file Unix-only.

#![cfg(unix)]

use crate::common;

use std::collections::BTreeMap;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use tempfile::TempDir;

const HOST: &str = "claude_code";
const LEGACY_HOST: &str = "codex";
const RECORD: &str = ".xr-skill.json";
const OLD_ORIGIN: &str = "https://github.com/brettdavies/xurl-rs-skill.git";
/// The old repository's `.gitattributes` at `f19387c`; a later commit's differs.
const EARLIER_GITATTRIBUTES: &str = "# Default to LF in the repo, with CRLF translated on checkout \
per platform default.\n* text=auto eol=lf\n\n# Shell scripts MUST be LF on every platform, \
because a Windows checkout otherwise breaks bash.\n*.sh text eol=lf\n";

fn skill_manifest() -> Value {
    let path = common::workspace_root().join("crates/xurl-cli/src/cli/skill_install/skill.json");
    let text = std::fs::read_to_string(&path).expect("skill.json must be readable");
    serde_json::from_str(&text).expect("skill.json must parse")
}

/// Every file of the skill as the repository holds it, by relative path.
fn skill_files() -> BTreeMap<String, Vec<u8>> {
    let root = common::workspace_root().join("crates/xurl-cli/skills/xurl-rs");
    let mut files = tree(&root);
    files.retain(|_, bytes| bytes != b"<dir>");
    files
}

/// A `.git/config` of the shape `git clone --depth 1` writes.
fn git_config(origin: &str) -> String {
    format!(
        "[core]\n\trepositoryformatversion = 0\n\tfilemode = true\n\tbare = false\n\
         \tlogallrefupdates = true\n[remote \"origin\"]\n\turl = {origin}\n\
         \tfetch = +refs/heads/main:refs/remotes/origin/main\n[branch \"main\"]\n\
         \tremote = origin\n\tmerge = refs/heads/main\n"
    )
}

/// A clone of `origin` holding one file, as the old `main` last held it.
fn write_clone_of(dir: &Path, origin: &str) {
    std::fs::create_dir_all(dir.join(".git")).expect("create the clone");
    std::fs::write(dir.join(".git").join("config"), git_config(origin)).expect("git config");
    std::fs::write(dir.join("VERSION"), "0.6.0\n").expect("VERSION");
}

fn write_old_clone(dir: &Path) {
    write_clone_of(dir, OLD_ORIGIN);
}

/// Every entry under `dir`, by relative path: a file's bytes, a directory's or
/// a pipe's marker, a link's target.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).expect("read_dir") {
            let path = entry.expect("entry").path();
            let name = path
                .strip_prefix(root)
                .expect("under the root")
                .display()
                .to_string();
            let kind = std::fs::symlink_metadata(&path).expect("lstat");
            if kind.is_symlink() {
                let target = std::fs::read_link(&path).expect("readlink");
                out.insert(name, format!("-> {}", target.display()).into_bytes());
            } else if kind.is_dir() {
                out.insert(name, b"<dir>".to_vec());
                walk(root, &path, out);
            } else if kind.is_file() {
                out.insert(name, std::fs::read(&path).expect("read"));
            } else {
                out.insert(name, b"<special>".to_vec());
            }
        }
    }
    let mut out = BTreeMap::new();
    if dir.exists() {
        walk(dir, dir, &mut out);
    }
    out
}

/// The names beside `dir`, so a staging directory left behind shows.
fn siblings(dir: &Path) -> Vec<String> {
    let parent = dir.parent().expect("a parent");
    let mut names: Vec<String> = std::fs::read_dir(parent)
        .expect("read_dir")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into())
        .collect();
    names.sort();
    names
}

/// `dir` holds the embedded skill and its record, and nothing else.
fn assert_holds_the_skill(dir: &Path) {
    let mut installed = tree(dir);
    installed.retain(|_, bytes| bytes != b"<dir>");
    let record = installed.remove(RECORD).expect("the install record");
    let record: Value = serde_json::from_slice(&record).expect("a JSON record");
    assert_eq!(record["xr_version"], env!("CARGO_PKG_VERSION"), "{record}");
    let expected = skill_files();
    assert_eq!(
        installed.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>()
    );
    for (path, bytes) in &expected {
        assert!(installed[path] == *bytes, "{path} is not the embedded file");
    }
}

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("set mode");
}

/// A scratch skill home, and an empty directory to stand as `PATH`.
struct Home {
    dir: TempDir,
    no_git: TempDir,
}

impl Home {
    fn new() -> Self {
        Self {
            dir: TempDir::new().expect("tempdir"),
            no_git: TempDir::new().expect("tempdir"),
        }
    }

    fn under(&self, template: &str) -> PathBuf {
        self.dir
            .path()
            .join(template.strip_prefix("~/").expect("a ~/ template"))
    }

    fn dest(&self, host: &str) -> PathBuf {
        self.under(
            skill_manifest()["destinations"][host]
                .as_str()
                .expect("a destination"),
        )
    }

    fn legacy(&self, host: &str) -> PathBuf {
        self.under(
            skill_manifest()["legacy_destinations"][host]["path"]
                .as_str()
                .expect("a legacy path"),
        )
    }

    fn run_raw(&self, args: &[&str]) -> std::process::Output {
        common::xr()
            .env("XURL_SKILL_HOME", self.dir.path())
            .env("PATH", self.no_git.path())
            .args(args)
            // A walk that opens a pipe never returns.
            .timeout(common::bounded::PATIENCE)
            .output()
            .expect("run xr")
    }

    fn run(&self, args: &[&str]) -> (i32, Value) {
        let out = self.run_raw(args);
        let value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "stdout is not a JSON envelope ({e}): {}",
                String::from_utf8_lossy(&out.stdout)
            )
        });
        (out.status.code().expect("an exit code"), value)
    }

    fn install(&self, host: &str) -> PathBuf {
        let (code, v) = self.run(&["skill", "install", host, "--output", "json"]);
        assert_eq!(code, 0, "{v}");
        self.dest(host)
    }

    fn update(&self, host: &str) -> (i32, Value) {
        self.run(&["skill", "update", host, "--output", "json"])
    }

    fn dry_run(&self, host: &str) -> (i32, Value) {
        self.run(&["skill", "update", host, "--dry-run", "--output", "json"])
    }
}

/// Update refused `dir`, said so in the shape a refusal takes, and left it as
/// it was.
fn assert_refused(home: &Home, host: &str, dir: &Path) -> String {
    let before = tree(dir);

    let (code, v) = home.update(host);

    assert_eq!(code, 1, "{v}");
    assert_eq!(v["status"], "error", "{v}");
    assert_eq!(v["reason"], "destination-not-empty", "{v}");
    assert_eq!(v["next_step"]["action"], "fix-input", "{v}");
    assert_eq!(v["next_step"].get("command"), None, "{v}");
    assert!(
        v["next_step"]["docs"]
            .as_str()
            .is_some_and(|docs| docs.ends_with("README.md#skill-bundle")),
        "{v}"
    );
    assert_eq!(
        v["refused_dir"].as_str(),
        Some(dir.to_string_lossy().as_ref()),
        "{v}"
    );
    let message = v["message"].as_str().expect("a message");
    assert!(message.contains(&*dir.to_string_lossy()), "{message}");
    assert_eq!(tree(dir), before, "the refusal touched the directory");
    assert_eq!(siblings(dir), ["xurl-rs"], "no staging is left");
    message.to_string()
}

#[rstest::rstest]
#[case::https("https://github.com/brettdavies/xurl-rs-skill.git")]
#[case::https_without_the_suffix("https://github.com/brettdavies/xurl-rs-skill")]
#[case::scp_form("git@github.com:brettdavies/xurl-rs-skill.git")]
#[case::scp_form_without_the_suffix("git@github.com:brettdavies/xurl-rs-skill")]
#[case::ssh_form("ssh://git@github.com/brettdavies/xurl-rs-skill.git")]
fn an_unedited_old_clone_is_replaced(#[case] origin: &str) {
    let home = Home::new();
    let dest = home.dest(HOST);
    write_clone_of(&dest, origin);

    let (code, v) = home.update(HOST);

    assert_eq!(code, 0, "{v}");
    assert_eq!(v["status"], "ok", "{v}");
    assert_eq!(v["action"], "skill-update", "{v}");
    assert_eq!(v["destination_status"], "non-empty-dir", "{v}");
    assert_holds_the_skill(&dest);
    assert_eq!(siblings(&dest), ["xurl-rs"], "staging is cleaned up");
}

#[test]
fn a_clone_holding_files_from_two_commits_is_replaced() {
    let home = Home::new();
    let dest = home.dest(HOST);
    write_old_clone(&dest);
    std::fs::write(dest.join(".gitattributes"), EARLIER_GITATTRIBUTES).expect("write");

    let (code, v) = home.update(HOST);

    assert_eq!(code, 0, "{v}");
    assert_holds_the_skill(&dest);
}

#[test]
fn an_edited_install_is_refused_naming_the_file() {
    let home = Home::new();
    let dest = home.install(HOST);
    std::fs::write(dest.join("references/auth-modes.md"), "my notes\n").expect("edit");

    let message = assert_refused(&home, HOST, &dest);

    assert!(message.contains("references/auth-modes.md"), "{message}");
}

#[rstest::rstest]
#[case::a_file_of_the_users("notes.md", "mine\n")]
#[case::a_changed_file("VERSION", "0.6.1\n")]
fn an_old_clone_with_the_users_work_in_it_is_refused(#[case] file: &str, #[case] content: &str) {
    let home = Home::new();
    let dest = home.dest(HOST);
    write_old_clone(&dest);
    std::fs::write(dest.join(file), content).expect("write");

    let message = assert_refused(&home, HOST, &dest);

    assert!(message.contains(file), "{message}");
}

fn add_a_file(dest: &Path) {
    std::fs::write(dest.join("references/mine.md"), "mine").expect("write");
}

fn add_a_git_directory(dest: &Path) {
    std::fs::create_dir(dest.join(".git")).expect("create .git");
}

fn add_an_empty_directory(dest: &Path) {
    std::fs::create_dir(dest.join("drafts")).expect("create the directory");
}

fn add_a_link(dest: &Path) {
    symlink(dest.join("SKILL.md"), dest.join("latest.md")).expect("symlink");
}

/// A link is an edit even when it leads to the very bytes that were installed,
/// since the walk never follows one.
fn replace_a_file_with_a_link_to_the_same_bytes(dest: &Path) {
    let elsewhere = dest
        .parent()
        .expect("a parent")
        .parent()
        .expect("a parent")
        .join("kept.md");
    std::fs::rename(dest.join("SKILL.md"), &elsewhere).expect("move the file out");
    symlink(elsewhere, dest.join("SKILL.md")).expect("symlink");
}

fn break_the_record(dest: &Path) {
    std::fs::write(dest.join(RECORD), "{not json").expect("write");
}

fn replace_the_record_with_a_link(dest: &Path) {
    let elsewhere = dest.parent().expect("a parent").join("../record.json");
    std::fs::rename(dest.join(RECORD), &elsewhere).expect("move the record out");
    symlink(elsewhere, dest.join(RECORD)).expect("symlink");
}

#[rstest::rstest]
#[case::a_file(add_a_file, "references/mine.md")]
#[case::a_git_directory(add_a_git_directory, ".git")]
#[case::an_empty_directory(add_an_empty_directory, "drafts")]
#[case::a_link(add_a_link, "latest.md")]
#[case::a_file_turned_link(replace_a_file_with_a_link_to_the_same_bytes, "SKILL.md")]
#[case::a_record_that_does_not_parse(break_the_record, ".xr-skill.json")]
#[case::a_record_that_is_a_link(replace_the_record_with_a_link, ".xr-skill.json")]
fn an_install_changed_by_hand_is_refused(#[case] change: fn(&Path), #[case] differs: &str) {
    let home = Home::new();
    let dest = home.install(HOST);
    change(&dest);

    let message = assert_refused(&home, HOST, &dest);

    assert!(
        message.contains(&format!("first at {differs},")),
        "{message}"
    );
}

/// The walk must not open a pipe, which would block until a writer came.
#[test]
fn a_pipe_where_a_file_was_is_refused_without_being_read() {
    let home = Home::new();
    let dest = home.install(HOST);
    let file = dest.join("SKILL.md");
    std::fs::remove_file(&file).expect("remove the file");
    let made = Command::new("mkfifo").arg(&file).status().expect("mkfifo");
    assert!(made.success(), "mkfifo failed");

    let message = assert_refused(&home, HOST, &dest);

    assert!(message.contains("SKILL.md"), "{message}");
}

#[rstest::rstest]
#[case::a_file("SKILL.md", 0o644)]
#[case::a_directory("references", 0o755)]
fn an_entry_that_cannot_be_read_is_refused(#[case] entry: &str, #[case] mode: u32) {
    let home = Home::new();
    let dest = home.install(HOST);
    let path = dest.join(entry);
    set_mode(&path, 0o000);
    // Root reads whatever the mode says.
    if std::fs::File::open(&path).is_ok() {
        set_mode(&path, mode);
        return;
    }

    let (code, v) = home.update(HOST);
    set_mode(&path, mode);

    assert_eq!(code, 1, "{v}");
    assert_eq!(v["reason"], "destination-not-empty", "{v}");
    let message = v["message"].as_str().expect("a message");
    assert!(message.contains(&format!("first at {entry},")), "{message}");
}

/// Stands in for what an earlier `xr` installed: other content, recorded as
/// its own, with a key this `xr` does not know.
#[test]
fn an_unedited_install_from_another_xr_is_replaced_and_its_record_rewritten() {
    let home = Home::new();
    let dest = home.install(HOST);
    std::fs::write(dest.join("SKILL.md"), "an earlier skill\n").expect("write");
    std::fs::write(dest.join("retired.md"), "dropped since\n").expect("write");
    let record = std::fs::read(dest.join(RECORD)).expect("the record");
    let mut record: Value = serde_json::from_slice(&record).expect("a JSON record");
    let hash = |text: &str| common::sha256_hex(text.as_bytes());
    record["xr_version"] = "0.0.1".into();
    record["installed_by"] = "a later xr".into();
    record["files"]["SKILL.md"] = hash("an earlier skill\n").into();
    record["files"]["retired.md"] = hash("dropped since\n").into();
    std::fs::write(dest.join(RECORD), record.to_string()).expect("write");

    let (code, v) = home.update(HOST);

    assert_eq!(code, 0, "{v}");
    assert_holds_the_skill(&dest);
}

/// The record says which bytes `xr` wrote, not how many of them to read.
#[test]
fn a_file_over_the_size_cap_is_an_edit_whatever_the_record_says() {
    let home = Home::new();
    let dest = home.install(HOST);
    let large = "x".repeat((1 << 20) + 1);
    std::fs::write(dest.join("SKILL.md"), &large).expect("write");
    let record = std::fs::read(dest.join(RECORD)).expect("the record");
    let mut record: Value = serde_json::from_slice(&record).expect("a JSON record");
    record["files"]["SKILL.md"] = common::sha256_hex(large.as_bytes()).into();
    std::fs::write(dest.join(RECORD), record.to_string()).expect("write");

    let message = assert_refused(&home, HOST, &dest);

    assert!(message.contains("SKILL.md"), "{message}");
}

#[test]
fn a_file_name_with_control_characters_reaches_the_message_without_them() {
    let home = Home::new();
    let dest = home.install(HOST);
    std::fs::write(dest.join("a\u{1b}[2J\u{7}.md"), "mine").expect("write");

    let message = assert_refused(&home, HOST, &dest);

    assert!(!message.chars().any(char::is_control), "{message:?}");
}

#[test]
fn an_empty_directory_keeps_its_permissions_through_an_install() {
    let home = Home::new();
    let dest = home.dest(HOST);
    std::fs::create_dir_all(&dest).expect("the empty directory");
    set_mode(&dest, 0o700);

    home.install(HOST);

    let mode = std::fs::metadata(&dest)
        .expect("metadata")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
}

/// Writes `content` at `name` under the clone's `.git/`.
fn git_file(clone: &Path, name: &str, content: &str) {
    let path = clone.join(".git").join(name);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("parent");
    std::fs::write(path, content).expect("write");
}

#[rstest::rstest]
#[case::a_branch("refs/heads/my-work", "1111\n", ".git/refs/heads/my-work")]
#[case::a_nested_branch("refs/heads/fix/typo", "1111\n", ".git/refs/heads/fix")]
#[case::a_stash("refs/stash", "1111\n", ".git/refs/stash")]
#[case::a_packed_stash("packed-refs", "1111 refs/stash\n", ".git/refs/stash")]
#[case::a_packed_branch("packed-refs", "1111 refs/heads/my-work\n", ".git/refs/heads/my-work")]
#[case::a_linked_worktree("worktrees/other/HEAD", "1111\n", ".git/worktrees")]
#[case::a_hook("hooks/pre-push", "#!/bin/sh\n", ".git/hooks/pre-push")]
#[case::a_detached_head("HEAD", "1111\n", ".git/HEAD")]
fn an_old_clone_holding_git_work_is_refused(
    #[case] file: &str,
    #[case] content: &str,
    #[case] named: &str,
) {
    let home = Home::new();
    let dest = home.dest(HOST);
    write_old_clone(&dest);
    git_file(&dest, file, content);

    let message = assert_refused(&home, HOST, &dest);

    assert!(message.contains(named), "{message}");
}

/// What `git clone --depth 1` leaves in `.git/` is not work of the user's.
#[test]
fn an_old_clone_as_git_leaves_it_is_replaced() {
    let home = Home::new();
    let dest = home.dest(HOST);
    write_old_clone(&dest);
    git_file(&dest, "HEAD", "ref: refs/heads/main\n");
    git_file(&dest, "refs/heads/main", "1111\n");
    git_file(
        &dest,
        "refs/remotes/origin/HEAD",
        "ref: refs/remotes/origin/main\n",
    );
    git_file(&dest, "hooks/pre-push.sample", "#!/bin/sh\n");
    git_file(
        &dest,
        "packed-refs",
        "# pack-refs with: peeled fully-peeled sorted\n1111 refs/remotes/origin/main\n",
    );

    let (code, v) = home.update(HOST);

    assert_eq!(code, 0, "{v}");
    assert_holds_the_skill(&dest);
}

#[test]
fn an_install_missing_a_file_is_replaced() {
    let home = Home::new();
    let dest = home.install(HOST);
    std::fs::remove_file(dest.join("references/auth-modes.md")).expect("remove");

    let (code, v) = home.update(HOST);

    assert_eq!(code, 0, "{v}");
    assert_holds_the_skill(&dest);
}

fn absent(_: &Home) {}

fn empty_dir(home: &Home) {
    std::fs::create_dir_all(home.dest(HOST)).expect("dir");
}

#[rstest::rstest]
#[case::absent(absent)]
#[case::empty_dir(empty_dir)]
fn an_update_with_nothing_there_installs_the_skill(#[case] arrange: fn(&Home)) {
    let home = Home::new();
    arrange(&home);

    let (code, v) = home.update(HOST);

    assert_eq!(code, 0, "{v}");
    assert_holds_the_skill(&home.dest(HOST));
}

#[test]
fn an_update_that_cannot_write_a_new_install_is_io() {
    let home = Home::new();
    let skills = home.dest(HOST).parent().expect("a parent").to_path_buf();
    std::fs::create_dir_all(&skills).expect("skills dir");
    set_mode(&skills, 0o555);
    if std::fs::create_dir(skills.join("probe")).is_ok() {
        return;
    }

    let (code, v) = home.update(HOST);
    set_mode(&skills, 0o755);

    assert_eq!(code, 1, "{v}");
    assert_eq!(v["reason"], "io", "{v}");
    assert_eq!(v["next_step"]["action"], "fix-input", "{v}");
    let message = v["message"].as_str().expect("a message");
    assert!(
        message.contains(&*home.dest(HOST).to_string_lossy()),
        "{message}"
    );
}

#[test]
fn a_copy_that_cannot_be_swapped_stays_as_it_was() {
    let home = Home::new();
    let dest = home.install(HOST);
    let skills = dest.parent().expect("a parent").to_path_buf();
    let before = tree(&dest);
    set_mode(&skills, 0o555);
    if std::fs::create_dir(skills.join("probe")).is_ok() {
        return;
    }

    let (code, v) = home.update(HOST);
    set_mode(&skills, 0o755);

    assert_eq!(code, 1, "{v}");
    assert_eq!(v["reason"], "remove-failed", "{v}");
    assert_eq!(v["next_step"]["action"], "fix-input", "{v}");
    assert_eq!(tree(&dest), before, "the copy is where it was");
    assert_eq!(siblings(&dest), ["xurl-rs"]);
}

/// The new copy is in place when only the old one cannot be deleted, so the
/// message names what to delete and never says to move anything back.
#[test]
fn an_old_copy_that_cannot_be_deleted_is_named_once_the_new_one_is_in_place() {
    let home = Home::new();
    let dest = home.install(HOST);
    let skills = dest.parent().expect("a parent").to_path_buf();
    set_mode(&dest.join("references"), 0o555);
    if std::fs::create_dir(dest.join("references/probe")).is_ok() {
        return;
    }

    let (code, v) = home.update(HOST);
    let left: Vec<String> = siblings(&dest)
        .into_iter()
        .filter(|name| name != "xurl-rs")
        .collect();
    let staged = skills.join(left.first().expect("the old copy is left"));
    set_mode(&staged.join("old/references"), 0o755);

    assert_eq!(code, 1, "{v}");
    assert_eq!(v["reason"], "remove-failed", "{v}");
    let message = v["message"].as_str().expect("a message");
    assert!(message.contains("is updated"), "{message}");
    assert!(message.contains(&*staged.to_string_lossy()), "{message}");
    assert!(!message.contains("Move it back"), "{message}");
    assert_holds_the_skill(&dest);
}

/// `skill install` writes through a link to an empty directory, so the update
/// that follows names the link as what stops it.
#[test]
fn an_install_through_a_link_is_refused_by_update_naming_the_link() {
    let home = Home::new();
    let dest = home.dest(HOST);
    let elsewhere = home.dir.path().join("linked");
    std::fs::create_dir_all(&elsewhere).expect("the link's target");
    std::fs::create_dir_all(dest.parent().expect("a parent")).expect("parent");
    symlink(&elsewhere, &dest).expect("symlink");
    home.install(HOST);

    let (code, v) = home.update(HOST);

    assert_eq!(code, 1, "{v}");
    assert_eq!(v["reason"], "destination-not-empty", "{v}");
    let message = v["message"].as_str().expect("a message");
    assert!(message.contains("is a symbolic link"), "{message}");
    assert_holds_the_skill(&elsewhere);
}

/// What sits at the destination in each case below: nothing `xr` wrote.
fn plain_files(dir: &Path) {
    std::fs::create_dir_all(dir).expect("dir");
    std::fs::write(dir.join("notes.md"), "mine").expect("file");
}

fn clone_of_another_repo(dir: &Path) {
    write_clone_of(dir, "https://github.com/someone/other-skill.git");
}

fn clone_of_a_fork(dir: &Path) {
    write_clone_of(dir, "https://github.com/someone/xurl-rs-skill.git");
}

fn clone_of_the_source_repo(dir: &Path) {
    write_clone_of(dir, "git@github.com:brettdavies/xurl-rs.git");
}

fn skill_named_xurl_rs_without_a_clone(dir: &Path) {
    std::fs::create_dir_all(dir).expect("dir");
    std::fs::write(dir.join("SKILL.md"), "---\nname: xurl-rs\n---\nmine\n").expect("file");
}

fn worktree_of_the_old_repo(dir: &Path) {
    std::fs::create_dir_all(dir).expect("dir");
    std::fs::write(dir.join(".git"), "gitdir: /elsewhere/.git/worktrees/x\n").expect("file");
    std::fs::write(dir.join("VERSION"), "0.6.0\n").expect("file");
}

/// Reading `.git/config` to find the origin must not open a pipe either.
fn clone_whose_config_is_a_pipe(dir: &Path) {
    std::fs::create_dir_all(dir.join(".git")).expect("dir");
    let made = Command::new("mkfifo")
        .arg(dir.join(".git/config"))
        .status()
        .expect("mkfifo");
    assert!(made.success(), "mkfifo failed");
}

#[rstest::rstest]
#[case::plain_files(plain_files)]
#[case::another_repo(clone_of_another_repo)]
#[case::fork(clone_of_a_fork)]
#[case::source_repo(clone_of_the_source_repo)]
#[case::skill_without_a_clone(skill_named_xurl_rs_without_a_clone)]
#[case::worktree(worktree_of_the_old_repo)]
#[case::config_pipe(clone_whose_config_is_a_pipe)]
fn a_directory_xr_did_not_install_is_refused(#[case] occupy: fn(&Path)) {
    let home = Home::new();
    let dest = home.dest(HOST);
    occupy(&dest);

    let message = assert_refused(&home, HOST, &dest);

    assert!(message.contains("is not a copy of the skill"), "{message}");
}

#[test]
fn a_file_at_the_destination_is_refused_and_left_untouched() {
    let home = Home::new();
    let dest = home.dest(HOST);
    std::fs::create_dir_all(dest.parent().expect("a parent")).expect("parent");
    std::fs::write(&dest, "mine").expect("file");

    let (code, v) = home.update(HOST);

    assert_eq!(code, 1, "{v}");
    assert_eq!(v["reason"], "destination-is-file", "{v}");
    assert_eq!(v["destination_status"], "file", "{v}");
    assert_eq!(v["next_step"]["action"], "fix-input", "{v}");
    let message = v["message"].as_str().expect("a message");
    assert!(message.contains("is a file"), "{message}");
    assert_eq!(std::fs::read_to_string(&dest).expect("file"), "mine");
}

#[test]
fn update_with_no_host_answers_as_update() {
    let home = Home::new();

    let (code, v) = home.run(&["skill", "update", "--output", "json"]);

    assert_eq!(code, 2, "{v}");
    assert_eq!(v["reason"], "missing-host", "{v}");
    assert_eq!(v["action"], "skill-update", "{v}");
    assert_eq!(v["next_step"]["command"], "xr skill update --help", "{v}");
}

/// Finder leaves `.DS_Store` in a directory it has shown, which is no edit of
/// the user's.
#[test]
fn a_finder_metadata_file_is_not_an_edit() {
    let home = Home::new();
    let dest = home.install(HOST);
    for dir in [dest.clone(), dest.join("references")] {
        std::fs::write(dir.join(".DS_Store"), "finder").expect("file");
    }

    let (code, v) = home.update(HOST);

    assert_eq!(code, 0, "{v}");
    assert_holds_the_skill(&dest);
}

#[rstest::rstest]
#[case::a_link(|path: &Path| symlink("elsewhere", path).expect("symlink"))]
#[case::a_directory(|path: &Path| std::fs::create_dir(path).expect("dir"))]
fn anything_else_under_the_finder_name_is_an_edit(#[case] make: fn(&Path)) {
    let home = Home::new();
    let dest = home.install(HOST);
    make(&dest.join(".DS_Store"));

    let message = assert_refused(&home, HOST, &dest);

    assert!(message.contains(".DS_Store"), "{message}");
}

/// `skill install` never writes a link, so one is someone's wiring even when
/// it leads to an unedited copy.
#[test]
fn a_link_at_the_destination_is_refused_even_when_it_leads_to_an_old_clone() {
    let home = Home::new();
    let dest = home.dest(HOST);
    let elsewhere = home.dir.path().join("checkout");
    write_old_clone(&elsewhere);
    std::fs::create_dir_all(dest.parent().expect("a parent")).expect("parent");
    symlink(&elsewhere, &dest).expect("symlink");
    let before = tree(&elsewhere);

    let (code, v) = home.update(HOST);

    assert_eq!(code, 1, "{v}");
    assert_eq!(v["reason"], "destination-not-empty", "{v}");
    assert_eq!(v["next_step"]["action"], "fix-input", "{v}");
    assert_eq!(std::fs::read_link(&dest).expect("still a link"), elsewhere);
    assert_eq!(tree(&elsewhere), before, "the link's target is untouched");
}

#[test]
fn a_dangling_link_at_the_destination_is_refused() {
    let home = Home::new();
    let dest = home.dest(HOST);
    let gone = home.dir.path().join("gone");
    std::fs::create_dir_all(dest.parent().expect("a parent")).expect("parent");
    symlink(&gone, &dest).expect("symlink");

    let (code, v) = home.update(HOST);

    assert_eq!(code, 1, "{v}");
    assert_eq!(v["reason"], "destination-is-file", "{v}");
    assert_eq!(std::fs::read_link(&dest).expect("still a link"), gone);
}

#[test]
fn an_unedited_legacy_clone_moves_to_the_new_destination() {
    let home = Home::new();
    let dest = home.dest(LEGACY_HOST);
    let legacy = home.legacy(LEGACY_HOST);
    write_old_clone(&legacy);

    let (code, v) = home.update(LEGACY_HOST);

    assert_eq!(code, 0, "{v}");
    assert_eq!(
        v["legacy_install_dir"].as_str(),
        Some(legacy.to_string_lossy().as_ref())
    );
    assert!(!legacy.exists(), "the copy is gone");
    assert_holds_the_skill(&dest);
}

fn old_clone_with_a_note(dir: &Path) {
    write_old_clone(dir);
    std::fs::write(dir.join("notes.md"), "mine").expect("file");
}

#[rstest::rstest]
#[case::edited_clone(old_clone_with_a_note)]
#[case::someones_own(plain_files)]
fn an_edited_legacy_copy_is_refused_and_neither_location_changes(#[case] occupy: fn(&Path)) {
    let home = Home::new();
    let dest = home.dest(LEGACY_HOST);
    let legacy = home.legacy(LEGACY_HOST);
    occupy(&legacy);

    assert_refused(&home, LEGACY_HOST, &legacy);

    assert!(!dest.exists(), "nothing was installed at the destination");
}

/// With one skills directory linked to the other, the two locations are one
/// copy, and removing "the legacy one" would remove the install.
#[test]
fn a_legacy_path_that_is_the_destination_is_not_removed() {
    let home = Home::new();
    let dest = home.dest(LEGACY_HOST);
    let legacy = home.legacy(LEGACY_HOST);
    write_old_clone(&dest);
    let legacy_skills = legacy.parent().expect("a parent");
    std::fs::create_dir_all(legacy_skills.parent().expect("a parent")).expect("parent");
    symlink(dest.parent().expect("a parent"), legacy_skills).expect("symlink");

    let (code, v) = home.update(LEGACY_HOST);

    assert_eq!(code, 0, "{v}");
    assert_eq!(v.get("legacy_install_dir"), None, "{v}");
    assert_holds_the_skill(&dest);
}

#[test]
fn update_all_refuses_one_host_refreshes_another_and_skips_the_rest() {
    let home = Home::new();
    let edited = home.install(HOST);
    std::fs::write(edited.join("SKILL.md"), "mine\n").expect("edit");
    let unedited = home.dest("cursor");
    write_old_clone(&unedited);
    let before = tree(&edited);

    let (code, v) = home.run(&["skill", "update", "--all", "--output", "json"]);

    assert_eq!(code, 1, "{v}");
    assert_eq!(v["status"], "error", "{v}");
    let entry = |host: &str| {
        v["installations"]
            .as_array()
            .expect("installations")
            .iter()
            .find(|entry| entry["host"] == host)
            .expect("the host appears")
            .clone()
    };
    assert_eq!(entry(HOST)["reason"], "destination-not-empty", "{v}");
    assert_eq!(entry(HOST)["next_step"]["action"], "fix-input", "{v}");
    assert_eq!(entry("cursor")["status"], "ok", "{v}");
    assert_eq!(entry(LEGACY_HOST)["reason"], "not-installed", "{v}");
    assert_eq!(tree(&edited), before, "the refused host is untouched");
    assert_holds_the_skill(&unedited);
}

fn old_clone(home: &Home) {
    write_old_clone(&home.dest(HOST));
}

fn installed(home: &Home) {
    home.install(HOST);
}

fn edited_install(home: &Home) {
    let dest = home.install(HOST);
    std::fs::write(dest.join("SKILL.md"), "mine\n").expect("edit");
}

fn someones_directory(home: &Home) {
    plain_files(&home.dest(HOST));
}

fn a_file(home: &Home) {
    let dest = home.dest(HOST);
    std::fs::create_dir_all(dest.parent().expect("a parent")).expect("parent");
    std::fs::write(dest, "mine").expect("file");
}

fn legacy_clone(home: &Home) {
    write_old_clone(&home.legacy(LEGACY_HOST));
}

fn legacy_someones_directory(home: &Home) {
    plain_files(&home.legacy(LEGACY_HOST));
}

/// Each destination and legacy state, with the answer a dry run owes for it.
/// A dry run ends at exit 0 either way, as on every other command, and reports
/// in `exit_code` the code the real run ends on.
#[rstest::rstest]
#[case::absent(HOST, absent, true)]
#[case::empty_dir(HOST, empty_dir, true)]
#[case::old_clone(HOST, old_clone, true)]
#[case::installed(HOST, installed, true)]
#[case::edited_install(HOST, edited_install, false)]
#[case::someones_directory(HOST, someones_directory, false)]
#[case::file(HOST, a_file, false)]
#[case::legacy_clone(LEGACY_HOST, legacy_clone, true)]
#[case::legacy_someones_directory(LEGACY_HOST, legacy_someones_directory, false)]
fn the_dry_run_answers_what_the_real_run_does_and_touches_nothing(
    #[case] host: &str,
    #[case] arrange: fn(&Home),
    #[case] would_succeed: bool,
) {
    let planned = Home::new();
    arrange(&planned);
    let before = tree(planned.dir.path());
    let (dry_code, dry) = planned.dry_run(host);
    assert_eq!(tree(planned.dir.path()), before, "the dry run wrote");
    assert_eq!(dry_code, 0, "a dry run answers at exit 0: {dry}");
    assert_eq!(dry["status"], "dry_run", "{dry}");
    assert_eq!(dry["would_succeed"], would_succeed, "{dry}");

    let ran = Home::new();
    arrange(&ran);
    let (real_code, real) = ran.update(host);
    assert_eq!(
        real["status"] == "ok",
        would_succeed,
        "the real run disagrees with the plan: {real}"
    );
    assert_eq!(dry["exit_code"], real_code, "{dry} / {real}");

    let strip = |envelope: &Value, home: &Home| {
        let text = envelope.to_string();
        text.replace(&*home.dir.path().to_string_lossy(), "<home>")
    };
    for key in [
        "action",
        "host",
        "exit_code",
        "reason",
        "next_step",
        "destination_status",
    ] {
        assert_eq!(dry[key], real[key], "{key}: {dry} / {real}");
    }
    for key in [
        "install_dir",
        "legacy_install_dir",
        "refused_dir",
        "message",
    ] {
        assert_eq!(
            strip(&dry[key], &planned),
            strip(&real[key], &ran),
            "{key}: {dry} / {real}"
        );
    }
}

/// In text a refused dry run says what the real run would do, and exits 0.
#[test]
fn a_refused_dry_run_in_text_says_the_real_run_would_fail() {
    let home = Home::new();
    let dest = home.dest(HOST);
    plain_files(&dest);

    let out = home.run_raw(&["skill", "update", HOST, "--dry-run"]);

    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("The real run would fail with exit code 1: destination-not-empty"),
        "{text}"
    );
    assert!(text.contains(&*dest.to_string_lossy()), "{text}");
    assert!(text.contains("is not a copy of the skill"), "{text}");
}

#[test]
fn text_output_says_what_was_refused_and_what_to_do() {
    let home = Home::new();
    let dest = home.dest(HOST);
    plain_files(&dest);

    let out = home.run_raw(&["skill", "update", HOST]);

    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("error: destination-not-empty") && text.contains(&*dest.to_string_lossy()),
        "{text}"
    );
    assert!(
        text.contains("then run `xr skill update claude_code` again"),
        "{text}"
    );
    assert_eq!(tree(&dest).len(), 1, "the refusal touched the directory");
}
