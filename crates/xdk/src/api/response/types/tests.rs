//! Unit tests for the response types and their decoding.

use serde_json::json;

use super::*;

// ── Happy path ──────────────────────────────────────────────────

#[test]
fn deserialize_single_post() {
    let json = json!({
        "data": {
            "id": "123",
            "text": "Hello world",
            "created_at": "2026-01-01T00:00:00.000Z",
            "public_metrics": {
                "repost_count": 5,
                "reply_count": 2,
                "like_count": 10,
                "quote_count": 1,
                "bookmark_count": 0,
                "impression_count": 100
            }
        }
    });
    let resp: ApiResponse<Post> =
        serde_json::from_value(json).expect("Post response must deserialize");
    assert_eq!(resp.data.id, "123");
    assert_eq!(resp.data.text, "Hello world");
    assert_eq!(
        resp.data.created_at.as_deref(),
        Some("2026-01-01T00:00:00.000Z")
    );
    let metrics = resp
        .data
        .public_metrics
        .expect("public_metrics must be present");
    assert_eq!(metrics.like_count, 10);
    assert_eq!(metrics.impression_count, 100);
}

#[test]
fn deserialize_post_list() {
    let json = json!({
        "data": [
            {"id": "1", "text": "first"},
            {"id": "2", "text": "second"}
        ],
        "meta": {"result_count": 2}
    });
    let resp: ApiResponse<Vec<Post>> =
        serde_json::from_value(json).expect("Post list response must deserialize");
    assert_eq!(resp.data.len(), 2);
    assert_eq!(resp.data[0].id, "1");
    assert_eq!(resp.data[1].text, "second");
    assert_eq!(
        resp.meta.expect("meta must be present").result_count,
        Some(2)
    );
}

#[test]
fn deserialize_action_liked() {
    let json = json!({"data": {"liked": true}});
    let resp: ApiResponse<LikedResult> =
        serde_json::from_value(json).expect("LikedResult response must deserialize");
    assert!(resp.data.liked);
}

#[test]
fn deserialize_with_includes_and_meta() {
    let json = json!({
        "data": [{"id": "1", "text": "post"}],
        "includes": {
            "users": [{"id": "42", "name": "Bot", "username": "bot"}]
        },
        "meta": {"result_count": 1, "next_token": "abc123"}
    });
    let resp: ApiResponse<Vec<Post>> =
        serde_json::from_value(json).expect("Post list with includes/meta must deserialize");
    let includes = resp.includes.expect("includes must be present");
    let users = includes.users.expect("includes.users must be present");
    assert_eq!(users[0].id, "42");
    assert_eq!(
        resp.meta
            .expect("meta must be present")
            .next_token
            .as_deref(),
        Some("abc123")
    );
}

#[test]
fn deserialize_user() {
    let json = json!({
        "data": {
            "id": "42",
            "name": "Test User",
            "username": "testuser",
            "verified": true,
            "public_metrics": {
                "followers_count": 100,
                "following_count": 50,
                "post_count": 1000,
                "listed_count": 5
            }
        }
    });
    let resp: ApiResponse<User> =
        serde_json::from_value(json).expect("User response must deserialize");
    assert_eq!(resp.data.id, "42");
    assert_eq!(resp.data.username, "testuser");
    assert_eq!(resp.data.verified, Some(true));
    let metrics = resp
        .data
        .public_metrics
        .expect("user.public_metrics must be present");
    assert_eq!(metrics.followers_count, 100);
}

#[test]
fn deserialize_dm_sent_result() {
    let json = json!({
        "data": {"dm_conversation_id": "222-111", "dm_event_id": "1580705921830768647"}
    });
    let resp: ApiResponse<DmSentResult> =
        serde_json::from_value(json).expect("the send confirmation must deserialize");
    assert_eq!(resp.data.dm_conversation_id, "222-111");
    assert_eq!(resp.data.dm_event_id, "1580705921830768647");
}

