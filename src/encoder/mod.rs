//! Streaming CBR MP3 encoder abstraction and configuration validation.

mod rusty_mp3;

use std::fmt;

/// Valid Layer III bitrates (kbps) for MPEG-1 sample rates (32, 44.1, 48 kHz).
pub const MPEG1_LAYER3_BITRATES_KBPS: &[u32] = &[
    32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];

/// Valid Layer III bitrates (kbps) for MPEG-2 sample rates (16, 22.05, 24 kHz).
pub const MPEG2_LAYER3_BITRATES_KBPS: &[u32] =
    &[8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];

/// Errors produced when configuring or running an MP3 encoder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// Sample rate is outside MPEG-1/2 Layer III supported rates.
    UnsupportedSampleRate(u32),
    /// Bitrate is not a valid Layer III CBR bitrate for the sample rate's MPEG version.
    UnsupportedBitrate { sample_rate: u32, bitrate_kbps: u32 },
    /// Underlying encoder backend error.
    Backend(String),
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSampleRate(rate) => {
                write!(f, "unsupported MP3 sample rate: {rate} Hz")
            }
            Self::UnsupportedBitrate {
                sample_rate,
                bitrate_kbps,
            } => write!(
                f,
                "unsupported MP3 bitrate {bitrate_kbps} kbps for sample rate {sample_rate} Hz"
            ),
            Self::Backend(msg) => write!(f, "MP3 encoder error: {msg}"),
        }
    }
}

impl std::error::Error for EncodeError {}

/// Error returned when parsing a bitrate string such as `"96k"` or `"96"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseBitrateError {
    raw: String,
}

impl fmt::Display for ParseBitrateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid MP3 bitrate value: {:?}", self.raw)
    }
}

impl std::error::Error for ParseBitrateError {}

/// Configuration for a mono CBR MP3 stream encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mp3Config {
    /// Input PCM sample rate in Hz (MPEG-1: 32/44.1/48 kHz; MPEG-2: 16/22.05/24 kHz).
    pub sample_rate: u32,
    /// Target constant bitrate in kbps.
    pub bitrate_kbps: u32,
}

impl Mp3Config {
    /// Validates that `sample_rate` and `bitrate_kbps` form a valid MPEG-1 or MPEG-2 Layer III CBR configuration.
    pub fn validate(&self) -> Result<(), EncodeError> {
        let valid_bitrates = match self.sample_rate {
            32_000 | 44_100 | 48_000 => MPEG1_LAYER3_BITRATES_KBPS,
            16_000 | 22_050 | 24_000 => MPEG2_LAYER3_BITRATES_KBPS,
            other => return Err(EncodeError::UnsupportedSampleRate(other)),
        };

        if !valid_bitrates.contains(&self.bitrate_kbps) {
            return Err(EncodeError::UnsupportedBitrate {
                sample_rate: self.sample_rate,
                bitrate_kbps: self.bitrate_kbps,
            });
        }

        Ok(())
    }
}

/// Parses a bitrate string such as `"96k"`, `"96K"`, or `"96"` into kbps.
pub fn parse_bitrate_kbps(raw: &str) -> Result<u32, ParseBitrateError> {
    let trimmed = raw.trim();
    let numeric = trimmed
        .strip_suffix('k')
        .or_else(|| trimmed.strip_suffix('K'))
        .unwrap_or(trimmed);

    if numeric.is_empty() || !numeric.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseBitrateError {
            raw: raw.to_string(),
        });
    }

    let kbps = numeric.parse::<u32>().map_err(|_| ParseBitrateError {
        raw: raw.to_string(),
    })?;
    if kbps == 0 {
        return Err(ParseBitrateError {
            raw: raw.to_string(),
        });
    }

    Ok(kbps)
}

/// Incremental mono CBR MP3 encoder accepting signed 16-bit PCM slices.
pub trait Mp3StreamEncoder: Send {
    /// Feeds mono 16-bit PCM samples and appends any newly completed MP3 frames to `out`.
    fn push_pcm(&mut self, samples: &[i16], out: &mut Vec<u8>) -> Result<(), EncodeError>;

    /// Flushes remaining buffered audio and appends final MP3 frames to `out`.
    fn finish(self: Box<Self>, out: &mut Vec<u8>) -> Result<(), EncodeError>;
}

/// Creates a new streaming mono CBR MP3 encoder backed by `rusty_mp3`.
pub fn new_mp3_encoder(config: Mp3Config) -> Result<Box<dyn Mp3StreamEncoder>, EncodeError> {
    Ok(Box::new(rusty_mp3::RustyMp3Encoder::new(config)?))
}
