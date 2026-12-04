//! The webhook receiver answers X's CRC check with the documented response
//! token, yields an event only when its signature verifies, and refuses
//! everything else with the status X's documentation gives. It stops on the
//! caller's token or when dropped, and it never cancels that token.
//!
//! Every expected signature below was computed outside this crate
//! (`hmac.new(key, message, sha256)` in Python, base64-encoded), so the tests
//! hold the receiver to the algorithm and not to its own implementation.

use std::net::SocketAddr;
use std::time::{Duration, SystemTime};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_util::sync::CancellationToken;
use xdk::error::{Error, NextAction};
use xdk::webhooks::{
    Event, LEGACY_SIGNATURE_HEADER, OAUTH2_SIGNATURE_HEADER, Receiver, ReceiverConfig, Signature,
    SignedSample, SigningSecrets,
};

use crate::common::bounded::within;

const CLIENT_SECRET: &str = "client-secret";
const CONSUMER_SECRET: &str = "consumer-secret";
const CRC_TOKEN: &str = "challenge_string";
const CRC_UNDER_CLIENT_SECRET: &str = "sha256=bACRGErecWu2jj2NpzrZglSUmdYwRiKKEr4qwY8EfB0=";
const CRC_UNDER_CONSUMER_SECRET: &str = "sha256=S/mG8E9n5SjoGuCqHguvP8K8uuu5ogCPF0dOpIdyZlk=";
const BODY: &str = r#"{"for_user_id":"2244994945","follow_events":[]}"#;
const BODY_UNDER_CLIENT_SECRET: &str = "sha256=5Bg4ljGblYRlSUh1r3Q/d52TsG7GmNV53cCzrrquwcw=";
const BODY_UNDER_CONSUMER_SECRET: &str = "sha256=hbnk9KfP6HMZYlRvN1bQQ62z6zAyI3oqWMeXXAoQztY=";
const OAUTH2_HEADER: &str = "X-Twitter-Webhooks-Signature-OAuth2";
const LEGACY_HEADER: &str = "X-Twitter-Webhooks-Signature";

fn loopback() -> SocketAddr {
    "127.0.0.1:0".parse().expect("an address")
}

fn both_secrets() -> SigningSecrets {
    SigningSecrets {
        oauth2_client_secret: Some(CLIENT_SECRET.to_string()),
        oauth1_consumer_secret: Some(CONSUMER_SECRET.to_string()),
    }
}

async fn receiver(secrets: SigningSecrets) -> Receiver {
    Receiver::bind(
        ReceiverConfig::new(loopback(), secrets),
        CancellationToken::new(),
    )
    .await
    .expect("the receiver binds")
}

fn url(receiver: &Receiver, path_and_query: &str) -> String {
    format!("http://{}{path_and_query}", receiver.local_addr())
}

async fn nothing_was_yielded(receiver: &mut Receiver) -> bool {
    tokio::time::timeout(Duration::from_millis(100), receiver.next_event())
        .await
        .is_err()
}

/// Sends `request` and takes the event it delivers, with the status X was
/// answered: the receiver answers a delivery once its caller takes it.
async fn take_delivery(request: reqwest::RequestBuilder, receiver: &mut Receiver) -> (u16, Event) {
    let sent = tokio::spawn(async move {
        request
            .send()
            .await
            .expect("the receiver answers")
            .status()
            .as_u16()
    });
    let event = within("the receiver's event", receiver.next_event())
        .await
        .expect("an event");
    let status = within("the delivery's answer", sent)
        .await
        .expect("the delivery task");
    (status, event)
}