#[test]
fn deserialize_dm_event() {
    let json = json!({
        "data": {
            "id": "dm1",
            "text": "hello",
            "event_type": "MessageCreate",
            "dm_conversation_id": "conv1",
            "sender_id": "42"
        }
    });
    let resp: ApiResponse<DmEvent> =
        serde_json::from_value(json).expect("DmEvent response must deserialize");
    assert_eq!(resp.data.id, "dm1");
    assert_eq!(resp.data.text.as_deref(), Some("hello"));
    assert_eq!(resp.data.sender_id.as_deref(), Some("42"));
}

#[test]
fn deserialize_usage_data() {
    let json = json!({
        "data": {
            "project_cap": "2000000",
            "project_id": "123",
            "project_usage": "399",
            "cap_reset_day": 19
        }
    });
    let resp: ApiResponse<UsageData> =
        serde_json::from_value(json).expect("UsageData response must deserialize");
    assert_eq!(resp.data.project_cap.as_deref(), Some("2000000"));
    assert_eq!(resp.data.cap_reset_day, Some(19));
}

#[test]
fn deserialize_media_upload_response() {
    let json = json!({
        "data": {
            "id": "media_123",
            "media_key": "key_456",
            "expires_after_secs": 3600
        }
    });
    let resp: ApiResponse<MediaUploadResponse> =
        serde_json::from_value(json).expect("MediaUploadResponse must deserialize");
    assert_eq!(resp.data.id, "media_123");
    assert_eq!(resp.data.media_key.as_deref(), Some("key_456"));
    assert_eq!(resp.data.expires_after_secs, Some(3600));
}

#[test]
fn deserialize_media_with_processing_info() {
    let json = json!({
        "data": {
            "id": "media_123",
            "processing_info": {
                "state": "in_progress",
                "check_after_secs": 5,
                "progress_percent": 45
            }
        }
    });
    let resp: ApiResponse<MediaUploadResponse> = serde_json::from_value(json)
        .expect("MediaUploadResponse with processing_info must deserialize");
    let info = resp
        .data
        .processing_info
        .expect("processing_info must be present");
    assert_eq!(info.state, "in_progress");
    assert_eq!(info.check_after_secs, Some(5));
    assert_eq!(info.progress_percent, Some(45));
}

// ── Edge cases ──────────────────────────────────────────────────

#[test]
fn unknown_fields_captured_in_extra() {
    let json = json!({
        "data": {
            "id": "123",
            "text": "hello",
            "brand_new_field": "surprise"
        },
        "top_level_extra": 42
    });
    let resp: ApiResponse<Post> =
        serde_json::from_value(json).expect("Post response with unknown fields must deserialize");
    assert_eq!(resp.data.extra["brand_new_field"], "surprise");
    assert_eq!(resp.extra["top_level_extra"], 42);
}

#[test]
fn unknown_fields_round_trip() {
    let json = json!({
        "data": {
            "id": "123",
            "text": "hello",
            "new_field": 42
        },
        "top_extra": "value"
    });
    let resp: ApiResponse<Post> =
        serde_json::from_value(json).expect("Post round-trip fixture must deserialize");
    let serialized = serde_json::to_value(&resp).expect("Post response must serialize");
    assert_eq!(serialized["data"]["new_field"], 42);
    assert_eq!(serialized["top_extra"], "value");
}

#[test]
fn nested_unknown_fields_both_captured() {
    let json = json!({
        "data": {
            "id": "123",
            "text": "hello",
            "post_extra": "a",
            "public_metrics": {
                "repost_count": 0,
                "reply_count": 0,
                "like_count": 0,
                "quote_count": 0,
                "bookmark_count": 0,
                "impression_count": 0,
                "metrics_extra": "b"
            }
        }
    });
    let resp: ApiResponse<Post> = serde_json::from_value(json)
        .expect("Post response with nested unknown fields must deserialize");
    assert_eq!(resp.data.extra["post_extra"], "a");
    let metrics = resp
        .data
        .public_metrics
        .expect("public_metrics must be present");
    assert_eq!(metrics.extra["metrics_extra"], "b");
}

