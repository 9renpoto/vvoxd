//! Incremental synthesis pipeline producing CBR MP3 or mono 16-bit PCM WAV output.

use std::fmt;

use tokio::time::Instant;

use crate::config::Config;
use crate::encoder::{EncodeError, Mp3Config, Mp3StreamEncoder, new_mp3_encoder};
use crate::splitter::SynthesisChunk;
use crate::voicevox::{VoicevoxClient, VoicevoxError};
use crate::wav::{
    WavBuilder, WavError, parse_mono_pcm16_wav, silence_pcm16, validate_consistent_sample_rate,
};

/// Output container format requested by the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseFormat {
    Mp3,
    Wav,
}

impl ResponseFormat {
    /// Returns the HTTP `Content-Type` header value.
    pub fn content_type(self) -> &'static str {
        match self {
            Self::Mp3 => "audio/mpeg",
            Self::Wav => "audio/wav",
        }
    }
}

/// Errors produced while synthesizing and encoding dialogue chunks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineError {
    Upstream(VoicevoxError),
    Wav(WavError),
    Encode(EncodeError),
    EmptyChunks,
}

impl fmt::Display for PipelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Upstream(err) => write!(f, "{err}"),
            Self::Wav(err) => write!(f, "{err}"),
            Self::Encode(err) => write!(f, "{err}"),
            Self::EmptyChunks => write!(f, "no synthesis chunks produced"),
        }
    }
}

impl std::error::Error for PipelineError {}

impl PipelineError {
    /// Returns a sanitized error category suitable for structured logs without URLs or response bodies.
    pub fn log_kind(&self) -> &'static str {
        match self {
            Self::Upstream(VoicevoxError::Timeout) => "upstream_timeout",
            Self::Upstream(VoicevoxError::UpstreamStatus { .. }) => "upstream_status",
            Self::Upstream(VoicevoxError::UpstreamRequest(_)) => "upstream_request",
            Self::Upstream(VoicevoxError::InvalidResponse(_)) => "upstream_invalid_response",
            Self::Wav(_) => "invalid_upstream_wav",
            Self::Encode(_) => "encode_error",
            Self::EmptyChunks => "empty_chunks",
        }
    }

    /// Returns the upstream HTTP status code when the failure came from a non-2xx upstream response.
    pub fn upstream_status(&self) -> Option<u16> {
        match self {
            Self::Upstream(VoicevoxError::UpstreamStatus { status, .. }) => Some(*status),
            _ => None,
        }
    }
}

enum AudioSink {
    Mp3 {
        encoder: Box<dyn Mp3StreamEncoder>,
        out: Vec<u8>,
    },
    Wav(WavBuilder),
}

impl AudioSink {
    fn new(
        format: ResponseFormat,
        sample_rate: u32,
        mp3_bitrate_kbps: u32,
    ) -> Result<Self, PipelineError> {
        match format {
            ResponseFormat::Mp3 => {
                let encoder = new_mp3_encoder(Mp3Config {
                    sample_rate,
                    bitrate_kbps: mp3_bitrate_kbps,
                })
                .map_err(PipelineError::Encode)?;
                Ok(Self::Mp3 {
                    encoder,
                    out: Vec::new(),
                })
            }
            ResponseFormat::Wav => Ok(Self::Wav(WavBuilder::new(sample_rate))),
        }
    }

    fn push_pcm(&mut self, samples: &[i16]) -> Result<(), PipelineError> {
        match self {
            Self::Mp3 { encoder, out } => encoder
                .push_pcm(samples, out)
                .map_err(PipelineError::Encode),
            Self::Wav(builder) => {
                builder.push_pcm(samples);
                Ok(())
            }
        }
    }

    fn finish(self) -> Result<Vec<u8>, PipelineError> {
        match self {
            Self::Mp3 { encoder, mut out } => {
                encoder.finish(&mut out).map_err(PipelineError::Encode)?;
                Ok(out)
            }
            Self::Wav(builder) => builder.finish().map_err(PipelineError::Wav),
        }
    }
}

/// Number of mono PCM samples processed per encoding slice (8 MPEG-2 frames at 24 kHz).
const ENCODE_SLICE_SAMPLES: usize = 4_608;

fn check_deadline(deadline: Instant) -> Result<(), PipelineError> {
    if Instant::now() >= deadline {
        Err(PipelineError::Upstream(VoicevoxError::Timeout))
    } else {
        Ok(())
    }
}

