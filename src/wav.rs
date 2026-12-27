//! Mono 16-bit PCM WAV parsing, sample-rate locking, silence generation, and WAV building.

use std::fmt;

/// Parsed PCM WAV format attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WavFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
}

/// Errors produced when validating or building WAV buffers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WavError {
    InvalidHeader(String),
    UnsupportedFormat(String),
    SampleRateMismatch { expected: u32, actual: u32 },
    SizeOverflow,
}

impl fmt::Display for WavError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHeader(msg) => write!(f, "invalid WAV header: {msg}"),
            Self::UnsupportedFormat(msg) => write!(f, "unsupported WAV format: {msg}"),
            Self::SampleRateMismatch { expected, actual } => write!(
                f,
                "upstream WAV sample rate mismatch: expected {expected} Hz, got {actual} Hz"
            ),
            Self::SizeOverflow => write!(f, "WAV payload exceeds 32-bit RIFF size limit"),
        }
    }
}

impl std::error::Error for WavError {}

fn read_u16_le(bytes: &[u8], offset: usize) -> Result<u16, WavError> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| WavError::InvalidHeader("truncated u16 field".to_string()))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, WavError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| WavError::InvalidHeader("truncated u32 field".to_string()))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Parses a RIFF/WAVE payload and verifies it is mono 16-bit linear PCM.
pub fn parse_mono_pcm16_wav(bytes: &[u8]) -> Result<(WavFormat, Vec<i16>), WavError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(WavError::InvalidHeader("missing RIFF/WAVE header".into()));
    }

    let mut offset = 12usize;
    let mut format: Option<WavFormat> = None;
    let mut data_slice: Option<&[u8]> = None;

    while offset < bytes.len() {
        if offset + 8 > bytes.len() {
            return Err(WavError::InvalidHeader("truncated chunk header".into()));
        }
        let chunk_id = &bytes[offset..offset + 4];
        let chunk_size = read_u32_le(bytes, offset + 4)? as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start
            .checked_add(chunk_size)
            .ok_or_else(|| WavError::InvalidHeader("chunk size overflow".into()))?;
        let payload = bytes
            .get(payload_start..payload_end)
            .ok_or_else(|| WavError::InvalidHeader("truncated chunk payload".into()))?;

        match chunk_id {
            b"fmt " => {
                if payload.len() < 16 {
                    return Err(WavError::InvalidHeader("truncated fmt chunk".into()));
                }
                let audio_format = read_u16_le(payload, 0)?;
                let channels = read_u16_le(payload, 2)?;
                let sample_rate = read_u32_le(payload, 4)?;
                let bits_per_sample = read_u16_le(payload, 14)?;
                if audio_format != 1 {
                    return Err(WavError::UnsupportedFormat(format!(
                        "expected PCM format 1, got {audio_format}"
                    )));
                }
                if channels != 1 {
                    return Err(WavError::UnsupportedFormat(format!(
                        "expected mono audio (1 channel), got {channels}"
                    )));
                }
                if bits_per_sample != 16 {
                    return Err(WavError::UnsupportedFormat(format!(
                        "expected 16-bit PCM, got {bits_per_sample}-bit"
                    )));
                }
                if sample_rate == 0 {
                    return Err(WavError::UnsupportedFormat(
                        "sample rate must be greater than zero".into(),
                    ));
                }
                format = Some(WavFormat {
                    sample_rate,
                    channels,
                    bits_per_sample,
                });
            }
            b"data" => {
                if payload.len() % 2 != 0 {
                    return Err(WavError::InvalidHeader(
                        "16-bit PCM data chunk has odd byte length".into(),
                    ));
                }
                data_slice = Some(payload);
            }
            _ => {}
        }

        // Subchunks are padded to an even byte boundary in RIFF containers.
        let padded = chunk_size + (chunk_size % 2);
        offset = payload_start
            .checked_add(padded)
            .ok_or_else(|| WavError::InvalidHeader("chunk offset overflow".into()))?;
        if format.is_some() && data_slice.is_some() {
            break;
        }
    }

    let fmt = format.ok_or_else(|| WavError::InvalidHeader("missing fmt chunk".into()))?;
    let data = data_slice.ok_or_else(|| WavError::InvalidHeader("missing data chunk".into()))?;
    let mut samples = Vec::with_capacity(data.len() / 2);
    for &pair in data.as_chunks::<2>().0 {
        samples.push(i16::from_le_bytes(pair));
    }

    Ok((fmt, samples))
}

/// Locks the sample rate from the first chunk and rejects subsequent mismatches.
pub fn validate_consistent_sample_rate(
    locked: &mut Option<u32>,
    fmt: &WavFormat,
) -> Result<u32, WavError> {
    match *locked {
        Some(expected) if expected != fmt.sample_rate => Err(WavError::SampleRateMismatch {
            expected,
            actual: fmt.sample_rate,
        }),
        Some(expected) => Ok(expected),
        None => {
            *locked = Some(fmt.sample_rate);
            Ok(fmt.sample_rate)
        }
    }
}

/// Generates zero-valued 16-bit mono PCM silence for `duration_ms`.
pub fn silence_pcm16(sample_rate: u32, duration_ms: u32) -> Vec<i16> {
    if duration_ms == 0 || sample_rate == 0 {
        return Vec::new();
    }
    let samples = ((u64::from(sample_rate) * u64::from(duration_ms)) + 500) / 1000;
    vec![0i16; samples as usize]
}

/// Incremental mono 16-bit PCM WAV builder.
#[derive(Debug, Clone)]
pub struct WavBuilder {
    sample_rate: u32,
    pcm: Vec<u8>,
}

