//! The check of an `OAuth1` header's signature that the signer's tests and the
//! request layer's tests share: it recomputes the HMAC-SHA1 apart from the signer.

use xdk::auth::oauth1::encode;

pub const CONSUMER_SECRET: &str = "kd94hf93k423kf44";
pub const TOKEN_SECRET: &str = "pfkkdhi9sl3r4s00";

/// Asserts that `header` carries the HMAC-SHA1 signature, under the test's
/// secrets (RFC 5849 section 3.4.2), of the base string a verifier builds.
pub fn assert_signs(header: &str, base: &str) {
    use base64::Engine;
    use hmac::{Hmac, KeyInit, Mac};

    let key = format!("{}&{}", encode(CONSUMER_SECRET), encode(TOKEN_SECRET));
    let mut mac =
        Hmac::<sha1::Sha1>::new_from_slice(key.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(base.as_bytes());
    let signature = base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes());
    let expected = format!("oauth_signature=\"{}\"", encode(&signature));
    assert!(
        header.contains(&expected),
        "the base string `{base}` signs as {expected}, got: {header}"
    );
}
