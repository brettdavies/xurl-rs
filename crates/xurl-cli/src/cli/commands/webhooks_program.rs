//! The program after `--` as a forward target: run once per event, with the
//! event's body on its stdin, no shell, and no terminal.
//!
//! Bytes from X reach the program on stdin alone, never in its arguments, its
//! environment, or a shell, so an event cannot become a command.

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::{ChildStdin, Command};
use xdk::error::Error;
use xdk::webhooks::{Attempt, AttemptTimedOut, Event};

use super::process_tree::ProcessTree;
use super::program_output;
use crate::cli::env::ProgramSearch;

/// The variable that carries the event's SHA-256, the key a URL target gets
/// as `Idempotency-Key`, as bare lowercase hex.
const EVENT_SHA256_VAR: &str = "XR_EVENT_SHA256";

/// A program found before `listen` binds, with the arguments it is given.
pub(super) struct ProgramTarget {
    program: PathBuf,
    args: Vec<String>,
}

/// Why one run of the program did not take the event.
#[derive(Debug)]
pub(super) enum ProgramFailure {
    /// It exited non-zero, or a signal ended it (`None`).
    Exit(Option<i32>),
    /// It could not be started.
    Start(String),
    /// It ran past the attempt timeout and was stopped with everything it
    /// started.
    TimedOut(Duration),
}

impl fmt::Display for ProgramFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exit(Some(code)) => write!(f, "the program exited with {code}"),
            Self::Exit(None) => write!(f, "a signal ended the program"),
            Self::Start(cause) => write!(f, "the program could not start: {cause}"),
            Self::TimedOut(after) => {
                write!(f, "the program ran past {after:?} and was stopped")
            }
        }
    }
}

impl From<AttemptTimedOut> for ProgramFailure {
    fn from(timed_out: AttemptTimedOut) -> Self {
        Self::TimedOut(timed_out.0)
    }
}

impl ProgramTarget {
    /// The program `argv` names, found the way the OS would find it.
    ///
    /// # Errors
    ///
    /// A `validation` error when no file matches.
    pub(super) fn resolve(argv: &[String], search: &ProgramSearch) -> Result<Self, Error> {
        let (name, args) = argv
            .split_first()
            .ok_or_else(|| Error::validation("missing-program"))?;
        let program = find(name, search)
            .ok_or_else(|| Error::validation_of("program-not-found", name.as_str()))?;
        Ok(Self {
            program,
            args: args.to_vec(),
        })
    }

    /// One run of the program on `event`, with no timeout of its own: the
    /// budget's cut drops the run, and the drop ends the program's tree.
    /// The program's stdout and stderr reach `output` a line at a time.
    pub(super) async fn attempt<F>(&self, event: &Event, output: F) -> Attempt<i32, ProgramFailure>
    where
        F: Fn(Vec<u8>) + Clone + Send + 'static,
    {
        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            .env(EVENT_SHA256_VAR, event.sha256())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut tree = match ProcessTree::spawn(command) {
            Ok(tree) => tree,
            Err(error) => return Attempt::Final(ProgramFailure::Start(error.to_string())),
        };
        let relays = [
            program_output::relay(tree.child.stdout.take(), output.clone()),
            program_output::relay(tree.child.stderr.take(), output),
        ];
        let write = write_stdin(tree.child.stdin.take(), event.body.clone());
        let ((), waited) = tokio::join!(write, tree.child.wait());
        let answer = match waited {
            Ok(status) => {
                tree.release();
                match status.code() {
                    Some(0) => Attempt::Delivered(0),
                    code => Attempt::Retryable(ProgramFailure::Exit(code)),
                }
            }
            Err(error) => Attempt::Retryable(ProgramFailure::Start(error.to_string())),
        };
        program_output::settle(relays).await;
        answer
    }
}

/// Writes `body` to the program's stdin, then closes it.
///
/// `xr` keeps SIGPIPE's default action, which ends the process on a write
/// to a pipe nobody reads, and a program may exit without reading. On Unix
/// the write therefore runs on a thread of its own that keeps the signal
/// from `xr` (see [`quiet_broken_pipe`]), and the write returns `EPIPE`
/// instead.
async fn write_stdin(stdin: Option<ChildStdin>, body: Vec<u8>) {
    let Some(stdin) = stdin else {
        return;
    };
    #[cfg(unix)]
    {
        use std::io::Write as _;
        let Ok(fd) = stdin.into_owned_fd() else {
            return;
        };
        let (done, finished) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            quiet_broken_pipe(&fd);
            let _ = std::fs::File::from(fd).write_all(&body);
            let _ = done.send(());
        });
        let _ = finished.await;
    }
    #[cfg(not(unix))]
    {
        use tokio::io::AsyncWriteExt as _;
        let mut stdin = stdin;
        let _ = stdin.write_all(&body).await;
    }
}

