//! `xr validate` — input-side schema validation for X API response shapes.
//!
//! Reads a JSON document from stdin or a file path, attempts to deserialize
//! it into the requested typed response struct, and emits an `ok` /
//! `validation-failed` envelope. The schema catalog mirrors the response
//! types exported from `src/api/response/types/` so the CLI's input-
//! validation surface is the same shape downstream agents see when they
//! deserialize an API response themselves.

use std::io::{Read, Write};
use std::path::Path;

use serde::de::DeserializeOwned;

use crate::cli::envelope::{Envelope, ErrorBody, Reason};
use crate::cli::hints::NextStep;
use crate::cli::output::OutputConfig;
use xdk::api::{
    AccountActivitySubscriptionCount, AccountActivitySubscriptions, ApiResponse, ArticleDraft,
    ArticlePublished, BlockingResult, BookmarkFolder, BookmarkFolderPost, BookmarkedResult,
    Broadcast, BroadcastChatMessage, BroadcastCohost, BroadcastUpdated, ChatModeratorsResult,
    ChatMute, ChatMutedResult, Community, DeletedResult, DmBlockResult, DmEvent, DmSentResult,
    FollowingResult, HiddenResult, IngestRegion, LikedResult, List, ListMemberResult,
    ListUpdatedResult, Media, MediaAnalytics, MediaMetadataResult, MediaSubtitlesResult,
    MutingResult, NewsStory, Note, NoteCreated, NoteEvaluation, NotesQuota, PersonalizedTrend,
    PinnedResult, Post, PostAnalytics, PostCount, PostDraft, PostDraftCreated, ProvisionedResult,
    RepostedResult, ScheduledBroadcast, ScheduledCall, ScheduledCallCancelled, ScheduledCallRsvp,
    ScheduledCallUpdated, Space, StreamRule, StreamRuleCounts, StreamSource, StreamSourceCreated,
    StreamSourceDeleted, StreamSourceKey, SubscribedResult, Thread, Trend, TrendLocation,
    UsageCreditsData, UsageData, User, Webhook, WebhookReplayJob, WebhookStreamLink,
    WebhookValidation, XCall,
};
use xdk::error::{EXIT_GENERAL_ERROR, EXIT_SUCCESS};

/// Canonical exit code for an input-validation failure, the same code the
/// other handlers hand back after writing their own envelope.
const EXIT_VALIDATION_FAILED: i32 = 1;

/// Auto-detection sentinel returned by [`detect_schema`] when the document
/// shape doesn't map cleanly to a known type.
const SCHEMA_UNKNOWN: &str = "unknown";

/// One name `--schema` accepts and the validator it dispatches to.
struct SchemaAlias {
    name: &'static str,
    validate: fn(&serde_json::Value) -> Result<(), String>,
    /// The response type the validator deserializes, by the compiler's
    /// name; `None` for a structural validator with no type.
    response_type: Option<fn() -> &'static str>,
}

/// An alias whose validator deserializes the API envelope around `T` or a
/// bare `T`.
const fn typed_alias<T: DeserializeOwned + Default>(name: &'static str) -> SchemaAlias {
    SchemaAlias {
        name,
        validate: typed::<T>,
        response_type: Some(std::any::type_name::<ApiResponse<T>>),
    }
}

/// An alias whose validator deserializes a bare `T`, for a response X sends
/// with no envelope.
const fn bare_alias<T: DeserializeOwned>(name: &'static str) -> SchemaAlias {
    SchemaAlias {
        name,
        validate: try_into::<T>,
        response_type: Some(std::any::type_name::<T>),
    }
}

/// Registry response types `xr validate` has no alias for, each with the
/// reason. Every one is a shape the CLI builds itself rather than an API
/// response, so nothing an agent pipes in would carry it.
pub const UNVALIDATED_TYPES: &[(&str, &str)] = &[
    (
        "Vec<AppStatusEntry>",
        "the auth status table the CLI renders from its own store",
    ),
    (
        "RedirectUriGetResponse",
        "the CLI's own redirect-uri lookup",
    ),
    (
        "RedirectUriSetResponse",
        "the CLI's own redirect-uri update",
    ),
];

