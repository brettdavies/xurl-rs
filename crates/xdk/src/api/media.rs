/// Chunked media upload — INIT -> APPEND -> FINALIZE -> STATUS.
///
/// Mirrors the Go `MediaUploader` with three-phase upload, 4MB chunks,
/// and status polling with backoff.
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use super::auth_matrix::Endpoint;
use super::auth_matrix::endpoints::{
    MEDIA_UPLOAD, MEDIA_UPLOAD_APPEND, MEDIA_UPLOAD_FINALIZE, MEDIA_UPLOAD_INITIALIZE,
    MEDIA_UPLOAD_STATUS,
};
use super::request::{AuthPreflight, Client, MultipartOptions, RequestOptions, RequestTarget};
use super::response::types::{ApiResponse, MediaUploadResponse, deserialize_response};
use crate::error::{Error, Result};

/// The bytes one APPEND request carries at most.
pub(super) const CHUNK_SIZE: usize = 4 * 1024 * 1024;

/// Base path for the X API media upload endpoint family.
pub const MEDIA_ENDPOINT: &str = MEDIA_UPLOAD.path;

/// Target of the upload's progress events: `INFO` for each phase's status
/// line and `DEBUG` for per-chunk and per-poll progress.
pub const MEDIA_TARGET: &str = "xdk::media";

/// How long a wait on media processing runs when the caller names no
/// deadline.
///
/// X sets no cap on processing time, so a wait without a deadline can poll a
/// stuck job, one paid status call a second, for as long as the caller lives.
/// Sixty seconds covers an ordinary video and returns inside an agent's
/// default tool-call budget. X keeps a media id valid for 24 hours, so a
/// longer job is resumed rather than lost: wait on the same id again, as
/// `xr media status <id> --wait=<secs>` does.
pub const DEFAULT_PROCESSING_WAIT: Duration = Duration::from_secs(60);

/// What a completed upload returned, phase by phase.
#[derive(Debug)]
pub struct MediaUploadOutcome {
    /// The INIT response, carrying the media id the later phases used.
    pub init: ApiResponse<MediaUploadResponse>,
    /// The FINALIZE response.
    pub finalize: ApiResponse<MediaUploadResponse>,
    /// The outcome of waiting for processing: `None` when the caller did not
    /// wait, `Some(Ok)` with the final STATUS response, `Some(Err)` when
    /// processing failed or timed out after the upload itself completed. The
    /// media id in [`Self::init`] is valid in every case.
    pub processing: Option<Result<ApiResponse<MediaUploadResponse>>>,
}

impl MediaUploadOutcome {
    /// The media id the upload produced, valid whether or not processing
    /// was awaited.
    #[must_use]
    pub fn media_id(&self) -> &str {
        &self.init.data.id
    }

    /// The upload's answer as one response: FINALIZE's, carrying the final
    /// processing state when a wait completed.
    ///
    /// With the final STATUS response in [`Self::processing`], its
    /// `processing_info` replaces FINALIZE's, and clears it when the status
    /// has none: X drops the field from media it has finished with, which
    /// leaves FINALIZE's pending state stale. Any other field only the
    /// status carried is added. Without a completed wait this is FINALIZE's
    /// response unchanged.
    #[must_use]
    pub fn response(&self) -> ApiResponse<MediaUploadResponse> {
        let mut response = self.finalize.clone();
        if let Some(Ok(status)) = &self.processing {
            let data = &mut response.data;
            data.processing_info
                .clone_from(&status.data.processing_info);
            if data.media_key.is_none() {
                data.media_key.clone_from(&status.data.media_key);
            }
            if data.expires_after_secs.is_none() {
                data.expires_after_secs = status.data.expires_after_secs;
            }
            for (key, value) in &status.data.extra {
                data.extra
                    .entry(key.clone())
                    .or_insert_with(|| value.clone());
            }
        }
        response
    }
}