#[test]
fn extra_is_empty_when_no_unknown_fields() {
    let json = json!({"data": {"id": "1", "text": "hi"}});
    let resp: ApiResponse<Post> =
        serde_json::from_value(json).expect("minimal Post response must deserialize");
    assert!(resp.extra.is_empty());
    assert!(resp.data.extra.is_empty());
    // Verify serialization produces no extra keys
    let out = serde_json::to_value(&resp).expect("Post response must serialize");
    let data = out["data"]
        .as_object()
        .expect("serialized data must be a JSON object");
    assert!(!data.contains_key("extra"));
}

#[test]
fn missing_optional_fields_are_none() {
    let json = json!({"data": {"id": "1", "text": "minimal"}});
    let resp: ApiResponse<Post> =
        serde_json::from_value(json).expect("minimal Post must deserialize");
    assert!(resp.data.created_at.is_none());
    assert!(resp.data.public_metrics.is_none());
    assert!(resp.data.author_id.is_none());
    assert!(resp.includes.is_none());
    assert!(resp.meta.is_none());
}

#[test]
fn default_produces_valid_structs() {
    let post = Post {
        id: "test".into(),
        text: "hello".into(),
        ..Default::default()
    };
    assert_eq!(post.id, "test");
    assert!(post.created_at.is_none());

    let user = User {
        id: "42".into(),
        name: "Bot".into(),
        username: "bot".into(),
        ..Default::default()
    };
    assert_eq!(user.username, "bot");

    let _resp: ApiResponse<Post> = ApiResponse {
        data: post,
        ..Default::default()
    };
}

#[test]
fn chat_moderators_result_reads_the_moderator_ids() {
    let json = json!({"data": {"moderator_user_ids": ["1", "2"]}});
    let r: ApiResponse<ChatModeratorsResult> =
        serde_json::from_value(json).expect("moderator set deserializes");
    assert_eq!(r.data.moderator_user_ids, vec!["1", "2"]);
}

#[test]
fn all_action_types_default_and_deserialize() {
    // Verify all 7 action types work
    let _: LikedResult = Default::default();
    let _: FollowingResult = Default::default();
    let _: DeletedResult = Default::default();
    let _: RepostedResult = Default::default();
    let _: BookmarkedResult = Default::default();
    let _: BlockingResult = Default::default();
    let _: MutingResult = Default::default();

    for (field, ty) in [
        ("liked", "LikedResult"),
        ("following", "FollowingResult"),
        ("deleted", "DeletedResult"),
        ("retweeted", "RepostedResult"),
        ("bookmarked", "BookmarkedResult"),
        ("blocking", "BlockingResult"),
        ("muting", "MutingResult"),
    ] {
        let json = json!({"data": {field: true}});
        // Verify they all parse — use a match to dispatch
        match ty {
            "LikedResult" => {
                let r: ApiResponse<LikedResult> = serde_json::from_value(json)
                    .expect("LikedResult action response must deserialize");
                assert!(r.data.liked);
            }
            "FollowingResult" => {
                let r: ApiResponse<FollowingResult> = serde_json::from_value(json)
                    .expect("FollowingResult action response must deserialize");
                assert!(r.data.following);
            }
            "DeletedResult" => {
                let r: ApiResponse<DeletedResult> = serde_json::from_value(json)
                    .expect("DeletedResult action response must deserialize");
                assert!(r.data.deleted);
            }
            "RepostedResult" => {
                let r: ApiResponse<RepostedResult> = serde_json::from_value(json)
                    .expect("RepostedResult action response must deserialize");
                assert!(r.data.retweeted);
            }
            "BookmarkedResult" => {
                let r: ApiResponse<BookmarkedResult> = serde_json::from_value(json)
                    .expect("BookmarkedResult action response must deserialize");
                assert!(r.data.bookmarked);
            }
            "BlockingResult" => {
                let r: ApiResponse<BlockingResult> = serde_json::from_value(json)
                    .expect("BlockingResult action response must deserialize");
                assert!(r.data.blocking);
            }
            "MutingResult" => {
                let r: ApiResponse<MutingResult> = serde_json::from_value(json)
                    .expect("MutingResult action response must deserialize");
                assert!(r.data.muting);
            }
            _ => unreachable!(),
        }
    }
}

