//! The skill `xr` carries, and the write that installs it. Every file and then
//! the install record go into a staging directory beside the destination, which
//! one rename puts in place.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::bundle::Staging;

include!(concat!(env!("OUT_DIR"), "/skill_bundle.rs"));

/// The install record's name, beside the files it lists.
pub(super) const RECORD: &str = ".xr-skill.json";

/// What an install leaves beside the files: the `xr` that wrote them and the
/// content hash of each, so a later `xr` can tell an edited copy. A reader
/// ignores any key it does not know.
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Record {
    xr_version: String,
    pub(super) files: BTreeMap<String, String>,
}

/// A write that failed: the path it failed on and what the system said.
pub(super) struct WriteError {
    path: PathBuf,
    source: io::Error,
}

impl WriteError {
    fn at(path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_path_buf();
        move |source| Self { path, source }
    }

    /// The envelope's sentence for this failure.
    pub(super) fn message(&self) -> String {
        format!(
            "{} could not be written: {}. Check the permissions and free space there, then run \
             this again.",
            self.path.display(),
            self.source
        )
    }
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// Writes the skill and its record at `dest`, which is absent or an empty
/// directory, creating any missing parent. A failure leaves `dest` as it was
/// and no staging directory beside it.
pub(super) fn install_into(dest: &Path) -> Result<(), WriteError> {
    // A link to an empty directory is written through, as the destination
    // check reads it.
    let target = fs::canonicalize(dest).unwrap_or_else(|_| dest.to_path_buf());
    if let Some(parent) = target.parent()
        && let Err(source) = fs::create_dir_all(parent)
    {
        // The directory the write was after is not there to name.
        let nearest = parent.ancestors().find(|dir| dir.is_dir());
        return Err(WriteError::at(nearest.unwrap_or(parent))(source));
    }
    let staging = Staging::beside(&target).map_err(WriteError::at(&target))?;
    let written = staging.path().join("new");
    write_files(&written).map_err(WriteError::at(&target))?;

    // An empty directory already there keeps the permissions it was given.
    if let Ok(metadata) = fs::metadata(&target) {
        fs::set_permissions(&written, metadata.permissions()).map_err(WriteError::at(&target))?;
    }
    // Windows cannot rename a directory over one that exists. `remove_dir`
    // removes only an empty one.
    let emptied = fs::remove_dir(&target).is_ok();
    fs::rename(&written, &target).map_err(|source| {
        if emptied {
            let _ = fs::create_dir(&target);
        }
        WriteError::at(&target)(source)
    })
}

/// Writes every embedded file under `root`, then the record that lists them.
pub(super) fn write_files(root: &Path) -> io::Result<()> {
    let mut record = Record {
        xr_version: env!("CARGO_PKG_VERSION").to_string(),
        files: BTreeMap::new(),
    };
    for &(relative, bytes, executable) in FILES {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, bytes)?;
        if executable {
            make_executable(&path)?;
        }
        record.files.insert(relative.to_string(), sha256_hex(bytes));
    }
    let json = serde_json::to_string_pretty(&record).map_err(io::Error::other)?;
    fs::write(root.join(RECORD), json + "\n")
}

/// Adds an execute bit wherever the umask left a read bit.
#[cfg(unix)]
fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = fs::metadata(path)?.permissions();
    let mode = permissions.mode();
    permissions.set_mode(mode | ((mode & 0o444) >> 2));
    fs::set_permissions(path, permissions)
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> io::Result<()> {
    Ok(())
}
