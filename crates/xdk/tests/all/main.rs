//! xdk-rs's integration tests, one module per file, built as one binary. A test
//! that sets or removes a process variable goes in `tests/isolated/`.

#[path = "../common/mod.rs"]
mod common;
#[path = "../../codegen/vocabulary.rs"]
mod vocabulary;

mod api_tests;
mod article_blocks_tests;
mod async_context_tests;
mod auth_matrix_coverage;
mod auth_pending_tests;
mod auth_preflight_tests;
mod auth_tests;
mod broadcast_live_session_tests;
mod broadcast_update_tests;
mod build_info;
mod call_tests;
mod callback_tests;
mod chat_moderator_tests;
mod chat_mute_tests;
mod client_builder_tests;
mod config_tests;
mod debug_redaction_tests;
mod endpoint_decisions;
mod error_tests;
mod http_client_guard;
mod live_smoke;
mod media_metadata_tests;
mod media_upload_tests;
#[cfg(feature = "testing")]
mod mock_endpoint_coverage;
mod oauth1_request_tests;
mod oauth1_tests;
mod path_literal_guard;
mod post_clip_tests;
mod post_drafts_tests;
mod pricing_coverage;
mod pricing_estimate_tests;
mod pricing_loader_tests;
mod property_tests;
mod readme_landing_tests;
mod readme_stability_tests;
mod resolve_app_mut_tests;
mod saved_identity_tests;
mod sign_in_app_tests;
mod spec_bounds;
mod spec_scripts;
mod spec_types_validation;
mod spec_validation;
mod store_default_tests;
mod store_layout_tests;
mod store_owners_tests;
mod store_rehearsal_tests;
mod stream_source_tests;
mod thread_tests;
mod time_window_tests;
mod tls_backend;
mod unknown_app_tests;
mod url_authority_property_tests;
mod user_fields_tests;
mod vocabulary_event_guard;
mod vocabulary_table;
mod webhook_checkpoint_tests;
mod webhook_forward_tests;
mod webhook_receiver_tests;
mod webhooks_tests;
mod yaml_compat_tests;
