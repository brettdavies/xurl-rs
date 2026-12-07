//! What the request layer signs: the body of a request that goes out
//! form-encoded, under auto-detect, `--auth oauth1`, a stored access pair, a
//! stream, and a header read, and nothing of a JSON or multipart body or a body
//! a send drops. Each test sends through a `wiremock` server and checks the
//! `Authorization` header against the base string a verifier builds from the
//! request as received.

use std::collections::HashMap;

use rstest::rstest;
use tempfile::TempDir;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};
use xdk::api::auth_matrix::WireScheme;
use xdk::api::{Client, MultipartOptions, RequestOptions, RequestTarget};
use xdk::auth::oauth1::encode;
use xdk::auth::{Auth, OAuth1Credential};
use xdk::config::{Config, EnvOverrides};
use xdk::store::TokenStore;

use crate::common::auth_stores::create_temp_token_store;
use crate::common::oauth1::{CONSUMER_SECRET, TOKEN_SECRET, assert_signs};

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
        .stream_request(&options("POST", "a=b", &[]))
        .await
        .expect("the stream opens");
    drop(lines);

    let request = the_one_request(&server).await;
    assert_eq!(request.body, b"a=b");
    let header = authorization(&request);
    assert_signs(&header, &base_of("POST", &server, &header, "a%3Db%26"));
}

#[tokio::test]
async fn a_streamed_get_sends_no_body_and_signs_none() {
    let server = answering().await;

    let lines = client_for(&server)
        .stream_request(&options("GET", "a=b", &[]))
        .await
        .expect("the stream opens");
    drop(lines);

    let request = the_one_request(&server).await;
    assert!(request.body.is_empty(), "a streamed GET carries no body");
    let header = authorization(&request);
    assert_signs(&header, &base_of("GET", &server, &header, ""));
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
        ..crate::common::offline()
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

/// An upload under `--auth oauth1` goes out under the stored pair, over an
/// `OAuth2` login auto-detect would pick, and signs its APPEND as the POST it
/// is.
#[tokio::test]
async fn an_upload_under_oauth1_signs_its_append_as_a_post() {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": {"id": "42"}})),
        )
        .mount(&server)
        .await;
    let (mut store, tmp) = create_temp_token_store();
    store
        .save_oauth2_token_for_app("default", "alice", "alice-at", "refresh", 4_102_444_800)
        .expect("save the login");
    store
        .save_oauth1_tokens_for_app("default", "at", TOKEN_SECRET, "ck", CONSUMER_SECRET)
        .expect("save the pair");
    let mut cfg = Config::from_overrides(&crate::common::offline());
    cfg.api_base_url = server.uri();
    let auth = Auth::new_with_store_path_and_overrides(
        &cfg,
        &tmp.path().join(".xurl"),
        &crate::common::offline(),
    )
    .with_token_store(store);
    let file = tmp.path().join("photo.png");
    std::fs::write(&file, b"not really a png").expect("write");

    Client::new(&cfg, auth)
        .expect("client builds")
        .upload_media(&file)
        .auth(WireScheme::OAuth1)
        .send()
        .await
        .expect("upload succeeds");

    let requests = server.received_requests().await.expect("requests recorded");
    let append = requests
        .iter()
        .find(|request| request.url.path().ends_with("/append"))
        .expect("an APPEND");
    let header = authorization(append);
    assert!(
        header.starts_with("OAuth "),
        "the stored pair signs: {header}"
    );
    let url = encode(&format!("{}/2/media/upload/42/append", server.uri()));
    assert_signs(&header, &format!("POST&{url}&{}", tail_of(&header)));
}
