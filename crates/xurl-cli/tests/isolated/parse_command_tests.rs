//! `parse::command` reads the process's variables once, on its first call, so
//! a test that sets one needs a process in which no call came before. nextest
//! gives each test its own; under plain `cargo test` this is the one test of
//! the binary that calls `parse::command`.

use std::ffi::OsStr;

/// A variable that reads as a boolean flag's absent value drops that flag's
/// binding, and one that reads as present leaves it.
#[test]
fn a_false_variable_unbinds_its_flag_and_a_true_one_keeps_the_binding() {
    // SAFETY: no other test in this binary sets a variable or calls
    // `parse::command`, and these are set before it first reads them.
    unsafe {
        std::env::set_var("XURL_QUIET", "0");
        std::env::set_var("XURL_VERBOSE", "1");
    }

    let command = xurl::cli::parse::command();
    let bound = |id: &str| -> Option<&OsStr> {
        command
            .get_arguments()
            .find(|arg| arg.get_id() == id)
            .and_then(clap::Arg::get_env)
    };

    assert_eq!(bound("quiet"), None);
    assert_eq!(bound("verbose"), Some(OsStr::new("XURL_VERBOSE")));
}
