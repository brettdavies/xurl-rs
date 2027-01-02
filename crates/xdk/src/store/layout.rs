//! Where the token store lives on disk.
//!
//! The store is `auth.yml` inside a directory, `~/.xurl/` by default, which
//! is where Go `xurl` 1.3.0 and later keep theirs. `xdk-rs` 0.2 and earlier,
//! and Go `xurl` before 1.3.0, kept the same YAML in a single file at the
//! directory's own path.
//!
//! Two functions read that history. [`locate_store`] finds the store and
//! moves nothing, which is what every constructor that resolves the default
//! path uses: opening a store never rearranges the caller's home directory.
//! [`adopt_directory_layout`] makes the move, and is the caller's deliberate
//! act; `xr` calls it on the first command that opens the store.
//!
//! ```text
//!                                        locate_store       adopt_directory_layout
//! <dir> missing or a directory         -> <dir>/auth.yml     <dir>/auth.yml
//! <dir> a regular file                 -> <dir>              moved to <dir>/auth.yml
//! <dir> a symbolic link to a file      -> <dir>              <dir>
//! <dir>.migrating, no <dir>/auth.yml   -> <dir>.migrating    moved to <dir>/auth.yml
//! the move fails                       ->                    left where it was
//! ```
//!
//! A `<dir>.migrating` file is a store a move left between its two renames.
//! Until `<dir>/auth.yml` exists it is the only copy of the store, so a reader
//! opens it and a write lands in it.
//!
//! A store opened at `<dir>` or `<dir>.migrating` keeps that path after a
//! move takes the file away. Its file is then missing, or `<dir>` is a
//! directory, and the store loads as unreadable: every save it makes is
//! refused with an error naming where the store is now, so no write lands in
//! a file no later call reads.
//!
//! The move takes each path's refresh lock before its store lock, as a
//! refresh does, and `<dir>`'s before `<dir>.migrating`'s, holding both of a
//! path until no rename of it is left, the rename that keeps a stranded file
//! as `.bak` included. A refresh through either path holds its refresh lock
//! from its read to its save, so the move never takes the file from under a
//! grant X is answering: the rotated pair lands in the file the move then
//! carries or keeps, and no later refresh sends the spent token again.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::lock::{RefreshLock, StoreLock};

/// The `tracing` target of every event the store emits.
pub const STORE_TARGET: &str = "xdk::store";

/// The store's file name inside its directory.
pub const AUTH_FILE_NAME: &str = "auth.yml";

/// The file beside the store that records which account owns each app's
/// developer app.
pub(crate) const OWNERS_FILE_NAME: &str = "app-owners.yml";

/// The store's directory name under the home directory.
const STORE_DIR_NAME: &str = ".xurl";

