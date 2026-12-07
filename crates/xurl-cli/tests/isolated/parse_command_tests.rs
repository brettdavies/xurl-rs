//! `parse::command` reads the process's variables once, so a test that sets
//! one is a binary of its own.

use std::ffi::OsStr;

/// A variable that reads as a boolean flag's absent value drops that flag's
/// binding, and one that reads as present leaves it.
#[test]
fn a_false_variable_unbinds_its_flag_and_a_true_one_keeps_the_binding() {
    // SAFETY: nothing else in this binary reads the process's variables
    // before `parse::command` does, and the variables are set before it runs.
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
