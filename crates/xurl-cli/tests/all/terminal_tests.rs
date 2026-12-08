//! What only a terminal answers: the picker behind a bare `xr auth default`,
//! the confirmation behind a destructive command, and the checks that decide
//! whether `xr` may prompt at all. Each test runs `xr` on a pseudo-terminal
//! (`common::pty`), so each of its three streams is a terminal or not as the test says.

use crate::common::{self, bounded::within, pty::Terminal};

use std::path::{Path, PathBuf};
use std::process::Stdio;

use tempfile::TempDir;
use xdk::store::TokenStore;

/// How one of `xr`'s streams is connected: to the terminal the test holds, or
/// to something that is not a terminal (an empty stdin, a pipe for stderr).
#[derive(Clone, Copy)]
enum Wire {
    Terminal,
    Piped,
}

/// How a run's three streams are connected.
#[derive(Clone, Copy)]
struct Wires {
    stdin: Wire,
    stdout: Wire,
    stderr: Wire,
}

impl Wires {
    /// A run whose stdout is piped, as `xr`'s output is for a caller that reads it.
    fn new(stdin: Wire, stderr: Wire) -> Self {
        Self {
            stdin,
            stdout: Wire::Piped,
            stderr,
        }
    }

    /// A run that only stdout is a terminal for, as a person's shell does when
    /// the run's input and diagnostics are redirected.
    fn on_stdout() -> Self {
        Self {
            stdin: Wire::Piped,
            stdout: Wire::Terminal,
            stderr: Wire::Piped,
        }
    }
}

/// What a run printed and how it ended. `terminal` is everything `xr` wrote to
/// the terminal, with one line break per line.
struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
    terminal: String,
}

impl Run {
    /// What `xr` said on stderr, wherever stderr went.
    fn said(&self) -> String {
        format!("{}{}", self.stderr, self.terminal)
    }
}

/// A store with two apps: `first` holds no login, `second` holds the logins
/// `alice` and `bob`. `default` is the store's default app.
fn store(tmp: &TempDir, default: &str) -> PathBuf {
    let path = tmp.path().join(".xurl");
    let mut ts = TokenStore::new_with_path(path.to_str().expect("utf-8 path"));
    for app in ["first", "second"] {
        ts.add_app(app, "CLIENT-ID-VALUE", "SECRET-VALUE")
            .expect("add_app");
    }
    for user in ["alice", "bob"] {
        ts.save_oauth2_token_for_app("second", user, "user-at", "user-rt", 9_999_999_999)
            .expect("save_oauth2");
    }
    ts.set_default_app(default).expect("set_default_app");
    let _ = ts.remove_app("default");
    path
}

/// The default app, and the default user of `app`, read back from the file.
fn defaults(store: &Path, app: &str) -> (String, String) {
    let ts = TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    (
        ts.get_default_app().to_string(),
        ts.get_default_user(app).to_string(),
    )
}

fn logins(store: &Path, app: &str) -> Vec<String> {
    TokenStore::new_with_path(store.to_str().expect("utf-8 path")).get_oauth2_usernames_for_app(app)
}

/// Runs `xr args` with its streams wired as named. For each
/// `(prompt, answer)` it waits for the prompt on the terminal and then types
/// the answer; a prompt that never comes fails the test in seconds.
async fn run(store: &Path, args: &[&str], wires: Wires, script: &[(&str, &str)]) -> Run {
    let mut terminal = Terminal::open();
    let mut command = common::xr_std_with_store_at(common::xr_bin(), store);
    command.args(args);
    // A sign-in on a terminal looks for a browser to open. With no opener on
    // `PATH` it finds none, so a run that gets past a refusal opens nothing.
    command.env("PATH", "/nonexistent-dir-without-an-opener");
    command.stdin(match wires.stdin {
        Wire::Terminal => terminal.child_end(),
        Wire::Piped => Stdio::null(),
    });
    command.stdout(match wires.stdout {
        Wire::Terminal => terminal.child_end(),
        Wire::Piped => Stdio::piped(),
    });
    command.stderr(match wires.stderr {
        Wire::Terminal => terminal.child_end(),
        Wire::Piped => Stdio::piped(),
    });
    let child = terminal.spawn(command);
    for (prompt, answer) in script {
        terminal.read_until(prompt, prompt).await;
        terminal.send(answer);
    }
    terminal.read_to_end("xr to end").await;
    let output = within("xr to exit", child.wait_with_output())
        .await
        .expect("xr exits");
    Run {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        terminal: terminal.transcript(),
    }
}

const APP_PROMPT: &str = "Select default app:\n  1) first\n  2) second\nChoice [1-2]: ";
const USER_PROMPT: &str = "Select default OAuth2 user:\n  1) alice\n  2) bob\nChoice [1-2]: ";

