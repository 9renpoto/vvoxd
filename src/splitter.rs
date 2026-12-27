//! Japanese text splitting and pause planning for dialogue synthesis.

use std::fmt;

/// Default pause durations and maximum chunk size for splitting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitOptions {
    /// Maximum Unicode character count per chunk before splitting.
    pub max_chunk_chars: usize,
    /// Pause between sentences or consecutive same-voice segments (ms).
    pub sentence_pause_ms: u32,
    /// Pause between paragraphs separated by blank lines (ms).
    pub paragraph_pause_ms: u32,
    /// Pause when consecutive segments change voice ID (ms).
    pub speaker_change_pause_ms: u32,
    /// Pause after a segment marked with `topic_break: true` (ms).
    pub topic_break_pause_ms: u32,
}

/// A validated segment in a dialogue synthesis request.
#[derive(Debug, Clone, PartialEq)]
pub struct DialogueSegment {
    pub text: String,
    pub voice: u32,
    pub speed: f32,
    pub topic_break: bool,
    pub pause_after_ms: Option<u32>,
}

/// A synthesis-ready text chunk paired with its trailing silence duration.
#[derive(Debug, Clone, PartialEq)]
pub struct SynthesisChunk {
    pub text: String,
    pub voice: u32,
    pub speed: f32,
    pub pause_after_ms: u32,
}

/// Error returned when splitting invalid dialogue inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SplitError {
    EmptySegments,
    EmptyText,
    InvalidMaxChunkChars,
}

impl fmt::Display for SplitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySegments => write!(f, "segments must not be empty"),
            Self::EmptyText => write!(f, "segment text must not be empty"),
            Self::InvalidMaxChunkChars => write!(f, "max_chunk_chars must be greater than zero"),
        }
    }
}

impl std::error::Error for SplitError {}

fn is_sentence_terminator(ch: char) -> bool {
    matches!(ch, '。' | '！' | '？' | '!' | '?')
}

fn is_closing_bracket_or_quote(ch: char) -> bool {
    matches!(ch, '」' | '』' | '）' | ')' | '】' | '》' | '"' | '\'')
}

fn is_comma(ch: char) -> bool {
    matches!(ch, '、' | '，' | ',')
}

fn split_line_into_sentences(line: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut chars = line.chars().peekable();
    let mut current = String::new();

    while let Some(ch) = chars.next() {
        current.push(ch);
        if is_sentence_terminator(ch) {
            while let Some(&next) = chars.peek() {
                if is_sentence_terminator(next) {
                    current.push(chars.next().unwrap());
                } else {
                    break;
                }
            }
            while let Some(&next) = chars.peek() {
                if is_closing_bracket_or_quote(next) {
                    current.push(chars.next().unwrap());
                } else {
                    break;
                }
            }
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                sentences.push(trimmed.to_string());
            }
            current.clear();
        }
    }

    let trimmed = current.trim();
    if !trimmed.is_empty() {
        sentences.push(trimmed.to_string());
    }

    sentences
}

fn split_long_sentence(sentence: &str, max_chunk_chars: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest: Vec<char> = sentence.chars().collect();
    let min_cut = max_chunk_chars / 2;

    while rest.len() > max_chunk_chars {
        let window = &rest[..max_chunk_chars];
        let comma_cut = window
            .iter()
            .enumerate()
            .rev()
            .find(|(idx, ch)| *idx >= min_cut && is_comma(**ch))
            .map(|(idx, _)| idx + 1);
        let ws_cut = window
            .iter()
            .enumerate()
            .rev()
            .find(|(idx, ch)| *idx >= min_cut && ch.is_whitespace())
            .map(|(idx, _)| idx + 1);
        let mut cut = comma_cut.or(ws_cut).unwrap_or(max_chunk_chars);

        // Keep sentence-ending punctuation and closing brackets/quotes attached to preceding text.
        if cut < rest.len()
            && (is_sentence_terminator(rest[cut]) || is_closing_bracket_or_quote(rest[cut]))
        {
            let mut adj = cut;
            while adj > 0
                && (is_sentence_terminator(rest[adj - 1])
                    || is_closing_bracket_or_quote(rest[adj - 1]))
            {
                adj -= 1;
            }
            if adj > 1 {
                adj -= 1;
            }
            if adj > 0 {
                cut = adj;
            }
        }

        let head: String = rest[..cut].iter().collect();
        let trimmed_head = head.trim();
        if !trimmed_head.is_empty() {
            parts.push(trimmed_head.to_string());
        }

        let tail: String = rest[cut..].iter().collect();
        rest = tail.trim().chars().collect();
    }

    if !rest.is_empty() {
        parts.push(rest.into_iter().collect());
    }

    parts
}

