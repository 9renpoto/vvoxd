use std::f32::consts::TAU;

use rusty_mp3::Mp3Decoder;
use vvoxd::encoder::{EncodeError, Mp3Config, new_mp3_encoder, parse_bitrate_kbps};

/// Total encoder + decoder Layer III priming delay reported by `rusty_mp3`.
const LAYER3_CODEC_DELAY_SAMPLES: u64 = 528 + 529;

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedFrameHeader {
    mpeg_version: u8,
    layer: u8,
    bitrate_kbps: u32,
    sample_rate: u32,
    padding: bool,
    channel_mode: u8,
    frame_size: usize,
    samples_per_frame: usize,
}

fn parse_frame_header(data: &[u8]) -> Option<ParsedFrameHeader> {
    if data.len() < 4 {
        return None;
    }
    let b0 = data[0];
    let b1 = data[1];
    let b2 = data[2];
    let b3 = data[3];

    if b0 != 0xFF || (b1 & 0xE0) != 0xE0 {
        return None;
    }

    let version_bits = (b1 >> 3) & 0x03;
    let mpeg_version = match version_bits {
        0b11 => 1,
        0b10 => 2,
        _ => return None,
    };

    let layer_bits = (b1 >> 1) & 0x03;
    let layer = match layer_bits {
        0b01 => 3,
        _ => return None,
    };

    let bitrate_idx = ((b2 >> 4) & 0x0F) as usize;
    const V1_L3_BITRATES: [u32; 16] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
    ];
    const V2_L3_BITRATES: [u32; 16] = [
        0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0,
    ];
    let bitrate_kbps = if mpeg_version == 1 {
        V1_L3_BITRATES[bitrate_idx]
    } else {
        V2_L3_BITRATES[bitrate_idx]
    };
    if bitrate_kbps == 0 {
        return None;
    }

    let sr_idx = ((b2 >> 2) & 0x03) as usize;
    const V1_SR: [u32; 4] = [44_100, 48_000, 32_000, 0];
    const V2_SR: [u32; 4] = [22_050, 24_000, 16_000, 0];
    let sample_rate = if mpeg_version == 1 {
        V1_SR[sr_idx]
    } else {
        V2_SR[sr_idx]
    };
    if sample_rate == 0 {
        return None;
    }

    let padding = ((b2 >> 1) & 0x01) == 1;
    let channel_mode = (b3 >> 6) & 0x03;

    let samples_per_frame = if mpeg_version == 1 { 1152 } else { 576 };
    let coeff = if mpeg_version == 1 { 144 } else { 72 };
    let frame_size =
        ((coeff as u32 * bitrate_kbps * 1000) / sample_rate) as usize + usize::from(padding);

    Some(ParsedFrameHeader {
        mpeg_version,
        layer,
        bitrate_kbps,
        sample_rate,
        padding,
        channel_mode,
        frame_size,
        samples_per_frame,
    })
}

