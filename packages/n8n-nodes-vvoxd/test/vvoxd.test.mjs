import assert from "node:assert/strict";
import { createRequire } from "node:module";
import test from "node:test";

const require = createRequire(import.meta.url);
const {
  buildDialoguePayloadFromJson,
  buildDialoguePayloadFromUi,
  buildSpeechPayload,
  defaultFileName,
  mapVoicesToOptions,
  mimeTypeForFormat,
  normalizeBaseUrl,
  resolveVoiceInput,
} = require("../dist/nodes/Vvoxd/helpers.js");
const { VvoxdApi } = require("../dist/credentials/VvoxdApi.credentials.js");
const { Vvoxd } = require("../dist/nodes/Vvoxd/Vvoxd.node.js");

function createExecuteContext(params, options = {}) {
  const requests = [];
  const prepared = [];
  const ctx = {
    getInputData: () => options.items ?? [{ json: {} }],
    getCredentials: async () => ({
      baseUrl: options.baseUrl ?? "http://vvoxd:8000/",
    }),
    getNodeParameter: (name, _itemIndex, fallback) => {
      if (Object.hasOwn(params, name)) {
        return params[name];
      }
      return fallback;
    },
    continueOnFail: () => Boolean(options.continueOnFail),
    getNode: () => ({ name: "vvoxd" }),
    helpers: {
      httpRequestWithAuthentication: async (_credName, req) => {
        requests.push(req);
        if (options.httpRequest) {
          return options.httpRequest(req);
        }
        return Buffer.from("audio-bytes");
      },
      prepareBinaryData: async (buffer, fileName, mimeType) => {
        prepared.push({ buffer, fileName, mimeType });
        return { data: buffer.toString("base64"), fileName, mimeType };
      },
    },
  };
  return { ctx, requests, prepared };
}

test("normalizeBaseUrl trims trailing slashes and rejects non-HTTP URLs", () => {
  assert.equal(normalizeBaseUrl("http://vvoxd:8000///"), "http://vvoxd:8000");
  assert.equal(normalizeBaseUrl(" https://tts.example.com/ "), "https://tts.example.com");
  assert.throws(() => normalizeBaseUrl("ftp://example.com"), /http/i);
});

test("resolveVoiceInput handles empty, integers, numeric strings, and invalid values", () => {
  assert.equal(resolveVoiceInput(undefined), undefined);
  assert.equal(resolveVoiceInput(""), undefined);
  assert.equal(resolveVoiceInput("  "), undefined);
  assert.equal(resolveVoiceInput(3), 3);
  assert.equal(resolveVoiceInput("12"), 12);
  assert.throws(() => resolveVoiceInput(-1), /voice/i);
  assert.throws(() => resolveVoiceInput(1.5), /voice/i);
  assert.throws(() => resolveVoiceInput("abc"), /voice/i);
  assert.throws(() => resolveVoiceInput(true), /voice/i);
});

test("payload builders validate and construct expected dialogue payloads", () => {
  assert.deepEqual(
    buildSpeechPayload({
      text: "Hello",
      voice: "3",
      speed: 1.2,
      responseFormat: "mp3",
    }),
    {
      segments: [{ text: "Hello", voice: 3 }],
      speed: 1.2,
      response_format: "mp3",
    },
  );
  assert.throws(() => buildSpeechPayload({ text: "   ", responseFormat: "mp3" }), /empty/i);
  assert.throws(
    () => buildSpeechPayload({ text: "hi", speed: 2.5, responseFormat: "mp3" }),
    /speed/i,
  );

  assert.deepEqual(
    buildDialoguePayloadFromUi({
      segments: [
        { text: "One", voice: "2", speed: "1.1", topicBreak: true, pauseAfterMs: "0" },
        { text: "Two" },
      ],
      speed: 1.0,
      responseFormat: "wav",
    }),
    {
      segments: [
        { text: "One", voice: 2, speed: 1.1, topic_break: true, pause_after_ms: 0 },
        { text: "Two" },
      ],
      speed: 1.0,
      response_format: "wav",
    },
  );
  assert.throws(
    () => buildDialoguePayloadFromUi({ segments: [], responseFormat: "mp3" }),
    /segment/i,
  );
  assert.throws(
    () =>
      buildDialoguePayloadFromUi({
        segments: [{ text: "hi", pauseAfterMs: "5001" }],
        responseFormat: "mp3",
      }),
    /5000/,
  );

  assert.deepEqual(
    buildDialoguePayloadFromJson({
      segmentsJson: JSON.stringify([{ text: "JSON", voice: 8, topic_break: false }]),
      responseFormat: "mp3",
    }),
    {
      segments: [{ text: "JSON", voice: 8, topic_break: false }],
      response_format: "mp3",
    },
  );
  assert.throws(
    () => buildDialoguePayloadFromJson({ segmentsJson: "{bad", responseFormat: "mp3" }),
    /json/i,
  );
  assert.throws(
    () => buildDialoguePayloadFromJson({ segmentsJson: [], responseFormat: "mp3" }),
    /array/i,
  );
  assert.throws(
    () =>
      buildDialoguePayloadFromJson({
        segmentsJson: [{ text: "hi", topic_break: "yes" }],
        responseFormat: "mp3",
      }),
    /boolean/i,
  );
});