/// Every schema `xr validate` accepts, in the order the `--schema` help and
/// the `unknown-schema` envelope list them. Singular and plural aliases
/// both resolve to the typed-response variant that round-trips a non-empty
/// value; auto-detection (`detect_schema`) follows the same precedence. `dm`
/// is the send confirmation `xr dm` prints, `dm-event` one event as `xr dms`
/// lists them.
const SCHEMA_ALIASES: &[SchemaAlias] = &[
    typed_alias::<Post>("post"),
    bare_alias::<Thread>("thread"),
    typed_alias::<Vec<Post>>("posts"),
    typed_alias::<User>("user"),
    typed_alias::<Vec<User>>("users"),
    typed_alias::<DmSentResult>("dm"),
    typed_alias::<Vec<DmEvent>>("dms"),
    typed_alias::<DmEvent>("dm-event"),
    typed_alias::<DmBlockResult>("dm-block"),
    typed_alias::<UsageData>("usage"),
    typed_alias::<UsageCreditsData>("credits"),
    SchemaAlias {
        name: "envelope",
        validate: validate_envelope,
        response_type: None,
    },
    typed_alias::<LikedResult>("like"),
    typed_alias::<HiddenResult>("hide"),
    typed_alias::<Vec<PostCount>>("post-counts"),
    typed_alias::<Vec<PostAnalytics>>("analytics"),
    typed_alias::<Vec<Media>>("media"),
    typed_alias::<Vec<MediaAnalytics>>("media-analytics"),
    typed_alias::<Vec<Space>>("spaces"),
    typed_alias::<Vec<StreamRule>>("stream-rules"),
    typed_alias::<Option<Vec<StreamRule>>>("stream-rules-update"),
    typed_alias::<StreamRuleCounts>("stream-rule-counts"),
    typed_alias::<ArticleDraft>("article-draft"),
    typed_alias::<ArticlePublished>("article-published"),
    typed_alias::<NoteCreated>("note-created"),
    typed_alias::<NoteEvaluation>("note-evaluation"),
    typed_alias::<NotesQuota>("notes-quota"),
    typed_alias::<Vec<Note>>("notes"),
    typed_alias::<Vec<PostDraft>>("drafts"),
    typed_alias::<PostDraftCreated>("draft-created"),
    typed_alias::<Broadcast>("broadcast"),
    typed_alias::<Vec<Broadcast>>("broadcasts"),
    typed_alias::<BroadcastUpdated>("broadcast-updated"),
    typed_alias::<ScheduledBroadcast>("scheduled-broadcast"),
    typed_alias::<Vec<ScheduledBroadcast>>("scheduled-broadcasts"),
    typed_alias::<Vec<BroadcastChatMessage>>("chat-messages"),
    typed_alias::<Vec<BroadcastCohost>>("broadcast-cohosts"),
    typed_alias::<ChatMutedResult>("chat-muted"),
    typed_alias::<Vec<ChatMute>>("chat-mutes"),
    typed_alias::<List>("list"),
    typed_alias::<Vec<List>>("lists"),
    typed_alias::<ListUpdatedResult>("list-updated"),
    typed_alias::<ListMemberResult>("list-member"),
    typed_alias::<PinnedResult>("pinned"),
    typed_alias::<Vec<Community>>("communities"),
    typed_alias::<Community>("community"),
    typed_alias::<Vec<NewsStory>>("news"),
    typed_alias::<NewsStory>("news-story"),
    typed_alias::<Vec<Trend>>("trends"),
    typed_alias::<Vec<TrendLocation>>("trend-locations"),
    typed_alias::<Vec<PersonalizedTrend>>("personalized-trends"),
    typed_alias::<FollowingResult>("follow"),
    typed_alias::<DeletedResult>("delete"),
    typed_alias::<RepostedResult>("repost"),
    typed_alias::<BookmarkedResult>("bookmark"),
    typed_alias::<Vec<BookmarkFolder>>("bookmark-folders"),
    typed_alias::<BookmarkFolder>("bookmark-folder"),
    typed_alias::<Vec<BookmarkFolderPost>>("bookmark-folder-posts"),
    typed_alias::<MutingResult>("mute"),
    typed_alias::<BlockingResult>("block"),
    typed_alias::<ChatModeratorsResult>("moderators"),
    typed_alias::<MediaMetadataResult>("alt-text"),
    typed_alias::<MediaSubtitlesResult>("subtitles"),
    typed_alias::<Webhook>("webhook"),
    typed_alias::<Vec<Webhook>>("webhooks"),
    typed_alias::<WebhookValidation>("webhook-validation"),
    typed_alias::<WebhookReplayJob>("webhook-replay"),
    typed_alias::<AccountActivitySubscriptionCount>("subscription-count"),
    typed_alias::<AccountActivitySubscriptions>("subscriptions"),
    typed_alias::<SubscribedResult>("subscribed"),
    typed_alias::<Vec<WebhookStreamLink>>("stream-links"),
    typed_alias::<ProvisionedResult>("stream-link"),
    typed_alias::<Vec<StreamSource>>("stream-sources"),
    typed_alias::<StreamSource>("stream-source"),
    typed_alias::<StreamSourceCreated>("stream-source-created"),
    typed_alias::<StreamSourceDeleted>("stream-source-deleted"),
    typed_alias::<StreamSourceKey>("stream-source-key"),
    bare_alias::<IngestRegion>("ingest-region"),
    typed_alias::<XCall>("call"),
    typed_alias::<Vec<ScheduledCall>>("scheduled-calls"),
    typed_alias::<ScheduledCall>("scheduled-call"),
    typed_alias::<ScheduledCallUpdated>("scheduled-call-updated"),
    typed_alias::<ScheduledCallCancelled>("scheduled-call-cancelled"),
    typed_alias::<ScheduledCallRsvp>("rsvp"),
];