async fn push_pcm_bounded(
    sink: &mut AudioSink,
    pcm: &[i16],
    deadline: Instant,
) -> Result<(), PipelineError> {
    for slice in pcm.chunks(ENCODE_SLICE_SAMPLES) {
        check_deadline(deadline)?;
        sink.push_pcm(slice)?;
        tokio::task::yield_now().await;
    }
    Ok(())
}

/// Synthesizes chunks sequentially and encodes PCM and trailing silence incrementally.
pub async fn synthesize_dialogue(
    chunks: &[SynthesisChunk],
    format: ResponseFormat,
    config: &Config,
    client: &VoicevoxClient,
    deadline: Instant,
) -> Result<Vec<u8>, PipelineError> {
    if chunks.is_empty() {
        return Err(PipelineError::EmptyChunks);
    }

    let mut locked_rate: Option<u32> = None;
    let mut sink: Option<AudioSink> = None;

    for chunk in chunks {
        let wav_bytes = client
            .synthesize_chunk(&chunk.text, chunk.voice, chunk.speed, deadline)
            .await
            .map_err(PipelineError::Upstream)?;
        check_deadline(deadline)?;

        let (fmt, pcm) = parse_mono_pcm16_wav(&wav_bytes).map_err(PipelineError::Wav)?;
        let sample_rate =
            validate_consistent_sample_rate(&mut locked_rate, &fmt).map_err(PipelineError::Wav)?;

        let active_sink = match sink.as_mut() {
            Some(existing) => existing,
            None => {
                let created = AudioSink::new(format, sample_rate, config.mp3_bitrate_kbps)?;
                sink.insert(created)
            }
        };

        push_pcm_bounded(active_sink, &pcm, deadline).await?;
        if chunk.pause_after_ms > 0 {
            let silence = silence_pcm16(sample_rate, chunk.pause_after_ms);
            push_pcm_bounded(active_sink, &silence, deadline).await?;
        }
    }

    check_deadline(deadline)?;
    let output = sink.ok_or(PipelineError::EmptyChunks)?.finish()?;
    // `timeout_at` cannot interrupt synchronous `finish()`; re-check before returning audio.
    check_deadline(deadline)?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use tokio::time::Instant;

    use super::{AudioSink, ENCODE_SLICE_SAMPLES, PipelineError, check_deadline, push_pcm_bounded};
    use crate::encoder::{EncodeError, Mp3StreamEncoder};
    use crate::voicevox::VoicevoxError;

    struct SlowEncoder {
        calls: Arc<AtomicUsize>,
        sleep_per_call: Duration,
    }

    impl Mp3StreamEncoder for SlowEncoder {
        fn push_pcm(&mut self, _samples: &[i16], _out: &mut Vec<u8>) -> Result<(), EncodeError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(self.sleep_per_call);
            Ok(())
        }

        fn finish(self: Box<Self>, _out: &mut Vec<u8>) -> Result<(), EncodeError> {
            Ok(())
        }
    }

    #[test]
    fn sanitized_log_fields_exclude_raw_body_and_url() {
        let status_err = PipelineError::Upstream(VoicevoxError::UpstreamStatus {
            status: 500,
            message: "SECRET_INPUT_ECHO".to_string(),
        });
        assert_eq!(status_err.log_kind(), "upstream_status");
        assert_eq!(status_err.upstream_status(), Some(500));

        let req_err = PipelineError::Upstream(VoicevoxError::UpstreamRequest(
            "http://vv/audio_query?text=SECRET".to_string(),
        ));
        assert_eq!(req_err.log_kind(), "upstream_request");
        assert_eq!(req_err.upstream_status(), None);
    }

    #[tokio::test]
    async fn check_deadline_rejects_expired_deadline() {
        let expired = Instant::now() - Duration::from_millis(1);
        assert_eq!(
            check_deadline(expired),
            Err(PipelineError::Upstream(VoicevoxError::Timeout))
        );
    }

    #[tokio::test]
    async fn push_pcm_bounded_aborts_on_deadline_during_encoding() {
        let calls = Arc::new(AtomicUsize::new(0));
        let mut sink = AudioSink::Mp3 {
            encoder: Box::new(SlowEncoder {
                calls: Arc::clone(&calls),
                sleep_per_call: Duration::from_millis(15),
            }),
            out: Vec::new(),
        };
        let pcm = vec![0i16; ENCODE_SLICE_SAMPLES * 4];
        let deadline = Instant::now() + Duration::from_millis(5);

        let err = push_pcm_bounded(&mut sink, &pcm, deadline)
            .await
            .unwrap_err();
        assert_eq!(err, PipelineError::Upstream(VoicevoxError::Timeout));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
