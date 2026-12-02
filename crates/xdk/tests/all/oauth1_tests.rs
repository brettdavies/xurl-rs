//! OAuth1 signature verification tests.
//!
//! Tests deterministic OAuth1 HMAC-SHA1 signature generation against
//! known test vectors from RFC 5849, X's published signature example, and
//! pre-captured reference values.

use std::collections::{BTreeMap, HashMap};

use rstest::rstest;
use tempfile::TempDir;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};
use xdk::api::{Client, MultipartOptions, RequestOptions, RequestTarget};
use xdk::auth::oauth1::{build_oauth1_header_with_nonce_ts, encode};
use xdk::auth::{Auth, OAuth1Credential};
use xdk::config::{Config, EnvOverrides};
use xdk::store::{OAuth1Token, TokenStore};

// ═══════════════════════════════════════════════════════════════════════════
// RFC 5849 Section 3.4 — Percent-Encoding Test Vectors
// ═══════════════════════════════════════════════════════════════════════════

// RFC 5849 Section 3.6: only the RFC 3986 unreserved characters (letters,
// digits, `-`, `.`, `_`, `~`) stay bare, and every other byte is `%XX` in
// uppercase hex. X recomputes the signature with this encoding, so a query
// encoder's `+` for a space or `%7E` for a tilde signs a different string.

