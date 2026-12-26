use rusty_mp3::{Error as RustyMp3Error, Mp3Encoder, Mp3EncoderConfig};

use super::{EncodeError, Mp3Config, Mp3StreamEncoder};

pub(super) struct RustyMp3Encoder {
    config: Mp3Config,
    inner: Mp3Encoder,
    pushed_any: bool,
    skipped_tag_frame: bool,
}

impl RustyMp3Encoder {
    pub(super) fn new(config: Mp3Config) -> Result<Self, EncodeError> {
        config.validate()?;
        let inner = Mp3Encoder::new(Mp3EncoderConfig {
            bitrate_kbps: config.bitrate_kbps,
            vbr_quality: None,
        });
        Ok(Self {
            config,
            inner,
            pushed_any: false,
            skipped_tag_frame: false,
        })
    }

    fn drain_into(&mut self, out: &mut Vec<u8>) -> Result<(), EncodeError> {
        loop {
            match self.inner.next_packet() {
                Ok(packet) => {
                    // `rusty_mp3` always prepends a silent LAME Info tag frame as packet 0.
                    // Drop it so the emitted stream contains only headerless CBR audio frames.
                    if !self.skipped_tag_frame {
                        self.skipped_tag_frame = true;
                        continue;
                    }
                    out.extend_from_slice(&packet);
                }
                Err(RustyMp3Error::Again | RustyMp3Error::Eof) => return Ok(()),
                Err(err) => return Err(EncodeError::Backend(err.to_string())),
            }
        }
    }
}

impl Mp3StreamEncoder for RustyMp3Encoder {
    fn push_pcm(&mut self, samples: &[i16], out: &mut Vec<u8>) -> Result<(), EncodeError> {
        if samples.is_empty() {
            return Ok(());
        }
        self.pushed_any = true;
        self.inner
            .push_pcm_s16(samples, 1, self.config.sample_rate)
            .map_err(|err| EncodeError::Backend(err.to_string()))?;
        self.drain_into(out)
    }

    fn finish(mut self: Box<Self>, out: &mut Vec<u8>) -> Result<(), EncodeError> {
        if !self.pushed_any {
            return Ok(());
        }
        self.inner.finish();
        self.drain_into(out)
    }
}
