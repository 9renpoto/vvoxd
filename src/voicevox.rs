//! Async HTTP client for VOICEVOX-compatible engines.

use std::fmt;
use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::time::{Instant, sleep, timeout_at};

/// Flattened voice entry returned by `GET /v1/voices`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceInfo {
    pub id: u32,
    pub speaker: String,
    pub style: String,
    pub name: String,
    pub speaker_uuid: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub style_type: Option<String>,
}

/// Errors produced when calling upstream VOICEVOX endpoints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoicevoxError {
    /// Per-call or request-wide deadline elapsed.
    Timeout,
    /// Upstream returned a non-2xx HTTP status.
    UpstreamStatus { status: u16, message: String },
    /// Network or transport error.
    UpstreamRequest(String),
    /// Upstream returned malformed JSON or unexpected payload shape.
    InvalidResponse(String),
}

impl fmt::Display for VoicevoxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout => write!(f, "VOICEVOX request timed out"),
            Self::UpstreamStatus { status, message } => {
                write!(f, "VOICEVOX returned HTTP {status}: {message}")
            }
            Self::UpstreamRequest(msg) => write!(f, "VOICEVOX request failed: {msg}"),
            Self::InvalidResponse(msg) => write!(f, "invalid VOICEVOX response: {msg}"),
        }
    }
}

impl std::error::Error for VoicevoxError {}

impl VoicevoxError {
    fn is_retryable(&self) -> bool {
        match self {
            Self::Timeout | Self::UpstreamRequest(_) => true,
            Self::UpstreamStatus { status, .. } => *status >= 500,
            Self::InvalidResponse(_) => false,
        }
    }
}

#[derive(Deserialize)]
struct RawSpeaker {
    name: String,
    speaker_uuid: String,
    styles: Vec<RawStyle>,
}

#[derive(Deserialize)]
struct RawStyle {
    name: String,
    id: u32,
    #[serde(rename = "type")]
    style_type: Option<String>,
}

/// HTTP client configured with base URL, timeouts, and retry policy.
#[derive(Clone)]
pub struct VoicevoxClient {
    http: Client,
    base_url: String,
    request_timeout: Duration,
    max_retries: usize,
    retry_delay: Duration,
}

impl VoicevoxClient {
    /// Constructs a new client targeting a VOICEVOX-compatible base URL.
    pub fn new(
        base_url: impl Into<String>,
        request_timeout: Duration,
        max_retries: usize,
        retry_delay: Duration,
    ) -> Result<Self, VoicevoxError> {
        let http = Client::builder()
            .build()
            .map_err(|err| VoicevoxError::UpstreamRequest(err.to_string()))?;
        let base_url = base_url.into().trim_end_matches('/').to_string();
        Ok(Self {
            http,
            base_url,
            request_timeout,
            max_retries,
            retry_delay,
        })
    }

    fn effective_timeout(&self, deadline: Instant) -> Result<Duration, VoicevoxError> {
        let now = Instant::now();
        if deadline <= now {
            return Err(VoicevoxError::Timeout);
        }
        Ok(self.request_timeout.min(deadline - now))
    }

    fn backoff_delay(&self, attempt: usize) -> Duration {
        let multiplier = 1u32.checked_shl(attempt as u32).unwrap_or(u32::MAX);
        self.retry_delay.saturating_mul(multiplier)
    }

    async fn wait_before_retry(
        &self,
        attempt: usize,
        deadline: Instant,
    ) -> Result<(), VoicevoxError> {
        let delay = self.backoff_delay(attempt);
        if delay.is_zero() {
            return if Instant::now() < deadline {
                Ok(())
            } else {
                Err(VoicevoxError::Timeout)
            };
        }
        let now = Instant::now();
        if deadline <= now {
            return Err(VoicevoxError::Timeout);
        }
        let remaining = deadline - now;
        if delay >= remaining {
            return Err(VoicevoxError::Timeout);
        }
        sleep(delay).await;
        Ok(())
    }

    async fn list_voices_once(&self, deadline: Instant) -> Result<Vec<VoiceInfo>, VoicevoxError> {
        let timeout = self.effective_timeout(deadline)?;
        let url = format!("{}/speakers", self.base_url);
        let resp = self
            .http
            .get(&url)
            .timeout(timeout)
            .send()
            .await
            .map_err(map_reqwest_err)?;

        let status = resp.status();
        if !status.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            return Err(VoicevoxError::UpstreamStatus {
                status: status.as_u16(),
                message: msg,
            });
        }

        let body_bytes = timeout_at(deadline, resp.bytes())
            .await
            .map_err(|_| VoicevoxError::Timeout)?
            .map_err(map_reqwest_err)?;
        let speakers: Vec<RawSpeaker> = serde_json::from_slice(&body_bytes)
            .map_err(|err| VoicevoxError::InvalidResponse(err.to_string()))?;

