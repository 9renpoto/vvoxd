//! Ultra-lightweight HTTP TTS gateway for VOICEVOX-compatible engines.

pub mod api;
pub mod config;
pub mod encoder;
pub mod pipeline;
pub mod queue;
pub mod splitter;
pub mod voicevox;
pub mod wav;

/// Crate version synchronized across release artifacts.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn version_is_non_empty() {
        assert!(!VERSION.is_empty());
    }
}