#[test]
fn test_percent_encoding_unreserved_chars() {
    // Letters and digits are never encoded
    assert_eq!(
        encode("abcdefghijklmnopqrstuvwxyz"),
        "abcdefghijklmnopqrstuvwxyz"
    );
    assert_eq!(
        encode("ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
    );
    assert_eq!(encode("0123456789"), "0123456789");
    assert_eq!(encode("-"), "-");
    assert_eq!(encode("."), ".");
    assert_eq!(encode("_"), "_");
    assert_eq!(encode("~"), "~");
}

#[test]
fn test_percent_encoding_reserved_chars() {
    // Reserved characters MUST be encoded
    assert_eq!(encode(":"), "%3A");
    assert_eq!(encode("/"), "%2F");
    assert_eq!(encode("?"), "%3F");
    assert_eq!(encode("#"), "%23");
    assert_eq!(encode("["), "%5B");
    assert_eq!(encode("]"), "%5D");
    assert_eq!(encode("@"), "%40");
    assert_eq!(encode("!"), "%21");
    assert_eq!(encode("$"), "%24");
    assert_eq!(encode("&"), "%26");
    assert_eq!(encode("'"), "%27");
    assert_eq!(encode("("), "%28");
    assert_eq!(encode(")"), "%29");
    assert_eq!(encode("*"), "%2A");
    assert_eq!(encode("+"), "%2B");
    assert_eq!(encode(","), "%2C");
    assert_eq!(encode(";"), "%3B");
    assert_eq!(encode("="), "%3D");
}

#[test]
fn test_percent_encoding_special_chars() {
    assert_eq!(encode("%"), "%25");
    assert_eq!(encode(" "), "%20");
    // A non-ASCII character is encoded byte by byte from its UTF-8 form.
    assert_eq!(encode("é"), "%C3%A9");
}

// ═══════════════════════════════════════════════════════════════════════════
// Deterministic signature generation
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_oauth1_deterministic_signature() {
    // Using fixed nonce and timestamp, the signature should be deterministic
    let token = OAuth1Token {
        consumer_key: "dpf43f3p2l4k3l03".to_string(),
        consumer_secret: "kd94hf93k423kf44".to_string(),
        access_token: "nnch734d00sl2jdk".to_string(),
        token_secret: "pfkkdhi9sl3r4s00".to_string(),
        user_id: None,
        account_username: None,
        display_name: None,
    };

    let fixed_nonce = "kllo9940pd9333jh";
    let fixed_timestamp = "1191242096";

    let header1 = build_oauth1_header_with_nonce_ts(
        "GET",
        "https://api.x.com/2/users/me",
        &token,
        None,
        Some(fixed_nonce),
        Some(fixed_timestamp),
    )
    .unwrap();

    let header2 = build_oauth1_header_with_nonce_ts(
        "GET",
        "https://api.x.com/2/users/me",
        &token,
        None,
        Some(fixed_nonce),
        Some(fixed_timestamp),
    )
    .unwrap();

    // Same inputs → same output
    assert_eq!(
        header1, header2,
        "Deterministic: same inputs should produce identical headers"
    );

    // Verify the header format
    assert!(
        header1.starts_with("OAuth "),
        "Header should start with 'OAuth '"
    );
    assert!(header1.contains("oauth_consumer_key=\"dpf43f3p2l4k3l03\""));
    assert!(header1.contains("oauth_token=\"nnch734d00sl2jdk\""));
    assert!(header1.contains(&format!("oauth_nonce=\"{fixed_nonce}\"")));
    assert!(header1.contains(&format!("oauth_timestamp=\"{fixed_timestamp}\"")));
    assert!(header1.contains("oauth_signature_method=\"HMAC-SHA1\""));
    assert!(header1.contains("oauth_version=\"1.0\""));
    assert!(header1.contains("oauth_signature="));
}

#[test]
fn test_oauth1_signature_changes_with_nonce() {
    let token = OAuth1Token {
        consumer_key: "consumer-key".to_string(),
        consumer_secret: "consumer-secret".to_string(),
        access_token: "access-token".to_string(),
        token_secret: "token-secret".to_string(),
        user_id: None,
        account_username: None,
        display_name: None,
    };

    let header1 = build_oauth1_header_with_nonce_ts(
        "GET",
        "https://api.x.com/2/users/me",
        &token,
        None,
        Some("nonce1"),
        Some("1000000000"),
    )
    .unwrap();

    let header2 = build_oauth1_header_with_nonce_ts(
        "GET",
        "https://api.x.com/2/users/me",
        &token,
        None,
        Some("nonce2"),
        Some("1000000000"),
    )
    .unwrap();

    // Different nonce → different signature
    assert_ne!(
        header1, header2,
        "Different nonces should produce different headers"
    );
}

#[test]
fn test_oauth1_signature_changes_with_method() {
    let token = OAuth1Token {
        consumer_key: "ck".to_string(),
        consumer_secret: "cs".to_string(),
        access_token: "at".to_string(),
        token_secret: "ts".to_string(),
        user_id: None,
        account_username: None,
        display_name: None,
    };

    let header_get = build_oauth1_header_with_nonce_ts(
        "GET",
        "https://api.x.com/2/tweets",
        &token,
        None,
        Some("fixed_nonce"),
        Some("1000000000"),
    )
    .unwrap();

    let header_post = build_oauth1_header_with_nonce_ts(
        "POST",
        "https://api.x.com/2/tweets",
        &token,
        None,
        Some("fixed_nonce"),
        Some("1000000000"),
    )
    .unwrap();

    assert_ne!(
        header_get, header_post,
        "Different methods should produce different signatures"
    );
}

#[test]
fn test_oauth1_signature_with_query_params() {
    let token = OAuth1Token {
        consumer_key: "ck".to_string(),
        consumer_secret: "cs".to_string(),
        access_token: "at".to_string(),
        token_secret: "ts".to_string(),
        user_id: None,
        account_username: None,
        display_name: None,
    };

    // Query params should be included in the signature base string
    let header = build_oauth1_header_with_nonce_ts(
        "GET",
        "https://api.x.com/2/tweets?query=hello&max_results=10",
        &token,
        None,
        Some("fixed_nonce"),
        Some("1000000000"),
    )
    .unwrap();

    assert!(header.starts_with("OAuth "));

    // Without query params should produce a different signature
    let header_no_params = build_oauth1_header_with_nonce_ts(
        "GET",
        "https://api.x.com/2/tweets",
        &token,
        None,
        Some("fixed_nonce"),
        Some("1000000000"),
    )
    .unwrap();

    assert_ne!(
        header, header_no_params,
        "Query params should affect the signature"
    );
}

#[test]
fn test_oauth1_signature_with_additional_params() {
    let token = OAuth1Token {
        consumer_key: "ck".to_string(),
        consumer_secret: "cs".to_string(),
        access_token: "at".to_string(),
        token_secret: "ts".to_string(),
        user_id: None,
        account_username: None,
        display_name: None,
    };

    let mut extra = BTreeMap::new();
    extra.insert("extra_param".to_string(), "extra_value".to_string());

    let header_with = build_oauth1_header_with_nonce_ts(
        "GET",
        "https://api.x.com/2/users/me",
        &token,
        Some(&extra),
        Some("fixed_nonce"),
        Some("1000000000"),
    )
    .unwrap();

    let header_without = build_oauth1_header_with_nonce_ts(
        "GET",
        "https://api.x.com/2/users/me",
        &token,
        None,
        Some("fixed_nonce"),
        Some("1000000000"),
    )
    .unwrap();

    assert_ne!(
        header_with, header_without,
        "Additional params should affect the signature"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// RFC 5849 Section 3.4.1 — Signature Base String construction
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_oauth1_known_vector_signature() {
    // Known test vector: we compute with fixed inputs and verify the output
    // is stable and correct format.
    //
    // Using the RFC 5849 example credentials:
    // Consumer key: dpf43f3p2l4k3l03
    // Consumer secret: kd94hf93k423kf44
    // Token: nnch734d00sl2jdk
    // Token secret: pfkkdhi9sl3r4s00
    // Nonce: kllo9940pd9333jh
    // Timestamp: 1191242096

    let token = OAuth1Token {
        consumer_key: "dpf43f3p2l4k3l03".to_string(),
        consumer_secret: "kd94hf93k423kf44".to_string(),
        access_token: "nnch734d00sl2jdk".to_string(),
        token_secret: "pfkkdhi9sl3r4s00".to_string(),
        user_id: None,
        account_username: None,
        display_name: None,
    };

    let header = build_oauth1_header_with_nonce_ts(
        "GET",
        "http://photos.example.net/photos?file=vacation.jpg&size=original",
        &token,
        None,
        Some("kllo9940pd9333jh"),
        Some("1191242096"),
    )
    .unwrap();

    // Extract the signature from the header
    let sig_start = header.find("oauth_signature=\"").unwrap() + 17;
    let sig_end = header[sig_start..].find('"').unwrap() + sig_start;
    let signature = &header[sig_start..sig_end];

    // The signature should be a percent-encoded base64 string
    // We can't easily predict the exact value without reimplementing the algorithm,
    // but we can verify it's non-empty, base64-ish after decoding the percent-encoding
    assert!(!signature.is_empty(), "Signature should not be empty");

    // Verify it's URL-encoded (the base64 = and + chars get encoded)
    // The signature value here is percent-encoded, so decode it
    let decoded: String = percent_decode(signature);
    // The decoded value should be valid base64
    assert!(
        base64_valid(&decoded),
        "Decoded signature should be valid base64, got: {decoded}"
    );

    // Pin the exact signature for regression detection.
    // This was computed by running the test once and capturing the output.
    // If the algorithm changes, this test will catch it.
    let expected_sig = "tR3%2BTy81lMeYAr%2FFid0kMTYa%2FWM%3D";
    assert_eq!(
        signature, expected_sig,
        "Signature should match known value"
    );
}

/// Percent-decode a string (reverse of encode).
fn percent_decode(s: &str) -> String {
    let mut result = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            let hex: String = chars.by_ref().take(2).collect();
            if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                result.push(byte as char);
            }
        } else if c == '+' {
            result.push(' ');
        } else {
            result.push(c);
        }
    }
    result
}

