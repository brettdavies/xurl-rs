//! `Config::validate_redirect_uri` takes http only to a loopback host and refuses any other
//! scheme, so an authorization code never leaves over plaintext to a remote host.

use xdk::config::Config;

#[test]
fn test_validate_redirect_uri_accepts_http_localhost() {
    Config::validate_redirect_uri("http://localhost:9090/cb").expect("localhost accepted");
}

#[test]
fn test_validate_redirect_uri_accepts_http_127_0_0_1() {
    Config::validate_redirect_uri("http://127.0.0.1:9090/cb").expect("127.0.0.1 accepted");
}

#[test]
fn test_validate_redirect_uri_accepts_http_ipv6_loopback() {
    Config::validate_redirect_uri("http://[::1]:9090/cb").expect("[::1] accepted");
}

#[test]
fn test_validate_redirect_uri_rejects_http_remote() {
    let err = Config::validate_redirect_uri("http://example.com/cb");
    assert!(err.is_err(), "http+remote should be rejected");
}

#[test]
fn test_validate_redirect_uri_rejects_ftp() {
    let err = Config::validate_redirect_uri("ftp://localhost/cb");
    assert!(err.is_err(), "ftp scheme should be rejected");
}

#[test]
fn test_validate_redirect_uri_rejects_file_scheme() {
    let err = Config::validate_redirect_uri("file:///etc/passwd");
    assert!(err.is_err(), "file scheme should be rejected");
}
