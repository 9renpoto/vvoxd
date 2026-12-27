import type {
  IAuthenticateGeneric,
  ICredentialTestRequest,
  ICredentialType,
  Icon,
  INodeProperties,
} from "n8n-workflow";

export class VvoxdApi implements ICredentialType {
  name = "vvoxdApi";

  displayName = "Vvoxd API";

  icon: Icon = {
    light: "file:vvoxd.svg",
    dark: "file:vvoxd.svg",
  };

  documentationUrl = "https://github.com/9renpoto/vvoxd";

  properties: INodeProperties[] = [
    {
      displayName: "Base URL",
      name: "baseUrl",
      type: "string",
      default: "http://vvoxd:8000",
      placeholder: "http://vvoxd:8000",
      required: true,
      description:
        "Base URL of the vvoxd HTTP TTS gateway (trailing slashes are normalized automatically)",
    },
  ];

  // v0.1 assumes a trusted network boundary with no gateway auth header.
  authenticate: IAuthenticateGeneric = {
    type: "generic",
    properties: {},
  };

  test: ICredentialTestRequest = {
    request: {
      baseURL: '={{$credentials.baseUrl.replace(/\\/+$/, "")}}',
      url: "/healthz",
      method: "GET",
    },
  };
}
