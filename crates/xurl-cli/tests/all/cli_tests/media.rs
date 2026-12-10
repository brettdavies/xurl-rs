use tempfile::TempDir;

use super::{parse_json, populate_oauth1_store, run_at};

// ═══════════════════════════════════════════════════════════════════════════
// --force, --dry-run, --limit mutation-safety envelopes
//
// The `wiremock::Mock::expect(0)` calls below double as no-HTTP guards: any
// stray API call would fail the test when the mock-server drop checks the
// expectation. The dry-run-only tests need no mounted endpoints because the
// envelope path short-circuits before HTTP.
// ═══════════════════════════════════════════════════════════════════════════

/// An upload's file is an input a dry run can check with nothing sent.
#[tokio::test]
async fn test_dry_run_reports_an_upload_file_that_is_not_there() {
    let tmp = TempDir::new().expect("tempdir");
    let store = tmp.path().join(".xurl");
    populate_oauth1_store(&store);
    let missing = tmp.path().join("no-such-file.png");

    let (code, stdout, stderr) = run_at(
        &store,
        &[
            "xr",
            "--dry-run",
            "--output",
            "json",
            "media",
            "upload",
            missing.to_str().expect("utf-8 path"),
        ],
    )
    .await;

    assert_eq!(code, 0, "a dry run answers at exit 0; stderr: {stderr}");
    let v = parse_json(&stdout);
    assert_eq!(v["would_succeed"], false, "{v}");
    assert_eq!(v["reason"], "io", "{v}");
    assert_eq!(v["exit_code"], 5, "{v}");
}
