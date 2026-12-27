//! HTTP API router, strict request validation, and OpenAI-compatible error responses.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::{Instant, timeout_at};

use crate::config::Config;
use crate::pipeline::{PipelineError, ResponseFormat, synthesize_dialogue};
use crate::queue::{QueueError, SynthesisQueue};
use crate::splitter::{DialogueSegment, SplitOptions, build_dialogue_chunks};
use crate::voicevox::{VoicevoxClient, VoicevoxError};

const MAX_EXPLICIT_PAUSE_MS: u32 = 5_000;
const MIN_SPEED: f32 = 0.5;
const MAX_SPEED: f32 = 2.0;

/// Shared application state wired into Axum handlers.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub voicevox: Arc<VoicevoxClient>,
    pub queue: Arc<SynthesisQueue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DialogueRequest {
    segments: Vec<SegmentInput>,
    speed: Option<f32>,
    response_format: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SegmentInput {
    text: String,
    voice: Option<Value>,
    speed: Option<f32>,
    topic_break: Option<bool>,
    pause_after_ms: Option<u32>,
}

struct ApiError {
    status: StatusCode,
    error_type: &'static str,
    code: &'static str,
    message: String,
}

impl ApiError {
    fn new(
        status: StatusCode,
        error_type: &'static str,
        code: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            status,
            error_type,
            code,
            message: message.into(),
        }
    }

    fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            code,
            message,
        )
    }

    fn payload_too_large(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "invalid_request_error",
            code,
            message,
        )
    }

    fn upstream(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_GATEWAY, "upstream_error", code, message)
    }

    fn queue_full() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "server_error",
            "queue_full",
            "synthesis queue is full",
        )
    }

    fn timeout() -> Self {
        Self::new(
            StatusCode::GATEWAY_TIMEOUT,
            "server_error",
            "synthesis_timeout",
            "synthesis timed out",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = json!({
            "error": {
                "message": self.message,
                "type": self.error_type,
                "code": self.code,
            }
        });
        (
            self.status,
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            )],
            serde_json::to_vec(&body).unwrap_or_default(),
        )
            .into_response()
    }
}

fn resolve_voice(raw: Option<Value>, default_speaker: u32) -> Result<u32, ApiError> {
    let Some(val) = raw else {
        return Ok(default_speaker);
    };
    match val {
        Value::Null => Ok(default_speaker),
        Value::Number(num) => num
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| {
                ApiError::bad_request("invalid_voice", "voice must be a non-negative integer")
            }),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
                return Err(ApiError::bad_request(
                    "invalid_voice",
                    "voice string must contain only ASCII digits",
                ));
            }
            trimmed
                .parse::<u32>()
                .map_err(|_| ApiError::bad_request("invalid_voice", "voice ID out of range"))
        }
        _ => Err(ApiError::bad_request(
            "invalid_voice",
            "voice must be a non-negative integer or numeric string",
        )),
    }
}

fn validate_speed(speed: f32) -> Result<f32, ApiError> {
    if !speed.is_finite() || !(MIN_SPEED..=MAX_SPEED).contains(&speed) {
        return Err(ApiError::bad_request(
            "invalid_speed",
            "speed must be a finite number between 0.5 and 2.0",
        ));
    }
    Ok(speed)
}

fn parse_response_format(raw: Option<&str>) -> Result<ResponseFormat, ApiError> {
    let Some(fmt) = raw else {
        return Ok(ResponseFormat::Mp3);
    };
    match fmt.trim().to_ascii_lowercase().as_str() {
        "mp3" => Ok(ResponseFormat::Mp3),
        "wav" => Ok(ResponseFormat::Wav),
        _ => Err(ApiError::bad_request(
            "invalid_response_format",
            "response_format must be 'mp3' or 'wav'",
        )),
    }
}