// ── Error paths ─────────────────────────────────────────────────

#[test]
fn invalid_json_missing_required_field() {
    // Missing required `id` field
    let json = json!({"data": {"text": "no id"}});
    let result = serde_json::from_value::<ApiResponse<Post>>(json);
    assert!(result.is_err());
}

#[test]
fn round_trip_serialize_deserialize() {
    let post = Post {
        id: "456".into(),
        text: "round trip".into(),
        created_at: Some("2026-01-01T00:00:00Z".into()),
        ..Default::default()
    };
    let resp = ApiResponse {
        data: post,
        ..Default::default()
    };
    let value = serde_json::to_value(&resp).expect("Post must serialize");
    let back: ApiResponse<Post> =
        serde_json::from_value(value).expect("round-tripped Post must deserialize");
    assert_eq!(back.data.id, "456");
    assert_eq!(back.data.text, "round trip");
}

#[test]
fn deserialize_helper_rejects_empty_object() {
    let value = json!({});
    let result = deserialize_response::<Post>(value);
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(err.contains("empty response body"), "Got: {err}");
}

// ── Legacy post vocabulary ──────────────────────────────────────

/// Deserializes both bodies directly through serde, asserts they read
/// back identically, and returns the one spelled the legacy way.
fn read_alike(legacy: Value, current: Value) -> ApiResponse<Post> {
    let from_legacy: ApiResponse<Post> =
        serde_json::from_value(legacy).expect("the legacy spelling deserializes");
    let from_current: ApiResponse<Post> =
        serde_json::from_value(current).expect("the current spelling deserializes");
    assert_eq!(
        serde_json::to_value(&from_legacy).expect("serializes"),
        serde_json::to_value(&from_current).expect("serializes"),
        "both spellings must read identically"
    );
    from_legacy
}

#[test]
fn retweet_count_fills_repost_count() {
    let post = read_alike(
        json!({"data": {"id": "1", "text": "t", "public_metrics": {"retweet_count": 4}}}),
        json!({"data": {"id": "1", "text": "t", "public_metrics": {"repost_count": 4}}}),
    );
    let metrics = post.data.public_metrics.expect("public_metrics present");
    assert_eq!(metrics.repost_count, 4);
    assert!(
        metrics.extra.is_empty(),
        "left in extra: {:?}",
        metrics.extra
    );
}

#[test]
fn referenced_tweets_fills_referenced_posts() {
    let refs = json!([{"id": "2", "type": "quoted"}]);
    let post = read_alike(
        json!({"data": {"id": "1", "text": "t", "referenced_tweets": refs}}),
        json!({"data": {"id": "1", "text": "t", "referenced_posts": refs}}),
    );
    assert_eq!(post.data.referenced_posts.map(|r| r.len()), Some(1));
    assert!(
        post.data.extra.is_empty(),
        "left in extra: {:?}",
        post.data.extra
    );
}

#[test]
fn tweets_under_includes_fills_posts() {
    let included = json!([{"id": "2", "text": "q"}]);
    let post = read_alike(
        json!({"data": {"id": "1", "text": "t"}, "includes": {"tweets": included}}),
        json!({"data": {"id": "1", "text": "t"}, "includes": {"posts": included}}),
    );
    let includes = post.includes.expect("includes present");
    assert_eq!(includes.posts.map(|p| p.len()), Some(1));
    assert!(
        includes.extra.is_empty(),
        "left in extra: {:?}",
        includes.extra
    );
}

