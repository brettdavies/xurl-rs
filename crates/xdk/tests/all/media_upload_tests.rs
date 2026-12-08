//! `Client::upload_media` runs INIT, APPEND, and FINALIZE with the media
//! type and category inferred from the file, and reports the media id.

use std::collections::HashMap;

use crate::common::bounded::{within, within_for};
use tempfile::TempDir;
use tracing::instrument::WithSubscriber;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xdk::api::{
    Client, MultipartOptions, RequestOptions, RequestTarget, handle_media_append_request,
    media_upload_preflight,
};
use xdk::auth::{Auth, OAuth2Credential};
use xdk::config::Config;

use crate::common::auth_stores::create_temp_token_store;
use crate::common::captured::Captured;

fn user_client(base_url: String) -> Client {
    Client::builder()
        .base_url(base_url)
        .oauth2(OAuth2Credential {
            client_id: "client-id".into(),
            client_secret: "client-secret".into(),
            access_token: "user-at".into(),
            refresh_token: None,
            expires_at: None,
        })
        .build()
        .expect("client builds")
}

/// A client over a store holding the `OAuth2` logins `alice`, the default,
/// and `bob`, so the token a request carries shows which login it named.
fn two_login_client(server: &MockServer) -> (Client, TempDir) {
    let (mut store, tmp) = create_temp_token_store();
    for user in ["alice", "bob"] {
        store
            .save_oauth2_token_for_app(
                "default",
                user,
                &format!("{user}-at"),
                "refresh",
                4_102_444_800,
            )
            .expect("save the login");
    }
    let mut cfg = Config::from_overrides(&crate::common::offline());
    cfg.api_base_url = server.uri();
    let auth = Auth::new_with_store_path_and_overrides(
        &cfg,
        &tmp.path().join(".xurl"),
        &crate::common::offline(),
    )
    .with_token_store(store);
    (Client::new(&cfg, auth).expect("client builds"), tmp)
}

async fn mount_phases(server: &MockServer, media_id: &str) {
    let body = serde_json::json!({
        "data": {"id": media_id, "media_key": format!("3_{media_id}"), "expires_after_secs": 86400}
    });
    Mock::given(method("POST"))
        .and(path("/2/media/upload/initialize"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&body))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/2/media/upload/{media_id}/append")))
        .respond_with(ResponseTemplate::new(204))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/2/media/upload/{media_id}/finalize")))
        .respond_with(ResponseTemplate::new(200).set_body_json(&body))
        .mount(server)
        .await;
}

#[tokio::test]
async fn upload_media_infers_the_type_and_category_and_returns_the_media_id() {
    let server = MockServer::start().await;
    mount_phases(&server, "710511363345354753").await;
    let tmp = TempDir::new().expect("tempdir");
    let file = tmp.path().join("photo.png");
    std::fs::write(&file, b"not really a png").expect("write");

    let outcome = user_client(server.uri())
        .upload_media(&file)
        .send()
        .await
        .expect("upload succeeds");

    assert_eq!(outcome.media_id(), "710511363345354753");
    assert!(outcome.processing.is_none(), "an image is not awaited");
    let requests = server.received_requests().await.expect("requests recorded");
    assert_eq!(requests.len(), 3, "INIT, APPEND, FINALIZE");
    let init: serde_json::Value = serde_json::from_slice(&requests[0].body).expect("INIT is JSON");
    assert_eq!(init["media_type"], "image/png");
    assert_eq!(init["media_category"], "tweet_image");
    assert_eq!(init["total_bytes"], 16);
    assert_eq!(
        requests[1].url.path(),
        "/2/media/upload/710511363345354753/append"
    );
    assert_eq!(
        requests[2].url.path(),
        "/2/media/upload/710511363345354753/finalize"
    );
}

