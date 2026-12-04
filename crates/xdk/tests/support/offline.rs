//! The endpoints a test sends to when it names no URL of its own: an address
//! nothing listens on, so a request that gets past a test's own refusal fails
//! with a connection error and never reaches X. The tests of both crates
//! include this file with `#[path]`, so the address has one copy.

use xdk::config::EnvOverrides;

/// An address no test answers. Port 1 sits below every port a test binds: a
/// port-0 bind draws from the ephemeral range (32768 and up on Linux, 49152 and
/// up on macOS and Windows), and `band_port` from 20000 to 32767.
pub const CLOSED: &str = "http://127.0.0.1:1";

/// The token endpoint on [`CLOSED`].
pub const CLOSED_TOKEN_URL: &str = "http://127.0.0.1:1/2/oauth2/token";

/// The authorize URL on [`CLOSED`].
pub const CLOSED_AUTH_URL: &str = "http://127.0.0.1:1/i/oauth2/authorize";

/// Each variable that names an endpoint a request or a sign-in goes to, with
/// the closed address a spawned `xr` reads from it. `INFO_URL` is left out
/// because it derives from `API_BASE_URL`, so a test that names a mock for the
/// API reaches `/2/users/me` on it.
pub const ENDPOINT_VARS: [(&str, &str); 3] = [
    ("API_BASE_URL", CLOSED),
    ("TOKEN_URL", CLOSED_TOKEN_URL),
    ("AUTH_URL", CLOSED_AUTH_URL),
];

/// Overrides that point the API, the token endpoint, and the authorize URL at
/// [`CLOSED`]. A test that talks to a mock names its URL on top of these, with
/// `..offline()` as the base of the struct.
pub fn offline() -> EnvOverrides {
    EnvOverrides {
        api_base_url: Some(CLOSED.to_string()),
        token_url: Some(CLOSED_TOKEN_URL.to_string()),
        auth_url: Some(CLOSED_AUTH_URL.to_string()),
        ..EnvOverrides::default()
    }
}