/// Every name `--schema` accepts, in declaration order.
pub fn schema_names() -> impl Iterator<Item = &'static str> {
    SCHEMA_ALIASES.iter().map(|alias| alias.name)
}

/// Every response type an alias validates, written the way the schema
/// registry writes it (`ApiResponse<Vec<Post>>`, no module paths).
pub fn validated_types() -> impl Iterator<Item = String> {
    SCHEMA_ALIASES
        .iter()
        .filter_map(|alias| alias.response_type)
        .map(|response_type| short_type_name(response_type()))
}

/// Strips every module path from a `std::any::type_name` rendering, so
/// `xdk::api::response::types::ApiResponse<alloc::vec::Vec<...::Post>>`
/// reads `ApiResponse<Vec<Post>>`.
fn short_type_name(full: &str) -> String {
    let mut out = String::new();
    let mut rest = full;
    while let Some(idx) = rest.find("::") {
        let head = &rest[..idx];
        let keep = head
            .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
            .map_or(0, |i| i + 1);
        out.push_str(&head[..keep]);
        rest = &rest[idx + 2..];
    }
    out.push_str(rest);
    out
}

/// The `--schema` argument's help text, listing every accepted name.
pub fn schema_arg_help() -> String {
    let names: Vec<String> = schema_names().map(|name| format!("`{name}`")).collect();
    format!(
        "Schema name to validate against ({}). Omit for auto-detection",
        names.join(", ")
    )
}