/// Check if a string looks like valid base64.
fn base64_valid(s: &str) -> bool {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s).is_ok()
}

// ═══════════════════════════════════════════════════════════════════════════
// Error cases
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_oauth1_invalid_url_returns_error() {
    let token = OAuth1Token {
        consumer_key: "ck".to_string(),
        consumer_secret: "cs".to_string(),
        access_token: "at".to_string(),
        token_secret: "ts".to_string(),
        user_id: None,
        account_username: None,
        display_name: None,
    };

    let result = build_oauth1_header_with_nonce_ts(
        "GET",
        "not a valid url",
        &token,
        None,
        Some("nonce"),
        Some("12345"),
    );

    assert!(result.is_err(), "Invalid URL should return an error");
}

#[test]
fn test_oauth1_header_contains_all_required_params() {
    let token = OAuth1Token {
        consumer_key: "my-consumer-key".to_string(),
        consumer_secret: "my-consumer-secret".to_string(),
        access_token: "my-access-token".to_string(),
        token_secret: "my-token-secret".to_string(),
        user_id: None,
        account_username: None,
        display_name: None,
    };

    let header = build_oauth1_header_with_nonce_ts(
        "POST",
        "https://api.x.com/2/tweets",
        &token,
        None,
        Some("test_nonce_123"),
        Some("1700000000"),
    )
    .unwrap();

    // RFC 5849 Section 3.5.1: Authorization Header
    assert!(header.starts_with("OAuth "), "Must start with 'OAuth '");

    // All required OAuth params must be present
    let required_params = [
        "oauth_consumer_key",
        "oauth_nonce",
        "oauth_signature",
        "oauth_signature_method",
        "oauth_timestamp",
        "oauth_token",
        "oauth_version",
    ];

    for param in &required_params {
        assert!(
            header.contains(param),
            "Header must contain '{param}', got: {header}"
        );
    }

    // Verify values
    assert!(header.contains("oauth_consumer_key=\"my-consumer-key\""));
    assert!(header.contains("oauth_token=\"my-access-token\""));
    assert!(header.contains("oauth_nonce=\"test_nonce_123\""));
    assert!(header.contains("oauth_timestamp=\"1700000000\""));
    assert!(header.contains("oauth_signature_method=\"HMAC-SHA1\""));
    assert!(header.contains("oauth_version=\"1.0\""));
}