/// The default token-store file: `~/.xurl/auth.yml`.
///
/// Falls back to `./.xurl/auth.yml` when the home directory cannot be
/// resolved. This names the path and touches nothing.
#[must_use]
pub fn default_store_path() -> PathBuf {
    store_path_under(&dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")))
}

pub(crate) fn store_path_under(home: &Path) -> PathBuf {
    home.join(STORE_DIR_NAME).join(AUTH_FILE_NAME)
}

/// The path to open for `store_path`, moving nothing.
///
/// `store_path` itself, unless it is in the directory layout and a file still
/// sits where its directory belongs: that file is the same store in the
/// single-file layout, and its path is returned. A store a move left at
/// `<dir>.migrating`, with nothing at `store_path`, is returned the same way.
#[must_use]
pub fn locate_store(store_path: &Path) -> PathBuf {
    match directory_of(store_path) {
        Some(dir) => path_to_open(dir, store_path),
        None => store_path.to_path_buf(),
    }
}

/// Moves a single-file store into the directory layout and returns the path
/// to open.
///
/// `store_path` is in the directory layout when its file name is `auth.yml`.
/// When a regular file sits where its directory belongs, that file is the
/// same store in the single-file layout: it becomes `store_path`, its pending
/// sign-in state moves with it, and a `tracing` event on [`STORE_TARGET`]
/// (`kind = "layout-moved"`, with `from` and `to`) reports the move. A path
/// with any other file name is returned as given.
///
/// The move is two renames under the single-file store's own locks, so two
/// processes cannot interleave it, and one interrupted between the renames is
/// finished by the next call, as is the carry of pending sign-in state a move
/// left behind, which on a file system with hard links never replaces state
/// saved since. When it cannot be made, the file is put back and its path is
/// returned, so the caller keeps working against it.
///
/// The call waits while another process writes, refreshes, or exchanges a
/// sign-in's code through the single-file store or its `.migrating` path, a
/// refresh or an exchange for as long as its requests to X take, the account
/// lookup after the token request included. Make it holding none of the
/// store's locks, and off an async runtime's threads.
#[must_use]
pub fn adopt_directory_layout(store_path: &Path) -> PathBuf {
    let Some(dir) = directory_of(store_path) else {
        return store_path.to_path_buf();
    };
    let aside = with_suffix(dir, ".migrating");
    if !is_regular_file(dir) && !aside.exists() {
        // A move that died after its renames left its pending sign-in state
        // behind, and no later call reaches the carry below.
        carry_pending(&aside, store_path);
        carry_pending(dir, store_path);
        return path_to_open(dir, store_path);
    }

    // The locks are the single-file store's own, so a release that still
    // reads that layout waits here too.
    let Ok(_refresh) = RefreshLock::acquire(dir) else {
        return path_to_open(dir, store_path);
    };
    let Ok(_lock) = StoreLock::acquire(dir) else {
        return path_to_open(dir, store_path);
    };
    finish_interrupted_move(dir, &aside, store_path);
    if !is_regular_file(dir) {
        return path_to_open(dir, store_path);
    }
    match move_into_directory(dir, &aside, store_path) {
        Ok(()) => {
            move_sidecars(dir, store_path);
            remove_lock_files(&aside);
            tracing::info!(
                target: STORE_TARGET,
                kind = "layout-moved",
                from = %dir.display(),
                to = %store_path.display(),
                "token store moved into its directory",
            );
            store_path.to_path_buf()
        }
        Err(e) => {
            tracing::warn!(
                target: STORE_TARGET,
                "could not move the token store {} to {}: {e}; using it where it is",
                dir.display(),
                store_path.display(),
            );
            dir.to_path_buf()
        }
    }
}

/// The directory of a path in the directory layout; `None` for any other
/// path.
fn directory_of(store_path: &Path) -> Option<&Path> {
    if store_path.file_name() != Some(OsStr::new(AUTH_FILE_NAME)) {
        return None;
    }
    store_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
}

/// `store_path`, unless a file, or a symbolic link to one, occupies its
/// directory's path, or a move stranded the store at `<dir>.migrating`. Once
/// [`adopt_directory_layout`] has moved a regular file, only a link is left
/// to find there: a link cannot be turned into a directory without breaking
/// whatever placed it, so the store stays where it points.
fn path_to_open(dir: &Path, store_path: &Path) -> PathBuf {
    if fs::metadata(dir).is_ok_and(|meta| meta.is_file()) {
        return dir.to_path_buf();
    }
    let aside = with_suffix(dir, ".migrating");
    if !store_path.exists() && is_own_file(&aside) {
        aside
    } else {
        store_path.to_path_buf()
    }
}

/// Where the store sits now, when `path` is a single-file store path or its
/// `.migrating` path that a move into the directory layout has taken the file
/// from: `<dir>/auth.yml` once it exists, or the stranded `<dir>.migrating`
/// before then. `None` when nothing shows such a move, so a missing file
/// at any other path stays a fresh store.
pub(crate) fn moved_to(path: &Path) -> Option<PathBuf> {
    if is_regular_file(path) {
        return None;
    }
    let dir = match path
        .file_name()
        .and_then(OsStr::to_str)
        .and_then(|name| name.strip_suffix(".migrating"))
    {
        Some(stem) => path.with_file_name(stem),
        None => path.to_path_buf(),
    };
    if dir != path && is_regular_file(&dir) {
        return Some(dir);
    }
    let store_path = dir.join(AUTH_FILE_NAME);
    if is_regular_file(&store_path) {
        return Some(store_path);
    }
    let aside = with_suffix(&dir, ".migrating");
    (aside != path && is_own_file(&aside)).then_some(aside)
}

/// Whether `path` is a file this user's own runs can have left: a regular
/// file, which on Unix the current user owns and no one else may write. A
/// file another user placed beside a store path in a shared directory is
/// neither opened as a stranded store nor carried as a pending sign-in.
fn is_own_file(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.uid() != rustix::process::getuid().as_raw() || meta.mode() & 0o022 != 0 {
            return false;
        }
    }
    meta.is_file()
}