/// The number picks the app, and an app with logins then asks for one of them.
#[tokio::test]
async fn a_number_picks_the_app_and_then_the_user() {
    let tmp = TempDir::new().expect("tempdir");
    let store = store(&tmp, "first");

    let run = run(
        &store,
        &["auth", "default"],
        Wires::new(Wire::Terminal, Wire::Terminal),
        &[(APP_PROMPT, "2\n"), (USER_PROMPT, "2\n")],
    )
    .await;

    assert_eq!(run.code, Some(0), "{}", run.terminal);
    assert!(
        run.stdout
            .contains(r#"Default app set to "second" and default user to "bob""#),
        "stdout: {}",
        run.stdout
    );
    assert_eq!(defaults(&store, "second"), ("second".into(), "bob".into()));
}

/// The first number picks the first item, and an app that holds no login is
/// set without a second question.
#[tokio::test]
async fn an_app_with_no_login_is_set_without_asking_for_a_user() {
    let tmp = TempDir::new().expect("tempdir");
    let store = store(&tmp, "second");

    let run = run(
        &store,
        &["auth", "default"],
        Wires::new(Wire::Terminal, Wire::Terminal),
        &[(APP_PROMPT, "1\n")],
    )
    .await;

    assert_eq!(run.code, Some(0), "{}", run.terminal);
    assert!(
        run.stdout.contains(r#"Default app set to "first""#),
        "stdout: {}",
        run.stdout
    );
    assert!(
        !run.terminal.contains("Select default OAuth2 user"),
        "{}",
        run.terminal
    );
    assert_eq!(defaults(&store, "first").0, "first");
}

/// An answer that names no item changes nothing and ends the command at exit 0.
#[rstest::rstest]
#[case::zero("0\n")]
#[case::past_the_end("3\n")]
#[case::blank("\n")]
#[case::not_a_number("one\n")]
#[tokio::test]
async fn an_answer_that_names_no_app_changes_nothing(#[case] answer: &str) {
    let tmp = TempDir::new().expect("tempdir");
    let store = store(&tmp, "first");

    let run = run(
        &store,
        &["auth", "default"],
        Wires::new(Wire::Terminal, Wire::Terminal),
        &[(APP_PROMPT, answer)],
    )
    .await;

    assert_eq!(run.code, Some(0), "{}", run.terminal);
    assert_eq!(run.stdout, "", "no message for a change that was not made");
    assert!(
        !run.terminal.contains("Select default OAuth2 user"),
        "{}",
        run.terminal
    );
    assert_eq!(defaults(&store, "second").0, "first");
}

/// The picker runs only when stdin and stderr are both terminals and
/// `--no-interactive` is absent: any other wiring is refused as `no-tty`.
#[rstest::rstest]
#[case::stdin_is_not_a_terminal(Wire::Piped, Wire::Terminal, &[])]
#[case::stderr_is_not_a_terminal(Wire::Terminal, Wire::Piped, &[])]
#[case::asked_not_to(Wire::Terminal, Wire::Terminal, &["--no-interactive"])]
#[tokio::test]
async fn the_picker_is_refused_unless_both_streams_are_terminals(
    #[case] stdin: Wire,
    #[case] stderr: Wire,
    #[case] flags: &[&str],
) {
    let tmp = TempDir::new().expect("tempdir");
    let store = store(&tmp, "first");
    let mut args = vec!["--output", "json"];
    args.extend_from_slice(flags);
    args.extend(["auth", "default"]);

    let run = run(&store, &args, Wires::new(stdin, stderr), &[]).await;

    assert_eq!(run.code, Some(1), "{}", run.said());
    assert!(run.said().contains("no-tty"), "{}", run.said());
    assert!(
        !run.terminal.contains("Select default app"),
        "{}",
        run.terminal
    );
    assert_eq!(defaults(&store, "second").0, "first");
}

/// A destructive command asks on the terminal and acts on `y`; the same
/// command with `n` stops, and with `--quiet` it never asks.
#[tokio::test]
async fn a_confirmation_on_the_terminal_acts_on_yes() {
    let tmp = TempDir::new().expect("tempdir");
    let store = store(&tmp, "first");

    let run = run(
        &store,
        &["--app", "second", "auth", "clear", "--all"],
        Wires::new(Wire::Terminal, Wire::Terminal),
        &[(r#"Clear all credentials in app "second"? [y/N]: "#, "y\n")],
    )
    .await;

    assert_eq!(run.code, Some(0), "{}", run.terminal);
    assert_eq!(logins(&store, "second"), Vec::<String>::new());
}

#[tokio::test]
async fn a_confirmation_on_the_terminal_stops_on_no() {
    let tmp = TempDir::new().expect("tempdir");
    let store = store(&tmp, "first");

    let run = run(
        &store,
        &["--app", "second", "auth", "clear", "--all"],
        Wires::new(Wire::Terminal, Wire::Terminal),
        &[(r#"Clear all credentials in app "second"? [y/N]: "#, "n\n")],
    )
    .await;

    assert_eq!(run.code, Some(1), "{}", run.terminal);
    assert!(
        run.terminal.contains("Cancelled: nothing was changed."),
        "{}",
        run.terminal
    );
    assert_eq!(logins(&store, "second"), ["alice", "bob"]);
}

/// With no terminal on one of the two streams there is nobody to ask, so the
/// command is refused as `confirmation-required` and changes nothing.
#[rstest::rstest]
#[case::stdin_is_not_a_terminal(Wire::Piped, Wire::Terminal, &[])]
#[case::stderr_is_not_a_terminal(Wire::Terminal, Wire::Piped, &[])]
#[case::quiet(Wire::Terminal, Wire::Terminal, &["--quiet"])]
#[tokio::test]
async fn a_confirmation_is_refused_unless_it_can_be_asked(
    #[case] stdin: Wire,
    #[case] stderr: Wire,
    #[case] flags: &[&str],
) {
    let tmp = TempDir::new().expect("tempdir");
    let store = store(&tmp, "first");
    let mut args = vec!["--output", "json", "--app", "second"];
    args.extend_from_slice(flags);
    args.extend(["auth", "clear", "--all"]);

    let run = run(&store, &args, Wires::new(stdin, stderr), &[]).await;

    assert_eq!(run.code, Some(1), "{}", run.said());
    assert!(
        run.said().contains("confirmation-required"),
        "{}",
        run.said()
    );
    assert!(!run.terminal.contains("[y/N]"), "{}", run.terminal);
    assert_eq!(logins(&store, "second"), ["alice", "bob"]);
}

/// A dry run of step 2 given `--auth-url -` on a terminal stdin does not wait
/// for a redirect URL to be typed: the terminal has none to read, and the dry
/// run answers that the step cannot go ahead.
#[tokio::test]
async fn a_dry_run_of_step_two_does_not_read_a_terminal_for_the_url() {
    let tmp = TempDir::new().expect("tempdir");
    let store = store(&tmp, "first");

    let run = run(
        &store,
        &[
            "--output",
            "json",
            "--dry-run",
            "auth",
            "oauth2",
            "--no-browser",
            "--step",
            "2",
            "--auth-url",
            "-",
        ],
        Wires::new(Wire::Terminal, Wire::Piped),
        &[],
    )
    .await;

    assert_eq!(run.code, Some(0), "stderr: {}", run.said());
    let document: serde_json::Value = serde_json::from_str(&run.stdout).expect("one document");
    assert_eq!(document["status"], "dry_run", "{document}");
    assert_eq!(document["would_succeed"], false, "{document}");
}

/// A sign-in on a terminal opens a browser, so an app the store does not hold
/// is refused before it gets that far.
#[tokio::test]
async fn a_sign_in_under_an_app_the_store_does_not_hold_is_refused_before_a_browser_opens() {
    let tmp = TempDir::new().expect("tempdir");
    let store = store(&tmp, "first");

    let run = run(
        &store,
        &["--output", "json", "--app", "ghost", "auth", "oauth2"],
        Wires::on_stdout(),
        &[],
    )
    .await;

    assert_eq!(run.code, Some(77), "{}", run.said());
    let refusal: serde_json::Value = serde_json::from_str(&run.stderr).expect("one envelope");
    assert_eq!(refusal["reason"], "token-store", "{refusal}");
    assert_eq!(refusal["value"], "ghost", "{refusal}");
    assert_eq!(run.terminal, "", "nothing reached the terminal");
}

#[tokio::test]
async fn a_dry_run_of_a_sign_in_under_an_app_the_store_does_not_hold_says_it_would_fail() {
    let tmp = TempDir::new().expect("tempdir");
    let store = store(&tmp, "first");

    let run = run(
        &store,
        &[
            "--output",
            "json",
            "--dry-run",
            "--app",
            "ghost",
            "auth",
            "oauth2",
        ],
        Wires::on_stdout(),
        &[],
    )
    .await;

    assert_eq!(run.code, Some(0), "{}", run.said());
    let answer: serde_json::Value = serde_json::from_str(&run.terminal).expect("one document");
    assert_eq!(answer["status"], "dry_run", "{answer}");
    assert_eq!(answer["would_succeed"], false, "{answer}");
    assert_eq!(answer["reason"], "token-store", "{answer}");
}
