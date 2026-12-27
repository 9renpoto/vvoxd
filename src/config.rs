//! Runtime configuration loaded from environment variables with fail-fast validation.

use std::fmt;

use crate::encoder::{MPEG1_LAYER3_BITRATES_KBPS, MPEG2_LAYER3_BITRATES_KBPS, parse_bitrate_kbps};

const MAX_PAUSE_MS: u32 = 5_000;

/// Validated gateway configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// TCP port to bind on `0.0.0.0`.
    pub port: u16,
    /// Base URL for the upstream VOICEVOX-compatible engine (no trailing slash).
    pub voicevox_url: String,
    /// Default voice ID used when omitted from a synthesis segment.
    pub default_speaker: u32,
    /// Target constant MP3 bitrate in kbps.
    pub mp3_bitrate_kbps: u32,
    /// Timeout for reading incoming HTTP request bodies (ms).
    pub request_timeout_ms: u64,
    /// Per-call timeout for upstream VOICEVOX requests (ms).
    pub voicevox_timeout_ms: u64,
    /// End-to-end deadline per synthesis request including queue wait time (ms).
    pub synthesis_timeout_ms: u64,
    /// Maximum retries for retryable upstream errors (network, timeout, 5xx).
    pub max_retries: usize,
    /// Base retry backoff delay (ms).
    pub retry_delay_ms: u64,
    /// Maximum accepted HTTP request body size (bytes).
    pub max_body_bytes: usize,
    /// Maximum total Unicode character count across all segments in a request.
    pub max_input_chars: usize,
    /// Maximum Unicode character count per split synthesis chunk.
    pub max_chunk_chars: usize,
    /// Maximum number of segments allowed in a single request.
    pub max_segments: usize,
    /// Maximum number of synthesis requests allowed to wait in the queue.
    pub max_queue_depth: usize,
    /// Default pause between sentences or same-voice segments (ms).
    pub sentence_pause_ms: u32,
    /// Default pause between paragraphs separated by blank lines (ms).
    pub paragraph_pause_ms: u32,
    /// Default pause when adjacent segments switch voice ID (ms).
    pub speaker_change_pause_ms: u32,
    /// Default pause after a segment marked with `topic_break: true` (ms).
    pub topic_break_pause_ms: u32,
}

/// Error returned when an environment variable fails parsing or validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub key: &'static str,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid configuration for {}: {}",
            self.key, self.message
        )
    }
}

impl std::error::Error for ConfigError {}

fn config_err(key: &'static str, message: impl Into<String>) -> ConfigError {
    ConfigError {
        key,
        message: message.into(),
    }
}

fn parse_optional<T, F>(lookup: &F, key: &'static str, default: T) -> Result<T, ConfigError>
where
    T: std::str::FromStr,
    T::Err: fmt::Display,
    F: Fn(&str) -> Option<String>,
{
    let Some(raw) = lookup(key) else {
        return Ok(default);
    };
    raw.trim()
        .parse::<T>()
        .map_err(|err| config_err(key, format!("cannot parse {raw:?}: {err}")))
}

fn parse_nonzero_u64<F>(lookup: &F, key: &'static str, default: u64) -> Result<u64, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    let val = parse_optional(lookup, key, default)?;
    if val == 0 {
        return Err(config_err(key, "must be greater than zero"));
    }
    Ok(val)
}

fn parse_nonzero_usize<F>(
    lookup: &F,
    key: &'static str,
    default: usize,
) -> Result<usize, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    let val = parse_optional(lookup, key, default)?;
    if val == 0 {
        return Err(config_err(key, "must be greater than zero"));
    }
    Ok(val)
}

fn parse_pause_ms<F>(lookup: &F, key: &'static str, default: u32) -> Result<u32, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    let val = parse_optional(lookup, key, default)?;
    if val > MAX_PAUSE_MS {
        return Err(config_err(key, format!("must be <= {MAX_PAUSE_MS}")));
    }
    Ok(val)
}

fn validate_port(raw_port: &str, key: &'static str) -> Result<(), ConfigError> {
    if raw_port.is_empty() || !raw_port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(config_err(key, "port must be a numeric value in 1..=65535"));
    }
    let port = raw_port
        .parse::<u16>()
        .map_err(|_| config_err(key, "port must be in 1..=65535"))?;
    if port == 0 {
        return Err(config_err(key, "port must be in 1..=65535"));
    }
    Ok(())
}