// ═══════════════════════════════════════════════════════════════════════════
// X's published signature example
// https://docs.x.com/resources/fundamentals/authentication/oauth-1-0a/creating-a-signature
// ═══════════════════════════════════════════════════════════════════════════

/// The `status` value of X's example, whose space, `+`, `,` and `!` are the
/// characters a query-string encoder and RFC 3986 disagree on.
const X_EXAMPLE_STATUS: &str = "Hello Ladies + Gentlemen, a signed OAuth request!";

/// The page's request, keys, nonce, and timestamp produce the page's
/// `oauth_signature`, `Ls93hJiZbQ3akF3HF3x1Bz8/zU4=`.
#[test]
fn test_x_published_example_produces_the_published_signature() {
    let token = OAuth1Token {
        consumer_key: "xvz1evFS4wEEPTGEFPHBog".to_string(),
        consumer_secret: "kAcSOqF21Fu85e7zjz7ZN2U4ZRhfV3WpwPAoE3Z7kBw".to_string(),
        access_token: "370773112-GmHxMAgYyLbNEtIKZeRNFsMKPR9EyMZeS9weJAEb".to_string(),
        token_secret: "LswwdoUaIvS8ltyTt5jkRh4J50vUPVVHtR2YPi5kE".to_string(),
        user_id: None,
        account_username: None,
        display_name: None,
    };
    let mut body = BTreeMap::new();
    body.insert("status".to_string(), X_EXAMPLE_STATUS.to_string());

    let header = build_oauth1_header_with_nonce_ts(
        "POST",
        "https://api.x.com/1.1/statuses/update.json?include_entities=true",
        &token,
        Some(&body),
        Some("kYjzVBB8Y0ZFabxSWbWovY3uYSQ2pTgmZeNu2VS4cg"),
        Some("1318622958"),
    )
    .unwrap();

    assert!(
        header.contains("oauth_signature=\"Ls93hJiZbQ3akF3HF3x1Bz8%2FzU4%3D\""),
        "got: {header}"
    );
}

/// The signature base string encodes each value once in the parameter string
/// and the parameter string once more, so the page's base string carries the
/// `status` value as below: `%2520` for a space and `%252B` for the `+`.
#[test]
fn test_x_published_example_status_as_the_base_string_carries_it() {
    assert_eq!(
        encode(&encode(X_EXAMPLE_STATUS)),
        "Hello%2520Ladies%2520%252B%2520Gentlemen%252C%2520a%2520signed%2520OAuth%2520request%2521"
    );
}