#[tokio::test]
async fn upload_media_takes_an_explicit_type_and_category_over_the_inferred_ones() {
    let server = MockServer::start().await;
    mount_phases(&server, "42").await;
    let tmp = TempDir::new().expect("tempdir");
    let file = tmp.path().join("frame.bin");
    std::fs::write(&file, b"gif bytes").expect("write");

    user_client(server.uri())
        .upload_media(&file)
        .media_type("image/gif")
        .category("dm_gif")
        .send()
        .await
        .expect("upload succeeds");

    let requests = server.received_requests().await.expect("requests recorded");
    let init: serde_json::Value = serde_json::from_slice(&requests[0].body).expect("INIT is JSON");
    assert_eq!(init["media_type"], "image/gif");
    assert_eq!(init["media_category"], "dm_gif");
}

#[tokio::test]
async fn upload_media_rejects_an_unknown_extension_before_any_request() {
    let server = MockServer::start().await;
    let tmp = TempDir::new().expect("tempdir");
    let file = tmp.path().join("notes.txt");
    std::fs::write(&file, b"x").expect("write");

    let err = user_client(server.uri())
        .upload_media(&file)
        .send()
        .await
        .expect_err("no media type to infer");

    assert!(
        matches!(
            &err,
            xdk::Error::Validation {
                rule: "unknown-media-type",
                value: Some(_)
            }
        ),
        "{err:?}"
    );
    assert_eq!(server.received_requests().await.expect("recorded").len(), 0);
}

// ── A wait on media processing always ends ─────────────────────────────

use std::time::Duration;

use wiremock::matchers::query_param;
use xdk::Error;
use xdk::api::execute_media_status;
use xdk::error::NextAction;

/// The STATUS endpoint for media `m1`, answering `data`.
fn status_mock(data: serde_json::Value) -> Mock {
    Mock::given(method("GET"))
        .and(path("/2/media/upload"))
        .and(query_param("command", "STATUS"))
        .and(query_param("media_id", "m1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "data": data })))
}

fn in_progress() -> serde_json::Value {
    serde_json::json!({
        "id": "m1",
        "processing_info": {"state": "in_progress", "check_after_secs": 1, "progress_percent": 10}
    })
}

async fn status_calls(server: &MockServer) -> usize {
    server
        .received_requests()
        .await
        .expect("requests recorded")
        .iter()
        .filter(|request| request.method == wiremock::http::Method::GET)
        .count()
}

#[tokio::test]
async fn a_status_without_processing_info_ends_the_wait_after_one_call() {
    let server = MockServer::start().await;
    status_mock(serde_json::json!({"id": "m1", "media_key": "3_m1"}))
        .mount(&server)
        .await;
    let client = user_client(server.uri());

    let status = tokio::time::timeout(
        Duration::from_secs(5),
        execute_media_status(
            "m1",
            "",
            "",
            Some(Duration::from_secs(30)),
            false,
            &[],
            &client,
        ),
    )
    .await
    .expect("the wait ends without a deadline's help")
    .expect("the status reads");

    assert!(status.data.processing_info.is_none());
    assert_eq!(status_calls(&server).await, 1);
}

#[tokio::test]
async fn a_wait_past_its_deadline_is_a_processing_timeout_carrying_the_id_and_the_wait() {
    let server = MockServer::start().await;
    status_mock(in_progress()).mount(&server).await;
    let client = user_client(server.uri());

    let error = within(
        "a wait on media processing with a two-second deadline",
        execute_media_status(
            "m1",
            "",
            "",
            Some(Duration::from_secs(2)),
            false,
            &[],
            &client,
        ),
    )
    .await
    .expect_err("the job never finishes");

    let Error::ProcessingTimeout { media_id, waited } = &error else {
        panic!("expected a processing timeout, got {error:?}");
    };
    assert_eq!(media_id, "m1");
    assert_eq!(*waited, Duration::from_secs(2));
    assert_eq!(error.kind(), "processing-timeout");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(error.next_action(), Some(NextAction::ResumeWait));
    let calls = status_calls(&server).await;
    assert!(
        (1..=3).contains(&calls),
        "a two-second deadline at one check a second allows at most three status calls, saw {calls}"
    );
}

/// Answers each request it receives with the next of `answers`, as the body of
/// a 200, from a task on the test's own runtime. A paused clock then moves only
/// while every task waits on a timer, never while a request waits on a socket,
/// which `MockServer`'s thread leaves the runtime idle for.
async fn loopback_status_server(answers: Vec<serde_json::Value>) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind a loopback port");
    let base_url = format!("http://{}", listener.local_addr().expect("a local address"));
    tokio::spawn(async move {
        for data in answers {
            let (mut socket, _) = listener.accept().await.expect("accept");
            let mut request = Vec::new();
            let mut chunk = [0u8; 1024];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                let read = socket.read(&mut chunk).await.expect("read the request");
                assert!(read > 0, "the client closed before it finished its request");
                request.extend_from_slice(&chunk[..read]);
            }
            let body = serde_json::json!({ "data": data }).to_string();
            let reply = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(reply.as_bytes()).await.expect("answer");
        }
    });
    base_url
}

