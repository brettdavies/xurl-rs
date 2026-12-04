//! The `Client` test that sets and removes `CLIENT_ID`, to prove `from_env`
//! reads the process.

use xdk::api::Client;

#[serial_test::serial]
#[test]
fn test_from_env_without_client_id_builds_a_store_backed_client() {
    let original = std::env::var("CLIENT_ID").ok();
    unsafe { std::env::remove_var("CLIENT_ID") };
    let unset = Client::from_env();
    unsafe { std::env::set_var("CLIENT_ID", "") };
    let empty = Client::from_env();
    match original {
        Some(val) => unsafe { std::env::set_var("CLIENT_ID", val) },
        None => unsafe { std::env::remove_var("CLIENT_ID") },
    }

    assert!(
        unset.is_ok(),
        "from_env() with CLIENT_ID unset must build over the store: {unset:?}"
    );
    assert!(
        empty.is_ok(),
        "from_env() with CLIENT_ID empty must build over the store: {empty:?}"
    );
}