/// Detects the most likely schema from the document's top-level shape.
///
/// The X API envelope is `{"data": ..., "meta": ..., "includes": ...}`. When
/// that shape is present we dispatch on `data`'s type. For bare payloads
/// (an agent calling `validate` on the `data` value directly) we fall back
/// to the same key/value heuristics.
fn detect_schema(value: &serde_json::Value) -> &'static str {
    // A thread's `data` is a list of posts; `orphans` is what tells it apart.
    if value.get("orphans").is_some() {
        return "thread";
    }
    let data = value.get("data").unwrap_or(value);
    match data {
        serde_json::Value::Array(arr) => {
            if let Some(first) = arr.first() {
                if first.get("text").is_some() {
                    "posts"
                } else if first.get("username").is_some() || first.get("name").is_some() {
                    "users"
                } else if first.get("event_type").is_some() {
                    "dms"
                } else {
                    SCHEMA_UNKNOWN
                }
            } else {
                "posts"
            }
        }
        serde_json::Value::Object(map) => {
            if map.contains_key("status") && map.contains_key("reason") {
                "envelope"
            } else if map.contains_key("text") {
                "post"
            } else if map.contains_key("username") || map.contains_key("name") {
                "user"
            } else if map.contains_key("dm_event_id") {
                "dm"
            } else if map.contains_key("event_type") {
                "dm-event"
            } else if map.contains_key("project_cap") || map.contains_key("cap_reset_day") {
                "usage"
            } else if map.contains_key("total_balance") || map.contains_key("free_balance") {
                "credits"
            } else if map.contains_key("associated_metadata") {
                "alt-text"
            } else if map.contains_key("associated_subtitles") {
                "subtitles"
            } else {
                SCHEMA_UNKNOWN
            }
        }
        _ => SCHEMA_UNKNOWN,
    }
}

/// Entrypoint for the `xr validate` subcommand.
///
/// Returns the process exit code. All output goes through `out` so library
/// callers passing `Vec<u8>` writers can capture the envelope.
pub fn run_validate(
    file: Option<&str>,
    schema_arg: Option<&str>,
    out: &OutputConfig,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let raw = match read_input(file) {
        Ok(s) => s,
        Err(reason) => {
            out.emit_error_envelope(
                stderr,
                ErrorBody {
                    reason: Reason::Io,
                    exit_code: EXIT_GENERAL_ERROR,
                    message: Some(reason),
                    next_step: Some(out.carry(NextStep::fix_input(None))),
                    ..ErrorBody::default()
                },
            );
            return EXIT_GENERAL_ERROR;
        }
    };

    let value: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            let payload = serde_json::json!({
                "status": "error",
                "reason": Reason::InvalidJson,
                "exit_code": EXIT_VALIDATION_FAILED,
                "message": format!("input is not valid JSON: {e}"),
                "next_step": out.carry(NextStep::show_help("xr validate --help".to_string())),
            });
            out.print_response(stderr, &payload);
            return EXIT_VALIDATION_FAILED;
        }
    };

    let schema = match schema_arg {
        Some(s) => s.to_string(),
        None => detect_schema(&value).to_string(),
    };

    let Some(alias) = SCHEMA_ALIASES.iter().find(|alias| alias.name == schema) else {
        let known: Vec<&str> = schema_names().collect();
        let payload = serde_json::json!({
            "status": "error",
            "reason": Reason::UnknownSchema,
            "exit_code": EXIT_VALIDATION_FAILED,
            "schema": schema,
            "known_schemas": known,
            "message": format!(
                "unknown schema {schema:?}; pass one of {} or omit --schema for auto-detection",
                known.join(", ")
            ),
            "next_step": out.carry(NextStep::show_help("xr validate --help".to_string())),
        });
        out.print_response(stderr, &payload);
        return EXIT_VALIDATION_FAILED;
    };

    match (alias.validate)(&value) {
        Ok(()) => {
            let payload = serde_json::json!({
                "status": "ok",
                "schema": schema,
                "valid": true,
            });
            out.print_response(stdout, &payload);
            EXIT_SUCCESS
        }
        Err(msg) => {
            let payload = serde_json::json!({
                "status": "error",
                "reason": Reason::ValidationFailed,
                "exit_code": EXIT_VALIDATION_FAILED,
                "schema": schema,
                "valid": false,
                "message": msg,
                "next_step": out.carry(NextStep::fix_input(None)),
            });
            out.print_response(stderr, &payload);
            EXIT_VALIDATION_FAILED
        }
    }
}

/// Reads the input document from `path` (or stdin if `None` or `"-"`).
fn read_input(path: Option<&str>) -> Result<String, String> {
    match path {
        None | Some("-") => {
            let mut buf = String::new();
            std::io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| format!("reading stdin: {e}"))?;
            Ok(buf)
        }
        Some(p) => std::fs::read_to_string(Path::new(p)).map_err(|e| format!("reading {p}: {e}")),
    }
}