/// The wait gives up when the next check would start past the deadline, and a
/// check that starts on it is made.
#[tokio::test(start_paused = true)]
async fn a_next_check_that_starts_on_the_deadline_is_made() {
    let base_url = loopback_status_server(vec![
        serde_json::json!({
            "id": "m1",
            "processing_info": {"state": "in_progress", "check_after_secs": 5}
        }),
        serde_json::json!({"id": "m1", "processing_info": {"state": "succeeded"}}),
    ])
    .await;
    let client = user_client(base_url);

    let status = within_for(
        "a wait whose second check starts on its five-second deadline",
        Duration::from_secs(60),
        execute_media_status(
            "m1",
            "",
            "",
            Some(Duration::from_secs(5)),
            false,
            &[],
            &client,
        ),
    )
    .await
    .expect("the check at the deadline is made and finds the job done");

    assert_eq!(
        status
            .data
            .processing_info
            .as_ref()
            .map(|info| info.state.as_str()),
        Some("succeeded")
    );
}

#[tokio::test]
async fn a_failed_job_is_a_validation_error_not_a_timeout() {
    let server = MockServer::start().await;
    status_mock(serde_json::json!({"id": "m1", "processing_info": {"state": "failed"}}))
        .mount(&server)
        .await;
    let client = user_client(server.uri());

    let error = execute_media_status(
        "m1",
        "",
        "",
        Some(Duration::from_secs(30)),
        false,
        &[],
        &client,
    )
    .await
    .expect_err("processing failed");

    assert!(
        matches!(
            &error,
            xdk::Error::MediaProcessingFailed { media_id, detail }
                if media_id == "m1" && detail == "X gave no detail"
        ),
        "got {error:?}"
    );
    assert_eq!(error.kind(), "invalid-request");
}

#[tokio::test]
async fn a_status_read_without_a_wait_returns_the_job_as_it_stands() {
    let server = MockServer::start().await;
    status_mock(in_progress()).mount(&server).await;
    let client = user_client(server.uri());

    let status = execute_media_status("m1", "", "", None, false, &[], &client)
        .await
        .expect("the status reads");

    assert_eq!(
        status
            .data
            .processing_info
            .as_ref()
            .map(|info| info.state.as_str()),
        Some("in_progress")
    );
    assert_eq!(status_calls(&server).await, 1);
}

/// An upload whose video outlasts the deadline still completed at FINALIZE:
/// the outcome carries the media id and the timeout beside it.
#[tokio::test]
async fn an_upload_reports_a_processing_timeout_beside_its_media_id() {
    let server = MockServer::start().await;
    mount_phases(&server, "m1").await;
    status_mock(in_progress()).mount(&server).await;
    let tmp = TempDir::new().expect("tempdir");
    let file = tmp.path().join("clip.mp4");
    std::fs::write(&file, b"not really a video").expect("write");

    let client = user_client(server.uri());
    let upload = client
        .upload_media(&file)
        .processing_deadline(Duration::from_secs(1))
        .send();

    let outcome = within("an upload with a one-second processing deadline", upload)
        .await
        .expect("the upload itself completes");

    assert_eq!(outcome.media_id(), "m1");
    assert!(
        matches!(
            &outcome.processing,
            Some(Err(Error::ProcessingTimeout { media_id, waited }))
                if media_id == "m1" && *waited == Duration::from_secs(1)
        ),
        "got {:?}",
        outcome.processing
    );
}