fn validate_request(
    req: DialogueRequest,
    config: &Config,
) -> Result<(Vec<DialogueSegment>, ResponseFormat), ApiError> {
    if req.segments.is_empty() {
        return Err(ApiError::bad_request(
            "empty_segments",
            "segments must be a non-empty array",
        ));
    }
    if req.segments.len() > config.max_segments {
        return Err(ApiError::payload_too_large(
            "too_many_segments",
            format!("segments exceeds maximum count of {}", config.max_segments),
        ));
    }

    let default_speed = match req.speed {
        Some(speed) => validate_speed(speed)?,
        None => 1.0,
    };
    let response_format = parse_response_format(req.response_format.as_deref())?;

    let mut total_chars = 0usize;
    let mut segments = Vec::with_capacity(req.segments.len());

    for seg in req.segments {
        if seg.text.trim().is_empty() {
            return Err(ApiError::bad_request(
                "empty_text",
                "segment text must not be empty",
            ));
        }
        total_chars += seg.text.chars().count();
        if total_chars > config.max_input_chars {
            return Err(ApiError::payload_too_large(
                "input_too_long",
                format!(
                    "total text exceeds maximum length of {} characters",
                    config.max_input_chars
                ),
            ));
        }

        let voice = resolve_voice(seg.voice, config.default_speaker)?;
        let speed = match seg.speed {
            Some(speed) => validate_speed(speed)?,
            None => default_speed,
        };
        let topic_break = seg.topic_break.unwrap_or(false);
        if let Some(pause) = seg.pause_after_ms
            && pause > MAX_EXPLICIT_PAUSE_MS
        {
            return Err(ApiError::bad_request(
                "invalid_pause",
                format!("pause_after_ms must be between 0 and {MAX_EXPLICIT_PAUSE_MS}"),
            ));
        }

        segments.push(DialogueSegment {
            text: seg.text,
            voice,
            speed,
            topic_break,
            pause_after_ms: seg.pause_after_ms,
        });
    }

    Ok((segments, response_format))
}

fn map_voicevox_error(err: VoicevoxError) -> ApiError {
    match err {
        VoicevoxError::Timeout => ApiError::timeout(),
        VoicevoxError::UpstreamStatus { status, .. } => {
            ApiError::upstream("voicevox_error", format!("VOICEVOX returned HTTP {status}"))
        }
        VoicevoxError::UpstreamRequest(_) => {
            ApiError::upstream("voicevox_error", "VOICEVOX upstream request failed")
        }
        VoicevoxError::InvalidResponse(_) => {
            ApiError::upstream("voicevox_error", "invalid VOICEVOX response")
        }
    }
}

fn map_pipeline_error(err: PipelineError) -> ApiError {
    match err {
        PipelineError::Upstream(inner) => map_voicevox_error(inner),
        PipelineError::Wav(wav_err) => {
            ApiError::upstream("invalid_upstream_wav", wav_err.to_string())
        }
        PipelineError::Encode(enc_err) => ApiError::upstream("encode_error", enc_err.to_string()),
        PipelineError::EmptyChunks => ApiError::bad_request("empty_text", "no synthesis chunks"),
    }
}

async fn healthz() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )],
        r#"{"status":"ok"}"#,
    )
}

async fn list_voices(State(state): State<AppState>) -> Result<impl IntoResponse, ApiError> {
    let voices = state.voicevox.list_voices().await.map_err(|err| {
        tracing::warn!(
            error_kind = match &err {
                VoicevoxError::Timeout => "upstream_timeout",
                VoicevoxError::UpstreamStatus { .. } => "upstream_status",
                VoicevoxError::UpstreamRequest(_) => "upstream_request",
                VoicevoxError::InvalidResponse(_) => "upstream_invalid_response",
            },
            upstream_status = match &err {
                VoicevoxError::UpstreamStatus { status, .. } => Some(*status),
                _ => None,
            },
            "failed to list voices"
        );
        map_voicevox_error(err)
    })?;
    let body = serde_json::to_vec(&json!({ "voices": voices })).map_err(|err| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "server_error",
            "serialization_error",
            err.to_string(),
        )
    })?;
    Ok((
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )],
        body,
    ))
}