/// Whether `path` is a regular file itself, not a link to one.
fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
}

/// Whether `path` is a symbolic link. A link at the `.migrating` path holds
/// no store a reader opens ([`is_own_file`]), so no reader holds
/// its locks, and a lock taken through it resolves to the file it names:
/// when that is the single-file store, to the refresh lock the move already
/// holds, which is not reentrant. The finish takes no lock on a link, and
/// the move sets it aside before it takes that path's locks.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

/// Completes a move that stopped between its two renames: the store is
/// stranded at `aside` and its directory is missing or empty.
///
/// A stranded file beside a store that is already in its directory is not
/// that store's content any more. It is kept under a `.bak` name, so it stops
/// sending every later call down the locked path.
///
/// The finish waits for a write or a refresh through the stranded path, which
/// holds that path's locks, so what it saves lands in the file that moves or
/// is kept. The single-file layout's pending sign-in state goes the way
/// [`move_sidecars`] takes it on a move that was not interrupted, and so do
/// the pending state and lock files a reader of the stranded file kept
/// beside it.
fn finish_interrupted_move(dir: &Path, aside: &Path, store_path: &Path) {
    if !aside.exists() || is_regular_file(dir) {
        return;
    }
    let locks = if is_link(aside) {
        None
    } else {
        let Ok(refresh) = RefreshLock::acquire(aside) else {
            return;
        };
        let Ok(writer) = StoreLock::acquire(aside) else {
            return;
        };
        Some((refresh, writer))
    };
    if store_path.exists() {
        keep_as_backup(aside, store_path);
        return;
    }
    if create_store_dir(dir).is_err() {
        return;
    }
    let moved = fs::rename(aside, store_path).is_ok();
    drop(locks);
    if moved {
        // State beside the stranded store was saved while it was stranded,
        // after any beside `dir`, and the carry keeps the first it finds.
        move_sidecars(aside, store_path);
        move_sidecars(dir, store_path);
        tracing::info!(
            target: STORE_TARGET,
            kind = "layout-moved",
            from = %dir.display(),
            to = %store_path.display(),
            "interrupted token store move finished",
        );
    }
}

/// Renames the file at `dir` aside, creates the directory, and renames the
/// file into it. Each failure undoes the steps before it.
fn move_into_directory(dir: &Path, aside: &Path, store_path: &Path) -> io::Result<()> {
    if is_link(aside) {
        keep_as_backup(aside, dir);
        if is_link(aside) {
            return Err(io::Error::other(format!(
                "{} is a symbolic link",
                aside.display()
            )));
        }
    }
    // A reader that located `aside`, an older stranded file or this one
    // between the renames below, writes and refreshes it under these locks;
    // held until the file is in the directory, its next read finds it gone.
    let _refresh = RefreshLock::acquire(aside).map_err(io::Error::other)?;
    let _writer = StoreLock::acquire(aside).map_err(io::Error::other)?;
    if aside.exists() {
        // A stranded file from an attempt that could not be finished is kept,
        // not overwritten.
        keep_as_backup(aside, dir);
    }
    fs::rename(dir, aside)?;
    if let Err(e) = create_store_dir(dir) {
        let _ = fs::rename(aside, dir);
        return Err(e);
    }
    if let Err(e) = fs::rename(aside, store_path) {
        let _ = fs::remove_dir(dir);
        let _ = fs::rename(aside, dir);
        return Err(e);
    }
    Ok(())
}

