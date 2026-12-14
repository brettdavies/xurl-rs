//! Which account owns each app's developer app, in `app-owners.yml` beside
//! the token store.
//!
//! The record lives apart from `auth.yml`: Go `xurl` shares that file and
//! drops every key its own structs lack on each write, so an owner kept there
//! would vanish. A record holds the SHA-256 fingerprint of each developer app
//! key its app entry held when it was written, so an entry pointed at another
//! developer app carries no owner over, and no credential is copied.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::api::auth_matrix::WireScheme;
use crate::error::{Error, Result};

use super::atomic::{no_temp_file, probe_temp_file, resolve, write_atomically};
use super::layout::{OWNERS_FILE_NAME, create_store_dir, outermost_missing};
use super::{App, STORE_TARGET};

/// Whether an account is recorded as owning the developer app a credential
/// signs with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AppOwner {
    /// The record names the account.
    Confirmed,
    /// No record names an owner of that developer app, and the account has not
    /// answered that it does not own it.
    Unknown,
    /// The record names another account, or says this one answered that it
    /// does not own the app.
    Another,
}

/// The fingerprints of the developer app keys an app entry holds: the
/// `client_id` its `OAuth2` logins are issued under, and the `OAuth1`
/// consumer key its access pair signs with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct AppKeys {
    /// SHA-256 of the `client_id`, in hex.
    pub client_id: Option<String>,
    /// SHA-256 of the consumer key, in hex.
    pub consumer_key: Option<String>,
}

impl AppKeys {
    /// The fingerprints of the keys `app` holds.
    #[must_use]
    pub fn of(app: &App) -> Self {
        let fingerprint = |key: &str| {
            (!key.is_empty()).then(|| {
                Sha256::digest(key.as_bytes())
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect()
            })
        };
        Self {
            client_id: fingerprint(&app.client_id),
            consumer_key: app
                .oauth1_token
                .as_ref()
                .and_then(|token| token.oauth1.as_ref())
                .and_then(|pair| fingerprint(&pair.consumer_key)),
        }
    }

    /// The one fingerprint a request under `scheme` signs with: none for an
    /// app-only bearer, which acts as no user.
    pub(crate) fn signing(self, scheme: WireScheme) -> Self {
        match scheme {
            WireScheme::OAuth1 => Self {
                client_id: None,
                ..self
            },
            WireScheme::OAuth2 => Self {
                consumer_key: None,
                ..self
            },
            WireScheme::App => Self::default(),
        }
    }

    /// Whether the entry holds neither key, so it has no user credential to
    /// own data with.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.client_id.is_none() && self.consumer_key.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Record {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    client_id_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    consumer_key_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    declined: Vec<String>,
}