/// A request with no query and no body parameters has nothing the two
/// encoders disagree on, so its header is the one the Go-compatible encoder
/// produced.
#[test]
fn test_a_request_without_parameters_signs_as_before() {
    let token = OAuth1Token {
        consumer_key: "dpf43f3p2l4k3l03".to_string(),
        consumer_secret: "kd94hf93k423kf44".to_string(),
        access_token: "nnch734d00sl2jdk".to_string(),
        token_secret: "pfkkdhi9sl3r4s00".to_string(),
        user_id: None,
        account_username: None,
        display_name: None,
    };

    let header = build_oauth1_header_with_nonce_ts(
        "GET",
        "https://api.x.com/2/users/me",
        &token,
        None,
        Some("kllo9940pd9333jh"),
        Some("1191242096"),
    )
    .unwrap();

    assert_eq!(
        header,
        "OAuth oauth_consumer_key=\"dpf43f3p2l4k3l03\", oauth_nonce=\"kllo9940pd9333jh\", \
         oauth_signature=\"n4eoY3O3I7bQ6slLqNVCxcXp9Mo%3D\", oauth_signature_method=\"HMAC-SHA1\", \
         oauth_timestamp=\"1191242096\", oauth_token=\"nnch734d00sl2jdk\", oauth_version=\"1.0\""
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// RFC 5849 Sections 3.4.1.2 and 3.4.1.3.2 — what the base string signs
// ═══════════════════════════════════════════════════════════════════════════

const CONSUMER_SECRET: &str = "kd94hf93k423kf44";
const TOKEN_SECRET: &str = "pfkkdhi9sl3r4s00";

fn token_for(consumer_key: &str, access_token: &str) -> OAuth1Token {
    OAuth1Token {
        consumer_key: consumer_key.to_string(),
        consumer_secret: CONSUMER_SECRET.to_string(),
        access_token: access_token.to_string(),
        token_secret: TOKEN_SECRET.to_string(),
        user_id: None,
        account_username: None,
        display_name: None,
    }
}

/// The six protocol parameters the signer adds, encoded and sorted as they end
/// a base string whose other names sort below `oauth_`: key `ck`, token `at`,
/// nonce `n`, timestamp `1`.
const PROTOCOL_TAIL: &str = "oauth_consumer_key%3Dck%26oauth_nonce%3Dn%26oauth_signature_method%3DHMAC-SHA1%26oauth_timestamp%3D1%26oauth_token%3Dat%26oauth_version%3D1.0";

fn header_for(method: &str, url: &str) -> String {
    build_oauth1_header_with_nonce_ts(
        method,
        url,
        &token_for("ck", "at"),
        None,
        Some("n"),
        Some("1"),
    )
    .unwrap()
}

/// Asserts that `header` carries the HMAC-SHA1 signature, under the test's
/// secrets (RFC 5849 section 3.4.2), of the base string a verifier builds.
fn assert_signs(header: &str, base: &str) {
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

/// RFC 5849 section 3.4.1.2: the base string URI carries the port when it is
/// not the scheme's default.
#[test]
fn a_port_other_than_the_default_is_part_of_the_signed_url() {
    let header = header_for("GET", "https://api.x.com:8443/2/users/me");

    assert_signs(
        &header,
        &format!("GET&https%3A%2F%2Fapi.x.com%3A8443%2F2%2Fusers%2Fme&{PROTOCOL_TAIL}"),
    );
}

/// RFC 5849 section 3.4.1.2: the default port stays out of the base string URI,
/// spelled out in the URL or not.
#[test]
fn a_default_port_is_not_part_of_the_signed_url() {
    let base = format!("GET&https%3A%2F%2Fapi.x.com%2F2%2Fusers%2Fme&{PROTOCOL_TAIL}");

    assert_signs(
        &header_for("GET", "https://api.x.com:443/2/users/me"),
        &base,
    );
    assert_signs(&header_for("GET", "https://api.x.com/2/users/me"), &base);
}

/// RFC 5849 section 3.4.1.3.2: a name that repeats signs each of its values,
/// sorted by value.
#[test]
fn a_repeated_query_key_signs_every_value() {
    let header = header_for("GET", "https://api.x.com/2/tweets?ids=3&ids=20");

    assert_signs(
        &header,
        &format!("GET&https%3A%2F%2Fapi.x.com%2F2%2Ftweets&ids%3D20%26ids%3D3%26{PROTOCOL_TAIL}"),
    );
}

/// RFC 5849 section 3.4.1.3.2: the parameters sort by encoded name. `@` encodes
/// to `%40`, which sorts before `1`, where the bare `@` sorts after it.
#[test]
fn parameters_sort_by_their_encoded_names() {
    let header = header_for("GET", "https://api.x.com/2/tweets?1=a&%40=b");

    assert_signs(
        &header,
        &format!("GET&https%3A%2F%2Fapi.x.com%2F2%2Ftweets&%2540%3Db%261%3Da%26{PROTOCOL_TAIL}"),
    );
}

/// RFC 5849 section 3.4.1.3.1: the query's names and values are decoded to the
/// octets they name, and section 3.6 encodes those octets. `%E9` is the one
/// byte `0xE9`, which is not UTF-8, so it signs as `%E9` where a lossy decode
/// signs the replacement character, `%EF%BF%BD`.
#[test]
fn a_query_escape_that_is_not_utf8_signs_the_byte_it_names() {
    let header = header_for("GET", "https://api.x.com/2/tweets?a=caf%E9");

    assert_signs(
        &header,
        &format!("GET&https%3A%2F%2Fapi.x.com%2F2%2Ftweets&a%3Dcaf%25E9%26{PROTOCOL_TAIL}"),
    );
}

/// The same octet rule for a name: `%FF` is the byte `0xFF`.
#[test]
fn a_query_name_that_is_not_utf8_signs_the_byte_it_names() {
    let header = header_for("GET", "https://api.x.com/2/tweets?%FF=1&a=2");

    assert_signs(
        &header,
        &format!("GET&https%3A%2F%2Fapi.x.com%2F2%2Ftweets&%25FF%3D1%26a%3D2%26{PROTOCOL_TAIL}"),
    );
}

/// The query reads as `application/x-www-form-urlencoded`: `+` is a space, a
/// name with no `=` has an empty value, an empty segment is dropped, the first
/// `=` splits a pair, and an invalid escape stays as written.
#[test]
fn a_query_is_read_as_form_urlencoded() {
    let header = header_for("GET", "https://api.x.com/2/tweets?a=x+y&b&&c=d=e&%zz=1");

    assert_signs(
        &header,
        &format!(
            "GET&https%3A%2F%2Fapi.x.com%2F2%2Ftweets&%2525zz%3D1%26a%3Dx%2520y%26b%3D%26c%3Dd%253De%26{PROTOCOL_TAIL}"
        ),
    );
}

/// RFC 5849 section 3.4.1.1's example request: a name repeated between the
/// query and the body (`a3`), an encoded name (`c@`), and an empty value (`c2`).
/// The RFC's base string has no `oauth_version`, which the signer always adds,
/// so the string below ends with it after `oauth_token`, where it sorts.
#[test]
fn test_rfc_5849_example_request_signs_over_its_published_base_string() {
    let mut body = BTreeMap::new();
    body.insert("c2".to_string(), String::new());
    body.insert("a3".to_string(), "2 q".to_string());

    let header = build_oauth1_header_with_nonce_ts(
        "POST",
        "http://example.com/request?b5=%3D%253D&a3=a&c%40=&a2=r%20b",
        &token_for("9djdj82h48djs9d2", "kkk9d7dh3k39sjv7"),
        Some(&body),
        Some("7d8f3e4a"),
        Some("137131201"),
    )
    .unwrap();

    assert_signs(
        &header,
        concat!(
            "POST&http%3A%2F%2Fexample.com%2Frequest&a2%3Dr%2520b%26a3%3D2%2520q",
            "%26a3%3Da%26b5%3D%253D%25253D%26c%2540%3D%26c2%3D%26oauth_consumer_key",
            "%3D9djdj82h48djs9d2%26oauth_nonce%3D7d8f3e4a%26oauth_signature_method",
            "%3DHMAC-SHA1%26oauth_timestamp%3D137131201%26oauth_token%3Dkkk9d7dh3k39sjv7",
            "%26oauth_version%3D1.0",
        ),
    );
}

/// RFC 5849 section 3.4.1.3.1: `oauth_signature` is the one parameter the base
/// string leaves out, whichever spelling of its name a query carries.
#[test]
fn an_oauth_signature_in_the_query_stays_out_of_the_base_string() {
    let header = header_for(
        "GET",
        "https://api.x.com/2/tweets?a=1&oauth_signature=stale&oauth%5Fsignature=other",
    );

    assert_signs(
        &header,
        &format!("GET&https%3A%2F%2Fapi.x.com%2F2%2Ftweets&a%3D1%26{PROTOCOL_TAIL}"),
    );
}

#[test]
fn an_oauth_signature_in_the_additional_parameters_stays_out_of_the_base_string() {
    let extra = BTreeMap::from([
        ("a".to_string(), "1".to_string()),
        ("oauth_signature".to_string(), "stale".to_string()),
    ]);

    let header = build_oauth1_header_with_nonce_ts(
        "GET",
        "https://api.x.com/2/tweets",
        &token_for("ck", "at"),
        Some(&extra),
        Some("n"),
        Some("1"),
    )
    .unwrap();

    assert_signs(
        &header,
        &format!("GET&https%3A%2F%2Fapi.x.com%2F2%2Ftweets&a%3D1%26{PROTOCOL_TAIL}"),
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// RFC 5849 Section 3.4.1.3.1 — a form-encoded body is signed with the request
// ═══════════════════════════════════════════════════════════════════════════

fn options(method: &str, data: &str, headers: &[&str]) -> RequestOptions {
    RequestOptions {
        method: method.to_string(),
        target: RequestTarget::Template {
            path: "/probe".to_string(),
            path_params: HashMap::new(),
            query: Vec::new(),
        },
        headers: headers.iter().map(ToString::to_string).collect(),
        data: data.to_string(),
        ..RequestOptions::default()
    }
}

fn credential() -> OAuth1Credential {
    OAuth1Credential {
        consumer_key: "ck".to_string(),
        consumer_secret: CONSUMER_SECRET.to_string(),
        access_token: "at".to_string(),
        token_secret: TOKEN_SECRET.to_string(),
    }
}

fn client_for(server: &MockServer) -> Client {
    Client::builder()
        .oauth1(credential())
        .base_url(server.uri())
        .build()
        .unwrap()
}

async fn answering() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
        .mount(&server)
        .await;
    server
}

async fn the_one_request(server: &MockServer) -> Request {
    let mut received = server.received_requests().await.expect("requests recorded");
    assert_eq!(received.len(), 1, "one request went out: {received:?}");
    received.remove(0)
}

fn authorization(request: &Request) -> String {
    request
        .headers
        .get("authorization")
        .expect("the request is signed")
        .to_str()
        .expect("the header is text")
        .to_string()
}

fn field<'a>(header: &'a str, name: &str) -> &'a str {
    let start = header
        .find(&format!("{name}=\""))
        .expect("the header carries the field")
        + name.len()
        + 2;
    &header[start..start + header[start..].find('"').expect("the value ends")]
}

/// The six protocol parameters of the request that `header` signs, encoded and
/// sorted as they end a base string whose other names sort below `oauth_`.
fn tail_of(header: &str) -> String {
    let nonce = field(header, "oauth_nonce");
    let timestamp = field(header, "oauth_timestamp");
    format!(
        "oauth_consumer_key%3Dck%26oauth_nonce%3D{nonce}%26oauth_signature_method%3DHMAC-SHA1%26oauth_timestamp%3D{timestamp}%26oauth_token%3Dat%26oauth_version%3D1.0"
    )
}

/// The base string of a request to `/probe` on `server` whose parameters,
/// before the protocol ones, are `body_params` (already encoded once).
fn base_of(method: &str, server: &MockServer, header: &str, body_params: &str) -> String {
    format!(
        "{method}&{}&{body_params}{}",
        encode(&format!("{}/probe", server.uri())),
        tail_of(header)
    )
}

fn content_type(request: &Request) -> Option<&str> {
    request
        .headers
        .get("content-type")
        .and_then(|value| value.to_str().ok())
}

/// Under auto-detect and under `--auth oauth1`, which select the scheme in
/// separate branches.
#[rstest]
#[case::detected("")]
#[case::explicit("oauth1")]
#[tokio::test]
async fn a_form_encoded_body_is_signed_with_the_request(#[case] auth_type: &str) {
    let server = answering().await;
    let request = RequestOptions {
        auth_type: auth_type.to_string(),
        ..options("POST", "b=x+y&a=1&a=0", &[])
    };

    client_for(&server)
        .send_request(&request)
        .await
        .expect("the request completes");

    let request = the_one_request(&server).await;
    assert_eq!(
        content_type(&request),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(request.body, b"b=x+y&a=1&a=0");
    let header = authorization(&request);
    assert_signs(
        &header,
        &base_of("POST", &server, &header, "a%3D0%26a%3D1%26b%3Dx%2520y%26"),
    );
}

#[rstest]
#[case::the_form_type("Content-Type: application/x-www-form-urlencoded")]
#[case::in_capitals_with_a_parameter(
    "content-type: APPLICATION/X-WWW-FORM-URLENCODED; charset=UTF-8"
)]
#[case::padded(" Content-Type :  application/x-www-form-urlencoded ;charset=utf-8")]
#[tokio::test]
async fn a_body_the_caller_types_as_a_form_is_signed_as_one(#[case] header_line: &str) {
    let server = answering().await;

    client_for(&server)
        .send_request(&options("POST", r#"{"a":"b"}"#, &[header_line]))
        .await
        .expect("the request completes");

    let request = the_one_request(&server).await;
    assert_eq!(request.body, br#"{"a":"b"}"#);
    let header = authorization(&request);
    assert_signs(
        &header,
        &base_of(
            "POST",
            &server,
            &header,
            "%257B%2522a%2522%253A%2522b%2522%257D%3D%26",
        ),
    );
}

#[tokio::test]
async fn a_json_body_is_not_signed() {
    let server = answering().await;

    client_for(&server)
        .send_request(&options("POST", r#"{"text":"a=b&c=d"}"#, &[]))
        .await
        .expect("the request completes");

    let request = the_one_request(&server).await;
    assert_eq!(content_type(&request), Some("application/json"));
    let header = authorization(&request);
    assert_signs(&header, &base_of("POST", &server, &header, ""));
}

#[rstest]
#[case::json("Content-Type: application/json")]
#[case::text("Content-Type: text/plain")]
#[case::a_longer_type("Content-Type: application/x-www-form-urlencoded-extra")]
#[case::multipart("Content-Type: multipart/form-data; boundary=x")]
#[tokio::test]
async fn a_body_the_caller_types_as_anything_else_is_not_signed(#[case] header_line: &str) {
    let server = answering().await;

    client_for(&server)
        .send_request(&options("POST", "a=b", &[header_line]))
        .await
        .expect("the request completes");

    let request = the_one_request(&server).await;
    assert_eq!(request.body, b"a=b");
    let header = authorization(&request);
    assert_signs(&header, &base_of("POST", &server, &header, ""));
}

/// Two `Content-Type` headers both go on the wire, and the body is a form only
/// when every one of them says so.
#[rstest]
#[case::both_forms(
    &["Content-Type: application/x-www-form-urlencoded", "content-type: application/x-www-form-urlencoded; charset=utf-8"],
    "a%3Db%26"
)]
#[case::form_then_json(
    &["Content-Type: application/x-www-form-urlencoded", "Content-Type: application/json"],
    ""
)]
#[case::json_then_form(
    &["Content-Type: application/json", "Content-Type: application/x-www-form-urlencoded"],
    ""
)]
#[tokio::test]
async fn two_content_types_sign_the_body_only_when_both_name_a_form(
    #[case] header_lines: &[&str],
    #[case] body_params: &str,
) {
    let server = answering().await;

    client_for(&server)
        .send_request(&options("POST", "a=b", header_lines))
        .await
        .expect("the request completes");

    let request = the_one_request(&server).await;
    let header = authorization(&request);
    assert_signs(&header, &base_of("POST", &server, &header, body_params));
}

