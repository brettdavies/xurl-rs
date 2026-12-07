//! A child on a pseudo-terminal, for what only a terminal answers: the
//! `is_terminal` checks on stdin and stderr, and the prompts behind them.
//!
//! The test owns the master side. It reads what the child prints to its
//! terminal and types what a person would. Every wait yields to the runtime
//! and is bounded by [`within`], so a prompt that never comes, or a child
//! that never ends, fails the test in seconds and names the wait.

use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::{Child, Command};

use super::bounded::within;

/// How long a read of an empty terminal waits before it asks again.
const POLL: Duration = Duration::from_millis(5);

pub struct Terminal {
    master: OwnedFd,
    child_end: Option<OwnedFd>,
    seen: Vec<u8>,
    mark: usize,
}

/// Keeps `fd` out of every process another thread spawns, so a child that
/// holds no end of the terminal on purpose cannot hold it open.
fn close_on_exec(fd: &OwnedFd) {
    // SAFETY: `fcntl` on a descriptor `fd` owns, setting a descriptor flag.
    let set = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
    assert_eq!(set, 0, "FD_CLOEXEC: {}", std::io::Error::last_os_error());
}

impl Terminal {
    pub fn open() -> Self {
        let (mut master, mut slave) = (0, 0);
        // SAFETY: `openpty` writes the two descriptors it returns; the name,
        // terminal settings, and window size are optional and left null.
        let made = unsafe {
            libc::openpty(
                &raw mut master,
                &raw mut slave,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        assert_eq!(made, 0, "openpty: {}", std::io::Error::last_os_error());
        // SAFETY: `openpty` returned both descriptors and nothing else owns them.
        let (master, slave) =
            unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
        close_on_exec(&master);
        close_on_exec(&slave);
        // SAFETY: `fcntl` on a descriptor this value owns, setting a status flag.
        let flagged = unsafe {
            libc::fcntl(
                master.as_raw_fd(),
                libc::F_SETFL,
                libc::fcntl(master.as_raw_fd(), libc::F_GETFL) | libc::O_NONBLOCK,
            )
        };
        assert_eq!(
            flagged,
            0,
            "O_NONBLOCK: {}",
            std::io::Error::last_os_error()
        );
        Self {
            master,
            child_end: Some(slave),
            seen: Vec::new(),
            mark: 0,
        }
    }

    /// The child's end of the terminal, to give one of its three streams.
    pub fn child_end(&self) -> Stdio {
        let end = self.child_end.as_ref().expect("the child's end is open");
        Stdio::from(end.try_clone().expect("a copy of the child's end"))
    }

    /// Spawns `command` with its streams as the test set them, killed when the
    /// returned child is dropped. This side's copy of the child's end closes
    /// at once, so the master reads end when the child does.
    pub fn spawn(&mut self, command: std::process::Command) -> Child {
        let mut command = Command::from(command);
        command.kill_on_drop(true);
        let child = command.spawn().expect("spawn xr");
        self.child_end = None;
        child
    }

    /// Types `text` as a person would.
    pub fn send(&self, text: &str) {
        let bytes = text.as_bytes();
        // SAFETY: writes the bytes of a live slice to a descriptor this value owns.
        let written =
            unsafe { libc::write(self.master.as_raw_fd(), bytes.as_ptr().cast(), bytes.len()) };
        assert_eq!(
            usize::try_from(written).ok(),
            Some(bytes.len()),
            "write to the terminal: {}",
            std::io::Error::last_os_error()
        );
    }

    /// Waits for the next `needle` after the one last waited for. A line break
    /// in `needle` is the two bytes a terminal prints for one.
    pub async fn read_until(&mut self, what: &str, needle: &str) {
        let needle = needle.replace('\n', "\r\n").into_bytes();
        within(what, async {
            loop {
                let unread = &self.seen[self.mark..];
                if let Some(at) = unread
                    .windows(needle.len())
                    .position(|window| window == needle.as_slice())
                {
                    self.mark += at + needle.len();
                    return;
                }
                assert!(
                    self.fill().await > 0,
                    "the terminal closed before {what}: {:?}",
                    self.transcript()
                );
            }
        })
        .await;
    }

    /// Reads until the child's end of the terminal closes.
    pub async fn read_to_end(&mut self, what: &str) {
        within(what, async { while self.fill().await > 0 {} }).await;
    }

    /// Everything the child has printed so far, one line break per line.
    pub fn transcript(&self) -> String {
        String::from_utf8_lossy(&self.seen).replace("\r\n", "\n")
    }

    /// Reads what the terminal holds, waiting while it holds nothing. Returns
    /// the bytes read, which is 0 once the child's end has closed.
    async fn fill(&mut self) -> usize {
        loop {
            let mut buffer = [0u8; 4096];
            // SAFETY: reads into a stack buffer for at most its length.
            let read = unsafe {
                libc::read(
                    self.master.as_raw_fd(),
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                )
            };
            if let Ok(read) = usize::try_from(read) {
                self.seen.extend_from_slice(&buffer[..read]);
                return read;
            }
            let error = std::io::Error::last_os_error();
            match error.raw_os_error() {
                Some(libc::EAGAIN) => tokio::time::sleep(POLL).await,
                Some(libc::EIO) => return 0,
                _ => panic!("read the terminal: {error}"),
            }
        }
    }
}