fn header<'a>(event: &'a Event, name: &str) -> Option<&'a str> {
    event
        .headers
        .iter()
        .find(|(held, _)| held.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

#[tokio::test]
async fn the_crc_check_is_answered_with_the_client_secrets_token() {
    let receiver = receiver(both_secrets()).await;

    let response = reqwest::get(url(&receiver, &format!("/webhook?crc_token={CRC_TOKEN}")))
        .await
        .expect("the receiver answers");

    assert_eq!(response.status(), 200);
    let body: serde_json::Value = response.json().await.expect("a JSON body");
    assert_eq!(body["response_token"], CRC_UNDER_CLIENT_SECRET);
}

#[tokio::test]
async fn an_app_with_only_a_consumer_secret_answers_the_crc_check_with_it() {
    let receiver = receiver(SigningSecrets {
        oauth2_client_secret: None,
        oauth1_consumer_secret: Some(CONSUMER_SECRET.to_string()),
    })
    .await;

    let response = reqwest::get(url(&receiver, &format!("/webhook?crc_token={CRC_TOKEN}")))
        .await
        .expect("the receiver answers");

    let body: serde_json::Value = response.json().await.expect("a JSON body");
    assert_eq!(body["response_token"], CRC_UNDER_CONSUMER_SECRET);
}

#[tokio::test]
async fn a_crc_check_without_a_token_is_a_bad_request() {
    let receiver = receiver(both_secrets()).await;

    let response = reqwest::get(url(&receiver, "/webhook"))
        .await
        .expect("the receiver answers");

    assert_eq!(response.status(), 400);
}

#[tokio::test]
async fn an_event_signed_with_the_client_secret_is_yielded() {
    let mut receiver = receiver(both_secrets()).await;

    let (status, event) = take_delivery(
        reqwest::Client::new()
            .post(url(&receiver, "/webhook"))
            .header(OAUTH2_HEADER, BODY_UNDER_CLIENT_SECRET)
            .body(BODY),
        &mut receiver,
    )
    .await;

    assert_eq!(status, 200);
    assert_eq!(event.body, BODY.as_bytes());
    assert_eq!(event.signature, Signature::OAuth2);
}

#[tokio::test]
async fn an_event_signed_with_the_consumer_secret_is_yielded() {
    let mut receiver = receiver(both_secrets()).await;

    let (status, event) = take_delivery(
        reqwest::Client::new()
            .post(url(&receiver, "/webhook"))
            .header(LEGACY_HEADER, BODY_UNDER_CONSUMER_SECRET)
            .body(BODY),
        &mut receiver,
    )
    .await;

    assert_eq!(status, 200);
    assert_eq!(event.body, BODY.as_bytes());
    assert_eq!(event.signature, Signature::OAuth1);
}

#[tokio::test]
async fn an_event_holds_its_signature_header_and_content_type_as_sent() {
    let mut receiver = receiver(both_secrets()).await;

    let (_, event) = take_delivery(
        reqwest::Client::new()
            .post(url(&receiver, "/webhook"))
            .header(OAUTH2_HEADER, BODY_UNDER_CLIENT_SECRET)
            .header("Content-Type", "application/json; charset=utf-8")
            .body(BODY),
        &mut receiver,
    )
    .await;

    assert_eq!(
        header(&event, OAUTH2_HEADER),
        Some(BODY_UNDER_CLIENT_SECRET)
    );
    assert_eq!(
        header(&event, "Content-Type"),
        Some("application/json; charset=utf-8")
    );
    assert_eq!(header(&event, LEGACY_HEADER), None);
}

#[tokio::test]
async fn a_legacy_signed_event_holds_the_legacy_header_only() {
    let mut receiver = receiver(both_secrets()).await;

    let (_, event) = take_delivery(
        reqwest::Client::new()
            .post(url(&receiver, "/webhook"))
            .header(LEGACY_HEADER, BODY_UNDER_CONSUMER_SECRET)
            .body(BODY),
        &mut receiver,
    )
    .await;

    assert_eq!(
        header(&event, LEGACY_HEADER),
        Some(BODY_UNDER_CONSUMER_SECRET)
    );
    assert_eq!(header(&event, OAUTH2_HEADER), None);
}

#[tokio::test]
async fn an_event_records_when_it_arrived() {
    let mut receiver = receiver(both_secrets()).await;

    let before = SystemTime::now();
    let (_, event) = take_delivery(
        reqwest::Client::new()
            .post(url(&receiver, "/webhook"))
            .header(OAUTH2_HEADER, BODY_UNDER_CLIENT_SECRET)
            .body(BODY),
        &mut receiver,
    )
    .await;
    let after = SystemTime::now();

    assert!(
        before <= event.received_at && event.received_at <= after,
        "{:?} lies outside {before:?}..={after:?}",
        event.received_at
    );
}

#[tokio::test]
async fn the_oauth2_header_decides_when_both_are_sent() {
    let mut receiver = receiver(both_secrets()).await;

    let response = reqwest::Client::new()
        .post(url(&receiver, "/webhook"))
        .header(OAUTH2_HEADER, "sha256=AAAA")
        .header(LEGACY_HEADER, BODY_UNDER_CONSUMER_SECRET)
        .body(BODY)
        .send()
        .await
        .expect("the receiver answers");

    assert_eq!(response.status(), 401);
    assert!(nothing_was_yielded(&mut receiver).await);
}

#[tokio::test]
async fn an_event_whose_body_was_changed_is_refused() {
    let mut receiver = receiver(both_secrets()).await;

    let response = reqwest::Client::new()
        .post(url(&receiver, "/webhook"))
        .header(OAUTH2_HEADER, BODY_UNDER_CLIENT_SECRET)
        .body(BODY.replace("2244994945", "1"))
        .send()
        .await
        .expect("the receiver answers");

    assert_eq!(response.status(), 401);
    assert!(nothing_was_yielded(&mut receiver).await);
}

#[tokio::test]
async fn an_event_with_no_signature_is_refused() {
    let mut receiver = receiver(both_secrets()).await;

    let response = reqwest::Client::new()
        .post(url(&receiver, "/webhook"))
        .body(BODY)
        .send()
        .await
        .expect("the receiver answers");

    assert_eq!(response.status(), 401);
    assert!(nothing_was_yielded(&mut receiver).await);
}

#[tokio::test]
async fn an_unsigned_event_is_yielded_only_when_the_caller_allows_it() {
    let mut config = ReceiverConfig::new(loopback(), both_secrets());
    config.allow_unsigned = true;
    let mut receiver = Receiver::bind(config, CancellationToken::new())
        .await
        .expect("the receiver binds");

    let (status, event) = take_delivery(
        reqwest::Client::new()
            .post(url(&receiver, "/webhook"))
            .body(BODY),
        &mut receiver,
    )
    .await;

    assert_eq!(status, 200);
    assert_eq!(event.signature, Signature::Unsigned);
}

#[tokio::test]
async fn a_wrong_signature_is_refused_even_when_unsigned_events_are_allowed() {
    let mut config = ReceiverConfig::new(loopback(), both_secrets());
    config.allow_unsigned = true;
    let mut receiver = Receiver::bind(config, CancellationToken::new())
        .await
        .expect("the receiver binds");

    let response = reqwest::Client::new()
        .post(url(&receiver, "/webhook"))
        .header(OAUTH2_HEADER, "sha256=AAAA")
        .body(BODY)
        .send()
        .await
        .expect("the receiver answers");

    assert_eq!(response.status(), 401);
    assert!(nothing_was_yielded(&mut receiver).await);
}

#[tokio::test]
async fn another_path_is_not_found_and_another_method_is_not_allowed() {
    let receiver = receiver(both_secrets()).await;
    let client = reqwest::Client::new();

    let elsewhere = client
        .get(url(&receiver, &format!("/other?crc_token={CRC_TOKEN}")))
        .send()
        .await
        .expect("the receiver answers");
    let put = client
        .put(url(&receiver, "/webhook"))
        .send()
        .await
        .expect("the receiver answers");

    assert_eq!(elsewhere.status(), 404);
    assert_eq!(put.status(), 405);
}

#[tokio::test]
async fn a_body_over_the_cap_is_refused() {
    let mut config = ReceiverConfig::new(loopback(), both_secrets());
    config.allow_unsigned = true;
    config.max_body_bytes = 16;
    let mut receiver = Receiver::bind(config, CancellationToken::new())
        .await
        .expect("the receiver binds");

    let response = reqwest::Client::new()
        .post(url(&receiver, "/webhook"))
        .body(BODY)
        .send()
        .await
        .expect("the receiver answers");

    assert_eq!(response.status(), 413);
    assert!(nothing_was_yielded(&mut receiver).await);
}

#[tokio::test]
async fn a_receiver_with_no_secret_does_not_bind() {
    let err = Receiver::bind(
        ReceiverConfig::new(loopback(), SigningSecrets::default()),
        CancellationToken::new(),
    )
    .await
    .expect_err("the CRC check cannot be answered without a secret");

    assert_eq!(err.kind(), "validation", "{err}");
}

#[tokio::test]
async fn binding_a_port_another_listener_holds_is_address_in_use() {
    let held = std::net::TcpListener::bind(loopback()).expect("a port to hold");
    let address = held.local_addr().expect("its address");

    let err = Receiver::bind(
        ReceiverConfig::new(address, both_secrets()),
        CancellationToken::new(),
    )
    .await
    .expect_err("the port is taken");

    assert_eq!(err.kind(), "address-in-use", "{err:?}");
    assert!(
        matches!(&err, Error::AddressInUse { address: named, .. } if *named == address),
        "the error names the held address: {err:?}"
    );
    assert_eq!(err.exit_code(), 5);
    assert_eq!(err.next_action(), Some(NextAction::FixInput));
    assert_eq!(err.docs_url(), None);
    let os = std::error::Error::source(&err)
        .and_then(|source| source.downcast_ref::<std::io::Error>())
        .expect("the OS error is the source");
    assert_eq!(os.kind(), std::io::ErrorKind::AddrInUse);
}

#[tokio::test]
async fn binding_an_address_the_host_does_not_have_stays_an_io_error() {
    // 192.0.2.0/24 is TEST-NET-1 (RFC 5737), assigned to no host.
    let err = Receiver::bind(
        ReceiverConfig::new("192.0.2.1:0".parse().expect("an address"), both_secrets()),
        CancellationToken::new(),
    )
    .await
    .expect_err("no interface holds that address");

    assert_eq!(err.kind(), "io", "{err:?}");
}

/// Posts `sample` to `receiver` the way X delivers an event, and takes it.
async fn deliver_sample(receiver: &mut Receiver, sample: &SignedSample) -> (u16, Event) {
    let mut request = reqwest::Client::new()
        .post(url(receiver, "/webhook"))
        .body(sample.body);
    for (name, value) in sample.headers() {
        request = request.header(name, value);
    }
    take_delivery(request, receiver).await
}

#[tokio::test]
async fn a_signed_sample_verifies_under_the_client_secret() {
    let sample = SignedSample::new(&both_secrets()).expect("a sample");
    let mut receiver = receiver(both_secrets()).await;

    assert_eq!(sample.signature_header, OAUTH2_SIGNATURE_HEADER);
    let (status, event) = deliver_sample(&mut receiver, &sample).await;
    assert_eq!(status, 200);
    assert_eq!(event.signature, Signature::OAuth2);
    assert_eq!(event.body, sample.body.as_bytes());
    let body: serde_json::Value = serde_json::from_slice(&event.body).expect("a JSON body");
    assert_eq!(body["xr_test_event"], true, "the sample marks itself");
}

#[tokio::test]
async fn a_signed_sample_verifies_under_the_consumer_secret_alone() {
    let consumer_only = SigningSecrets {
        oauth2_client_secret: None,
        oauth1_consumer_secret: Some(CONSUMER_SECRET.to_string()),
    };
    let sample = SignedSample::new(&consumer_only).expect("a sample");
    let mut receiver = receiver(consumer_only).await;

    assert_eq!(sample.signature_header, LEGACY_SIGNATURE_HEADER);
    let (status, event) = deliver_sample(&mut receiver, &sample).await;
    assert_eq!(status, 200);
    assert_eq!(event.signature, Signature::OAuth1);
}

#[test]
fn a_sample_needs_a_secret_and_never_carries_one() {
    let err = SignedSample::new(&SigningSecrets::default()).expect_err("nothing to sign with");
    assert_eq!(err.kind(), "validation", "{err}");

    let sample = SignedSample::new(&both_secrets()).expect("a sample");
    let shown = format!("{sample:?}");
    assert!(!shown.contains(CLIENT_SECRET), "{shown}");
    assert!(!shown.contains(CONSUMER_SECRET), "{shown}");
}

#[cfg(feature = "testing")]
#[tokio::test]
async fn the_testing_sender_delivers_a_sample_the_receiver_verifies() {
    let mut receiver = receiver(both_secrets()).await;

    let address = receiver.local_addr();
    let sent = tokio::spawn(async move {
        xdk::testing::deliver_signed_sample(address, xdk::webhooks::DEFAULT_PATH, &both_secrets())
            .await
            .expect("the receiver answers")
    });
    let event = within("the receiver's event", receiver.next_event())
        .await
        .expect("the sample");

    assert_eq!(
        within("the delivery's answer", sent)
            .await
            .expect("the delivery task"),
        200
    );
    assert_eq!(event.signature, Signature::OAuth2);
    let body: serde_json::Value = serde_json::from_slice(&event.body).expect("a JSON body");
    assert_eq!(body["xr_test_event"], true);
}

/// How long a stop may take to reach the receiver's tasks. This is under the
/// 10 seconds a connection waits for its body, so a connection nothing stopped
/// is still open when it runs out.
const STOPS_WITHIN: Duration = Duration::from_secs(5);

/// A connection the receiver is serving: a `POST` whose body never comes, held
/// past the `100 Continue` that shows its task is reading that body.
async fn connection_in_service(receiver: &Receiver) -> TcpStream {
    let mut stream = TcpStream::connect(receiver.local_addr())
        .await
        .expect("the receiver accepts");
    stream
        .write_all(
            b"POST /webhook HTTP/1.1\r\n\
              Host: receiver\r\n\
              Content-Length: 1\r\n\
              Expect: 100-continue\r\n\r\n",
        )
        .await
        .expect("the request goes out");
    let mut answer = [0; b"HTTP/1.1 100 Continue\r\n\r\n".len()];
    tokio::time::timeout(STOPS_WITHIN, stream.read_exact(&mut answer))
        .await
        .expect("the receiver reads the body")
        .expect("the receiver answers");
    assert_eq!(&answer, b"HTTP/1.1 100 Continue\r\n\r\n");
    stream
}

async fn closes(stream: &mut TcpStream) -> bool {
    let mut byte = [0; 1];
    matches!(
        tokio::time::timeout(STOPS_WITHIN, stream.read(&mut byte)).await,
        Ok(Ok(0) | Err(_))
    )
}

async fn binds_again(address: SocketAddr) -> bool {
    let bound = async {
        loop {
            let config = ReceiverConfig::new(address, both_secrets());
            match Receiver::bind(config, CancellationToken::new()).await {
                Err(Error::AddressInUse { .. }) => {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                result => return result.expect("a held address is the only refusal"),
            }
        }
    };
    tokio::time::timeout(STOPS_WITHIN, bound).await.is_ok()
}

#[tokio::test]
async fn cancelling_the_token_ends_the_event_stream_and_stops_the_tasks() {
    let cancel = CancellationToken::new();
    let mut receiver = Receiver::bind(
        ReceiverConfig::new(loopback(), both_secrets()),
        cancel.clone(),
    )
    .await
    .expect("the receiver binds");
    let address = receiver.local_addr();
    let mut connection = connection_in_service(&receiver).await;

    cancel.cancel();

    let next = tokio::time::timeout(STOPS_WITHIN, receiver.next_event()).await;
    assert!(
        matches!(next, Ok(None)),
        "the caller's stop ends the event stream: {next:?}"
    );
    assert!(
        closes(&mut connection).await,
        "the caller's stop ends a connection in service"
    );
    assert!(
        binds_again(address).await,
        "the caller's stop releases the port"
    );
}

/// The token is the caller's stop: it may be a signal handler's, or shared with
/// other work, so a receiver going away must leave it as it was.
#[tokio::test]
async fn dropping_the_receiver_leaves_the_callers_token_alone() {
    let cancel = CancellationToken::new();
    let receiver = Receiver::bind(
        ReceiverConfig::new(loopback(), both_secrets()),
        cancel.clone(),
    )
    .await
    .expect("the receiver binds");

    drop(receiver);

    assert!(
        !cancel.is_cancelled(),
        "dropping the receiver cancelled the caller's token"
    );
}

#[tokio::test]
async fn dropping_the_receiver_stops_its_tasks_and_releases_the_port() {
    let cancel = CancellationToken::new();
    let receiver = Receiver::bind(
        ReceiverConfig::new(loopback(), both_secrets()),
        cancel.clone(),
    )
    .await
    .expect("the receiver binds");
    let address = receiver.local_addr();
    let mut connection = connection_in_service(&receiver).await;

    drop(receiver);

    assert!(
        closes(&mut connection).await,
        "a connection in service ran on past the drop"
    );
    assert!(
        binds_again(address).await,
        "the accept loop held the port past the drop"
    );
}

#[test]
fn the_secrets_do_not_print() {
    let shown = format!("{:?}", both_secrets());
    assert!(!shown.contains(CLIENT_SECRET), "{shown}");
    assert!(!shown.contains(CONSUMER_SECRET), "{shown}");
}

#[tokio::test]
async fn a_held_connection_does_not_starve_the_receiver_forever() {
    let mut config = ReceiverConfig::new(loopback(), both_secrets());
    config.max_connections = 1;
    let receiver = Receiver::bind(config, CancellationToken::new())
        .await
        .expect("the receiver binds");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(300))
        .build()
        .expect("a client");
    let crc = url(&receiver, &format!("/webhook?crc_token={CRC_TOKEN}"));

    // One connection that sends nothing takes the only slot.
    let idle = tokio::net::TcpStream::connect(receiver.local_addr())
        .await
        .expect("the receiver accepts");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(
        client.get(&crc).send().await.is_err(),
        "a second connection waits while the slot is taken"
    );

    drop(idle);
    let answered = client
        .get(&crc)
        .send()
        .await
        .expect("the slot is free again");
    assert_eq!(answered.status(), 200);
}

/// Delivers [`BODY`] signed with the client secret; the status the receiver
/// answered with, or `None` when it closed the connection unanswered.
async fn deliver_signed(url: String) -> Option<u16> {
    reqwest::Client::new()
        .post(url)
        .header(OAUTH2_HEADER, BODY_UNDER_CLIENT_SECRET)
        .body(BODY)
        .send()
        .await
        .ok()
        .map(|response| response.status().as_u16())
}

/// X does not deliver an event again, so a 200 is the receiver's word that
/// its caller has the event. A caller that takes one of two events and
/// drops the receiver at once, as `xr webhooks listen --max-events 1` does,
/// has told X about the one it took, and about no other.
#[tokio::test]
async fn x_is_told_an_event_arrived_only_for_an_event_the_caller_took() {
    let mut receiver = receiver(both_secrets()).await;
    let deliveries: Vec<_> = (0..2)
        .map(|_| tokio::spawn(deliver_signed(url(&receiver, "/webhook"))))
        .collect();
    // Both deliveries reach the receiver before the caller takes one.
    tokio::time::sleep(Duration::from_millis(300)).await;

    within("the receiver's event", receiver.next_event())
        .await
        .expect("an event");
    drop(receiver);

    let mut statuses = Vec::new();
    for delivery in deliveries {
        statuses.push(
            within("the delivery's answer", delivery)
                .await
                .expect("the delivery task"),
        );
    }
    let answered_ok = statuses
        .iter()
        .filter(|status| **status == Some(200))
        .count();
    assert_eq!(answered_ok, 1, "one event taken, answers {statuses:?}");
}

/// A stop ends the connection of each delivery the caller has not taken, and
/// X records that delivery as failed. The caller is not handed its event
/// afterwards, so it never holds an event X was not answered 200 for.
#[tokio::test]
async fn an_event_whose_delivery_the_stop_ended_is_not_handed_out() {
    let stop = CancellationToken::new();
    let mut receiver = Receiver::bind(
        ReceiverConfig::new(loopback(), both_secrets()),
        stop.clone(),
    )
    .await
    .expect("the receiver binds");
    let delivery = tokio::spawn(deliver_signed(url(&receiver, "/webhook")));
    // The delivery waits in the buffer before the stop.
    tokio::time::sleep(Duration::from_millis(300)).await;

    stop.cancel();
    let status = delivery.await.expect("the delivery task");

    assert_eq!(status, None, "the stop ends the delivery unanswered");
    assert!(
        receiver.next_event().await.is_none(),
        "the caller was handed an event X was not answered for"
    );
}

/// X stops waiting for its answer after ten seconds. A delivery the caller has
/// not taken by then is answered 503 and never handed out, which frees its
/// connection slot, so a caller that stops taking events still answers X's
/// CRC check.
#[tokio::test]
async fn an_untaken_delivery_frees_its_slot_once_x_stops_waiting() {
    let mut config = ReceiverConfig::new(loopback(), both_secrets());
    config.max_connections = 1;
    let mut receiver = Receiver::bind(config, CancellationToken::new())
        .await
        .expect("the receiver binds");
    let delivery = tokio::spawn(deliver_signed(url(&receiver, "/webhook")));
    // The delivery holds the only slot before the check arrives.
    tokio::time::sleep(Duration::from_millis(300)).await;

    let crc = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .expect("a client")
        .get(url(&receiver, &format!("/webhook?crc_token={CRC_TOKEN}")))
        .send()
        .await
        .map(|response| response.status().as_u16())
        .map_err(|e| e.to_string());

    assert_eq!(crc, Ok(200), "the untaken delivery kept the only slot");
    assert_eq!(delivery.await.expect("the delivery task"), Some(503));
    assert!(
        nothing_was_yielded(&mut receiver).await,
        "the caller was handed an event X had stopped waiting for"
    );
}
