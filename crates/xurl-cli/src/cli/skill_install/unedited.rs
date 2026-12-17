//! Whether a directory holds the skill as `xr` installed it: the files its
//! install record lists, or, for a clone of the old repository, the files that
//! repository's `main` held.
//!
//! Only regular files and directories are read. A link, a pipe, or a device
//! inside is an edit and is never followed or waited on, and no path a record
//! names is opened, so nothing in a record leads out of the directory.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::Path;

use super::embedded::{RECORD, Record, sha256_hex};

/// The repository a clone of the old bundle names as its `origin`.
const CLONE_ORIGIN: &str = "https://github.com/brettdavies/xurl-rs-skill.git";

/// `<sha256>  <path>` for every file in each commit of that repository's
/// `main`.
const CLONE_FILES: &str = include_str!("legacy_clone_files.txt");

/// Larger than any file the skill or the old repository holds.
const MAX_FILE_BYTES: u64 = 1 << 20;

/// What the files of a directory are compared with.
enum Source {
    /// The record an install wrote: path to content hash.
    Record(BTreeMap<String, String>),
    /// The old repository's `main`, for a clone of it.
    Clone,
}

/// `Ok` when everything in `dir` is as `xr` installed it, so replacing the
/// directory loses nothing.
///
/// `Err` holds the first entry that differs, as a `/`-separated path relative
/// to `dir`, or `None` when `dir` holds neither a record nor a clone, so there
/// is nothing to differ from.
pub(super) fn check(dir: &Path) -> Result<(), Option<String>> {
    let Some(source) = Source::of(dir).map_err(Some)? else {
        return Err(None);
    };
    if matches!(source, Source::Clone)
        && let Some(work) = local_git_work(dir)
    {
        return Err(Some(work));
    }
    source
        .first_edit(dir, "")
        .map_or(Ok(()), |path| Err(Some(path)))
}

impl Source {
    /// What `dir` was installed from. `Err` names a record that is there and
    /// cannot be read.
    fn of(dir: &Path) -> Result<Option<Self>, String> {
        let record = dir.join(RECORD);
        let unreadable = || RECORD.to_string();
        match fs::symlink_metadata(&record) {
            Ok(metadata) if metadata.is_file() => read_regular(&record)
                .and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok())
                .map(|recorded| Some(Self::Record(recorded.files)))
                .ok_or_else(unreadable),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                Ok(is_clone(dir).then_some(Self::Clone))
            }
            Ok(_) | Err(_) => Err(unreadable()),
        }
    }

    /// The entry at the top of the directory that belongs to the source and is
    /// not compared.
    fn own_entry(&self) -> &'static str {
        match self {
            Self::Record(_) => RECORD,
            Self::Clone => ".git",
        }
    }

    /// Whether any listed `(path, hash)` satisfies `wanted`.
    fn any(&self, mut wanted: impl FnMut(&str, &str) -> bool) -> bool {
        match self {
            Self::Record(files) => files.iter().any(|(path, hash)| wanted(path, hash)),
            Self::Clone => CLONE_FILES
                .lines()
                .filter_map(|line| line.split_once("  "))
                .any(|(hash, path)| wanted(path, hash)),
        }
    }

    /// The first entry under `dir`, in name order, that is not what the source
    /// says was written there; `prefix` is `dir`'s own path below the top. A
    /// listed file that is missing is not one, since replacing the copy loses
    /// nothing.
    fn first_edit(&self, dir: &Path, prefix: &str) -> Option<String> {
        let entries = fs::read_dir(dir).and_then(|entries| entries.collect::<io::Result<Vec<_>>>());
        let Ok(mut entries) = entries else {
            return Some(prefix.trim_end_matches('/').to_string());
        };
        entries.sort_by_key(fs::DirEntry::file_name);
        entries.into_iter().find_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if prefix.is_empty() && name == self.own_entry() {
                return None;
            }
            // Finder writes one into a directory it has shown.
            if name == ".DS_Store" && entry.file_type().is_ok_and(|kind| kind.is_file()) {
                return None;
            }
            self.judge(&entry.path(), format!("{prefix}{name}"))
        })
    }

    /// `relative` when what sits at `full` is an edit, or the first edit under
    /// it when it is a directory the source has files in.
    fn judge(&self, full: &Path, relative: String) -> Option<String> {
        let Ok(metadata) = fs::symlink_metadata(full) else {
            return Some(relative);
        };
        if metadata.is_dir() {
            let below = format!("{relative}/");
            return if self.any(|path, _| path.starts_with(&below)) {
                self.first_edit(full, &below)
            } else {
                Some(relative)
            };
        }
        let as_written = metadata.is_file()
            && self.any(|path, _| path == relative)
            && read_regular(full).is_some_and(|bytes| {
                let hash = sha256_hex(&bytes);
                self.any(|path, listed| path == relative && listed == hash)
            });
        (!as_written).then_some(relative)
    }
}

