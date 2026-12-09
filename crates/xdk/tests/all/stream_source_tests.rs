//! The offline validators hold the spec's bounds on a stream source's id,
//! name, and region, and a stream key stays out of `Debug` output.

use serde_json::json;
use xdk::api::shortcuts::{validate_source_id, validate_source_name, validate_source_region};
use xdk::api::{StreamSourceCreated, StreamSourceKey};

const SOURCE_ID: &str = "9012345678901234567";
const STREAM_KEY: &str = "example-stream-key-4f2a";

/// A source as X describes one to a list, a read, or a rename: it carries no
/// stream key.
fn source(name: &str) -> serde_json::Value {
    json!({
        "id": SOURCE_ID,
        "name": name,
        "region": "pdxa",
        "rtmp_url": "rtmp://va.pscp.tv:80/x",
        "rtmps_url": "rtmps://va.pscp.tv:443/x",
        "is_stream_active": false,
        "created_at_ms": "1761148800000"
    })
}

/// A source as X answers the request that creates it, which carries the key.
fn created_source(name: &str) -> serde_json::Value {
    let mut created = source(name);
    created["stream_key"] = json!(STREAM_KEY);
    created
}

#[test]
fn a_stream_key_stays_out_of_debug_output() {
    let created: StreamSourceCreated =
        serde_json::from_value(created_source("Studio A")).expect("a created source decodes");
    let key: StreamSourceKey =
        serde_json::from_value(json!({"id": SOURCE_ID, "stream_key": STREAM_KEY}))
            .expect("a stream key answer decodes");

    for printed in [format!("{created:?}"), format!("{key:?}")] {
        assert!(!printed.contains(STREAM_KEY), "{printed}");
        assert!(printed.contains(SOURCE_ID), "{printed}");
    }
    assert_eq!(created.stream_key, STREAM_KEY);
    assert_eq!(key.stream_key, STREAM_KEY);
}

#[test]
fn a_source_name_and_region_must_not_be_empty() {
    assert_eq!(validate_source_name("Studio A"), Ok(()));
    assert_eq!(validate_source_name(""), Err("empty-source-name"));
    assert_eq!(validate_source_name("   "), Err("empty-source-name"));
    assert_eq!(validate_source_region("eu-west-1"), Ok(()));
    assert_eq!(validate_source_region(""), Err("empty-source-region"));
}

#[test]
fn a_source_id_is_one_to_nineteen_digits() {
    assert_eq!(validate_source_id(SOURCE_ID), Ok(()));
    assert_eq!(validate_source_id("1"), Ok(()));
    for refused in ["", " ", "abc", "not-an-id!", "-1", "90123456789012345678"] {
        assert_eq!(
            validate_source_id(refused),
            Err("invalid-source-id"),
            "{refused:?}"
        );
    }
}