/// Renames a stranded store to `<aside>.bak`, with a warning naming both,
/// since the store at `current` is the one every later call reads and the
/// credentials left in the stranded file would otherwise vanish unannounced.
fn keep_as_backup(aside: &Path, current: &Path) {
    let backup = with_suffix(aside, ".bak");
    if fs::rename(aside, &backup).is_ok() {
        tracing::warn!(
            target: STORE_TARGET,
            "kept {} as {}: an interrupted move left a token store there, and {} holds the store now, so the credentials in {} are no longer read",
            aside.display(),
            backup.display(),
            current.display(),
            backup.display(),
        );
    }
}

/// Carries the pending sign-in state across and drops the two lock files the
/// single-file layout kept beside the store, which are recreated on demand at
/// their new path.
fn move_sidecars(from: &Path, store_path: &Path) {
    carry_pending(from, store_path);
    remove_lock_files(from);
}

/// Moves the pending sign-in state beside `from` to the one beside
/// `store_path`. State already there was saved after it, so that state is
/// kept and this one dropped. Where the file system has no hard links, the
/// move is a rename once the target is found missing, and a step 1 that
/// saves in between is replaced.
fn carry_pending(from: &Path, store_path: &Path) {
    let pending = with_suffix(from, ".pending");
    // Only a file this user's step 1 can have saved is a flow; a link or a
    // directory at `auth.yml.pending` would refuse every step 1 after.
    if !is_own_file(&pending) {
        return;
    }
    let carried = with_suffix(store_path, ".pending");
    // A hard link is the move that replaces nothing, so a step 1 that saves
    // beside `store_path` meanwhile keeps its state.
    match fs::hard_link(&pending, &carried) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists && !carried.exists() => {
            // The link failed with nothing there, as on a file system with
            // no hard links.
            let _ = fs::rename(&pending, &carried);
        }
        _ => {
            let _ = fs::remove_file(&pending);
        }
    }
}

/// Drops the two lock files beside `path`.
fn remove_lock_files(path: &Path) {
    for lock in [".lock", ".refresh.lock"] {
        let _ = fs::remove_file(with_suffix(path, lock));
    }
}

/// Creates the directory a store file or one of its sidecars lives in, when
/// `path` is in the directory layout and the directory is missing. The store
/// owns that directory; a path in any other shape names a directory the
/// caller chose, and a missing one stays an error.
pub(crate) fn ensure_store_dir(path: &Path) -> io::Result<()> {
    store_dir_to_create(path).map_or(Ok(()), create_store_dir)
}

/// The directory [`ensure_store_dir`] creates for `path`, if any.
fn store_dir_to_create(path: &Path) -> Option<&Path> {
    let in_layout = path
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| {
            name.strip_prefix(AUTH_FILE_NAME)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        });
    path.parent()
        .filter(|dir| in_layout && !dir.as_os_str().is_empty() && !dir.exists())
}

/// The outermost directory [`ensure_store_dir`] creates for `path`: the one
/// whose parent exists, and so the one whose creation can be refused.
pub(crate) fn outermost_store_dir_to_create(path: &Path) -> Option<&Path> {
    store_dir_to_create(path).map(outermost_missing)
}

/// The outermost missing directory on the way to `dir`, a missing directory:
/// the one whose parent exists.
pub(crate) fn outermost_missing(mut dir: &Path) -> &Path {
    while let Some(parent) = dir
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty() && !parent.exists())
    {
        dir = parent;
    }
    dir
}