// ── The upload's one answer ────────────────────────────────────────────

/// Mounts the phases for a video whose FINALIZE answers `finalize`.
async fn mount_phases_finalizing(server: &MockServer, finalize: serde_json::Value) {
    Mock::given(method("POST"))
        .and(path("/2/media/upload/initialize"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": {"id": "m1", "expires_after_secs": 86400}
        })))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/2/media/upload/m1/append"))
        .respond_with(ResponseTemplate::new(204))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/2/media/upload/m1/finalize"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "data": finalize })),
        )
        .mount(server)
        .await;
}

fn pending_finalize() -> serde_json::Value {
    serde_json::json!({
        "id": "m1",
        "expires_after_secs": 86400,
        "processing_info": {"state": "pending", "check_after_secs": 1}
    })
}

/// Uploads a video against `server` with a one-second deadline.
async fn upload_a_video(server: &MockServer) -> xdk::api::MediaUploadOutcome {
    let tmp = TempDir::new().expect("tempdir");
    let file = tmp.path().join("clip.mp4");
    std::fs::write(&file, b"not really a video").expect("write");
    user_client(server.uri())
        .upload_media(&file)
        .processing_deadline(Duration::from_secs(1))
        .send()
        .await
        .expect("the upload itself completes")
}

/// After a wait, the one response is FINALIZE's with the final state in
/// place of the pending one, and with the media key only the status named.
#[tokio::test]
async fn the_response_is_finalize_carrying_the_final_processing_state() {
    let server = MockServer::start().await;
    mount_phases_finalizing(&server, pending_finalize()).await;
    status_mock(serde_json::json!({
        "id": "m1",
        "media_key": "7_m1",
        "processing_info": {"state": "succeeded", "progress_percent": 100}
    }))
    .mount(&server)
    .await;

    let response = upload_a_video(&server).await.response();

    assert_eq!(response.data.id, "m1");
    assert_eq!(response.data.expires_after_secs, Some(86400));
    assert_eq!(response.data.media_key.as_deref(), Some("7_m1"));
    let info = response.data.processing_info.expect("the final state");
    assert_eq!(info.state, "succeeded");
    assert_eq!(info.progress_percent, Some(100));
    assert_eq!(
        info.check_after_secs, None,
        "nothing of the pending state is left"
    );
}

/// X drops `processing_info` from media it has finished with, so the
/// pending state FINALIZE reported is not carried into the response.
#[tokio::test]
async fn the_response_drops_a_pending_state_the_final_status_does_not_report() {
    let server = MockServer::start().await;
    mount_phases_finalizing(&server, pending_finalize()).await;
    status_mock(serde_json::json!({"id": "m1", "media_key": "7_m1"}))
        .mount(&server)
        .await;

    let response = upload_a_video(&server).await.response();

    assert_eq!(response.data.id, "m1");
    assert!(response.data.processing_info.is_none());
}

/// A wait that did not complete leaves FINALIZE's response as it was, with
/// the state X last reported there.
#[tokio::test]
async fn the_response_is_finalize_unchanged_when_the_wait_did_not_complete() {
    let server = MockServer::start().await;
    mount_phases_finalizing(&server, pending_finalize()).await;
    status_mock(in_progress()).mount(&server).await;

    let outcome = within(
        "an upload whose video never finishes processing",
        upload_a_video(&server),
    )
    .await;

    assert!(matches!(outcome.processing, Some(Err(_))));
    let info = outcome
        .response()
        .data
        .processing_info
        .expect("FINALIZE's own state");
    assert_eq!(info.state, "pending");
}

/// Answers INIT after resizing the file being uploaded, as a recording still
/// being written, or a file another program truncates, would be resized.
struct ResizeThenInit {
    file: std::path::PathBuf,
    len: u64,
    media_id: &'static str,
}