/// Accepts `value` as either the API envelope around `T` or a bare `T`.
fn typed<T: DeserializeOwned + Default>(value: &serde_json::Value) -> Result<(), String> {
    try_into::<ApiResponse<T>>(value).or_else(|_| try_into::<T>(value))
}

/// Validates that `value` matches the canonical xurl error / success envelope.
///
/// The envelope shape is intentionally untyped at the API boundary (errors
/// from every layer flatten in via `print_error`), so we validate structurally
/// rather than by `serde_json::from_value::<T>` into a single struct.
fn validate_envelope(value: &serde_json::Value) -> Result<(), String> {
    let map = value
        .as_object()
        .ok_or_else(|| "envelope must be a JSON object".to_string())?;
    let status = map
        .get("status")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "envelope missing required string field `status`".to_string())?;
    let declared = Envelope::statuses();
    if !declared.iter().any(|known| known == status) {
        return Err(format!(
            "envelope `status` must be one of {}; got {status:?}",
            declared.join(" / ")
        ));
    }
    if status == "error" {
        for field in ["reason", "exit_code", "message"] {
            if !map.contains_key(field) {
                return Err(format!("error envelope missing required field {field:?}"));
            }
        }
        if !map["exit_code"].is_i64() {
            return Err("error envelope `exit_code` must be an integer".into());
        }
    }
    Ok(())
}

