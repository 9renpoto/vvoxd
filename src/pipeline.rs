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

        active_sink.push_pcm(&pcm)?;
        if chunk.pause_after_ms > 0 {
            let silence = silence_pcm16(sample_rate, chunk.pause_after_ms);
            active_sink.push_pcm(&silence)?;
        }
    }

    sink.ok_or(PipelineError::EmptyChunks)?.finish()
}
