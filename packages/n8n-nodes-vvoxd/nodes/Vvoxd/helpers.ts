export type ResponseFormat = "mp3" | "wav";

export interface DialogueSegmentPayload {
  text: string;
  voice?: number | string;
  speed?: number;
  topic_break?: boolean;
  pause_after_ms?: number;
}

export interface DialogueRequestPayload {
  segments: DialogueSegmentPayload[];
  speed?: number;
  response_format: ResponseFormat;
}

export interface UiSegmentInput {
  text?: string;
  voice?: string | number;
  speed?: string | number;
  topicBreak?: boolean;
  pauseAfterMs?: string | number;
}

export interface VoiceRecord {
  id: number;
  speaker: string;
  style: string;
  name: string;
  speaker_uuid: string;
  type?: string;
}

export interface VoiceOption {
  name: string;
  value: string;
}

export function normalizeBaseUrl(raw: string): string {
  const trimmed = raw.trim().replace(/\/+$/, "");
  if (!trimmed.startsWith("http://") && !trimmed.startsWith("https://")) {
    throw new Error("Base URL must start with http:// or https://");
  }
  return trimmed;
}

export function resolveVoiceInput(raw: unknown): number | undefined {
  if (raw === undefined || raw === null || raw === "") {
    return undefined;
  }
  if (typeof raw === "number") {
    if (!Number.isInteger(raw) || raw < 0) {
      throw new Error(`Invalid voice ID: ${String(raw)}`);
    }
    return raw;
  }
  if (typeof raw === "string") {
    const trimmed = raw.trim();
    if (trimmed === "") {
      return undefined;
    }
    if (!/^\d+$/.test(trimmed)) {
      throw new Error(`Invalid voice ID: ${raw}`);
    }
    return Number.parseInt(trimmed, 10);
  }
  throw new Error("Voice ID must be a non-negative integer or numeric string");
}

function parseOptionalSpeed(raw: unknown): number | undefined {
  if (raw === undefined || raw === null || raw === "") {
    return undefined;
  }
  const num = typeof raw === "number" ? raw : Number(String(raw).trim());
  if (!Number.isFinite(num) || num < 0.5 || num > 2.0) {
    throw new Error(`Speed must be between 0.5 and 2.0 (got ${String(raw)})`);
  }
  return num;
}

function parseOptionalPauseMs(raw: unknown): number | undefined {
  if (raw === undefined || raw === null || raw === "") {
    return undefined;
  }
  const str = String(raw).trim();
  if (!/^\d+$/.test(str)) {
    throw new Error(
      `pause_after_ms must be an integer between 0 and 5000 (got ${str})`,
    );
  }
  const num = Number.parseInt(str, 10);
  if (num < 0 || num > 5000) {
    throw new Error(`pause_after_ms must be between 0 and 5000 (got ${num})`);
  }
  return num;
}

export function buildSpeechPayload(input: {
  text: string;
  voice?: unknown;
  speed?: unknown;
  responseFormat: ResponseFormat;
}): DialogueRequestPayload {
  if (typeof input.text !== "string" || input.text.trim() === "") {
    throw new Error("Text must not be empty");
  }
  const segment: DialogueSegmentPayload = { text: input.text };
  const voice = resolveVoiceInput(input.voice);
  if (voice !== undefined) {
    segment.voice = voice;
  }
  const speed = parseOptionalSpeed(input.speed);
  return {
    segments: [segment],
    ...(speed !== undefined ? { speed } : {}),
    response_format: input.responseFormat,
  };
}

export function buildDialoguePayloadFromUi(input: {
  segments: UiSegmentInput[];
  speed?: unknown;
  responseFormat: ResponseFormat;
}): DialogueRequestPayload {
  if (!Array.isArray(input.segments) || input.segments.length === 0) {
    throw new Error("At least one segment is required");
  }
  const segments: DialogueSegmentPayload[] = input.segments.map((item, idx) => {
    if (typeof item.text !== "string" || item.text.trim() === "") {
      throw new Error(`Segment ${idx + 1} text must not be empty`);
    }
    const seg: DialogueSegmentPayload = { text: item.text };
    const voice = resolveVoiceInput(item.voice);
    if (voice !== undefined) {
      seg.voice = voice;
    }
    const speed = parseOptionalSpeed(item.speed);
    if (speed !== undefined) {
      seg.speed = speed;
    }
    if (item.topicBreak) {
      seg.topic_break = true;
    }
    const pauseAfterMs = parseOptionalPauseMs(item.pauseAfterMs);
    if (pauseAfterMs !== undefined) {
      seg.pause_after_ms = pauseAfterMs;
    }
    return seg;
  });
  const defaultSpeed = parseOptionalSpeed(input.speed);
  return {
    segments,
    ...(defaultSpeed !== undefined ? { speed: defaultSpeed } : {}),
    response_format: input.responseFormat,
  };
}

function safeJsonParse(
  raw: string,
): { ok: true; value: unknown } | { ok: false } {
  try {
    return { ok: true, value: JSON.parse(raw) };
  } catch {
    return { ok: false };
  }
}

export function buildDialoguePayloadFromJson(input: {
  segmentsJson: unknown;
  speed?: unknown;
  responseFormat: ResponseFormat;
}): DialogueRequestPayload {
  let raw: unknown = input.segmentsJson;
  if (typeof raw === "string") {
    const parsed = safeJsonParse(raw);
    if (!parsed.ok) {
      throw new Error("Segments JSON must be valid JSON");
    }
    raw = parsed.value;
  }
  if (!Array.isArray(raw) || raw.length === 0) {
    throw new Error("Segments JSON must be a non-empty array");
  }
  const segments: DialogueSegmentPayload[] = raw.map((entry, idx) => {
    if (!entry || typeof entry !== "object" || Array.isArray(entry)) {
      throw new Error(`Segment ${idx + 1} must be an object`);
    }
    const rec = entry as Record<string, unknown>;
    if (typeof rec.text !== "string" || rec.text.trim() === "") {
      throw new Error(`Segment ${idx + 1} text must not be empty`);
    }
    const seg: DialogueSegmentPayload = { text: rec.text };
    const voice = resolveVoiceInput(rec.voice);
    if (voice !== undefined) {
      seg.voice = voice;
    }
    const speed = parseOptionalSpeed(rec.speed);
    if (speed !== undefined) {
      seg.speed = speed;
    }
    if (rec.topic_break !== undefined) {
      if (typeof rec.topic_break !== "boolean") {
        throw new Error(`Segment ${idx + 1} topic_break must be a boolean`);
      }
      seg.topic_break = rec.topic_break;
    }
    const pauseAfterMs = parseOptionalPauseMs(rec.pause_after_ms);
    if (pauseAfterMs !== undefined) {
      seg.pause_after_ms = pauseAfterMs;
    }
    return seg;
  });
  const defaultSpeed = parseOptionalSpeed(input.speed);
  return {
    segments,
    ...(defaultSpeed !== undefined ? { speed: defaultSpeed } : {}),
    response_format: input.responseFormat,
  };
}

export function mimeTypeForFormat(format: ResponseFormat): string {
  return format === "wav" ? "audio/wav" : "audio/mpeg";
}

export function defaultFileName(
  operation: "speech" | "dialogue",
  format: ResponseFormat,
): string {
  return `${operation}.${format}`;
}

export function mapVoicesToOptions(voices: VoiceRecord[]): VoiceOption[] {
  return voices.map((voice) => ({
    name: `${voice.name} [${voice.id}]`,
    value: String(voice.id),
  }));
}