test("format helpers and credential definition match contract", () => {
  assert.equal(mimeTypeForFormat("mp3"), "audio/mpeg");
  assert.equal(mimeTypeForFormat("wav"), "audio/wav");
  assert.equal(defaultFileName("speech", "mp3"), "speech.mp3");
  assert.equal(defaultFileName("dialogue", "wav"), "dialogue.wav");
  assert.deepEqual(
    mapVoicesToOptions([
      { id: 3, speaker: "Alpha", style: "Normal", name: "Alpha (Normal)", speaker_uuid: "u1" },
    ]),
    [{ name: "Alpha (Normal) [3]", value: "3" }],
  );

  const cred = new VvoxdApi();
  assert.equal(cred.name, "vvoxdApi");
  assert.equal(cred.properties[0].default, "http://vvoxd:8000");
  assert.equal(cred.test.request.url, "/healthz");
});

test("Vvoxd node executes speech, dialogue (UI & JSON), listVoices, loadOptions, and continueOnFail", async () => {
  const node = new Vvoxd();

  // Speech
  const speech = createExecuteContext({
    operation: "speech",
    text: "Hello",
    voice: "3",
    speed: 1.2,
    responseFormat: "mp3",
    binaryPropertyName: "audio",
    options: { fileName: "custom.mp3", timeoutMs: 30000 },
  });
  const [speechOut] = await node.execute.call(speech.ctx);
  assert.equal(speech.requests[0].url, "http://vvoxd:8000/v1/audio/dialogue");
  assert.equal(speech.requests[0].timeout, 30000);
  assert.deepEqual(speech.requests[0].body, {
    segments: [{ text: "Hello", voice: 3 }],
    speed: 1.2,
    response_format: "mp3",
  });
  assert.equal(speechOut[0].binary.audio.fileName, "custom.mp3");
  assert.equal(speechOut[0].binary.audio.mimeType, "audio/mpeg");

  // Dialogue UI
  const dialogueUi = createExecuteContext({
    operation: "dialogue",
    inputMode: "ui",
    segmentsUi: { segment: [{ text: "A", voice: "2" }, { text: "B", voice: "3" }] },
    speed: 1.0,
    responseFormat: "wav",
    binaryPropertyName: "data",
    options: {},
  });
  const [uiOut] = await node.execute.call(dialogueUi.ctx);
  assert.equal(dialogueUi.requests[0].timeout, 900_000);
  assert.equal(uiOut[0].binary.data.fileName, "dialogue.wav");
  assert.equal(uiOut[0].binary.data.mimeType, "audio/wav");

  // Dialogue JSON
  const dialogueJson = createExecuteContext({
    operation: "dialogue",
    inputMode: "json",
    segmentsJson: [{ text: "From LLM", voice: 3 }],
    speed: 1.0,
    responseFormat: "mp3",
    binaryPropertyName: "data",
    options: {},
  });
  const [jsonOut] = await node.execute.call(dialogueJson.ctx);
  assert.equal(jsonOut[0].json.segmentCount, 1);

  // List Voices
  const voicesResp = {
    voices: [
      { id: 3, speaker: "Alpha", style: "Normal", name: "Alpha (Normal)", speaker_uuid: "u1" },
    ],
  };
  const list = createExecuteContext(
    { operation: "listVoices", options: {} },
    { httpRequest: async () => voicesResp },
  );
  const [listOut] = await node.execute.call(list.ctx);
  assert.equal(list.requests[0].url, "http://vvoxd:8000/v1/voices");
  assert.equal(listOut[0].json.id, 3);

  // loadOptions.getVoices
  const loaded = await node.methods.loadOptions.getVoices.call(list.ctx);
  assert.deepEqual(loaded, [{ name: "Alpha (Normal) [3]", value: "3" }]);

  // continueOnFail
  const failing = createExecuteContext(
    { operation: "speech", text: "   ", responseFormat: "mp3", options: {} },
    { continueOnFail: true },
  );
  const [failOut] = await node.execute.call(failing.ctx);
  assert.match(failOut[0].json.error, /empty/i);
});