// ── Red team / adversarial ──────────────────────────────────────

#[test]
fn adversarial_array_where_object_expected() {
    // data is an array but we expect a single Post
    let json = json!({"data": [{"id": "1", "text": "oops"}]});
    let result = serde_json::from_value::<ApiResponse<Post>>(json);
    assert!(result.is_err(), "Should fail: array where object expected");
}

#[test]
fn adversarial_string_where_object_expected() {
    let json = json!({"data": "not an object"});
    let result = serde_json::from_value::<ApiResponse<Post>>(json);
    assert!(result.is_err(), "Should fail: string where object expected");
}

#[test]
fn adversarial_null_data_field() {
    let json = json!({"data": null});
    let result = serde_json::from_value::<ApiResponse<Post>>(json);
    assert!(result.is_err(), "Should fail: null data");
}

#[test]
fn adversarial_numeric_overflow_u64() {
    // u64::MAX + 1 would overflow — serde should error, not panic
    let json = json!({
        "data": {
            "id": "123",
            "text": "hi",
            "public_metrics": {
                "like_count": 99_999_999_999_999u64,
                "repost_count": 0,
                "reply_count": 0,
                "quote_count": 0,
                "bookmark_count": 0,
                "impression_count": 0
            }
        }
    });
    // This should succeed — 99_999_999_999_999 fits in u64
    let resp: ApiResponse<Post> =
        serde_json::from_value(json).expect("Post with large u64 must deserialize");
    assert_eq!(
        resp.data
            .public_metrics
            .expect("public_metrics must be present")
            .like_count,
        99_999_999_999_999
    );
}

#[test]
fn adversarial_negative_count() {
    // Negative number in a u64 field — should error
    let json = json!({
        "data": {
            "id": "123",
            "text": "hi",
            "public_metrics": {
                "like_count": -1,
                "repost_count": 0,
                "reply_count": 0,
                "quote_count": 0,
                "bookmark_count": 0,
                "impression_count": 0
            }
        }
    });
    let result = serde_json::from_value::<ApiResponse<Post>>(json);
    assert!(result.is_err(), "Should fail: negative u64");
}

#[test]
fn adversarial_deeply_nested_unknown_fields() {
    let json = json!({
        "data": {"id": "123", "text": "hi"},
        "extra_field": {
            "a": {"b": {"c": [1, 2, 3]}}
        }
    });
    let resp: ApiResponse<Post> =
        serde_json::from_value(json).expect("Post with deep unknown fields must deserialize");
    assert!(resp.extra.contains_key("extra_field"));
}

#[test]
fn adversarial_empty_string_required_fields() {
    // Empty strings are valid String values — consumer must validate semantics
    let json = json!({"data": {"id": "", "text": ""}});
    let resp: ApiResponse<Post> = serde_json::from_value(json)
        .expect("Post with empty string required fields must deserialize");
    assert_eq!(resp.data.id, "");
    assert_eq!(resp.data.text, "");
}

#[test]
fn adversarial_errors_field_no_data_raw_serde() {
    // Raw serde (not deserialize_response) — should fail on missing data
    let json = json!({"errors": [{"message": "forbidden"}]});
    let result = serde_json::from_value::<ApiResponse<Post>>(json);
    assert!(result.is_err(), "Should fail: no data field");
}

#[test]
fn a_page_with_no_results_decodes_as_an_empty_list() {
    let page: ApiResponse<Vec<Post>> =
        deserialize_response(json!({"meta": {"result_count": 0}})).expect("an empty page");
    assert!(page.data.is_empty());
    assert_eq!(page.meta.expect("meta").result_count, Some(0));
}

