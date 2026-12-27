use std::env;
use std::f32::consts::TAU;
use std::fs;
use std::time::Instant;

use rusty_mp3::{Error as RustyMp3Error, Mp3Encoder, Mp3EncoderConfig};
use vvoxd::encoder::{Mp3Config, new_mp3_encoder};

const SAMPLE_RATE: u32 = 24_000;
const BITRATE_KBPS: u32 = 96;
const TOTAL_SECONDS: usize = 310;
const CHUNK_SECONDS: usize = 1;

struct StreamReport {
    frames: usize,
    bitrates_match: bool,
    all_mono_24k_v2: bool,
    has_xing: bool,
    has_info: bool,
    has_vbri: bool,
    trailing_bytes: usize,
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn inspect_mp3(bytes: &[u8]) -> StreamReport {
    let mut offset = 0usize;
    let mut frames = 0usize;
    let mut bitrates_match = true;
    let mut all_mono_24k_v2 = true;

    const V2_L3_BITRATES: [u32; 16] = [
        0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0,
    ];
    const V2_SR: [u32; 4] = [22_050, 24_000, 16_000, 0];

    while offset + 4 <= bytes.len() {
        let b0 = bytes[offset];
        let b1 = bytes[offset + 1];
        let b2 = bytes[offset + 2];
        let b3 = bytes[offset + 3];

        if b0 != 0xFF || (b1 & 0xE0) != 0xE0 {
            break;
        }
        let version_bits = (b1 >> 3) & 0x03;
        let layer_bits = (b1 >> 1) & 0x03;
        let bitrate_kbps = V2_L3_BITRATES[((b2 >> 4) & 0x0F) as usize];
        let sample_rate = V2_SR[((b2 >> 2) & 0x03) as usize];
        let padding = ((b2 >> 1) & 0x01) as usize;
        let channel_mode = (b3 >> 6) & 0x03;

        if version_bits != 0b10
            || layer_bits != 0b01
            || sample_rate != SAMPLE_RATE
            || channel_mode != 3
        {
            all_mono_24k_v2 = false;
        }
        if bitrate_kbps != BITRATE_KBPS {
            bitrates_match = false;
        }
        if bitrate_kbps == 0 || sample_rate == 0 {
            break;
        }
        let frame_size = (72 * bitrate_kbps * 1000) / sample_rate + padding as u32;
        if offset + frame_size as usize > bytes.len() {
            break;
        }
        offset += frame_size as usize;
        frames += 1;
    }

    StreamReport {
        frames,
        bitrates_match,
        all_mono_24k_v2,
        has_xing: contains_subslice(bytes, b"Xing"),
        has_info: contains_subslice(bytes, b"Info"),
        has_vbri: contains_subslice(bytes, b"VBRI"),
        trailing_bytes: bytes.len().saturating_sub(offset),
    }
}

/// Generates 1 second of spoken-cadence harmonic PCM whose base pitch shifts each minute
/// so listeners can verify seek accuracy immediately by ear.
fn make_chunk(second_idx: usize) -> Vec<i16> {
    let minute = second_idx / 60;
    let base_freq = match minute {
        0 => 220.0,
        1 => 293.66,
        2 => 349.23,
        3 => 440.0,
        4 => 523.25,
        _ => 659.25,
    };

    let pause_ms = match second_idx % 8 {
        2 => 250,
        4 => 400,
        6 => 600,
        7 => 700,
        _ => 0,
    };
    let total_samples = SAMPLE_RATE as usize * CHUNK_SECONDS;
    let active_samples = total_samples - (SAMPLE_RATE as usize * pause_ms) / 1000;

    let mut pcm = vec![0i16; total_samples];
    for (i, sample) in pcm.iter_mut().take(active_samples).enumerate() {
        let t = i as f32 / SAMPLE_RATE as f32;
        // Soft amplitude envelope avoids clicks at chunk boundaries.
        let fade_len = 240.0;
        let fade_in = (i as f32 / fade_len).min(1.0);
        let fade_out = ((active_samples - i) as f32 / fade_len).min(1.0);
        let env = fade_in.min(fade_out);
        let wave = (TAU * base_freq * t).sin() * 0.45
            + (TAU * base_freq * 2.0 * t).sin() * 0.2
            + (TAU * base_freq * 3.0 * t).sin() * 0.08;
        *sample = (wave * env * i16::MAX as f32) as i16;
    }
    pcm
}

fn print_report(label: &str, path: &str, bytes: &[u8], input_samples: u64, elapsed_ms: f64) {
    let r = inspect_mp3(bytes);
    let input_sec = input_samples as f64 / SAMPLE_RATE as f64;
    let mp3_sec = (r.frames * 576) as f64 / SAMPLE_RATE as f64;
    let delta_ms = (mp3_sec - input_sec) * 1000.0;

    println!("[{label}]");
    println!("  path:            {path}");
    println!("  bytes:           {}", bytes.len());
    println!("  input_duration:  {input_sec:.3} s ({input_samples} samples)");
    println!("  frames:          {}", r.frames);
    println!("  mp3_duration:    {mp3_sec:.3} s (raw frame sum)");
    println!("  delta_ms:        {delta_ms:+.2} ms");
    println!("  all_v2_24k_mono: {}", r.all_mono_24k_v2);
    println!("  strict_96k_cbr:  {}", r.bitrates_match);
    println!(
        "  headers:         Xing={} Info={} VBRI={}",
        r.has_xing, r.has_info, r.has_vbri
    );
    println!("  trailing_bytes:  {}", r.trailing_bytes);
    println!("  encode_time_ms:  {elapsed_ms:.2}");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let headerless_path = args
        .get(1)
        .map(String::as_str)
        .unwrap_or("/tmp/vvoxd-mp3-poc.mp3");
    let lame_info_path = args
        .get(2)
        .map(String::as_str)
        .unwrap_or("/tmp/vvoxd-mp3-poc-lame-info.mp3");

    let input_samples = (TOTAL_SECONDS * SAMPLE_RATE as usize) as u64;

    // 1. Headerless CBR via vvoxd's streaming trait wrapper.
    let start = Instant::now();
    let mut enc = new_mp3_encoder(Mp3Config {
        sample_rate: SAMPLE_RATE,
        bitrate_kbps: BITRATE_KBPS,
    })?;
    let mut headerless_out = Vec::new();
    for second_idx in 0..TOTAL_SECONDS {
        let chunk = make_chunk(second_idx);
        enc.push_pcm(&chunk, &mut headerless_out)?;
    }
    enc.finish(&mut headerless_out)?;
    let headerless_ms = start.elapsed().as_secs_f64() * 1000.0;
    fs::write(headerless_path, &headerless_out)?;
    print_report(
        "headerless-cbr",
        headerless_path,
        &headerless_out,
        input_samples,
        headerless_ms,
    );

    // 2. Patched LAME Info CBR directly via rusty_mp3 for comparison.
    let start = Instant::now();
    let mut raw_enc = Mp3Encoder::new(Mp3EncoderConfig {
        bitrate_kbps: BITRATE_KBPS,
        vbr_quality: None,
    });
    let mut lame_info_out = Vec::new();
    for second_idx in 0..TOTAL_SECONDS {
        let chunk = make_chunk(second_idx);
        raw_enc.push_pcm_s16(&chunk, 1, SAMPLE_RATE)?;
        loop {
            match raw_enc.next_packet() {
                Ok(pkt) => lame_info_out.extend_from_slice(&pkt),
                Err(RustyMp3Error::Again) => break,
                Err(err) => return Err(err.into()),
            }
        }
    }
    raw_enc.finish();
    loop {
        match raw_enc.next_packet() {
            Ok(pkt) => lame_info_out.extend_from_slice(&pkt),
            Err(RustyMp3Error::Eof | RustyMp3Error::Again) => break,
            Err(err) => return Err(err.into()),
        }
    }
    if let Some(tag) = raw_enc.lame_tag_frame() {
        lame_info_out[..tag.len()].copy_from_slice(tag);
    }
    let lame_info_ms = start.elapsed().as_secs_f64() * 1000.0;
    fs::write(lame_info_path, &lame_info_out)?;
    print_report(
        "lame-info-cbr",
        lame_info_path,
        &lame_info_out,
        input_samples,
        lame_info_ms,
    );

    Ok(())
}
