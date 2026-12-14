use crate::common;

// ═══════════════════════════════════════════════════════════════════════════
// An empty store is empty; a store that failed to load is never
// overwritten; registration promotes past a credential-less default
// ═══════════════════════════════════════════════════════════════════════════

/// Every structured error the binary emits must validate against the
/// declared envelope body, including the verb-local shapes that carry their
/// own fields. The schema closes the object, so an emitter that grew a key
/// the type does not name would publish a schema that rejects its own output.
#[rstest::rstest]
#[case::unknown_schema(&["validate", "--schema", "nope", "-"], "{}", "unknown-schema")]
#[case::invalid_json(&["validate", "--schema", "post", "-"], "not json at all", "invalid-json")]
#[case::validation_failed(&["validate", "--schema", "post", "-"], "{\"unexpected\": 1}", "validation-failed")]
fn test_verb_local_error_envelopes_match_the_declared_body(
    #[case] args: &[&str],
    #[case] stdin: &str,
    #[case] expected_reason: &str,
) {
    use std::io::Write as _;
    let mut child = common::xr_std()
        .args(args)
        .arg("--output")
        .arg("json")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn xr");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(stdin.as_bytes())
        .expect("write stdin");
    let out = child.wait_with_output().expect("wait");
    let emitted = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let mut value: serde_json::Value = serde_json::from_str(emitted.trim())
        .unwrap_or_else(|e| panic!("envelope must parse ({e}): {emitted}"));
    let obj = value.as_object_mut().expect("an object");
    assert_eq!(obj["reason"], expected_reason, "got: {emitted}");
    obj.remove("status");
    serde_json::from_value::<xurl::cli::envelope::ErrorBody>(value)
        .unwrap_or_else(|e| panic!("undeclared key in a verb-local envelope ({e}): {emitted}"));
}