#[rstest]
#[case("POST")]
#[case("PUT")]
#[case("PATCH")]
#[case("DELETE")]
#[tokio::test]
async fn every_method_that_sends_a_body_signs_it(#[case] method: &str) {
    let server = answering().await;

    client_for(&server)
        .send_request(&options(method, "a=b", &[]))
        .await
        .expect("the request completes");

    let request = the_one_request(&server).await;
    assert_eq!(request.body, b"a=b");
    let header = authorization(&request);
    assert_signs(&header, &base_of(method, &server, &header, "a%3Db%26"));
}

#[tokio::test]
async fn a_method_that_sends_no_body_signs_none() {
    let server = answering().await;

    client_for(&server)
        .send_request(&options("GET", "a=b", &[]))
        .await
        .expect("the request completes");

    let request = the_one_request(&server).await;
    assert!(request.body.is_empty(), "a GET carries no body");
    let header = authorization(&request);
    assert_signs(&header, &base_of("GET", &server, &header, ""));
}

#[tokio::test]
async fn a_streamed_request_signs_the_body_it_sends() {
    let server = answering().await;

    let lines = client_for(&server)
        .stream_request(&options("GET", "a=b", &[]))
        .await
        .expect("the stream opens");
    drop(lines);

    let request = the_one_request(&server).await;
    assert_eq!(request.body, b"a=b");
    let header = authorization(&request);
    assert_signs(&header, &base_of("GET", &server, &header, "a%3Db%26"));
}

