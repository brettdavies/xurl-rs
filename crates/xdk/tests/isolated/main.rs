//! The tests that set or remove process variables, in a binary of their own, so
//! no test in `tests/all/` sees what they set.

#[path = "../common/mod.rs"]
mod common;

mod api_tests;
mod auth_tests;
mod config_tests;