/// The size of the file an upload sends, which has to be a regular file.
pub(super) fn upload_file_size(file_path: &str) -> Result<u64> {
    let metadata = std::fs::metadata(file_path)
        .map_err(|e| Error::io(format!("error accessing file: {e}")).with_source(e))?;
    if !metadata.is_file() {
        return Err(Error::io(format!("{file_path} is not a regular file")));
    }
    Ok(metadata.len())
}

/// Checks what a media upload can be checked for without sending it: that
/// `file_path` is a file an upload can read, and that every request of an
/// upload finds a credential, INIT through FINALIZE, and the status read
/// too when the upload `waits` on processing. Reports that credential.
///
/// # Errors
///
/// [`Error::Io`] for a path that is not a readable regular file, and what
/// [`Client::auth_preflight`] returns for the first request that finds no
/// credential.
#[doc(hidden)]
pub async fn media_upload_preflight(
    file_path: &str,
    auth_type: &str,
    username: &str,
    headers: &[String],
    waits: bool,
    client: &Client,
) -> Result<Option<AuthPreflight>> {
    upload_file_size(file_path)?;
    let mut phases = vec![
        MEDIA_UPLOAD_INITIALIZE,
        MEDIA_UPLOAD_APPEND,
        MEDIA_UPLOAD_FINALIZE,
    ];
    if waits {
        phases.push(MEDIA_UPLOAD_STATUS);
    }
    let mut found = None;
    for phase in phases {
        found = phase_auth_preflight(phase, auth_type, username, headers, client).await?;
    }
    Ok(found)
}

/// Reports the credential a media status read would be sent with. Nothing
/// is sent.
///
/// # Errors
///
/// What [`Client::auth_preflight`] returns.
#[doc(hidden)]
pub async fn media_status_auth_preflight(
    auth_type: &str,
    username: &str,
    headers: &[String],
    client: &Client,
) -> Result<Option<AuthPreflight>> {
    phase_auth_preflight(MEDIA_UPLOAD_STATUS, auth_type, username, headers, client).await
}

/// The preflight of one media request. Scheme selection reads the method
/// and the path template, so the upload id a path carries is a stand-in.
async fn phase_auth_preflight(
    phase: Endpoint,
    auth_type: &str,
    username: &str,
    headers: &[String],
    client: &Client,
) -> Result<Option<AuthPreflight>> {
    let path_params = if phase.path.contains("{id}") {
        HashMap::from([("id".to_string(), "0".to_string())])
    } else {
        HashMap::new()
    };
    let options = RequestOptions {
        method: phase.method.to_string(),
        target: RequestTarget::Template {
            path: phase.path.to_string(),
            path_params,
            query: Vec::new(),
        },
        headers: headers.to_vec(),
        auth_type: auth_type.to_string(),
        username: username.to_string(),
        ..Default::default()
    };
    client.auth_preflight(&options).await
}