fn split_segment_text(text: &str, opts: SplitOptions) -> Result<Vec<(String, u32)>, SplitError> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");

    // Group non-empty lines into paragraphs separated by one or more blank lines.
    let mut paragraphs: Vec<Vec<String>> = Vec::new();
    let mut current_para: Vec<String> = Vec::new();
    for line in normalized.split('\n') {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !current_para.is_empty() {
                paragraphs.push(std::mem::take(&mut current_para));
            }
        } else {
            current_para.push(trimmed.to_string());
        }
    }
    if !current_para.is_empty() {
        paragraphs.push(current_para);
    }

    if paragraphs.is_empty() {
        return Err(SplitError::EmptyText);
    }

    let mut out = Vec::new();
    for (p_idx, lines) in paragraphs.iter().enumerate() {
        let is_last_para = p_idx + 1 == paragraphs.len();
        let mut sentences = Vec::new();
        for line in lines {
            sentences.extend(split_line_into_sentences(line));
        }
        for (s_idx, sentence) in sentences.iter().enumerate() {
            let is_last_sentence = s_idx + 1 == sentences.len();
            let trailing_pause = if is_last_para && is_last_sentence {
                0
            } else if is_last_sentence {
                opts.paragraph_pause_ms
            } else {
                opts.sentence_pause_ms
            };
            let parts = split_long_sentence(sentence, opts.max_chunk_chars);
            for (part_idx, part) in parts.iter().enumerate() {
                let is_last_part = part_idx + 1 == parts.len();
                let pause = if is_last_part { trailing_pause } else { 0 };
                out.push((part.clone(), pause));
            }
        }
    }

    if out.is_empty() {
        return Err(SplitError::EmptyText);
    }
    Ok(out)
}

/// Splits dialogue segments into synthesis chunks with planned trailing pauses.
pub fn build_dialogue_chunks(
    segments: &[DialogueSegment],
    opts: SplitOptions,
) -> Result<Vec<SynthesisChunk>, SplitError> {
    if opts.max_chunk_chars == 0 {
        return Err(SplitError::InvalidMaxChunkChars);
    }
    if segments.is_empty() {
        return Err(SplitError::EmptySegments);
    }

    let mut chunks = Vec::new();
    for (seg_idx, seg) in segments.iter().enumerate() {
        let seg_chunks = split_segment_text(&seg.text, opts)?;
        let is_last_seg = seg_idx + 1 == segments.len();
        let next_seg = segments.get(seg_idx + 1);

        for (chunk_idx, (text, inner_pause)) in seg_chunks.iter().enumerate() {
            let is_last_chunk = chunk_idx + 1 == seg_chunks.len();
            let pause_after_ms = if !is_last_chunk {
                *inner_pause
            } else if is_last_seg {
                0
            } else if let Some(explicit) = seg.pause_after_ms {
                explicit
            } else if seg.topic_break {
                opts.topic_break_pause_ms
            } else if next_seg.is_some_and(|next| next.voice != seg.voice) {
                opts.speaker_change_pause_ms
            } else {
                opts.sentence_pause_ms
            };

            chunks.push(SynthesisChunk {
                text: text.clone(),
                voice: seg.voice,
                speed: seg.speed,
                pause_after_ms,
            });
        }
    }

    Ok(chunks)
}

