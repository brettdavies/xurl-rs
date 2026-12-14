use tempfile::TempDir;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

use super::{CliMockServer, api_env, parse_json, populate_oauth1_store, run_at, run_at_with};

// ═══════════════════════════════════════════════════════════════════════════
// `resolve_my_user_id` and its --username fallback
//
// Drives the `like` shortcut through wiremock to verify the resolver picks
// `/2/users/by/username/<u>` when `-u` is non-empty and `/2/users/me` when
// empty. A single shortcut is representative because all 18 engagement
// handlers route through the same resolver.
// ═══════════════════════════════════════════════════════════════════════════

/// `--of @handle` looks the handle up before it reads the list. When the
/// default app holds no credential and another app does, the real run is
/// refused at the lookup, naming its endpoint, and a dry run names the same.
#[tokio::test]
async fn test_dry_run_of_a_handle_is_refused_at_the_lookup_the_real_run_stops_at() {
    use xdk::store::TokenStore;
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    let mut ts = TokenStore::new_with_path(store.to_str().expect("utf-8 path"));
    ts.add_app("first", "CLIENT-AAAAAAAA", "SECRET-A")
        .expect("add first");
    ts.add_app("second", "CLIENT-BBBBBBBB", "SECRET-B")
        .expect("add second");
    ts.save_oauth2_token_for_app("second", "alice", "ACCESS", "REFRESH", 4_000_000_000)
        .expect("save a login");
    ts.set_default_app("first").expect("set the default");

    let (_, _, stderr) = run_at(
        &store,
        &["xr", "--output", "json", "followers", "--of", "@jack"],
    )
    .await;
    let real = parse_json(stderr.trim());
    assert_eq!(real["endpoint"], "/2/users/by", "{real}");

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--dry-run",
            "--output",
            "json",
            "followers",
            "--of",
            "@jack",
        ],
    )
    .await;
    assert_eq!(code, 0, "a dry run answers at exit 0; stderr: {stderr}");
    let dry = parse_json(&stdout);
    assert_eq!(dry["would_succeed"], false, "{dry}");
    assert_eq!(dry["endpoint"], real["endpoint"], "{dry}");
    assert_eq!(dry["reason"], real["reason"], "{dry}");
}

// ═══════════════════════════════════════════════════════════════════════════
// --force, --dry-run, --limit mutation-safety envelopes
//
// The `wiremock::Mock::expect(0)` calls below double as no-HTTP guards: any
// stray API call would fail the test when the mock-server drop checks the
// expectation. The dry-run-only tests need no mounted endpoints because the
// envelope path short-circuits before HTTP.
// ═══════════════════════════════════════════════════════════════════════════

/// Without `--of`, `followers` and `following` read the caller's own list
/// from `/2/users/me/*` and send no id lookup first; with `--of`, the handle
/// resolves and the request goes to that user's list.
#[tokio::test]
async fn followers_and_following_read_the_callers_own_list_without_an_id_lookup() {
    for (args, own_path, of_path) in [
        (
            "followers",
            "/2/users/me/followers",
            "/2/users/783214/followers",
        ),
        (
            "following",
            "/2/users/me/following",
            "/2/users/783214/following",
        ),
    ] {
        let ts = CliMockServer::new().await;
        let tmp = TempDir::new().expect("tempdir");
        let store = tmp.path().join(".xurl");
        populate_oauth1_store(&store);
        let empty_page = serde_json::json!({"data": [], "meta": {"result_count": 0}});
        ts.mount(
            Mock::given(method("GET"))
                .and(path("/2/users/me"))
                .respond_with(ResponseTemplate::new(500))
                .expect(0),
        )
        .await;
        ts.mount(
            Mock::given(method("GET"))
                .and(path(own_path))
                .respond_with(ResponseTemplate::new(200).set_body_json(empty_page.clone()))
                .expect(1),
        )
        .await;
        ts.mount(
            Mock::given(method("GET"))
                .and(path("/2/users/by"))
                .and(query_param("usernames", "jack"))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "data": [{"id": "783214", "name": "jack", "username": "jack"}]
                })))
                .expect(1),
        )
        .await;
        ts.mount(
            Mock::given(method("GET"))
                .and(path(of_path))
                .respond_with(ResponseTemplate::new(200).set_body_json(empty_page))
                .expect(1),
        )
        .await;

        let own = ["xr", "--output", "json", args, "--auth", "oauth1"];
        let (code, _stdout, stderr) = run_at_with(&store, &api_env(ts.uri()), &own).await;
        assert_eq!(code, 0, "xr {args}: {stderr}");
        let of = [
            "xr", "--output", "json", args, "--of", "@jack", "--auth", "oauth1",
        ];
        let (code, _stdout, stderr) = run_at_with(&store, &api_env(ts.uri()), &of).await;
        assert_eq!(code, 0, "xr {args} --of @jack: {stderr}");
    }
}