#[tokio::test]
async fn a_multipart_request_signs_no_part() {
    let server = answering().await;
    let upload = MultipartOptions {
        request: options("POST", "", &[]),
        form_fields: HashMap::from([("media_category".to_string(), "tweet_image".to_string())]),
        file_field: "media".to_string(),
        file_path: String::new(),
        file_name: "a.png".to_string(),
        file_data: b"bytes".to_vec(),
    };

    client_for(&server)
        .send_multipart_request(&upload)
        .await
        .expect("the request completes");

    let request = the_one_request(&server).await;
    assert!(
        content_type(&request).is_some_and(|value| value.starts_with("multipart/form-data")),
        "a multipart body: {:?}",
        content_type(&request)
    );
    let header = authorization(&request);
    assert_signs(&header, &base_of("POST", &server, &header, ""));
}

/// The header a caller reads off the client for a request is the one a send
/// attaches to it.
#[tokio::test]
async fn the_header_read_for_a_request_signs_its_body() {
    let server = answering().await;

    let header = client_for(&server)
        .get_auth_header_public(&options("POST", "a=b", &[]))
        .await
        .expect("the header is built");

    assert_signs(&header, &base_of("POST", &server, &header, "a%3Db%26"));
}

/// A `GET` drops its body in a send, so the header read for it signs none.
#[tokio::test]
async fn the_header_read_for_a_get_signs_no_body() {
    let server = answering().await;

    let header = client_for(&server)
        .get_auth_header_public(&options("GET", "a=b", &[]))
        .await
        .expect("the header is built");

    assert_signs(&header, &base_of("GET", &server, &header, ""));
}

#[tokio::test]
async fn a_stored_access_pair_signs_a_form_body() {
    let server = answering().await;
    let tmp = TempDir::new().expect("tempdir");
    let path = tmp.path().join("auth.yml");
    let mut store = TokenStore::new_with_path(&path.to_string_lossy());
    store.add_app("signing", "cid", "csec").expect("add app");
    store
        .save_oauth1_tokens_for_app("signing", "at", TOKEN_SECRET, "ck", CONSUMER_SECRET)
        .expect("save the access pair");
    let overrides = EnvOverrides {
        api_base_url: Some(server.uri()),
        ..EnvOverrides::default()
    };
    let cfg = Config::from_overrides(&overrides);
    let mut auth = Auth::new_with_store_path_and_overrides(&cfg, &path, &overrides);
    auth.with_app_name("signing");
    let client = Client::new(&cfg, auth).expect("client builds");

    client
        .send_request(&options("POST", "a=b", &[]))
        .await
        .expect("the request completes");

    let request = the_one_request(&server).await;
    let header = authorization(&request);
    assert_signs(&header, &base_of("POST", &server, &header, "a%3Db%26"));
}