impl wiremock::Respond for ResizeThenInit {
    fn respond(&self, _: &wiremock::Request) -> ResponseTemplate {
        std::fs::OpenOptions::new()
            .write(true)
            .open(&self.file)
            .and_then(|file| file.set_len(self.len))
            .expect("resize the file");
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": {"id": self.media_id, "media_key": "3_42", "expires_after_secs": 86400}
        }))
    }
}

/// INIT declares the file's size, and FINALIZE asks X to assemble that many
/// bytes. A file that changed size after INIT would have the APPEND
/// segments disagree with the declaration, so the upload stops before
/// FINALIZE, naming the file.
#[tokio::test]
async fn an_upload_whose_file_changes_size_after_init_sends_no_finalize() {
    for (declared, len) in [(16, 32), (16, 4), (CHUNK + 1, CHUNK + 2)] {
        let server = MockServer::start().await;
        mount_phases(&server, "42").await;
        let tmp = TempDir::new().expect("tempdir");
        let file = tmp.path().join("photo.png");
        std::fs::write(&file, vec![b'x'; declared]).expect("write");
        Mock::given(method("POST"))
            .and(path("/2/media/upload/initialize"))
            .respond_with(ResizeThenInit {
                file: file.clone(),
                len: len as u64,
                media_id: "42",
            })
            .with_priority(1)
            .mount(&server)
            .await;

        let result = user_client(server.uri()).upload_media(&file).send().await;

        let requests = server.received_requests().await.expect("requests recorded");
        let finalized = requests
            .iter()
            .any(|request| request.url.path().ends_with("/finalize"));
        assert!(
            !finalized,
            "a file resized to {len} bytes after INIT declared {declared} was finalized: {result:?}"
        );
        let error = result.expect_err("the upload stops");
        assert!(matches!(error, Error::Io { .. }), "{error:?}");
        assert!(
            error.to_string().contains("photo.png"),
            "the error names the file: {error}"
        );
    }
}

// ── What every request of an upload carries ───────────────────────────

/// The largest piece of a file one APPEND carries.
const CHUNK: usize = 4 * 1024 * 1024;

#[tokio::test]
async fn a_file_past_one_chunk_goes_out_in_numbered_segments() {
    let server = MockServer::start().await;
    mount_phases(&server, "42").await;
    let tmp = TempDir::new().expect("tempdir");
    let file = tmp.path().join("photo.png");
    std::fs::write(&file, vec![b'x'; CHUNK + 1]).expect("write");
    let log = Captured::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(move || writer.clone())
        .finish();

    user_client(server.uri())
        .upload_media(&file)
        .send()
        .with_subscriber(subscriber)
        .await
        .expect("upload succeeds");

    let requests = server.received_requests().await.expect("requests recorded");
    let appends: Vec<_> = requests
        .iter()
        .filter(|request| request.url.path().ends_with("/append"))
        .collect();
    assert_eq!(appends.len(), 2);
    for (index, append) in appends.iter().enumerate() {
        assert!(
            String::from_utf8_lossy(&append.body)
                .contains(&format!("name=\"segment_index\"\r\n\r\n{index}\r\n")),
            "APPEND {index} carries its segment index"
        );
    }
    let log = log.text();
    for uploaded in [CHUNK, CHUNK + 1] {
        let progress = format!("Uploaded {uploaded} of {} bytes (100.00%)", CHUNK + 1);
        assert!(log.contains(&progress), "no `{progress}` in:\n{log}");
    }
}

/// The bytes of the multipart part named `name`: what lies between its headers
/// and the next boundary.
fn part<'a>(body: &'a [u8], name: &str) -> Option<&'a [u8]> {
    let find = |from: usize, needle: &[u8]| {
        body[from..]
            .windows(needle.len())
            .position(|window| window == needle)
            .map(|at| from + at)
    };
    let named = find(0, format!("name=\"{name}\"").as_bytes())?;
    let start = find(named, b"\r\n\r\n")? + 4;
    Some(&body[start..find(start, b"\r\n--")?])
}