impl WavBuilder {
    /// Creates a new builder for the given sample rate.
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            pcm: Vec::new(),
        }
    }

    /// Appends mono 16-bit PCM samples.
    pub fn push_pcm(&mut self, samples: &[i16]) {
        self.pcm.reserve(samples.len() * 2);
        for sample in samples {
            self.pcm.extend_from_slice(&sample.to_le_bytes());
        }
    }

    /// Serializes a complete RIFF/WAVE buffer with finalized chunk lengths.
    pub fn finish(self) -> Result<Vec<u8>, WavError> {
        let data_len = u32::try_from(self.pcm.len()).map_err(|_| WavError::SizeOverflow)?;
        let riff_len = 36u32.checked_add(data_len).ok_or(WavError::SizeOverflow)?;
        let byte_rate = self
            .sample_rate
            .checked_mul(2)
            .ok_or(WavError::SizeOverflow)?;

        let mut out = Vec::with_capacity(44 + self.pcm.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_len.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // Linear PCM
        out.extend_from_slice(&1u16.to_le_bytes()); // Mono
        out.extend_from_slice(&self.sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes()); // Block align
        out.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(&self.pcm);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        WavBuilder, WavError, WavFormat, parse_mono_pcm16_wav, silence_pcm16,
        validate_consistent_sample_rate,
    };

    fn make_wav(
        audio_format: u16,
        channels: u16,
        sample_rate: u32,
        bits_per_sample: u16,
        samples: &[i16],
        extra_chunk: Option<(&[u8; 4], &[u8])>,
    ) -> Vec<u8> {
        let block_align = channels * (bits_per_sample / 8);
        let byte_rate = sample_rate * block_align as u32;
        let data_bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();

        let mut body = Vec::new();
        body.extend_from_slice(b"WAVE");
        if let Some((id, payload)) = extra_chunk {
            body.extend_from_slice(id);
            body.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            body.extend_from_slice(payload);
            if payload.len() % 2 == 1 {
                body.push(0);
            }
        }
        body.extend_from_slice(b"fmt ");
        body.extend_from_slice(&16u32.to_le_bytes());
        body.extend_from_slice(&audio_format.to_le_bytes());
        body.extend_from_slice(&channels.to_le_bytes());
        body.extend_from_slice(&sample_rate.to_le_bytes());
        body.extend_from_slice(&byte_rate.to_le_bytes());
        body.extend_from_slice(&block_align.to_le_bytes());
        body.extend_from_slice(&bits_per_sample.to_le_bytes());
        body.extend_from_slice(b"data");
        body.extend_from_slice(&(data_bytes.len() as u32).to_le_bytes());
        body.extend_from_slice(&data_bytes);

        let mut out = Vec::with_capacity(8 + body.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn parses_mono_pcm16_wav_and_skips_odd_sized_chunks() {
        let samples = [0i16, 1200, -1200, i16::MAX];
        let raw = make_wav(1, 1, 24_000, 16, &samples, Some((b"JUNK", b"abc")));
        let (fmt, pcm) = parse_mono_pcm16_wav(&raw).unwrap();
        assert_eq!(
            fmt,
            WavFormat {
                sample_rate: 24_000,
                channels: 1,
                bits_per_sample: 16,
            }
        );
        assert_eq!(pcm, samples);
    }

    #[test]
    fn rejects_non_pcm_stereo_or_non_16bit_wav() {
        assert!(matches!(
            parse_mono_pcm16_wav(b"not a wav"),
            Err(WavError::InvalidHeader(_))
        ));
        let float_wav = make_wav(3, 1, 24_000, 16, &[0, 0], None);
        assert!(matches!(
            parse_mono_pcm16_wav(&float_wav),
            Err(WavError::UnsupportedFormat(_))
        ));
        let stereo_wav = make_wav(1, 2, 24_000, 16, &[0, 0], None);
        assert!(matches!(
            parse_mono_pcm16_wav(&stereo_wav),
            Err(WavError::UnsupportedFormat(_))
        ));
        let pcm8_wav = make_wav(1, 1, 24_000, 8, &[0, 0], None);
        assert!(matches!(
            parse_mono_pcm16_wav(&pcm8_wav),
            Err(WavError::UnsupportedFormat(_))
        ));
    }

    #[test]
    fn locks_sample_rate_and_rejects_mismatch() {
        let mut locked = None;
        let fmt24 = WavFormat {
            sample_rate: 24_000,
            channels: 1,
            bits_per_sample: 16,
        };
        let fmt48 = WavFormat {
            sample_rate: 48_000,
            channels: 1,
            bits_per_sample: 16,
        };
        assert_eq!(
            validate_consistent_sample_rate(&mut locked, &fmt24).unwrap(),
            24_000
        );
        assert_eq!(
            validate_consistent_sample_rate(&mut locked, &fmt24).unwrap(),
            24_000
        );
        assert_eq!(
            validate_consistent_sample_rate(&mut locked, &fmt48),
            Err(WavError::SampleRateMismatch {
                expected: 24_000,
                actual: 48_000,
            })
        );
    }

    #[test]
    fn generates_silence_and_round_trips_wav_builder() {
        assert!(silence_pcm16(24_000, 0).is_empty());
        let sil = silence_pcm16(24_000, 250);
        assert_eq!(sil.len(), 6_000);
        assert!(sil.iter().all(|&s| s == 0));

        let mut builder = WavBuilder::new(24_000);
        builder.push_pcm(&[100, -100]);
        builder.push_pcm(&sil[..4]);
        let bytes = builder.finish().unwrap();
        let (fmt, pcm) = parse_mono_pcm16_wav(&bytes).unwrap();
        assert_eq!(fmt.sample_rate, 24_000);
        assert_eq!(pcm, vec![100, -100, 0, 0, 0, 0]);
    }
}