/// Handles the full media upload lifecycle.
///
/// `wait_for_processing` is the deadline processing is awaited to, for a
/// video and for any upload whose FINALIZE answer reports processing still
/// under way; `None` returns after FINALIZE.
///
/// # Errors
///
/// Returns an error if the file cannot be read or any upload phase (INIT,
/// APPEND, FINALIZE) fails. A processing failure or timeout after FINALIZE is
/// reported in [`MediaUploadOutcome::processing`], not here.
#[doc(hidden)]
#[expect(
    clippy::too_many_arguments,
    reason = "doc-hidden plumbing that `xr media upload` passes each of its inputs through"
)]
pub async fn execute_media_upload(
    file_path: &str,
    media_type: &str,
    media_category: &str,
    auth_type: &str,
    username: &str,
    trace: bool,
    wait_for_processing: Option<Duration>,
    headers: &[String],
    client: &Client,
) -> Result<MediaUploadOutcome> {
    let file_size = upload_file_size(file_path)?;

    let base_opts = RequestOptions {
        auth_type: auth_type.to_string(),
        username: username.to_string(),
        trace,
        headers: headers.to_vec(),
        ..Default::default()
    };

    // INIT
    tracing::info!(target: MEDIA_TARGET, "Initializing media upload...");

    let init_body = serde_json::json!({
        "total_bytes": file_size,
        "media_type": media_type,
        "media_category": media_category,
    });

    let mut init_opts = base_opts.clone();
    init_opts.method = MEDIA_UPLOAD_INITIALIZE.method.to_string();
    init_opts.target = RequestTarget::Template {
        path: MEDIA_UPLOAD_INITIALIZE.path.to_string(),
        path_params: HashMap::new(),
        query: Vec::new(),
    };
    init_opts.data = init_body.to_string();

    let init_response: ApiResponse<MediaUploadResponse> =
        deserialize_response(client.send_request(&init_opts).await?)?;
    let media_id = init_response.data.id.clone();
    if media_id.is_empty() {
        return Err(Error::json("failed to parse media ID from init response"));
    }

    // APPEND — upload in 4MB chunks
    upload_chunks(file_path, &media_id, &base_opts, file_size, client).await?;

    // FINALIZE
    tracing::info!(target: MEDIA_TARGET, "Finalizing media upload...");

    let mut finalize_opts = base_opts.clone();
    finalize_opts.method = MEDIA_UPLOAD_FINALIZE.method.to_string();
    finalize_opts.target = RequestTarget::Template {
        path: MEDIA_UPLOAD_FINALIZE.path.to_string(),
        path_params: HashMap::from([("id".to_string(), media_id.clone())]),
        query: Vec::new(),
    };
    finalize_opts.data.clear();

    let finalize_response: ApiResponse<MediaUploadResponse> =
        deserialize_response(client.send_request(&finalize_opts).await?)?;

    let processing = match wait_for_processing {
        Some(deadline) if needs_processing(media_category, &finalize_response.data) => {
            tracing::info!(target: MEDIA_TARGET, "Waiting for media processing to complete...");
            Some(wait_for_media_processing(&media_id, &base_opts, client, deadline).await)
        }
        _ => None,
    };

    Ok(MediaUploadOutcome {
        init: init_response,
        finalize: finalize_response,
        processing,
    })
}

/// Whether X still has work to do on an upload after FINALIZE.
///
/// A video category always does. For anything else X says so itself: its
/// FINALIZE answer carries a `processing_info` that has not reached a final
/// state, which is how an animated GIF reports. An answer with none, or with
/// one already final, is media ready to use.
fn needs_processing(media_category: &str, finalize: &MediaUploadResponse) -> bool {
    media_category.contains("video")
        || finalize
            .processing_info
            .as_ref()
            .is_some_and(|info| !matches!(info.state.as_str(), "succeeded" | "failed"))
}

/// Uploads file data in 4 MB chunks via APPEND requests: exactly the
/// `file_size` bytes INIT declared, since FINALIZE asks X to assemble that
/// many.
async fn upload_chunks(
    file_path: &str,
    media_id: &str,
    base_opts: &RequestOptions,
    file_size: u64,
    client: &Client,
) -> Result<()> {
    tracing::info!(target: MEDIA_TARGET, "Uploading media in chunks...");

    let mut file = std::fs::File::open(file_path)?;
    let chunk_size = CHUNK_SIZE;
    let mut buffer = vec![0u8; chunk_size];
    let mut segment_index = 0;
    let mut bytes_uploaded: u64 = 0;
    let changed_size = || {
        Error::io(format!(
            "{file_path} changed size while it was uploading; INIT declared {file_size} bytes"
        ))
    };

    while bytes_uploaded < file_size {
        let left = usize::try_from(file_size - bytes_uploaded).unwrap_or(chunk_size);
        let bytes_read = file.read(&mut buffer[..left.min(chunk_size)])?;
        if bytes_read == 0 {
            return Err(changed_size());
        }

        let file_name = Path::new(file_path)
            .file_name()
            .map_or_else(|| "file".to_string(), |n| n.to_string_lossy().to_string());

        let mut form_fields = HashMap::new();
        form_fields.insert("segment_index".to_string(), segment_index.to_string());

        let multipart_opts = MultipartOptions {
            request: RequestOptions {
                method: MEDIA_UPLOAD_APPEND.method.to_string(),
                target: RequestTarget::Template {
                    path: MEDIA_UPLOAD_APPEND.path.to_string(),
                    path_params: HashMap::from([("id".to_string(), media_id.to_string())]),
                    query: Vec::new(),
                },
                headers: base_opts.headers.clone(),
                auth_type: base_opts.auth_type.clone(),
                username: base_opts.username.clone(),
                trace: base_opts.trace,
                ..Default::default()
            },
            form_fields,
            file_field: "media".to_string(),
            file_path: String::new(),
            file_name,
            file_data: buffer[..bytes_read].to_vec(),
        };

        client.send_multipart_request(&multipart_opts).await?;

        bytes_uploaded += bytes_read as u64;
        segment_index += 1;

        let pct = (bytes_uploaded as f64 / file_size as f64) * 100.0;
        tracing::debug!(
            target: MEDIA_TARGET,
            "Uploaded {bytes_uploaded} of {file_size} bytes ({pct:.2}%)"
        );
    }
    if file.read(&mut [0u8; 1])? != 0 {
        return Err(changed_size());
    }

    tracing::info!(target: MEDIA_TARGET, "Upload complete!");
    Ok(())
}