/// A raw append sends the file at its path under the segment its data names,
/// and a multipart request carries a file part only when it holds a file.
#[tokio::test]
async fn a_multipart_request_attaches_the_file_it_is_given() {
    let server = MockServer::start().await;
    mount_phases(&server, "42").await;
    let tmp = TempDir::new().expect("tempdir");
    let file = tmp.path().join("photo.png");
    std::fs::write(&file, b"from a path").expect("write");
    let client = user_client(server.uri());
    let options = RequestOptions {
        method: "POST".to_string(),
        target: RequestTarget::RawUrl(format!("{}/2/media/upload/42/append", server.uri())),
        data: r#"{"segment_index":"3"}"#.to_string(),
        ..Default::default()
    };

    handle_media_append_request(&options, &file.to_string_lossy(), &client)
        .await
        .expect("the raw append goes out");
    for file_data in [b"from memory".to_vec(), Vec::new()] {
        client
            .send_multipart_request(&MultipartOptions {
                request: options.clone(),
                form_fields: HashMap::new(),
                file_field: "media".to_string(),
                file_path: String::new(),
                file_name: "photo.png".to_string(),
                file_data,
            })
            .await
            .expect("the request goes out");
    }

    let requests = server.received_requests().await.expect("requests recorded");
    let files: Vec<_> = requests
        .iter()
        .map(|request| part(&request.body, "media"))
        .collect();
    assert_eq!(
        files,
        [Some(&b"from a path"[..]), Some(&b"from memory"[..]), None]
    );
    assert_eq!(part(&requests[0].body, "segment_index"), Some(&b"3"[..]));
}

#[tokio::test]
async fn every_request_of_an_upload_goes_out_under_the_options_given() {
    let server = MockServer::start().await;
    mount_phases(&server, "42").await;
    status_mock(serde_json::json!({"id": "m1"}))
        .mount(&server)
        .await;
    let tmp = TempDir::new().expect("tempdir");
    let file = tmp.path().join("photo.png");
    std::fs::write(&file, b"not really a png").expect("write");
    let (client, _store) = two_login_client(&server);

    client
        .upload_media(&file)
        .username("bob")
        .trace(true)
        .header("X-Probe", "1")
        .send()
        .await
        .expect("upload succeeds");
    execute_media_status(
        "m1",
        "",
        "bob",
        None,
        true,
        &["X-Probe: 1".to_string()],
        &client,
    )
    .await
    .expect("the status reads");

    let requests = server.received_requests().await.expect("requests recorded");
    assert_eq!(requests.len(), 4, "INIT, APPEND, FINALIZE, STATUS");
    for request in &requests {
        for (name, value) in [
            ("authorization", "Bearer bob-at"),
            ("x-b3-flags", "1"),
            ("x-probe", "1"),
        ] {
            assert_eq!(
                request.headers.get(name).and_then(|v| v.to_str().ok()),
                Some(value),
                "{name} on {}",
                request.url
            );
        }
    }
}

#[tokio::test]
async fn the_upload_preflight_reads_the_credential_the_upload_would_use() {
    let server = MockServer::start().await;
    let tmp = TempDir::new().expect("tempdir");
    let file = tmp.path().join("photo.png");
    std::fs::write(&file, b"x").expect("write");
    let file = file.to_str().expect("a UTF-8 path");
    let (client, _store) = two_login_client(&server);

    let named = media_upload_preflight(file, "", "bob", &[], false, &client)
        .await
        .expect("bob can upload")
        .expect("a stored credential");
    assert_eq!(named.username.as_deref(), Some("bob"));

    let own = ["Authorization: Bearer mine".to_string()];
    let under_own = media_upload_preflight(file, "", "", &own, false, &client)
        .await
        .expect("the caller's header serves");
    assert!(
        under_own.is_none(),
        "no stored credential is read: {under_own:?}"
    );

    let app_only = Client::builder()
        .base_url(server.uri())
        .bearer("app-only")
        .build()
        .expect("client builds");
    let refused = media_upload_preflight(file, "", "", &[], false, &app_only)
        .await
        .expect_err("a bearer token cannot upload");
    assert_eq!(refused.kind(), "auth-method-mismatch", "{refused:?}");
}