        let mut voices = Vec::new();
        for speaker in speakers {
            for style in speaker.styles {
                let name = format!("{} ({})", speaker.name, style.name);
                voices.push(VoiceInfo {
                    id: style.id,
                    speaker: speaker.name.clone(),
                    style: style.name,
                    name,
                    speaker_uuid: speaker.speaker_uuid.clone(),
                    style_type: style.style_type,
                });
            }
        }
        Ok(voices)
    }

    /// Fetches `/speakers` and returns a flattened list of selectable voices.
    pub async fn list_voices(&self) -> Result<Vec<VoiceInfo>, VoicevoxError> {
        let backoff_budget = (0..self.max_retries).fold(Duration::ZERO, |acc, attempt| {
            acc.saturating_add(self.backoff_delay(attempt))
        });
        // Add a small scheduling margin so the final retry is not starved by timer jitter.
        let deadline = Instant::now()
            + self
                .request_timeout
                .saturating_mul(self.max_retries.saturating_add(1) as u32)
                .saturating_add(backoff_budget)
                .saturating_add(Duration::from_millis(10));
        let mut last_err = VoicevoxError::Timeout;
        for attempt in 0..=self.max_retries {
            match self.list_voices_once(deadline).await {
                Ok(voices) => return Ok(voices),
                Err(err) => {
                    let retryable = err.is_retryable();
                    last_err = err;
                    if !retryable || attempt == self.max_retries {
                        return Err(last_err);
                    }
                    self.wait_before_retry(attempt, deadline).await?;
                }
            }
        }
        Err(last_err)
    }

    async fn synthesize_chunk_once(
        &self,
        text: &str,
        voice: u32,
        speed: f32,
        deadline: Instant,
    ) -> Result<Vec<u8>, VoicevoxError> {
        let query_timeout = self.effective_timeout(deadline)?;
        let speaker_str = voice.to_string();
        let query_url = format!("{}/audio_query", self.base_url);
        let query_resp = self
            .http
            .post(&query_url)
            .query(&[("text", text), ("speaker", speaker_str.as_str())])
            .timeout(query_timeout)
            .send()
            .await
            .map_err(map_reqwest_err)?;

        let status = query_resp.status();
        if !status.is_success() {
            let msg = query_resp.text().await.unwrap_or_default();
            return Err(VoicevoxError::UpstreamStatus {
                status: status.as_u16(),
                message: msg,
            });
        }

        let query_bytes = timeout_at(deadline, query_resp.bytes())
            .await
            .map_err(|_| VoicevoxError::Timeout)?
            .map_err(map_reqwest_err)?;
        let mut query_json: Value = serde_json::from_slice(&query_bytes)
            .map_err(|err| VoicevoxError::InvalidResponse(err.to_string()))?;

        let obj = query_json.as_object_mut().ok_or_else(|| {
            VoicevoxError::InvalidResponse("audio_query must return a JSON object".into())
        })?;
        let speed_num = serde_json::Number::from_f64(f64::from(speed))
            .ok_or_else(|| VoicevoxError::InvalidResponse("speed must be finite".into()))?;
        obj.insert("speedScale".to_string(), Value::Number(speed_num));

        let synth_timeout = self.effective_timeout(deadline)?;
        let synth_url = format!("{}/synthesis", self.base_url);
        let synth_resp = self
            .http
            .post(&synth_url)
            .query(&[("speaker", speaker_str.as_str())])
            .json(&query_json)
            .timeout(synth_timeout)
            .send()
            .await
            .map_err(map_reqwest_err)?;

        let status = synth_resp.status();
        if !status.is_success() {
            let msg = synth_resp.text().await.unwrap_or_default();
            return Err(VoicevoxError::UpstreamStatus {
                status: status.as_u16(),
                message: msg,
            });
        }

        let bytes = timeout_at(deadline, synth_resp.bytes())
            .await
            .map_err(|_| VoicevoxError::Timeout)?
            .map_err(map_reqwest_err)?;

        Ok(bytes.to_vec())
    }

    /// Synthesizes a single text chunk via `/audio_query` and `/synthesis`, overriding `speedScale`.
    pub async fn synthesize_chunk(
        &self,
        text: &str,
        voice: u32,
        speed: f32,
        deadline: Instant,
    ) -> Result<Vec<u8>, VoicevoxError> {
        let mut last_err = VoicevoxError::Timeout;
        for attempt in 0..=self.max_retries {
            match self
                .synthesize_chunk_once(text, voice, speed, deadline)
                .await
            {
                Ok(wav) => return Ok(wav),
                Err(err) => {
                    let retryable = err.is_retryable();
                    last_err = err;
                    if !retryable || attempt == self.max_retries {
                        return Err(last_err);
                    }
                    self.wait_before_retry(attempt, deadline).await?;
                }
            }
        }
        Err(last_err)
    }
}

fn map_reqwest_err(err: reqwest::Error) -> VoicevoxError {
    if err.is_timeout() {
        VoicevoxError::Timeout
    } else {
        // Strip the request URL so query parameters such as synthesis text never leak into errors or logs.
        VoicevoxError::UpstreamRequest(err.without_url().to_string())
    }
}