/// Reads a media upload's status, or waits on its processing.
///
/// `wait` is the deadline to wait to, [`DEFAULT_PROCESSING_WAIT`] being the
/// usual one; `None` reads the status once. A wait ends when the status
/// carries no processing information, when processing succeeds or fails, or
/// when the next check would fall past the deadline.
///
/// # Errors
///
/// Returns an error if a status request fails, [`Error::Validation`] if
/// processing failed, and [`Error::ProcessingTimeout`] if the deadline
/// passed with the job still running.
pub async fn execute_media_status(
    media_id: &str,
    auth_type: &str,
    username: &str,
    wait: Option<Duration>,
    trace: bool,
    headers: &[String],
    client: &Client,
) -> Result<ApiResponse<MediaUploadResponse>> {
    let base_opts = RequestOptions {
        auth_type: auth_type.to_string(),
        username: username.to_string(),
        trace,
        headers: headers.to_vec(),
        ..Default::default()
    };

    match wait {
        Some(deadline) => wait_for_media_processing(media_id, &base_opts, client, deadline).await,
        None => check_media_status(media_id, &base_opts, client).await,
    }
}

/// Checks media upload status.
async fn check_media_status(
    media_id: &str,
    base_opts: &RequestOptions,
    client: &Client,
) -> Result<ApiResponse<MediaUploadResponse>> {
    let mut opts = base_opts.clone();
    opts.method = MEDIA_UPLOAD_STATUS.method.to_string();
    opts.target = RequestTarget::Template {
        path: MEDIA_UPLOAD_STATUS.path.to_string(),
        path_params: HashMap::new(),
        query: vec![
            ("command".to_string(), "STATUS".to_string()),
            ("media_id".to_string(), media_id.to_string()),
        ],
    };
    opts.data.clear();

    deserialize_response(client.send_request(&opts).await?)
}

/// Polls media processing status until it finishes or `deadline` passes.
///
/// A status with no `processing_info` is a finished one: X attaches it only
/// while there is processing to report, so an image, or a video already
/// done, has nothing to wait for. The wait stops before a sleep that would
/// carry it past the deadline, so it never overruns by a whole interval.
async fn wait_for_media_processing(
    media_id: &str,
    base_opts: &RequestOptions,
    client: &Client,
    deadline: Duration,
) -> Result<ApiResponse<MediaUploadResponse>> {
    let started = tokio::time::Instant::now();
    loop {
        let response = check_media_status(media_id, base_opts, client).await?;

        let Some(info) = response.data.processing_info.as_ref() else {
            return Ok(response);
        };
        match info.state.as_str() {
            "succeeded" => {
                tracing::info!(target: MEDIA_TARGET, "Media processing complete!");
                return Ok(response);
            }
            "failed" => {
                return Err(Error::MediaProcessingFailed {
                    media_id: media_id.to_string(),
                    detail: failure_detail(info.error.as_ref()),
                });
            }
            _ => {}
        }

        let check_after = Duration::from_secs(info.check_after_secs.unwrap_or(1).max(1));
        if started.elapsed() + check_after > deadline {
            return Err(Error::ProcessingTimeout {
                media_id: media_id.to_string(),
                waited: deadline,
            });
        }

        let pct = info.progress_percent.unwrap_or(0);
        tracing::debug!(
            target: MEDIA_TARGET,
            "Media processing in progress ({pct}%), checking again in {} seconds...",
            check_after.as_secs()
        );

        tokio::time::sleep(check_after).await;
    }
}

