import type {
  IDataObject,
  IExecuteFunctions,
  ILoadOptionsFunctions,
  INodeExecutionData,
  INodePropertyOptions,
  INodeType,
  INodeTypeDescription,
} from "n8n-workflow";
import { NodeConnectionTypes, NodeOperationError } from "n8n-workflow";

import {
  buildDialoguePayloadFromJson,
  buildDialoguePayloadFromUi,
  buildSpeechPayload,
  type DialogueRequestPayload,
  defaultFileName,
  mapVoicesToOptions,
  mimeTypeForFormat,
  normalizeBaseUrl,
  type ResponseFormat,
  type UiSegmentInput,
  type VoiceRecord,
} from "./helpers";

const DEFAULT_TIMEOUT_MS = 900_000;

export class Vvoxd implements INodeType {
  description: INodeTypeDescription = {
    displayName: "vvoxd",
    name: "vvoxd",
    icon: { light: "file:vvoxd.svg", dark: "file:vvoxd.svg" },
    group: ["transform"],
    version: 1,
    subtitle: '={{$parameter["operation"]}}',
    description:
      "Synthesize single- and multi-speaker speech via the vvoxd HTTP TTS gateway",
    defaults: {
      name: "vvoxd",
    },
    usableAsTool: true,
    inputs: [NodeConnectionTypes.Main],
    outputs: [NodeConnectionTypes.Main],
    credentials: [
      {
        name: "vvoxdApi",
        required: true,
      },
    ],
    properties: [
      {
        displayName: "Operation",
        name: "operation",
        type: "options",
        noDataExpression: true,
        options: [
          {
            name: "Dialogue",
            value: "dialogue",
            action: "Synthesize multi speaker dialogue",
            description:
              "Synthesize multiple segments with per-segment voices and pauses",
          },
          {
            name: "List Voices",
            value: "listVoices",
            action: "List available voices",
            description: "Fetch flattened voices from GET /v1/voices",
          },
          {
            name: "Speech",
            value: "speech",
            action: "Synthesize speech",
            description:
              "Synthesize a single text input using POST /v1/audio/dialogue",
          },
        ],
        default: "speech",
      },
      {
        displayName: "Text",
        name: "text",
        type: "string",
        typeOptions: {
          rows: 4,
        },
        default: "",
        required: true,
        displayOptions: {
          show: {
            operation: ["speech"],
          },
        },
        description: "Text to synthesize",
      },
      {
        displayName: "Voice Name or ID",
        name: "voice",
        type: "options",
        typeOptions: {
          loadOptionsMethod: "getVoices",
        },
        default: "",
        displayOptions: {
          show: {
            operation: ["speech"],
          },
        },
        description:
          'Choose from the list, or specify an ID using an <a href="https://docs.n8n.io/code/expressions/">expression</a>',
      },
      {
        displayName: "Input Mode",
        name: "inputMode",
        type: "options",
        options: [
          {
            name: "Segments (UI)",
            value: "ui",
          },
          {
            name: "Segments (JSON)",
            value: "json",
          },
        ],
        default: "ui",
        displayOptions: {
          show: {
            operation: ["dialogue"],
          },
        },
      },
      {
        displayName: "Segments",
        name: "segmentsUi",
        type: "fixedCollection",
        typeOptions: {
          multipleValues: true,
        },
        default: {},
        placeholder: "Add Segment",
        displayOptions: {
          show: {
            operation: ["dialogue"],
            inputMode: ["ui"],
          },
        },
        options: [
          {
            name: "segment",
            displayName: "Segment",
            values: [
              {
                displayName: "Pause After (MS)",
                name: "pauseAfterMs",
                type: "string",
                default: "",
                placeholder: "400",
                description: "Optional explicit pause between 0 and 5000 ms",
              },
              {
                displayName: "Speed Override",
                name: "speed",
                type: "string",
                default: "",
                placeholder: "1.0",
                description: "Optional per-segment speed between 0.5 and 2.0",
              },
              {
                displayName: "Text",
                name: "text",
                type: "string",
                typeOptions: {
                  rows: 3,
                },
                default: "",
                required: true,
              },
              {
                displayName: "Topic Break",
                name: "topicBreak",
                type: "boolean",
                default: false,
                description:
                  "Whether to insert a longer topic-break pause after this segment",
              },
              {
                displayName: "Voice Name or ID",
                name: "voice",
                type: "options",
                typeOptions: {
                  loadOptionsMethod: "getVoices",
                },
                default: "",
                description:
                  'Choose from the list, or specify an ID using an <a href="https://docs.n8n.io/code/expressions/">expression</a>',
              },
            ],
          },
        ],
      },
      {
        displayName: "Segments JSON",
        name: "segmentsJson",
        type: "json",
        default: "[]",
        required: true,
        displayOptions: {
          show: {
            operation: ["dialogue"],
            inputMode: ["json"],
          },
        },
        description:
          "JSON array of segment objects matching POST /v1/audio/dialogue",
      },
      {
        displayName: "Speed",
        name: "speed",
        type: "number",
        typeOptions: {
          minValue: 0.5,
          maxValue: 2.0,
          numberPrecision: 2,
        },
        default: 1.0,
        displayOptions: {
          show: {
            operation: ["speech", "dialogue"],
          },
        },
        description: "Speech rate between 0.5 and 2.0",
      },
      {
        displayName: "Response Format",
        name: "responseFormat",
        type: "options",
        options: [
          {
            name: "MP3 (CBR)",
            value: "mp3",
          },
          {
            name: "WAV (PCM 16-Bit)",
            value: "wav",
          },
        ],
        default: "mp3",
        displayOptions: {
          show: {
            operation: ["speech", "dialogue"],
          },
        },
      },
      {
        displayName: "Binary Property",
        name: "binaryPropertyName",
        type: "string",
        default: "data",
        displayOptions: {
          show: {
            operation: ["speech", "dialogue"],
          },
        },
        description: "Name of the binary property to store the generated audio",
      },
      {
        displayName: "Options",
        name: "options",
        type: "collection",
        placeholder: "Add Option",
        default: {},
        options: [
          {
            displayName: "File Name",
            name: "fileName",
            type: "string",
            default: "",
            placeholder: "dialogue.mp3",
            description: "Override the generated binary file name",
          },
          {
            displayName: "Timeout (MS)",
            name: "timeoutMs",
            type: "number",
            typeOptions: {
              minValue: 1000,
            },
            default: DEFAULT_TIMEOUT_MS,
            description: "HTTP request timeout in milliseconds",
          },
        ],
      },
    ],
  };