fn validate_authority(authority: &str, key: &'static str) -> Result<(), ConfigError> {
    if authority.is_empty() {
        return Err(config_err(key, "must include a non-empty host"));
    }
    if authority.contains('@') {
        return Err(config_err(key, "must not include userinfo"));
    }

    if let Some(after_open) = authority.strip_prefix('[') {
        let Some((ip_str, rest)) = after_open.split_once(']') else {
            return Err(config_err(key, "unterminated IPv6 host literal"));
        };
        ip_str
            .parse::<std::net::Ipv6Addr>()
            .map_err(|_| config_err(key, "invalid IPv6 host literal"))?;
        if let Some(port_part) = rest.strip_prefix(':') {
            validate_port(port_part, key)?;
        } else if !rest.is_empty() {
            return Err(config_err(key, "invalid characters after IPv6 literal"));
        }
        return Ok(());
    }

    if authority.contains('[') || authority.contains(']') {
        return Err(config_err(key, "invalid brackets in host"));
    }

    let (host, port_opt) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if host.is_empty() {
        return Err(config_err(key, "must include a non-empty host"));
    }
    let valid_labels = host.split('.').all(|label| {
        !label.is_empty()
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    });
    if !valid_labels {
        return Err(config_err(
            key,
            "must include a valid hostname or IPv4 host",
        ));
    }
    if let Some(port_str) = port_opt {
        validate_port(port_str, key)?;
    }
    Ok(())
}

fn parse_voicevox_url<F>(lookup: &F) -> Result<String, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    const KEY: &str = "VOICEVOX_URL";
    let raw = lookup(KEY).unwrap_or_else(|| "http://voicevox-engine:50021".to_string());
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.chars().any(char::is_whitespace) {
        return Err(config_err(KEY, "must not contain whitespace"));
    }
    if trimmed.contains('?') || trimmed.contains('#') {
        return Err(config_err(KEY, "must not contain query or fragment"));
    }
    let rest = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .ok_or_else(|| config_err(KEY, "must start with http:// or https://"))?;
    let authority = rest.split('/').next().unwrap_or("");
    validate_authority(authority, KEY)?;
    Ok(trimmed.to_string())
}

fn parse_mp3_bitrate<F>(lookup: &F) -> Result<u32, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    const KEY: &str = "MP3_BITRATE";
    let Some(raw) = lookup(KEY) else {
        return Ok(96);
    };
    let kbps = parse_bitrate_kbps(&raw).map_err(|err| config_err(KEY, err.to_string()))?;
    if !MPEG1_LAYER3_BITRATES_KBPS.contains(&kbps) && !MPEG2_LAYER3_BITRATES_KBPS.contains(&kbps) {
        return Err(config_err(
            KEY,
            format!("{kbps} kbps is not a valid MPEG-1/2 Layer III CBR bitrate"),
        ));
    }
    Ok(kbps)
}

impl Config {
    /// Loads and validates configuration from process environment variables.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Loads and validates configuration using a caller-supplied lookup function.
    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let port = parse_optional(&lookup, "PORT", 8000u16)?;
        if port == 0 {
            return Err(config_err("PORT", "must be between 1 and 65535"));
        }