/// Wrapper around `serde_json::from_value` returning the failure message.
fn try_into<T: DeserializeOwned>(value: &serde_json::Value) -> Result<(), String> {
    serde_json::from_value::<T>(value.clone())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::ColorChoice;
    use crate::cli::output::OutputFormat;

    fn cfg(format: OutputFormat) -> OutputConfig {
        OutputConfig::new(format, false, false, ColorChoice::Never)
    }

    fn run(
        value: &serde_json::Value,
        schema: Option<&str>,
        format: OutputFormat,
    ) -> (i32, String, String) {
        let out = cfg(format);
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        // Drive the validate path via a temp file so we don't poll stdin.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("in.json");
        std::fs::write(&path, serde_json::to_string(value).unwrap()).unwrap();
        let code = run_validate(
            Some(path.to_str().unwrap()),
            schema,
            &out,
            &mut stdout,
            &mut stderr,
        );
        (
            code,
            String::from_utf8(stdout).unwrap(),
            String::from_utf8(stderr).unwrap(),
        )
    }

    #[test]
    fn short_type_name_drops_every_module_path() {
        assert_eq!(
            short_type_name(
                "xdk::api::response::types::ApiResponse<alloc::vec::Vec<xdk::api::response::types::Post>>"
            ),
            "ApiResponse<Vec<Post>>"
        );
        assert_eq!(short_type_name("Plain"), "Plain");
    }

    #[test]
    fn validates_a_post_envelope() {
        let v = serde_json::json!({
            "data": {"id": "1", "text": "hi"},
        });
        let (code, stdout, _) = run(&v, Some("post"), OutputFormat::Json);
        assert_eq!(code, 0);
        assert!(stdout.contains("\"valid\": true"), "got: {stdout}");
        assert!(stdout.contains("\"schema\": \"post\""), "got: {stdout}");
    }

    #[test]
    fn auto_detects_the_dm_send_confirmation_and_a_dm_event_apart() {
        let sent = serde_json::json!({
            "data": {"dm_conversation_id": "222-111", "dm_event_id": "1580705921830768647"},
        });
        let (code, stdout, _) = run(&sent, None, OutputFormat::Json);
        assert_eq!(code, 0);
        assert!(stdout.contains("\"schema\": \"dm\""), "got: {stdout}");

        let event = serde_json::json!({
            "data": {"id": "1", "event_type": "ParticipantsJoin", "participant_ids": ["2"]},
        });
        let (code, stdout, _) = run(&event, None, OutputFormat::Json);
        assert_eq!(code, 0);
        assert!(stdout.contains("\"schema\": \"dm-event\""), "got: {stdout}");
    }

    #[test]
    fn auto_detects_a_thread_document_by_its_orphans() {
        let thread = serde_json::json!({
            "data": [{"id": "1", "text": "root", "depth": 0}],
            "orphans": [],
            "meta": {
                "conversation_id": "1", "root_id": "1", "given_post_id": "1",
                "total_posts": 1, "pages_fetched": 1, "complete": true,
            },
        });
        let (code, stdout, _) = run(&thread, None, OutputFormat::Json);
        assert_eq!(code, 0, "got: {stdout}");
        assert!(stdout.contains("\"schema\": \"thread\""), "got: {stdout}");
    }

    #[test]
    fn auto_detects_the_media_alt_text_and_subtitles_results() {
        let alt_text = serde_json::json!({
            "data": {"id": "1", "associated_metadata": {"alt_text": {"text": "A dog"}}},
        });
        let (code, stdout, _) = run(&alt_text, None, OutputFormat::Json);
        assert_eq!(code, 0);
        assert!(stdout.contains("\"schema\": \"alt-text\""), "got: {stdout}");

        let subtitles = serde_json::json!({
            "data": {"id": "1", "media_category": "AmplifyVideo", "associated_subtitles": {}},
        });
        let (code, stdout, _) = run(&subtitles, None, OutputFormat::Json);
        assert_eq!(code, 0);
        assert!(
            stdout.contains("\"schema\": \"subtitles\""),
            "got: {stdout}"
        );
    }

    #[test]
    fn auto_detects_user_shape() {
        let v = serde_json::json!({
            "data": {"id": "1", "username": "elonmusk", "name": "Elon Musk"},
        });
        let (code, stdout, _) = run(&v, None, OutputFormat::Json);
        assert_eq!(code, 0);
        assert!(stdout.contains("\"schema\": \"user\""), "got: {stdout}");
    }

    #[test]
    fn validates_canonical_error_envelope() {
        let v = serde_json::json!({
            "status": "error",
            "reason": "auth-required",
            "exit_code": 2,
            "message": "no token",
        });
        let (code, stdout, _stderr) = run(&v, Some("envelope"), OutputFormat::Json);
        assert_eq!(code, 0);
        assert!(stdout.contains("\"valid\": true"), "got: {stdout}");
    }

    #[test]
    fn envelope_rejects_missing_required_field() {
        let v = serde_json::json!({
            "status": "error",
            "reason": "auth-required",
            "exit_code": 2,
            // missing `message`
        });
        let (code, _stdout, stderr) = run(&v, Some("envelope"), OutputFormat::Json);
        assert_eq!(code, 1);
        assert!(stderr.contains("missing required field"), "got: {stderr}");
    }

    #[test]
    fn detects_a_document_by_the_first_key_of_each_shape_it_holds() {
        use serde_json::json;
        let shapes = [
            (json!([{"text": "hi"}]), "posts"),
            (json!([]), "posts"),
            (json!([{"username": "jack"}]), "users"),
            (json!([{"name": "Jack"}]), "users"),
            (json!([{"event_type": "MessageCreate"}]), "dms"),
            (json!([{"id": "1"}]), SCHEMA_UNKNOWN),
            (json!({"status": "error", "reason": "x"}), "envelope"),
            (json!({"status": "ok"}), SCHEMA_UNKNOWN),
            (json!({"reason": "x"}), SCHEMA_UNKNOWN),
            (json!({"username": "jack"}), "user"),
            (json!({"name": "Jack"}), "user"),
            (json!({"project_cap": 1}), "usage"),
            (json!({"cap_reset_day": 1}), "usage"),
            (json!({"total_balance": 1}), "credits"),
            (json!({"free_balance": 1}), "credits"),
            (json!("text"), SCHEMA_UNKNOWN),
        ];

        for (document, schema) in shapes {
            assert_eq!(detect_schema(&document), schema, "{document}");
        }
    }

    #[test]
    fn an_envelope_status_must_be_one_the_envelope_declares() {
        let refusal = validate_envelope(&serde_json::json!({"status": "bogus"}))
            .expect_err("an undeclared status is refused");

        assert!(refusal.contains("must be one of"), "{refusal}");
        assert_eq!(
            validate_envelope(&serde_json::json!({"status": "ok"})),
            Ok(())
        );
    }
}
