//! `walk`, the concurrent visit the guards share, and `run_xr`, the
//! in-process run each visit makes.

use crate::common;

use std::sync::mpsc;
use std::time::Duration;

use common::invoke::{Ran, Seed, nothing, run_xr, walk};
use wiremock::MockServer;

/// Runs that send nothing never yield, so a walk over them can end with the
/// task's coop budget spent, and a `MockServer`'s drop blocks on a tokio lock.
/// The walk runs on a thread of its own so that a drop that never returns fails
/// this test rather than hanging the binary.
#[test]
fn a_walk_ends_after_a_visit_spends_the_tasks_budget() {
    let (ended, on_end) = mpsc::channel();
    std::thread::spawn(move || {
        walk(&[()], MockServer::start, async |_: &MockServer, (): &()| {
            while tokio::task::coop::has_budget_remaining() {
                tokio::task::coop::consume_budget().await;
            }
        });
        ended.send(()).expect("the test is waiting on this");
    });
    on_end
        .recv_timeout(Duration::from_secs(30))
        .expect("the walk did not end: dropping its mock server never returned");
}

/// `run_xr` reaches no X origin on a skill command, which sends no request.
async fn skill_install(dry_run: bool) -> Ran {
    let host = vec!["claude_code".to_string()];
    run_xr(
        "http://127.0.0.1:9",
        &Seed::of(nothing),
        "skill install",
        &host,
        dry_run,
    )
    .await
}

#[tokio::test]
async fn a_skill_dry_run_from_run_xr_writes_nothing_in_its_skill_home() {
    let ran = skill_install(true).await;
    let envelope = Ran::document(&ran.stdout);
    assert_eq!(envelope["would_succeed"], true, "{envelope}");
    assert_eq!(ran.installed, 0);
}

#[tokio::test]
async fn a_skill_install_from_run_xr_writes_under_its_skill_home() {
    let ran = skill_install(false).await;
    let envelope = Ran::document(&ran.stdout);
    assert_eq!(envelope["status"], "ok", "{envelope}");
    assert_eq!(ran.code, Some(0));
    assert_eq!(ran.installed, 1);
}