#[cfg(test)]
mod tests {
    use super::{DialogueSegment, SplitError, SplitOptions, SynthesisChunk, build_dialogue_chunks};

    fn default_opts() -> SplitOptions {
        SplitOptions {
            max_chunk_chars: 120,
            sentence_pause_ms: 250,
            paragraph_pause_ms: 600,
            speaker_change_pause_ms: 400,
            topic_break_pause_ms: 700,
        }
    }

    fn seg(text: &str, voice: u32) -> DialogueSegment {
        DialogueSegment {
            text: text.to_string(),
            voice,
            speed: 1.0,
            topic_break: false,
            pause_after_ms: None,
        }
    }

    #[test]
    fn splits_paragraphs_lines_sentences_and_attaches_closing_quotes() {
        let input = "\r\n「こんにちは。」次の文！\r\n改行された文。\r\n\r\n新しい段落？\n";
        let chunks = build_dialogue_chunks(&[seg(input, 3)], default_opts()).unwrap();
        assert_eq!(
            chunks,
            vec![
                SynthesisChunk {
                    text: "「こんにちは。」".to_string(),
                    voice: 3,
                    speed: 1.0,
                    pause_after_ms: 250,
                },
                SynthesisChunk {
                    text: "次の文！".to_string(),
                    voice: 3,
                    speed: 1.0,
                    pause_after_ms: 250,
                },
                SynthesisChunk {
                    text: "改行された文。".to_string(),
                    voice: 3,
                    speed: 1.0,
                    pause_after_ms: 600,
                },
                SynthesisChunk {
                    text: "新しい段落？".to_string(),
                    voice: 3,
                    speed: 1.0,
                    pause_after_ms: 0,
                },
            ]
        );
    }

