//! What sits at a skill path, and the swap that replaces an unedited copy with
//! the skill `xr` carries.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{DestinationStatus, InstallError, embedded, unedited};

/// What [`Occupant::of`] found at a path, read without following a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Occupant {
    /// Nothing is there.
    Absent,
    /// An empty directory, which holds nothing to lose.
    EmptyDir,
    /// The skill as `xr` installed it, holding nothing of the user's.
    Unedited,
    /// A directory holding anything else, or a link leading to a directory:
    /// `skill install` never writes a link, so one is someone's own wiring
    /// even when it leads to a copy of the skill. Carries the first entry that
    /// differs from what `xr` installed, when there is one to compare with.
    Edited(Option<String>),
    /// A file, a dangling link, or a device, socket, or fifo.
    NotADirectory,
}

impl Occupant {
    /// Reads what sits at `path`.
    pub(super) fn of(path: &Path) -> Self {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Self::Absent,
            Err(_) => return Self::Edited(None),
        };
        if metadata.is_symlink() {
            return if path.is_dir() {
                Self::Edited(None)
            } else {
                Self::NotADirectory
            };
        }
        if !metadata.is_dir() {
            return Self::NotADirectory;
        }
        let Ok(mut entries) = fs::read_dir(path) else {
            return Self::Edited(None);
        };
        if entries.next().is_none() {
            return Self::EmptyDir;
        }
        match unedited::check(path) {
            Ok(()) => Self::Unedited,
            Err(differs) => Self::Edited(differs),
        }
    }

    /// Why `skill update` leaves this occupant in place, when it does.
    pub(super) fn refusal(&self) -> Option<InstallError> {
        match self {
            Self::Absent | Self::EmptyDir | Self::Unedited => None,
            Self::Edited(_) => Some(InstallError::DestNotEmpty),
            Self::NotADirectory => Some(InstallError::DestIsFile),
        }
    }

    /// The occupant as the envelope's `destination_status` names it.
    pub(super) fn status(&self) -> DestinationStatus {
        match self {
            Self::Absent => DestinationStatus::Absent,
            Self::EmptyDir => DestinationStatus::EmptyDir,
            Self::Unedited | Self::Edited(_) => DestinationStatus::NonEmptyDir,
            Self::NotADirectory => DestinationStatus::File,
        }
    }
}

/// A directory beside the destination, on its filesystem so a rename out of it
/// is atomic. Removed when dropped, unless it is left holding the only copy.
pub(super) struct Staging {
    path: PathBuf,
    keep: bool,
}

impl Staging {
    pub(super) fn beside(dest: &Path) -> io::Result<Self> {
        let name = dest
            .file_name()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?
            .to_string_lossy();
        let path = dest.with_file_name(format!(".{name}.update-{}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self { path, keep: false })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    fn remove(mut self) -> io::Result<()> {
        self.keep = true;
        fs::remove_dir_all(&self.path)
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// Replaces the copy at `dest` with the skill `xr` carries.
///
/// The new copy is written beside `dest` first, so a failure before the swap
/// leaves `dest` as it was. A swap whose second rename fails moves the old copy
/// back. Directories cannot be renamed over one another on every platform, so
/// the swap is two renames, and `dest` is briefly absent between them.
///
/// `Ok` holds the staging directory when the new copy is in place and the old
/// one could not be deleted from it. `Err` holds the path the old copy is left
/// at when it is not back at `dest`.
pub(super) fn replace(dest: &Path) -> Result<Option<PathBuf>, Option<PathBuf>> {
    let mut staging = Staging::beside(dest).map_err(|_| None)?;
    let fresh = staging.path.join("new");
    let replaced = staging.path.join("old");

    embedded::write_files(&fresh).map_err(|_| None)?;

    fs::rename(dest, &replaced).map_err(|_| None)?;
    // What moved aside is read again, so an edit made since the first check is
    // put back rather than deleted.
    if Occupant::of(&replaced).refusal().is_some() || fs::rename(&fresh, dest).is_err() {
        staging.keep = fs::rename(&replaced, dest).is_err();
        return Err(staging.keep.then_some(replaced));
    }
    let staged = staging.path.clone();
    Ok(staging.remove().err().map(|_| staged))
}

/// Deletes the copy at `dir`, moving it aside and reading it again first, so
/// what is deleted is what was read. `Ok` and `Err` read as [`replace`]'s do.
pub(super) fn remove(dir: &Path) -> Result<Option<PathBuf>, Option<PathBuf>> {
    let mut staging = Staging::beside(dir).map_err(|_| None)?;
    let moved = staging.path.join("old");
    fs::rename(dir, &moved).map_err(|_| None)?;
    if Occupant::of(&moved).refusal().is_some() {
        staging.keep = fs::rename(&moved, dir).is_err();
        return Err(staging.keep.then_some(moved));
    }
    let staged = staging.path.clone();
    Ok(staging.remove().err().map(|_| staged))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_directory_and_a_missing_path_hold_nothing_to_lose() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert_eq!(Occupant::of(tmp.path()), Occupant::EmptyDir);
        assert_eq!(Occupant::of(&tmp.path().join("nothing")), Occupant::Absent);
    }

    #[test]
    fn a_swap_that_cannot_stage_leaves_no_staging_behind() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("no-such-parent").join("xurl-rs");
        assert_eq!(replace(&dest), Err(None));
        assert!(!dest.parent().expect("a parent").exists());
    }

    /// Both run only after a check passed, so a copy that fails it here was
    /// edited since.
    #[test]
    fn a_copy_edited_since_it_was_checked_is_put_back() {
        for delete in [replace, remove] {
            let tmp = tempfile::tempdir().expect("tempdir");
            let dest = tmp.path().join("xurl-rs");
            fs::create_dir(&dest).expect("the copy");
            fs::write(dest.join("notes.md"), "mine").expect("the edit");

            assert_eq!(delete(&dest), Err(None));
            assert_eq!(
                fs::read_to_string(dest.join("notes.md")).expect("still there"),
                "mine"
            );
            assert_eq!(fs::read_dir(tmp.path()).expect("list").count(), 1);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_path_under_a_file_holds_no_copy_and_is_not_absent() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("file");
        fs::write(&file, "x").expect("write the file");

        assert_eq!(Occupant::of(&file.join("child")), Occupant::Edited(None));
        assert_eq!(Occupant::of(&tmp.path().join("missing")), Occupant::Absent);
    }

    #[cfg(unix)]
    #[test]
    fn staging_that_cannot_be_removed_says_so() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let staging = Staging::beside(&tmp.path().join("dest")).expect("create the staging");
        let sub = staging.path.join("old").join("sub");
        fs::create_dir_all(&sub).expect("create the directories");
        fs::write(sub.join("file"), "x").expect("write the file");
        fs::set_permissions(&sub, fs::Permissions::from_mode(0o500)).expect("lock the directory");
        let unremovable = fs::remove_dir_all(staging.path.join("old")).is_err();
        let path = staging.path.clone();

        let removed = staging.remove();

        let _ = fs::set_permissions(&sub, fs::Permissions::from_mode(0o700));
        if unremovable {
            assert!(
                removed.is_err(),
                "the staging holds a directory it cannot remove"
            );
        }
        let _ = fs::remove_dir_all(path);
    }
}