/// The bytes of the regular file at `path`. `None` for anything else, for a
/// file over [`MAX_FILE_BYTES`], and for one that cannot be read. On unix the
/// open neither follows a link nor waits on a pipe, so a file swapped for
/// either after it was looked at reads as nothing.
fn read_regular(path: &Path) -> Option<Vec<u8>> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The first thing in a clone's `.git/` that may hold work of the user's: a
/// `HEAD` off `main`, another local branch, a stash, a linked worktree, or a
/// hook git did not ship. `git clone` writes none of them.
fn local_git_work(dir: &Path) -> Option<String> {
    let git = dir.join(".git");
    let there = |name: &str| fs::symlink_metadata(git.join(name)).is_ok();
    let other_than = |name: &str, wanted: fn(&str) -> bool| {
        let entries = fs::read_dir(git.join(name)).ok()?;
        entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|entry| !wanted(entry))
            .min()
            .map(|entry| format!(".git/{name}/{entry}"))
    };

    let head_moved = there("HEAD")
        && read_regular(&git.join("HEAD"))
            .is_none_or(|head| head.trim_ascii() != b"ref: refs/heads/main");
    if head_moved {
        return Some(".git/HEAD".to_string());
    }
    if let Some(name) = ["refs/stash", "worktrees"]
        .into_iter()
        .find(|name| there(name))
    {
        return Some(format!(".git/{name}"));
    }
    other_than("refs/heads", |branch| branch == "main")
        .or_else(|| other_than("hooks", |hook| hook.ends_with(".sample")))
        .or_else(|| packed_work(&git))
}

/// The first branch besides `main`, or stash, that `.git/packed-refs` lists.
fn packed_work(git: &Path) -> Option<String> {
    let path = git.join("packed-refs");
    fs::symlink_metadata(&path).ok()?;
    let Some(packed) = read_regular(&path) else {
        return Some(".git/packed-refs".to_string());
    };
    String::from_utf8_lossy(&packed)
        .lines()
        .filter_map(|line| line.split_once(' ').map(|(_, name)| name))
        .find(|name| {
            *name == "refs/stash"
                || name
                    .strip_prefix("refs/heads/")
                    .is_some_and(|branch| branch != "main")
        })
        .map(|name| format!(".git/{name}"))
}

/// Whether `dir` is a clone of the old repository, read from the `origin` git
/// wrote there: a skill someone wrote under the same name has no such remote.
fn is_clone(dir: &Path) -> bool {
    origin_url(dir).is_some_and(|origin| same_repository(&origin, CLONE_ORIGIN))
}

/// The `url` of the `origin` remote in `dir`'s own `.git/config`. A `.git`
/// file, which a worktree or a submodule has, reads as no origin, since
/// `git clone` never writes one, and neither does a link or a pipe.
fn origin_url(dir: &Path) -> Option<String> {
    let git = dir.join(".git");
    let config = git.join("config");
    let own = fs::symlink_metadata(&git).is_ok_and(|m| m.is_dir())
        && fs::symlink_metadata(&config).is_ok_and(|m| m.is_file());
    let config = own.then(|| read_regular(&config)).flatten()?;
    let config = String::from_utf8(config).ok()?;
    let mut in_origin = false;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            in_origin = line == r#"[remote "origin"]"#;
        } else if in_origin
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("url")
        {
            return Some(value.trim().to_string());
        }
    }
    None
}

/// Whether two remote URLs name one repository. GitHub serves a repository
/// under its HTTPS form and both SSH forms, with or without `.git`, and treats
/// the host, owner, and name without regard to case.
fn same_repository(left: &str, right: &str) -> bool {
    match (repository_path(left), repository_path(right)) {
        (Some(left), Some(right)) => left.eq_ignore_ascii_case(&right),
        _ => false,
    }
}

/// `host/owner/name` for an HTTPS or SSH remote URL; `None` for any other
/// form.
fn repository_path(url: &str) -> Option<String> {
    let path = if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("ssh://git@"))
    {
        rest.to_string()
    } else {
        let (host, rest) = url.strip_prefix("git@")?.split_once(':')?;
        format!("{host}/{rest}")
    };
    let path = path.trim_end_matches('/');
    Some(path.strip_suffix(".git").unwrap_or(path).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_read_takes_no_link_and_waits_on_no_pipe() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("file");
        fs::write(&file, "x").expect("write the file");
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&file, &link).expect("symlink");
        let pipe = tmp.path().join("pipe");
        let made = std::process::Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .expect("mkfifo");
        assert!(made.success(), "mkfifo failed");

        assert_eq!(read_regular(&file).as_deref(), Some(b"x".as_slice()));
        assert_eq!(read_regular(&link), None);
        assert_eq!(read_regular(&pipe), None);
    }

    #[test]
    fn anything_else_is_another_repository() {
        for other in [
            "https://github.com/someone/xurl-rs-skill.git",
            "git@github.com:someone/xurl-rs-skill.git",
            "https://github.com/brettdavies/xurl-rs.git",
            "https://github.com/brettdavies/xurl-rs-skill-extra.git",
            "https://github.com.example.org/brettdavies/xurl-rs-skill.git",
            "https://gitlab.com/brettdavies/xurl-rs-skill.git",
            "http://github.com/brettdavies/xurl-rs-skill.git",
            "file:///home/someone/xurl-rs-skill.git",
            "/home/someone/xurl-rs-skill",
            "",
        ] {
            assert!(!same_repository(other, CLONE_ORIGIN), "{other}");
        }
    }

    #[test]
    fn origin_is_read_from_its_own_section() {
        let tmp = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(tmp.path().join(".git")).expect("create .git");
        fs::write(
            tmp.path().join(".git").join("config"),
            "[remote \"upstream\"]\n\turl = https://example.org/a.git\n\
             [remote \"origin\"]\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n\
             \turl = https://example.org/b.git\n[branch \"main\"]\n\tremote = origin\n",
        )
        .expect("write config");
        assert_eq!(
            origin_url(tmp.path()).as_deref(),
            Some("https://example.org/b.git")
        );
    }
}