    #[test]
    fn keeps_multiple_punctuation_and_hanging_brackets_attached() {
        let chunks =
            build_dialogue_chunks(&[seg("本当ですか！？』次です。", 2)], default_opts()).unwrap();
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].text, "本当ですか！？』");
        assert_eq!(chunks[0].pause_after_ms, 250);
        assert_eq!(chunks[1].text, "次です。");
        assert_eq!(chunks[1].pause_after_ms, 0);
    }

    #[test]
    fn splits_long_sentence_preferring_commas_then_whitespace_with_zero_intra_pause() {
        let opts = SplitOptions {
            max_chunk_chars: 10,
            ..default_opts()
        };
        // Comma at char index 6 (>= 10 / 2) is preferred over whitespace at index 8.
        let text = "ああああああ、い うううう。";
        let chunks = build_dialogue_chunks(&[seg(text, 3)], opts).unwrap();
        assert_eq!(
            chunks,
            vec![
                SynthesisChunk {
                    text: "ああああああ、".to_string(),
                    voice: 3,
                    speed: 1.0,
                    pause_after_ms: 0,
                },
                SynthesisChunk {
                    text: "い うううう。".to_string(),
                    voice: 3,
                    speed: 1.0,
                    pause_after_ms: 0,
                },
            ]
        );

        // Comma at index 2 (< 5) is ignored; whitespace at index 6 (>= 5) is used.
        let ws_text = "ああ、いいい うううう。";
        let ws_chunks = build_dialogue_chunks(&[seg(ws_text, 3)], opts).unwrap();
        assert_eq!(ws_chunks.len(), 2);
        assert_eq!(ws_chunks[0].text, "ああ、いいい");
        assert_eq!(ws_chunks[0].pause_after_ms, 0);
        assert_eq!(ws_chunks[1].text, "うううう。");

        // No delimiter at >= half: hard cut at max_chunk_chars with 0ms between parts.
        let hard = "あ".repeat(25);
        let hard_chunks = build_dialogue_chunks(&[seg(&hard, 3)], opts).unwrap();
        assert_eq!(hard_chunks.len(), 3);
        assert_eq!(hard_chunks[0].text.chars().count(), 10);
        assert_eq!(hard_chunks[0].pause_after_ms, 0);
        assert_eq!(hard_chunks[1].text.chars().count(), 10);
        assert_eq!(hard_chunks[1].pause_after_ms, 0);
        assert_eq!(hard_chunks[2].text.chars().count(), 5);
        assert_eq!(hard_chunks[2].pause_after_ms, 0);
    }

    #[test]
    fn enforces_segment_end_pause_precedence_and_zero_trailing_pause() {
        let segments = vec![
            DialogueSegment {
                text: "同一話者一。".to_string(),
                voice: 2,
                speed: 1.0,
                topic_break: false,
                pause_after_ms: None,
            },
            DialogueSegment {
                text: "同一話者二。".to_string(),
                voice: 2,
                speed: 1.1,
                topic_break: false,
                pause_after_ms: None,
            },
            DialogueSegment {
                text: "話題切替。".to_string(),
                voice: 3,
                speed: 1.2,
                topic_break: true,
                pause_after_ms: None,
            },
            DialogueSegment {
                text: "明示ゼロ。".to_string(),
                voice: 2,
                speed: 1.0,
                topic_break: true,
                pause_after_ms: Some(0),
            },
            DialogueSegment {
                text: "明示長め。".to_string(),
                voice: 3,
                speed: 1.0,
                topic_break: false,
                pause_after_ms: Some(1500),
            },
            DialogueSegment {
                text: "最終発話。".to_string(),
                voice: 3,
                speed: 1.0,
                topic_break: true,
                pause_after_ms: Some(900),
            },
        ];

        let chunks = build_dialogue_chunks(&segments, default_opts()).unwrap();
        let pauses: Vec<u32> = chunks.iter().map(|c| c.pause_after_ms).collect();
        assert_eq!(pauses, vec![250, 400, 700, 0, 1500, 0]);
        assert_eq!(chunks[2].speed, 1.2);
    }

    #[test]
    fn preserves_hanging_closing_quotes_on_long_sentence_split() {
        let s121 = format!("「{}。」", "あ".repeat(118));
        let c121 = build_dialogue_chunks(&[seg(&s121, 3)], default_opts()).unwrap();
        assert_eq!(c121.len(), 2);
        assert_eq!(c121[0].text.chars().count(), 118);
        assert_eq!(c121[1].text, "あ。」");
        assert_eq!(c121[0].pause_after_ms, 0);
        assert_eq!(c121[1].pause_after_ms, 0);

        let s122 = format!("「{}。」", "あ".repeat(119));
        let c122 = build_dialogue_chunks(&[seg(&s122, 3)], default_opts()).unwrap();
        assert_eq!(c122.len(), 2);
        assert_eq!(c122[0].text.chars().count(), 119);
        assert_eq!(c122[1].text, "あ。」");

        // All-punctuation input must still make progress and terminate cleanly.
        let opts = SplitOptions {
            max_chunk_chars: 10,
            ..default_opts()
        };
        let punct = "。".repeat(15);
        let p_chunks = build_dialogue_chunks(&[seg(&punct, 3)], opts).unwrap();
        assert_eq!(p_chunks.len(), 2);
        assert_eq!(p_chunks[0].text.chars().count(), 10);
        assert_eq!(p_chunks[1].text.chars().count(), 5);
    }

    #[test]
    fn rejects_empty_segments_empty_text_and_zero_chunk_size() {
        assert_eq!(
            build_dialogue_chunks(&[], default_opts()),
            Err(SplitError::EmptySegments)
        );
        assert_eq!(
            build_dialogue_chunks(&[seg("  \r\n\t ", 3)], default_opts()),
            Err(SplitError::EmptyText)
        );
        assert_eq!(
            build_dialogue_chunks(
                &[seg("こんにちは", 3)],
                SplitOptions {
                    max_chunk_chars: 0,
                    ..default_opts()
                }
            ),
            Err(SplitError::InvalidMaxChunkChars)
        );
    }
}
