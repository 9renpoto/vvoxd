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
npm ci
npm run lint
npm run build
npm run test:coverage
npm pack --dry-run --json | node ../../.github/scripts/verify-n8n-node-pack.js
```

## Releasing

`n8n-nodes-vvoxd` is released in lockstep with `vvoxd` when a GitHub Release (`vX.Y.Z`) is published ([ADR 0001](../../docs/adr/0001-monorepo-layout-and-distribution.md)).

The [`.github/workflows/release.yml`](../../.github/workflows/release.yml) workflow:

1. Verifies that the release tag matches `Cargo.toml`, `Cargo.lock`, `packages/n8n-nodes-vvoxd/package.json`, and `packages/n8n-nodes-vvoxd/package-lock.json`.
2. Runs `npm ci`, `npm run lint`, `npm run build`, `npm test`, and tarball file verification (`verify-n8n-node-pack.js`).
3. Publishes the package with `npm publish --provenance --access public` using OIDC Trusted Publishing (`id-token: write`, no `NPM_TOKEN` secret).

### One-time npm Trusted Publishing setup

On [npmjs.com](https://www.npmjs.com/), open the `n8n-nodes-vvoxd` package **Settings → Trusted Publisher → GitHub Actions** and configure:

| Field | Value |
| --- | --- |
| Repository owner | `9renpoto` |
| Repository name | `vvoxd` |
| Workflow filename | `release.yml` |
| Environment | *(leave empty)* |

npm requires the package to exist on npmjs.com before a Trusted Publisher can be attached. For the very first setup, publish an initial version once from an authorized maintainer account, attach the Trusted Publisher above, and then publish subsequent releases tokenlessly from GitHub Releases.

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
npm ci
npm run lint
npm run build
npm run test:coverage
npm pack --dry-run --json | node ../../.github/scripts/verify-n8n-node-pack.js
```

## リリース手順

`n8n-nodes-vvoxd` は GitHub Release（`vX.Y.Z`）の公開を契機に、`vvoxd` 本体と同一バージョン（lockstep）で公開されます（[ADR 0001](../../docs/adr/0001-monorepo-layout-and-distribution.md)）。

[`.github/workflows/release.yml`](../../.github/workflows/release.yml) ワークフローは以下を実行します。

1. リリースタグと `Cargo.toml`・`Cargo.lock`・`packages/n8n-nodes-vvoxd/package.json`・`packages/n8n-nodes-vvoxd/package-lock.json` のバージョン一致を検証します。
2. `npm ci`・`npm run lint`・`npm run build`・`npm test` および公開 tarball 内容の検証（`verify-n8n-node-pack.js`）を実行します。
3. OIDC Trusted Publishing（`id-token: write`、`NPM_TOKEN` シークレット不要）により `npm publish --provenance --access public` で公開します。

### 初回の npm Trusted Publishing 設定

[npmjs.com](https://www.npmjs.com/) で `n8n-nodes-vvoxd` パッケージの **Settings → Trusted Publisher → GitHub Actions** を開き、以下を設定します。

| 項目 | 値 |
| --- | --- |
| Repository owner | `9renpoto` |
| Repository name | `vvoxd` |
| Workflow filename | `release.yml` |
| Environment | *（空欄）* |

npm の仕様上、Trusted Publisher を紐付けるにはパッケージが npmjs.com 上に既に存在している必要があります。初回のみメンテナーアカウントから初期バージョンを一度公開したうえで上記 Trusted Publisher を設定すると、以降のリリースを GitHub Release からトークンレスで公開できます。

## ライセンス

MIT

</details>
