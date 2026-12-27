# n8n-nodes-vvoxd

n8n community node for the `vvoxd` HTTP TTS gateway.

## Features

- **`vvoxdApi` credential** with automatic trailing-slash normalization and `GET /healthz` connection test.
- **Speech**: synthesizes a single text input through `POST /v1/audio/dialogue`.
- **Dialogue**: synthesizes multi-speaker scripts via either structured UI segments or raw JSON array expressions.
- **List Voices**: fetches flattened voices from `GET /v1/voices` and powers the dynamic voice dropdown (`loadOptions`).
- **Configurable output**: custom binary property name (default `data`), file name, and request timeout (default `900000` ms).
- **Zero runtime dependencies** (`peerDependencies: { "n8n-workflow": "*" }`).

## Development

```bash
npm install
npm run lint
npm run build
npm run test:coverage
```

## License

MIT

<details>
<summary>日本語</summary>

# n8n-nodes-vvoxd

`vvoxd` HTTP TTS ゲートウェイ向けの n8n コミュニティノードです。

## 主な機能

- **`vvoxdApi` Credential**: 末尾スラッシュの自動正規化および `GET /healthz` 接続テストに対応。
- **Speech**: 単一テキストを `POST /v1/audio/dialogue` 経由で合成。
- **Dialogue**: UI フォームまたは JSON 配列式で複数話者スクリプトを合成。
- **List Voices**: `GET /v1/voices` からフラット化済み話者一覧を取得し、動的ドロップダウン（`loadOptions`）にも利用。
- **出力設定**: バイナリプロパティ名（既定 `data`）、ファイル名、タイムアウト（既定 `900000` ms）を変更可能。
- **ランタイム依存ゼロ**（`peerDependencies: { "n8n-workflow": "*" }`）。

## 開発

```bash
npm install
npm run lint
npm run build
npm run test:coverage
```

## ライセンス

MIT

</details>