async fn dialogue(State(state): State<AppState>, body: Body) -> Result<Response, ApiError> {
    let started = Instant::now();
    let deadline = started + Duration::from_millis(state.config.synthesis_timeout_ms);
    let body_deadline =
        deadline.min(started + Duration::from_millis(state.config.request_timeout_ms));

    // Read up to max_body_bytes + 1 so payload overflow is unambiguously distinguished from I/O errors.
    let raw_bytes = timeout_at(
        body_deadline,
        to_bytes(body, state.config.max_body_bytes + 1),
    )
    .await
    .map_err(|_| ApiError::timeout())?
    .map_err(|err| {
        let msg = err.to_string();
        if msg.contains("length limit") {
            ApiError::payload_too_large(
                "body_too_large",
                format!("request body exceeds {} bytes", state.config.max_body_bytes),
            )
        } else {
            ApiError::bad_request(
                "invalid_body",
                format!("failed to read request body: {msg}"),
            )
        }
    })?;
    if raw_bytes.len() > state.config.max_body_bytes {
        return Err(ApiError::payload_too_large(
            "body_too_large",
            format!("request body exceeds {} bytes", state.config.max_body_bytes),
        ));
    }

    let parsed: DialogueRequest = serde_json::from_slice(&raw_bytes).map_err(|err| {
        ApiError::bad_request("invalid_json", format!("malformed request payload: {err}"))
    })?;
    let (segments, response_format) = validate_request(parsed, &state.config)?;
    let segment_count = segments.len();

    let chunks = build_dialogue_chunks(
        &segments,
        SplitOptions {
            max_chunk_chars: state.config.max_chunk_chars,
            sentence_pause_ms: state.config.sentence_pause_ms,
            paragraph_pause_ms: state.config.paragraph_pause_ms,
            speaker_change_pause_ms: state.config.speaker_change_pause_ms,
            topic_break_pause_ms: state.config.topic_break_pause_ms,
        },
    )
    .map_err(|err| ApiError::bad_request("invalid_text", err.to_string()))?;
    let chunk_count = chunks.len();

    // Holding `_permit` across the async call guarantees immediate release on timeout or client disconnect.
    let _permit = state
        .queue
        .acquire_until(deadline)
        .await
        .map_err(|err| match err {
            QueueError::Full => ApiError::queue_full(),
            QueueError::Timeout => ApiError::timeout(),
        })?;

    let audio = timeout_at(
        deadline,
        synthesize_dialogue(
            &chunks,
            response_format,
            &state.config,
            &state.voicevox,
            deadline,
        ),
    )
    .await
    .map_err(|_| ApiError::timeout())?
    .map_err(|err| {
        tracing::warn!(
            segment_count,
            chunk_count,
            format = response_format.content_type(),
            error_kind = err.log_kind(),
            upstream_status = err.upstream_status(),
            "dialogue synthesis failed"
        );
        map_pipeline_error(err)
    })?;
    if Instant::now() >= deadline {
        return Err(ApiError::timeout());
    }

    let content_length = audio.len();
    tracing::info!(
        segment_count,
        chunk_count,
        format = response_format.content_type(),
        bytes = content_length,
        elapsed_ms = started.elapsed().as_millis() as u64,
        "dialogue synthesis completed"
    );

    let response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, response_format.content_type())
        .header(header::CONTENT_LENGTH, content_length)
        .body(Body::from(audio))
        .map_err(|err| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "server_error",
                "response_build_error",
                err.to_string(),
            )
        })?;
    Ok(response)
}

async fn not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "not_found_error",
        "not_found",
        "Not found",
    )
}

/// Builds the unaliased v0.1 HTTP API router (`GET /healthz`, `GET /v1/voices`, `POST /v1/audio/dialogue`).
pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/v1/voices", get(list_voices))
        .route("/v1/audio/dialogue", post(dialogue))
        .fallback(not_found)
        .with_state(state)
}