        Ok(Self {
            port,
            voicevox_url: parse_voicevox_url(&lookup)?,
            default_speaker: parse_optional(&lookup, "DEFAULT_SPEAKER", 3u32)?,
            mp3_bitrate_kbps: parse_mp3_bitrate(&lookup)?,
            request_timeout_ms: parse_nonzero_u64(&lookup, "REQUEST_TIMEOUT_MS", 60_000)?,
            voicevox_timeout_ms: parse_nonzero_u64(&lookup, "VOICEVOX_TIMEOUT_MS", 120_000)?,
            synthesis_timeout_ms: parse_nonzero_u64(&lookup, "SYNTHESIS_TIMEOUT_MS", 900_000)?,
            max_retries: parse_optional(&lookup, "MAX_RETRIES", 2usize)?,
            retry_delay_ms: parse_optional(&lookup, "RETRY_DELAY_MS", 500u64)?,
            max_body_bytes: parse_nonzero_usize(&lookup, "MAX_BODY_BYTES", 262_144)?,
            max_input_chars: parse_nonzero_usize(&lookup, "MAX_INPUT_CHARS", 10_000)?,
            max_chunk_chars: parse_nonzero_usize(&lookup, "MAX_CHUNK_CHARS", 120)?,
            max_segments: parse_nonzero_usize(&lookup, "MAX_SEGMENTS", 200)?,
            max_queue_depth: parse_nonzero_usize(&lookup, "MAX_QUEUE_DEPTH", 32)?,
            sentence_pause_ms: parse_pause_ms(&lookup, "SENTENCE_PAUSE_MS", 250)?,
            paragraph_pause_ms: parse_pause_ms(&lookup, "PARAGRAPH_PAUSE_MS", 600)?,
            speaker_change_pause_ms: parse_pause_ms(&lookup, "SPEAKER_CHANGE_PAUSE_MS", 400)?,
            topic_break_pause_ms: parse_pause_ms(&lookup, "TOPIC_BREAK_PAUSE_MS", 700)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::Config;

    fn lookup_from(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn defaults_match_contract() {
        let cfg = Config::from_lookup(lookup_from(&[])).unwrap();
        assert_eq!(cfg.port, 8000);
        assert_eq!(cfg.voicevox_url, "http://voicevox-engine:50021");
        assert_eq!(cfg.default_speaker, 3);
        assert_eq!(cfg.mp3_bitrate_kbps, 96);
        assert_eq!(cfg.request_timeout_ms, 60_000);
        assert_eq!(cfg.voicevox_timeout_ms, 120_000);
        assert_eq!(cfg.synthesis_timeout_ms, 900_000);
        assert_eq!(cfg.max_retries, 2);
        assert_eq!(cfg.retry_delay_ms, 500);
        assert_eq!(cfg.max_body_bytes, 262_144);
        assert_eq!(cfg.max_input_chars, 10_000);
        assert_eq!(cfg.max_chunk_chars, 120);
        assert_eq!(cfg.max_segments, 200);
        assert_eq!(cfg.max_queue_depth, 32);
        assert_eq!(cfg.sentence_pause_ms, 250);
        assert_eq!(cfg.paragraph_pause_ms, 600);
        assert_eq!(cfg.speaker_change_pause_ms, 400);
        assert_eq!(cfg.topic_break_pause_ms, 700);
    }

    #[test]
    fn parses_overrides_and_normalizes_voicevox_url() {
        let cfg = Config::from_lookup(lookup_from(&[
            ("PORT", "9090"),
            ("VOICEVOX_URL", "https://vv.example.com:50021///"),
            ("DEFAULT_SPEAKER", "8"),
            ("MP3_BITRATE", "128K"),
            ("REQUEST_TIMEOUT_MS", "30000"),
            ("VOICEVOX_TIMEOUT_MS", "45000"),
            ("SYNTHESIS_TIMEOUT_MS", "180000"),
            ("MAX_RETRIES", "0"),
            ("RETRY_DELAY_MS", "0"),
            ("MAX_BODY_BYTES", "65536"),
            ("MAX_INPUT_CHARS", "5000"),
            ("MAX_CHUNK_CHARS", "80"),
            ("MAX_SEGMENTS", "50"),
            ("MAX_QUEUE_DEPTH", "4"),
            ("SENTENCE_PAUSE_MS", "0"),
            ("PARAGRAPH_PAUSE_MS", "1000"),
            ("SPEAKER_CHANGE_PAUSE_MS", "500"),
            ("TOPIC_BREAK_PAUSE_MS", "5000"),
        ]))
        .unwrap();
        assert_eq!(cfg.port, 9090);
        assert_eq!(cfg.voicevox_url, "https://vv.example.com:50021");
        assert_eq!(cfg.default_speaker, 8);
        assert_eq!(cfg.mp3_bitrate_kbps, 128);
        assert_eq!(cfg.max_retries, 0);
        assert_eq!(cfg.retry_delay_ms, 0);
        assert_eq!(cfg.sentence_pause_ms, 0);
        assert_eq!(cfg.topic_break_pause_ms, 5000);
    }

    #[test]
    fn accepts_ipv6_ipv4_and_path_prefixed_voicevox_urls() {
        for (input, expected) in [
            ("http://[::1]:50021", "http://[::1]:50021"),
            (
                "http://127.0.0.1:50021/prefix/",
                "http://127.0.0.1:50021/prefix",
            ),
            ("https://vv.example.com", "https://vv.example.com"),
        ] {
            let cfg = Config::from_lookup(lookup_from(&[("VOICEVOX_URL", input)])).unwrap();
            assert_eq!(cfg.voicevox_url, expected);
        }
    }

    #[test]
    fn rejects_invalid_values() {
        let bad_cases = [
            ("PORT", "0"),
            ("PORT", "not-a-port"),
            ("VOICEVOX_URL", "ftp://example.com"),
            ("VOICEVOX_URL", "http://"),
            ("VOICEVOX_URL", "http://:50021"),
            ("VOICEVOX_URL", "http://host:invalid"),
            ("VOICEVOX_URL", "http://host:0"),
            ("VOICEVOX_URL", "http://host:99999"),
            ("VOICEVOX_URL", "http://[::1"),
            ("VOICEVOX_URL", "http://user@host:50021"),
            ("VOICEVOX_URL", "http://host:50021?x=1"),
            ("VOICEVOX_URL", "http://host:50021#frag"),
            ("VOICEVOX_URL", "http://host:1:2"),
            ("VOICEVOX_URL", "http://host with space:50021"),
            ("DEFAULT_SPEAKER", "-1"),
            ("MP3_BITRATE", "999k"),
            ("MP3_BITRATE", "100k"),
            ("REQUEST_TIMEOUT_MS", "0"),
            ("VOICEVOX_TIMEOUT_MS", "0"),
            ("SYNTHESIS_TIMEOUT_MS", "0"),
            ("MAX_BODY_BYTES", "0"),
            ("MAX_INPUT_CHARS", "0"),
            ("MAX_CHUNK_CHARS", "0"),
            ("MAX_SEGMENTS", "0"),
            ("MAX_QUEUE_DEPTH", "0"),
            ("SENTENCE_PAUSE_MS", "5001"),
            ("PARAGRAPH_PAUSE_MS", "5001"),
            ("SPEAKER_CHANGE_PAUSE_MS", "5001"),
            ("TOPIC_BREAK_PAUSE_MS", "5001"),
        ];
        for (key, value) in bad_cases {
            let err = Config::from_lookup(lookup_from(&[(key, value)])).unwrap_err();
            assert_eq!(err.key, key, "expected error for {key}={value}");
        }
    }
}