#[test]
fn a_single_item_without_data_is_still_an_error() {
    let err = deserialize_response::<Post>(json!({"meta": {"result_count": 0}}))
        .expect_err("a post has no empty form")
        .to_string();
    assert!(err.contains("missing field `data`"), "got: {err}");
}

#[test]
fn a_list_without_data_that_counts_results_is_still_an_error() {
    let err = deserialize_response::<Vec<Post>>(json!({"meta": {"result_count": 3}}))
        .expect_err("three results and no data is not an empty page")
        .to_string();
    assert!(err.contains("missing field `data`"), "got: {err}");
}

#[test]
fn errors_only_response_is_x_refusing_the_request() {
    // X answers a lookup of a resource that does not exist with a 200 that
    // carries `errors` and no `data`; it reads by its problem type.
    let json = json!({
        "errors": [{
            "detail": "Could not find tweet with id: [123].",
            "title": "Not Found Error",
            "resource_type": "tweet",
            "type": "https://api.twitter.com/2/problems/resource-not-found"
        }]
    });
    let result = deserialize_response::<Post>(json);
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.is_api(), "Expected X's refusal, got: {err:?}");
    assert_eq!(err.kind(), "not-found", "{err}");
    assert_eq!(err.exit_code(), crate::error::EXIT_NOT_FOUND, "{err}");
    let msg = err.to_string();
    assert!(
        msg.contains("Not Found Error"),
        "Error should contain API message: {msg}"
    );
}

#[test]
fn adversarial_extra_top_level_on_action() {
    let json = json!({
        "data": {"liked": true},
        "extra_top_level": "ignored_by_consumer"
    });
    let resp: ApiResponse<LikedResult> = serde_json::from_value(json)
        .expect("LikedResult with extra top-level fields must deserialize");
    assert!(resp.data.liked);
    assert_eq!(resp.extra["extra_top_level"], "ignored_by_consumer");
}

#[test]
fn adversarial_wrong_bool_type_for_action() {
    // String "true" instead of boolean true
    let json = json!({"data": {"liked": "true"}});
    let result = serde_json::from_value::<ApiResponse<LikedResult>>(json);
    assert!(result.is_err(), "Should fail: string instead of bool");
}

#[test]
fn adversarial_partial_errors_with_valid_data() {
    // 200 response with both data and errors (partial failure)
    let json = json!({
        "data": {"id": "123", "text": "partial"},
        "errors": [{"message": "some field unavailable", "title": "Partial Error"}]
    });
    let resp: ApiResponse<Post> =
        serde_json::from_value(json).expect("Post with partial errors payload must deserialize");
    assert_eq!(resp.data.id, "123");
    let errors = resp.errors.expect("errors field must be present");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].message.as_deref(), Some("some field unavailable"));
}

#[test]
fn adversarial_huge_array_in_data() {
    // Large but valid list
    let posts: Vec<Value> = (0..1000)
        .map(|i| json!({"id": i.to_string(), "text": format!("post {i}")}))
        .collect();
    let json = json!({"data": posts});
    let resp: ApiResponse<Vec<Post>> =
        serde_json::from_value(json).expect("1000-element Post list must deserialize");
    assert_eq!(resp.data.len(), 1000);
}

#[test]
fn adversarial_completely_wrong_shape() {
    // Total garbage for data
    let json = json!({"data": 42});
    let result = serde_json::from_value::<ApiResponse<Post>>(json);
    assert!(result.is_err());
}

#[test]
fn adversarial_api_error_with_extra_fields() {
    let json = json!({
        "data": {"id": "1", "text": "ok"},
        "errors": [{
            "message": "oops",
            "new_error_field": "surprise"
        }]
    });
    let resp: ApiResponse<Post> = serde_json::from_value(json)
        .expect("Post with errors containing extra fields must deserialize");
    let error = &resp.errors.expect("errors field must be present")[0];
    assert_eq!(error.extra["new_error_field"], "surprise");
}