/// What X said about a failed processing job: the error's `message` when it
/// has one, its JSON otherwise.
fn failure_detail(error: Option<&serde_json::Value>) -> String {
    match error {
        Some(error) => error
            .get("message")
            .and_then(serde_json::Value::as_str)
            .map_or_else(|| error.to_string(), str::to_string),
        None => "X gave no detail".to_string(),
    }
}

/// Handles a media append request with a file (raw mode).
///
/// # Errors
///
/// Returns an error if the `media_id` is missing, the file cannot be read,
/// or the multipart request fails.
pub async fn handle_media_append_request(
    options: &RequestOptions,
    media_file: &str,
    client: &Client,
) -> Result<serde_json::Value> {
    // Raw mode is the only caller — its target is a `RawUrl` carrying
    // the user-supplied URL with the media_id embedded in the path.
    // Template targets reach this function only via misuse; their `{id}`
    // segment would silently propagate as the media_id, so we reject
    // explicitly with the path template named in the error.
    let url_for_id = match &options.target {
        RequestTarget::RawUrl(u) => u.clone(),
        RequestTarget::Template { path, .. } => {
            return Err(Error::Internal(format!(
                "handle_media_append_request requires a RawUrl target; got Template {{ path: {path:?} }} — call this only from the raw-mode path"
            )));
        }
    };
    let media_id = extract_media_id(&url_for_id);
    if media_id.is_empty() {
        return Err(Error::validation("missing-media-id"));
    }

    let segment_index = if options.data.is_empty() {
        "0".to_string()
    } else {
        extract_segment_index(&options.data)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "0".to_string())
    };

    let file_name = Path::new(media_file)
        .file_name()
        .map_or_else(|| "file".to_string(), |n| n.to_string_lossy().to_string());

    let mut form_fields = HashMap::new();
    form_fields.insert("segment_index".to_string(), segment_index);

    let multipart_opts = MultipartOptions {
        request: options.clone(),
        form_fields,
        file_field: "media".to_string(),
        file_path: media_file.to_string(),
        file_name,
        file_data: Vec::new(),
    };

    client.send_multipart_request(&multipart_opts).await
}

/// Extracts `media_id` from a URL.
#[must_use]
pub fn extract_media_id(url: &str) -> String {
    if url.is_empty() || !url.contains(MEDIA_ENDPOINT) {
        return String::new();
    }

    if url.ends_with(MEDIA_UPLOAD_INITIALIZE.path) {
        return String::new();
    }

    if let Some(rest) = url
        .split(MEDIA_ENDPOINT)
        .nth(1)
        .and_then(|rest| rest.strip_prefix('/'))
    {
        for suffix in &["/append", "/finalize"] {
            if let Some(idx) = rest.find(suffix) {
                return rest[..idx].to_string();
            }
        }
    }

    if let Some(query) = url.split('?').nth(1) {
        for param in query.split('&') {
            if let Some(value) = param.strip_prefix("media_id=") {
                return value.to_string();
            }
        }
    }

    String::new()
}

/// Extracts `segment_index` from a JSON data string.
#[must_use]
pub fn extract_segment_index(data: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(data).ok()?;
    json.get("segment_index").and_then(|v| {
        v.as_str()
            .map(std::string::ToString::to_string)
            .or_else(|| Some(v.to_string()))
    })
}

/// Checks if the request is a media append request.
#[must_use]
pub fn is_media_append_request(url: &str, media_file: &str) -> bool {
    url.contains(MEDIA_ENDPOINT) && url.contains("append") && !media_file.is_empty()
}