/// Creates the store's directory, readable by its owner alone.
pub(crate) fn create_store_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const STORE: &[u8] =
        b"apps:\n  work:\n    client_id: abc\n    client_secret: shh\ndefault_app: work\n";

    /// `<tmp>/.xurl` and the directory-layout path inside it.
    fn paths(tmp: &TempDir) -> (PathBuf, PathBuf) {
        let dir = tmp.path().join(".xurl");
        let store = dir.join(AUTH_FILE_NAME);
        (dir, store)
    }

    /// Writes pending sign-in state with the owner-only mode step 1 saves it
    /// with, so the move carries it whatever the process umask.
    fn write_pending(path: &Path) {
        fs::write(path, b"pending").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
        }
    }

    #[test]
    fn a_single_file_store_moves_into_its_directory() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        fs::write(&dir, STORE).unwrap();

        assert_eq!(adopt_directory_layout(&store), store);
        assert!(dir.is_dir());
        assert_eq!(fs::read(&store).unwrap(), STORE);
        assert!(!with_suffix(&dir, ".migrating").exists());
    }

    #[cfg(unix)]
    #[test]
    fn the_moved_store_keeps_its_mode_in_a_directory_only_its_owner_reads() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        fs::write(&dir, STORE).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o600)).unwrap();

        let _ = adopt_directory_layout(&store);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&store), 0o600);
    }

    #[test]
    fn locating_a_single_file_store_returns_it_and_moves_nothing() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        fs::write(&dir, STORE).unwrap();
        write_pending(&with_suffix(&dir, ".pending"));

        assert_eq!(locate_store(&store), dir);
        assert!(dir.is_file());
        assert_eq!(fs::read(&dir).unwrap(), STORE);
        assert!(with_suffix(&dir, ".pending").is_file());
    }

    #[test]
    fn locating_a_store_in_its_directory_or_not_yet_written_returns_its_path() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        assert_eq!(locate_store(&store), store);
        assert!(!dir.exists());

        fs::create_dir(&dir).unwrap();
        fs::write(&store, STORE).unwrap();
        assert_eq!(locate_store(&store), store);

        let explicit = tmp.path().join("my-store.yaml");
        assert_eq!(locate_store(&explicit), explicit);
    }

    #[test]
    fn a_path_with_nothing_there_is_returned_and_nothing_is_created() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);

        assert_eq!(adopt_directory_layout(&store), store);
        assert!(!dir.exists());
    }

    #[test]
    fn a_store_already_in_its_directory_is_left_alone() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        fs::create_dir(&dir).unwrap();
        fs::write(&store, STORE).unwrap();

        assert_eq!(adopt_directory_layout(&store), store);
        assert_eq!(fs::read(&store).unwrap(), STORE);
    }

    #[test]
    fn a_path_outside_the_directory_layout_is_returned_as_given() {
        let tmp = TempDir::new().unwrap();
        let explicit = tmp.path().join("my-store.yaml");
        fs::write(&explicit, STORE).unwrap();

        assert_eq!(adopt_directory_layout(&explicit), explicit);
        assert!(explicit.is_file());
    }

    #[test]
    fn a_move_interrupted_between_its_renames_is_finished() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        fs::write(with_suffix(&dir, ".migrating"), STORE).unwrap();
        write_pending(&with_suffix(&dir, ".pending"));

        assert_eq!(adopt_directory_layout(&store), store);
        assert_eq!(fs::read(&store).unwrap(), STORE);
        assert!(!with_suffix(&dir, ".migrating").exists());
        assert_eq!(
            fs::read(with_suffix(&store, ".pending")).unwrap(),
            b"pending",
            "the single-file layout's pending sign-in moves with the store"
        );
        assert!(!with_suffix(&dir, ".pending").exists());
    }

    /// A write through the stranded path holds that path's lock; the move
    /// waits for it, so the write is in the store that moves.
    #[test]
    fn an_interrupted_move_waits_for_a_write_through_the_stranded_path() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        let stranded = with_suffix(&dir, ".migrating");
        fs::write(&stranded, STORE).unwrap();
        let writer = StoreLock::acquire(&stranded).unwrap();
        let (moved, finished) = std::sync::mpsc::channel();
        let mover = {
            let store = store.clone();
            std::thread::spawn(move || {
                let opened = adopt_directory_layout(&store);
                let _ = moved.send(());
                opened
            })
        };

        let waited = finished
            .recv_timeout(std::time::Duration::from_millis(300))
            .is_err();
        fs::write(&stranded, b"written while the move waited").unwrap();
        drop(writer);

        assert_eq!(mover.join().unwrap(), store);
        assert!(waited, "the move did not wait for the write");
        assert_eq!(fs::read(&store).unwrap(), b"written while the move waited");
    }

    /// A stranded file someone else could have written is not opened as the
    /// store.
    #[cfg(unix)]
    #[test]
    fn a_stranded_file_others_may_write_is_not_opened() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        let stranded = with_suffix(&dir, ".migrating");
        fs::write(&stranded, STORE).unwrap();
        fs::set_permissions(&stranded, fs::Permissions::from_mode(0o666)).unwrap();

        assert_eq!(locate_store(&store), store);

        fs::set_permissions(&stranded, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(locate_store(&store), stranded);
    }

    /// A process killed between the move's renames leaves the store at
    /// `.xurl.migrating` and nothing at `.xurl`. A write before the next move
    /// lands in that store, and the move then carries the store and what its
    /// writer kept beside it into the directory.
    #[test]
    fn a_write_before_an_interrupted_move_finishes_lands_in_its_store() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        let stranded = with_suffix(&dir, ".migrating");
        fs::write(&stranded, STORE).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&stranded, fs::Permissions::from_mode(0o600)).unwrap();
        }

        let opened = locate_store(&store);
        let mut writer = crate::store::TokenStore::new_with_path(&opened.to_string_lossy());
        writer.add_app("other", "OTHER-ID", "OTHER-SECRET").unwrap();
        write_pending(&with_suffix(&opened, ".pending"));

        assert_eq!(adopt_directory_layout(&store), store);
        let moved = crate::store::TokenStore::new_with_path(&store.to_string_lossy());
        let left: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            moved.get_app("work").is_some() && moved.get_app("other").is_some(),
            "the store at {} holds {:?}; the directory holds {left:?}",
            store.display(),
            moved.list_apps()
        );
        assert_eq!(
            fs::read(with_suffix(&store, ".pending")).unwrap(),
            b"pending"
        );
        assert!(
            !left.iter().any(|name| name.starts_with(".xurl.migrating")),
            "the stranded store's files are left behind: {left:?}"
        );
    }

    #[test]
    fn a_stranded_file_beside_a_store_in_its_directory_is_kept_aside() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        fs::create_dir(&dir).unwrap();
        fs::write(&store, STORE).unwrap();
        let stranded = with_suffix(&dir, ".migrating");
        fs::write(&stranded, b"older").unwrap();

        assert_eq!(adopt_directory_layout(&store), store);
        assert_eq!(fs::read(&store).unwrap(), STORE);
        assert!(!stranded.exists());
        assert_eq!(fs::read(with_suffix(&stranded, ".bak")).unwrap(), b"older");
    }

    #[test]
    fn pending_sign_in_state_moves_and_the_old_lock_files_go() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        fs::write(&dir, STORE).unwrap();
        write_pending(&with_suffix(&dir, ".pending"));
        fs::write(with_suffix(&dir, ".refresh.lock"), b"").unwrap();

        let _ = adopt_directory_layout(&store);
        assert_eq!(
            fs::read(with_suffix(&store, ".pending")).unwrap(),
            b"pending"
        );
        for gone in [".pending", ".lock", ".refresh.lock"] {
            assert!(!with_suffix(&dir, gone).exists(), "{gone} is left behind");
        }
        let aside = with_suffix(&dir, ".migrating");
        for gone in [".lock", ".refresh.lock"] {
            assert!(
                !with_suffix(&aside, gone).exists(),
                ".migrating{gone} is left behind"
            );
        }
    }

    /// Runs the move on another thread and returns the path it opens, or
    /// `None` when it has not returned within five seconds.
    #[cfg(unix)]
    fn adopt_within_bound(store: &Path) -> Option<PathBuf> {
        let (done, finished) = std::sync::mpsc::channel();
        let store = store.to_path_buf();
        std::thread::spawn(move || {
            let _ = done.send(adopt_directory_layout(&store));
        });
        finished
            .recv_timeout(std::time::Duration::from_secs(5))
            .ok()
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_the_aside_path_is_kept_and_the_move_goes_on() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        fs::write(&dir, STORE).unwrap();
        let aside = with_suffix(&dir, ".migrating");
        std::os::unix::fs::symlink(&dir, &aside).unwrap();

        assert_eq!(adopt_within_bound(&store), Some(store.clone()));
        assert_eq!(fs::read(&store).unwrap(), STORE);
        let backup = fs::symlink_metadata(with_suffix(&aside, ".bak")).unwrap();
        assert!(backup.file_type().is_symlink());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_the_aside_path_beside_a_moved_store_is_kept() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        fs::create_dir(&dir).unwrap();
        fs::write(&store, STORE).unwrap();
        let aside = with_suffix(&dir, ".migrating");
        std::os::unix::fs::symlink(&dir, &aside).unwrap();

        assert_eq!(adopt_within_bound(&store), Some(store.clone()));
        let backup = fs::symlink_metadata(with_suffix(&aside, ".bak")).unwrap();
        assert!(backup.file_type().is_symlink());
    }

    #[test]
    fn a_move_that_cannot_lock_the_aside_path_leaves_the_file() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        fs::write(&dir, STORE).unwrap();
        fs::create_dir(with_suffix(&dir, ".migrating.refresh.lock")).unwrap();

        assert_eq!(adopt_directory_layout(&store), dir);
        assert_eq!(fs::read(&dir).unwrap(), STORE);
        assert!(!store.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_to_a_store_is_used_where_it_points() {
        let tmp = TempDir::new().unwrap();
        let (dir, store) = paths(&tmp);
        let target = tmp.path().join("elsewhere.yaml");
        fs::write(&target, STORE).unwrap();
        std::os::unix::fs::symlink(&target, &dir).unwrap();

        assert_eq!(adopt_directory_layout(&store), dir);
        assert!(fs::symlink_metadata(&dir).unwrap().file_type().is_symlink());
        assert_eq!(fs::read(&target).unwrap(), STORE);
    }

    #[cfg(unix)]
    #[test]
    fn a_move_that_cannot_be_made_leaves_the_file_and_returns_its_path() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir(&home).unwrap();
        let dir = home.join(".xurl");
        let store = dir.join(AUTH_FILE_NAME);
        fs::write(&dir, STORE).unwrap();
        fs::set_permissions(&home, fs::Permissions::from_mode(0o500)).unwrap();
        // A process that may write a read-only directory (root) cannot make
        // the move fail this way.
        let writable = fs::write(home.join("probe"), b"").is_ok();

        let opened = adopt_directory_layout(&store);
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
        if writable {
            return;
        }
        assert_eq!(opened, dir);
        assert_eq!(fs::read(&dir).unwrap(), STORE);
    }

    /// A store whose directories a save would create is writable when the
    /// first of them can be made, and the probe leaves nothing behind either
    /// way.
    #[test]
    fn a_store_whose_directories_are_missing_is_probed_where_they_would_be_made() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let store = home.join(".xurl").join(AUTH_FILE_NAME);
        let view = super::super::TokenStore::new_with_path(&store.to_string_lossy());

        assert!(view.refuse_unless_writable().is_ok());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o500)).unwrap();
            // A process that may write a read-only directory (root) cannot
            // be refused this way.
            let writable = fs::write(tmp.path().join("probe"), b"").is_ok();
            let refused = view.refuse_unless_writable();
            fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            if !writable {
                assert!(
                    matches!(&refused, Err(crate::Error::Io { message, .. })
                        if message.starts_with(crate::error::STORE_DIR_UNCREATABLE)),
                    "{refused:?}"
                );
                assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
            }
        }
    }

    /// A link that leads nowhere, where the store's directory goes, refuses
    /// the probe as it refuses the save's `mkdir`.
    #[cfg(unix)]
    #[test]
    fn a_store_directory_that_is_a_dangling_link_is_refused() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join(".xurl");
        std::os::unix::fs::symlink(tmp.path().join("nowhere"), &dir).unwrap();
        let mut view =
            super::super::TokenStore::new_with_path(&dir.join(AUTH_FILE_NAME).to_string_lossy());

        let refused = view.refuse_unless_writable();
        let saved = view.add_app("work", "id", "secret");

        assert!(
            matches!(&saved, Err(crate::Error::Io { message, .. })
                if message.starts_with(crate::error::STORE_DIR_UNCREATABLE)),
            "{saved:?}"
        );
        assert!(
            matches!(&refused, Err(crate::Error::Io { message, .. })
                if message.starts_with(crate::error::STORE_DIR_UNCREATABLE)),
            "{refused:?}"
        );
    }
}