impl Record {
    /// Whether the record was made for the developer app `keys` name: one of
    /// their fingerprints is the one it holds for that key.
    fn is_for(&self, keys: &AppKeys) -> bool {
        let same = |held: &Option<String>, asked: &Option<String>| asked.is_some() && held == asked;
        same(&self.client_id_sha256, &keys.client_id)
            || same(&self.consumer_key_sha256, &keys.consumer_key)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct OwnersFile {
    #[serde(default)]
    apps: BTreeMap<String, Record>,
}

/// The owners file beside a token store: for each app, the account that owns
/// its developer app and the accounts that said they do not.
#[derive(Debug, Clone)]
pub struct AppOwners {
    path: PathBuf,
    apps: BTreeMap<String, Record>,
}

impl AppOwners {
    /// Reads the owners file beside `store_path`, the token store's path as
    /// configured. A missing file, or a path whose directory is a file, holds
    /// no records; one that cannot be read or parsed holds none and warns.
    #[must_use]
    pub fn beside(store_path: &Path) -> Self {
        let path = store_path.with_file_name(OWNERS_FILE_NAME);
        let apps = read(&path);
        Self { path, apps }
    }

    /// The account recorded as owning the developer app `keys` name, under
    /// `app`.
    #[must_use]
    pub fn owner(&self, app: &str, keys: &AppKeys) -> Option<&str> {
        self.record(app, keys)?.owner.as_deref()
    }

    /// Whether `user_id` owns the developer app `keys` name, under `app`.
    #[must_use]
    pub fn status(&self, app: &str, keys: &AppKeys, user_id: &str) -> AppOwner {
        match self.owner(app, keys) {
            Some(owner) if owner == user_id => AppOwner::Confirmed,
            Some(_) => AppOwner::Another,
            None if self.declined(app, keys, user_id) => AppOwner::Another,
            None => AppOwner::Unknown,
        }
    }

    /// Whether the recorded owner of `app` applied to a request signed with
    /// one of `before`'s keys and no longer does under `after`'s.
    // `xr auth apps update` and `xr auth oauth1` warn on it after a write.
    #[doc(hidden)]
    #[must_use]
    pub fn left_behind(&self, app: &str, before: &AppKeys, after: &AppKeys) -> bool {
        let applies =
            |keys: &AppKeys, scheme| self.owner(app, &keys.clone().signing(scheme)).is_some();
        [WireScheme::OAuth1, WireScheme::OAuth2]
            .into_iter()
            .any(|scheme| applies(before, scheme) && !applies(after, scheme))
    }

    /// Whether `user_id` answered that it does not own that developer app.
    #[must_use]
    pub fn declined(&self, app: &str, keys: &AppKeys, user_id: &str) -> bool {
        self.record(app, keys)
            .is_some_and(|record| record.declined.iter().any(|held| held == user_id))
    }

    /// Records `user_id` as the owner of the developer app `keys` name.
    ///
    /// # Errors
    ///
    /// The store-write error the token store's writes return.
    pub fn set_owner(&mut self, app: &str, keys: &AppKeys, user_id: &str) -> Result<()> {
        self.refresh();
        let mut declined = self
            .record(app, keys)
            .map(|record| record.declined.clone())
            .unwrap_or_default();
        declined.retain(|held| held != user_id);
        self.update(|apps| {
            apps.insert(
                app.to_string(),
                Record {
                    client_id_sha256: keys.client_id.clone(),
                    consumer_key_sha256: keys.consumer_key.clone(),
                    owner: Some(user_id.to_string()),
                    declined,
                },
            );
        })
    }

    /// Removes the recorded owner of `app`, writing nothing when none is
    /// recorded.
    ///
    /// # Errors
    ///
    /// The store-write error the token store's writes return.
    pub fn clear_owner(&mut self, app: &str) -> Result<()> {
        self.refresh();
        if self
            .apps
            .get(app)
            .is_none_or(|record| record.owner.is_none())
        {
            return Ok(());
        }
        self.update(|apps| {
            if let Some(record) = apps.get_mut(app) {
                record.owner = None;
            }
        })
    }

    /// Remembers that `user_id` does not own the developer app `keys` name.
    ///
    /// # Errors
    ///
    /// The store-write error the token store's writes return.
    pub fn decline(&mut self, app: &str, keys: &AppKeys, user_id: &str) -> Result<()> {
        self.refresh();
        let mut record = self.record(app, keys).cloned().unwrap_or_else(|| Record {
            client_id_sha256: keys.client_id.clone(),
            consumer_key_sha256: keys.consumer_key.clone(),
            ..Record::default()
        });
        if !record.declined.iter().any(|held| held == user_id) {
            record.declined.push(user_id.to_string());
        }
        self.update(|apps| {
            apps.insert(app.to_string(), record);
        })
    }

    /// Whether a write could land, writing nothing.
    ///
    /// # Errors
    ///
    /// The error the write would return.
    pub fn refuse_unless_writable(&self) -> Result<()> {
        if let Some(dir) = self.dir_to_create() {
            // A link whose target is missing is not there to `exists()`, but
            // the write's `mkdir` meets it in the directory's place.
            if dir.symlink_metadata().is_ok() {
                return Err(self.dir_refused(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{} is a link to a path that does not exist", dir.display()),
                )));
            }
            return probe_temp_file(dir).map_err(|e| self.dir_refused(e));
        }
        let target = resolve(&self.path);
        probe_temp_file(&target).map_err(|e| self.write_refused(no_temp_file(&target, e)))
    }

    /// Takes the records the file holds now, so a write keeps what another
    /// process wrote since this view read it. A file that cannot be read or
    /// parsed leaves the view as it is.
    fn refresh(&mut self) {
        if let Ok(apps) = parse(&self.path) {
            self.apps = apps;
        }
    }

    fn record(&self, app: &str, keys: &AppKeys) -> Option<&Record> {
        self.apps.get(app).filter(|record| record.is_for(keys))
    }

    /// Writes the file as `change` leaves it, keeping the records as they were
    /// when the write fails.
    fn update(&mut self, change: impl FnOnce(&mut BTreeMap<String, Record>)) -> Result<()> {
        let mut apps = self.apps.clone();
        change(&mut apps);
        let file = OwnersFile { apps };
        let text = crate::yaml::to_string(&file).map_err(|e| Error::Internal(e.to_string()))?;
        if let Some(dir) = self.path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            create_store_dir(dir).map_err(|e| self.dir_refused(e))?;
        }
        write_atomically(&self.path, text.as_bytes()).map_err(|e| self.write_refused(e))?;
        self.apps = file.apps;
        Ok(())
    }

    fn dir_to_create(&self) -> Option<&Path> {
        self.path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty() && !dir.exists())
            .map(outermost_missing)
    }

    fn dir_refused(&self, e: io::Error) -> Error {
        let dir = self.path.parent().unwrap_or(Path::new("."));
        Error::io(format!(
            "{} {}: {e}",
            crate::error::STORE_DIR_UNCREATABLE,
            dir.display()
        ))
        .with_source(e)
    }

    fn write_refused(&self, e: io::Error) -> Error {
        let target = resolve(&self.path);
        Error::io(format!(
            "{}{}: {e}",
            crate::error::STORE_WRITE_REFUSED,
            target.display()
        ))
        .with_source(e)
    }
}

/// The records `path` holds, none when it cannot be read or parsed, which
/// warns.
fn read(path: &Path) -> BTreeMap<String, Record> {
    parse(path).unwrap_or_else(|cause| {
        warn_unused(path, &cause);
        BTreeMap::new()
    })
}

/// The records `path` holds, or why it cannot be read or parsed.
fn parse(path: &Path) -> std::result::Result<BTreeMap<String, Record>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        // A directory that is a file holds no owners file either.
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(BTreeMap::new());
        }
        Err(e) => return Err(e.to_string()),
    };
    crate::yaml::from_str_without_snippet::<OwnersFile>(&text)
        .map(|file| file.apps)
        .map_err(|e| e.to_string())
}

fn warn_unused(path: &Path, cause: &str) {
    tracing::warn!(
        target: STORE_TARGET,
        "could not load the app owners file {}: {cause}; no app owner applies",
        path.display()
    );
}