  methods = {
    loadOptions: {
      async getVoices(
        this: ILoadOptionsFunctions,
      ): Promise<INodePropertyOptions[]> {
        const credentials = await this.getCredentials("vvoxdApi");
        const baseUrl = normalizeBaseUrl(String(credentials.baseUrl ?? ""));
        const response = (await this.helpers.httpRequestWithAuthentication.call(
          this,
          "vvoxdApi",
          {
            method: "GET",
            url: `${baseUrl}/v1/voices`,
            json: true,
          },
        )) as { voices?: VoiceRecord[] };
        return mapVoicesToOptions(response.voices ?? []);
      },
    },
  };

  async execute(this: IExecuteFunctions): Promise<INodeExecutionData[][]> {
    const items = this.getInputData();
    const credentials = await this.getCredentials("vvoxdApi");
    const baseUrl = normalizeBaseUrl(String(credentials.baseUrl ?? ""));
    const returnData: INodeExecutionData[] = [];

    for (let i = 0; i < items.length; i += 1) {
      try {
        const operation = this.getNodeParameter("operation", i) as
          | "speech"
          | "dialogue"
          | "listVoices";
        const options = this.getNodeParameter("options", i, {}) as {
          fileName?: string;
          timeoutMs?: number;
        };
        const timeout =
          typeof options.timeoutMs === "number" && options.timeoutMs > 0
            ? options.timeoutMs
            : DEFAULT_TIMEOUT_MS;

        if (operation === "listVoices") {
          const response =
            (await this.helpers.httpRequestWithAuthentication.call(
              this,
              "vvoxdApi",
              {
                method: "GET",
                url: `${baseUrl}/v1/voices`,
                json: true,
                timeout,
              },
            )) as { voices?: VoiceRecord[] };
          const voices = response.voices ?? [];
          for (const voice of voices) {
            returnData.push({
              json: voice as unknown as IDataObject,
              pairedItem: { item: i },
            });
          }
          continue;
        }

        const responseFormat = this.getNodeParameter(
          "responseFormat",
          i,
        ) as ResponseFormat;
        const speed = this.getNodeParameter("speed", i, 1.0) as number;
        const binaryPropertyName = this.getNodeParameter(
          "binaryPropertyName",
          i,
          "data",
        ) as string;

        let payload: DialogueRequestPayload;
        if (operation === "speech") {
          const text = this.getNodeParameter("text", i) as string;
          const voice = this.getNodeParameter("voice", i, "");
          payload = buildSpeechPayload({
            text,
            voice,
            speed,
            responseFormat,
          });
        } else {
          const inputMode = this.getNodeParameter("inputMode", i) as
            | "ui"
            | "json";
          if (inputMode === "ui") {
            const segmentsUi = this.getNodeParameter("segmentsUi", i, {}) as {
              segment?: UiSegmentInput[];
            };
            payload = buildDialoguePayloadFromUi({
              segments: segmentsUi.segment ?? [],
              speed,
              responseFormat,
            });
          } else {
            const segmentsJson = this.getNodeParameter("segmentsJson", i);
            payload = buildDialoguePayloadFromJson({
              segmentsJson,
              speed,
              responseFormat,
            });
          }
        }

        const rawAudio = (await this.helpers.httpRequestWithAuthentication.call(
          this,
          "vvoxdApi",
          {
            method: "POST",
            url: `${baseUrl}/v1/audio/dialogue`,
            body: payload,
            json: true,
            encoding: "arraybuffer",
            timeout,
          },
        )) as ArrayBuffer | Uint8Array | Buffer;

        const buffer = Buffer.isBuffer(rawAudio)
          ? rawAudio
          : Buffer.from(
              rawAudio instanceof Uint8Array
                ? rawAudio
                : new Uint8Array(rawAudio),
            );
        const fileName =
          options.fileName && options.fileName.trim() !== ""
            ? options.fileName.trim()
            : defaultFileName(operation, responseFormat);
        const mimeType = mimeTypeForFormat(responseFormat);

        const binaryData = await this.helpers.prepareBinaryData(
          buffer,
          fileName,
          mimeType,
        );
        returnData.push({
          json: {
            operation,
            responseFormat,
            mimeType,
            fileName,
            bytes: buffer.length,
            segmentCount: payload.segments.length,
          },
          binary: {
            [binaryPropertyName]: binaryData,
          },
          pairedItem: { item: i },
        });
      } catch (error) {
        if (this.continueOnFail()) {
          const message =
            error instanceof Error ? error.message : String(error);
          returnData.push({
            json: { error: message },
            pairedItem: { item: i },
          });
          continue;
        }
        throw new NodeOperationError(this.getNode(), error as Error, {
          itemIndex: i,
        });
      }
    }

    return [returnData];
  }
}