fn parse_all_frames(bytes: &[u8]) -> Vec<ParsedFrameHeader> {
    let mut frames = Vec::new();
    let mut offset = 0;
    while offset < bytes.len() {
        let header = parse_frame_header(&bytes[offset..])
            .unwrap_or_else(|| panic!("invalid MPEG frame sync/header at byte offset {offset}"));
        assert!(
            offset + header.frame_size <= bytes.len(),
            "truncated frame at byte offset {offset}: need {} bytes, have {}",
            header.frame_size,
            bytes.len() - offset
        );
        offset += header.frame_size;
        frames.push(header);
    }
    assert_eq!(offset, bytes.len(), "trailing bytes after last MP3 frame");
    frames
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn tone_chunk(sample_rate: u32, duration_ms: usize, freq_hz: f32) -> Vec<i16> {
    let len = (sample_rate as usize * duration_ms) / 1000;
    (0..len)
        .map(|i| {
            let t = i as f32 / sample_rate as f32;
            let sample = (TAU * freq_hz * t).sin() * 0.5 + (TAU * freq_hz * 2.0 * t).sin() * 0.2;
            (sample * i16::MAX as f32) as i16
        })
        .collect()
}

fn silence_chunk(sample_rate: u32, duration_ms: usize) -> Vec<i16> {
    vec![0i16; (sample_rate as usize * duration_ms) / 1000]
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

fn assert_headerless_cbr_stream(
    sample_rate: u32,
    bitrate_kbps: u32,
    expected_version: u8,
    expected_spf: usize,
) -> (Vec<u8>, u64) {
    let chunks = [
        tone_chunk(sample_rate, 1200, 440.0),
        silence_chunk(sample_rate, 250),
        tone_chunk(sample_rate, 1500, 554.37),
        silence_chunk(sample_rate, 400),
        tone_chunk(sample_rate, 1000, 659.25),
        silence_chunk(sample_rate, 600),
        tone_chunk(sample_rate, 1100, 880.0),
        silence_chunk(sample_rate, 700),
        tone_chunk(sample_rate, 900, 523.25),
    ];

    let mut enc = new_mp3_encoder(Mp3Config {
        sample_rate,
        bitrate_kbps,
    })
    .expect("valid encoder config");

    let mut out = Vec::new();
    let mut emitted_before_finish = 0usize;
    let mut total_samples = 0u64;

    for chunk in &chunks {
        total_samples += chunk.len() as u64;
        enc.push_pcm(chunk, &mut out).expect("push_pcm succeeds");
        if emitted_before_finish == 0 && !out.is_empty() {
            emitted_before_finish = out.len();
        }
    }

    assert!(
        emitted_before_finish > 0,
        "encoder must emit MP3 bytes incrementally before finish"
    );

    enc.finish(&mut out).expect("finish succeeds");
    assert!(!out.is_empty(), "encoded MP3 must not be empty");

    for tag in [b"Xing".as_slice(), b"Info".as_slice(), b"VBRI".as_slice()] {
        assert!(
            !contains_subslice(&out, tag),
            "unexpected VBR/Info header {:?} in headerless CBR stream",
            std::str::from_utf8(tag)
        );
    }

    let frames = parse_all_frames(&out);
    assert!(!frames.is_empty());

    let expected_frames = (total_samples + LAYER3_CODEC_DELAY_SAMPLES)
        .div_ceil(expected_spf as u64)
        .max(2) as usize;
    assert_eq!(
        frames.len(),
        expected_frames,
        "frame count must match codec-delayed Layer III frame count"
    );

    for (idx, frame) in frames.iter().enumerate() {
        assert_eq!(frame.mpeg_version, expected_version, "frame {idx} version");
        assert_eq!(frame.layer, 3, "frame {idx} layer");
        assert_eq!(frame.sample_rate, sample_rate, "frame {idx} sample rate");
        assert_eq!(frame.channel_mode, 3, "frame {idx} must be mono");
        assert_eq!(frame.bitrate_kbps, bitrate_kbps, "frame {idx} CBR bitrate");
        assert_eq!(frame.samples_per_frame, expected_spf, "frame {idx} spf");
        if expected_version == 2 && sample_rate == 24_000 && bitrate_kbps == 96 {
            assert_eq!(frame.frame_size, 288, "frame {idx} fixed 288-byte size");
            assert!(!frame.padding, "frame {idx} no padding at 24kHz/96kbps");
        }
    }

    (out, total_samples)
}

#[test]
fn mpeg2_24khz_mono_96kbps_cbr_is_headerless_incremental_and_decodable() {
    let (mp3, total_samples) = assert_headerless_cbr_stream(24_000, 96, 2, 576);

    let mut decoder = Mp3Decoder::default();
    decoder.push(&mp3);
    decoder.flush();

    let mut decoded = Vec::new();
    while let Ok(frame) = decoder.next_frame() {
        assert_eq!(frame.sample_rate, 24_000);
        assert_eq!(frame.channels, 1);
        decoded.extend_from_slice(&frame.samples);
    }

    assert!(
        decoded.len() >= total_samples as usize,
        "decoded length {} must cover input samples {}",
        decoded.len(),
        total_samples
    );

    // Check active region around 0.5s and silence region around the middle of the 600ms pause (4.6s).
    let active_slice = &decoded[12_000..18_000];
    let silence_start = (24_000.0 * 4.6) as usize;
    let silence_slice = &decoded[silence_start..silence_start + 4_800];
    assert!(
        rms(active_slice) > 0.1,
        "active region RMS too low: {}",
        rms(active_slice)
    );
    assert!(
        rms(silence_slice) < 0.01,
        "silence region RMS too high: {}",
        rms(silence_slice)
    );
}

#[test]
fn mpeg1_44100hz_and_48000hz_mono_96kbps_cbr_are_headerless_and_incremental() {
    let _ = assert_headerless_cbr_stream(44_100, 96, 1, 1152);
    let _ = assert_headerless_cbr_stream(48_000, 96, 1, 1152);
}

#[test]
fn empty_input_produces_no_output() {
    let mut enc = new_mp3_encoder(Mp3Config {
        sample_rate: 24_000,
        bitrate_kbps: 96,
    })
    .expect("valid encoder config");
    let mut out = Vec::new();
    enc.push_pcm(&[], &mut out).expect("empty push succeeds");
    enc.finish(&mut out).expect("finish succeeds");
    assert!(out.is_empty());
}

#[test]
fn rejects_unsupported_sample_rates_and_bitrates() {
    assert_eq!(
        new_mp3_encoder(Mp3Config {
            sample_rate: 11_025,
            bitrate_kbps: 96,
        })
        .err(),
        Some(EncodeError::UnsupportedSampleRate(11_025))
    );
    assert_eq!(
        new_mp3_encoder(Mp3Config {
            sample_rate: 96_000,
            bitrate_kbps: 96,
        })
        .err(),
        Some(EncodeError::UnsupportedSampleRate(96_000))
    );
    assert_eq!(
        new_mp3_encoder(Mp3Config {
            sample_rate: 24_000,
            bitrate_kbps: 0,
        })
        .err(),
        Some(EncodeError::UnsupportedBitrate {
            sample_rate: 24_000,
            bitrate_kbps: 0,
        })
    );
    assert_eq!(
        new_mp3_encoder(Mp3Config {
            sample_rate: 24_000,
            bitrate_kbps: 192,
        })
        .err(),
        Some(EncodeError::UnsupportedBitrate {
            sample_rate: 24_000,
            bitrate_kbps: 192,
        })
    );
    assert_eq!(
        new_mp3_encoder(Mp3Config {
            sample_rate: 44_100,
            bitrate_kbps: 100,
        })
        .err(),
        Some(EncodeError::UnsupportedBitrate {
            sample_rate: 44_100,
            bitrate_kbps: 100,
        })
    );
}

#[test]
fn parses_bitrate_strings() {
    assert_eq!(parse_bitrate_kbps("96k").unwrap(), 96);
    assert_eq!(parse_bitrate_kbps("96K").unwrap(), 96);
    assert_eq!(parse_bitrate_kbps("96").unwrap(), 96);
    assert_eq!(parse_bitrate_kbps(" 128k ").unwrap(), 128);

    for invalid in ["", "   ", "0", "0k", "-96", "abc", "96kbps", "96.5", "96kk"] {
        assert!(
            parse_bitrate_kbps(invalid).is_err(),
            "expected error for {invalid:?}"
        );
    }
}