/// Makes a write through `fd` on the calling thread return `EPIPE`, rather
/// than raise SIGPIPE, once the program has stopped reading.
///
/// Linux directs the signal at the writing thread, so blocking it in that
/// thread's mask holds it pending until the thread ends. macOS raises it on
/// the process, where any other thread's mask lets it through, so there the
/// descriptor's `F_SETNOSIGPIPE` flag turns it off for writes through `fd`.
#[cfg(unix)]
fn quiet_broken_pipe(fd: &std::os::fd::OwnedFd) {
    block_sigpipe();
    #[cfg(target_vendor = "apple")]
    {
        use std::os::fd::AsRawFd as _;
        // SAFETY: `fd` is open for the whole call, and F_SETNOSIGPIPE only
        // sets a flag on it.
        unsafe {
            libc::fcntl(fd.as_raw_fd(), libc::F_SETNOSIGPIPE, 1);
        }
    }
    #[cfg(not(target_vendor = "apple"))]
    let _ = fd;
}

/// Blocks SIGPIPE for the calling thread alone.
#[cfg(unix)]
fn block_sigpipe() {
    let broken_pipe = libc::SIGPIPE;
    // SAFETY: `set` is initialized by sigemptyset before it is read, and
    // pthread_sigmask changes only the calling thread's mask.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, broken_pipe);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
    }
}

/// The file `name` runs: itself when it holds a path separator, otherwise
/// the first match in a `PATH` directory, trying each `PATHEXT` extension on
/// Windows when `name` has none.
fn find(name: &str, search: &ProgramSearch) -> Option<PathBuf> {
    if name.chars().any(std::path::is_separator) {
        return candidates(Path::new(name), search)
            .into_iter()
            .find(|path| runnable(path));
    }
    let dirs = search.path.as_ref()?;
    std::env::split_paths(dirs)
        .flat_map(|dir| candidates(&dir.join(name), search))
        .find(|path| runnable(path))
}

/// `path` itself, then, on Windows and for a name with no extension, `path`
/// with each `PATHEXT` extension.
fn candidates(path: &Path, search: &ProgramSearch) -> Vec<PathBuf> {
    let mut found = vec![path.to_path_buf()];
    if cfg!(windows) && path.extension().is_none() {
        let extensions = search.pathext.as_deref().unwrap_or(".COM;.EXE;.BAT;.CMD");
        found.extend(
            extensions
                .split(';')
                .filter(|ext| !ext.is_empty())
                .map(|ext| {
                    let mut with = path.as_os_str().to_owned();
                    with.push(ext);
                    PathBuf::from(with)
                }),
        );
    }
    found
}

/// Whether `path` is a file the OS would run: on Unix, one with an execute
/// bit set.
fn runnable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        metadata.is_file()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use super::{candidates, runnable};
    use crate::cli::env::ProgramSearch;

    fn file_with_mode(dir: &tempfile::TempDir, name: &str, mode: u32) -> PathBuf {
        let path = dir.path().join(name);
        std::fs::write(&path, "#!/bin/sh\n").expect("write the file");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))
            .expect("set the mode");
        path
    }

    #[test]
    fn a_name_with_no_extension_has_only_itself_to_try() {
        let search = ProgramSearch {
            path: None,
            pathext: Some(".EXE;.CMD".to_string()),
        };

        assert_eq!(
            candidates(Path::new("hook"), &search),
            [PathBuf::from("hook")]
        );
    }

    #[test]
    fn a_file_with_an_execute_bit_is_runnable() {
        let dir = tempfile::tempdir().expect("tempdir");

        assert!(runnable(&file_with_mode(&dir, "owner", 0o700)));
        assert!(runnable(&file_with_mode(&dir, "group", 0o610)));
        assert!(runnable(&file_with_mode(&dir, "other", 0o601)));
    }

    #[test]
    fn a_file_with_no_execute_bit_is_not_runnable() {
        let dir = tempfile::tempdir().expect("tempdir");

        assert!(!runnable(&file_with_mode(&dir, "data", 0o644)));
    }

    #[test]
    fn a_directory_and_a_missing_path_are_not_runnable() {
        let dir = tempfile::tempdir().expect("tempdir");

        assert!(!runnable(dir.path()));
        assert!(!runnable(&dir.path().join("missing")));
    }
}
