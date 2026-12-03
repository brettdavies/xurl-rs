//! A wait on the code under test that gives up. A change that never delivers
//! what a test waits for then fails the test in seconds, naming the wait,
//! where an unbounded one holds the run until its runner kills it. The tests
//! of both crates include this file with `#[path]`.
//!
//! It bounds a wait that yields to the runtime. Code that spins or blocks the
//! test's own thread never reaches the timer, so a test whose hang is that
//! has no bounded form.

use std::future::Future;
use std::time::Duration;

/// How long a test waits on code that answers in milliseconds. It is reached
/// only when something is wrong, and is long enough for a host loaded with
/// other test binaries.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// Awaits `future` for [`PATIENCE`], and panics naming `what` when it has not
/// finished by then.
pub async fn within<F: Future>(what: &str, future: F) -> F::Output {
    within_for(what, PATIENCE, future).await
}

/// [`within`] for `limit`, which a test on a paused clock measures in that
/// clock's time.
pub async fn within_for<F: Future>(what: &str, limit: Duration, future: F) -> F::Output {
    match tokio::time::timeout(limit, future).await {
        Ok(output) => output,
        Err(_) => panic!("{what} did not finish within {limit:?}"),
    }
}
