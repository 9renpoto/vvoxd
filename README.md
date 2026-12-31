# vvoxd

[![Coverage](https://9renpoto.github.io/vvoxd/coverage.svg)](https://github.com/9renpoto/vvoxd)

Ultra-lightweight Rust HTTP TTS gateway in front of VOICEVOX-compatible engines, paired with the `n8n-nodes-vvoxd` community node in a single MIT-licensed monorepo.
The Japanese reading of vvoxd is **ブイボックスディー**.

## Highlights

- **Minimal container footprint**: statically linked `musl` binary packaged `FROM scratch` as non-root (`65532:65532`) with `readOnlyRootFilesystem: true` and no `/tmp` or external CLI (`ffmpeg`) dependency.
- **In-process CBR MP3 encoding**: incremental chunk-by-chunk PCM concatenation, silence generation, and constant-bitrate MP3 encoding for accurate seeking in podcast clients.
- **Dialogue-first HTTP API**: `GET /healthz`, `GET /v1/voices`, and `POST /v1/audio/dialogue` (OpenAI-compatible error JSON).
- **Operational safety**: bounded single-permit FIFO synthesis queue, total request deadlines, client-disconnect cancellation, selective retries, fail-fast startup config validation, and graceful shutdown.
- **Companion n8n node**: `packages/n8n-nodes-vvoxd` (`n8n-community-node-package`, zero runtime dependencies, Node.js latest).

## Repository Layout

- `/` — `vvoxd` Rust gateway crate (`publish = false`)
- `packages/n8n-nodes-vvoxd/` — `n8n-nodes-vvoxd` npm package
- `docs/adr/` — Architecture Decision Records
- `GLOSSARY.md` — Domain glossary

## API (v0.1 Scope)

| Method | Path | Description |
| --- | --- | --- |
| `GET` | `/healthz` | Health check (`200 {"status":"ok"}`) |
| `GET` | `/v1/voices` | Flattened voice list from upstream `/speakers` |
| `POST` | `/v1/audio/dialogue` | Single- and multi-speaker synthesis returning `audio/mpeg` or `audio/wav` |

## Releasing

Publishing a GitHub Release (`vX.Y.Z`) runs [`.github/workflows/release.yml`](.github/workflows/release.yml) to ship both artifacts in lockstep ([ADR 0001](docs/adr/0001-monorepo-layout-and-distribution.md)):

- Multi-arch OCI image (`ghcr.io/9renpoto/vvoxd`) with SBOM and build provenance attestation.
- Companion npm package (`n8n-nodes-vvoxd`) via OIDC Trusted Publishing (`--provenance`, no `NPM_TOKEN` secret). See [`packages/n8n-nodes-vvoxd/README.md`](packages/n8n-nodes-vvoxd/README.md) for one-time Trusted Publishing setup.

## License

[MIT](LICENSE)

<details>
<summary>日本語</summary>

# vvoxd

[![カバレッジ](https://9renpoto.github.io/vvoxd/coverage.svg)](https://github.com/9renpoto/vvoxd)

VOICEVOX 互換エンジンの前段に置く超軽量 Rust HTTP TTS ゲートウェイと、`n8n-nodes-vvoxd` コミュニティノードを単一の MIT ライセンスモノレポで提供するプロジェクトです。

## 主な特徴

- **極小コンテナ構成**: `musl` 静的リンクバイナリを `FROM scratch`・non-root（`65532:65532`）・`readOnlyRootFilesystem: true`・`/tmp` 不要・外部 CLI（`ffmpeg`）依存なしで動作。
- **インプロセス CBR MP3 エンコード**: PCM 結合・無音生成・チャンク単位の逐次 CBR MP3 エンコードをインプロセスで完結し、ポッドキャストアプリでのシークズレを防止。
- **対談ベース HTTP API**: `GET /healthz`・`GET /v1/voices`・`POST /v1/audio/dialogue`（エラーは OpenAI 互換 JSON）。
- **運用耐性**: 上限付き単一 permit FIFO 合成キュー、全体期限管理、クライアント切断キャンセル、選択的リトライ、起動時 fail-fast 設定検証、Graceful Shutdown。
- **コンパニオン n8n ノード**: `packages/n8n-nodes-vvoxd`（`n8n-community-node-package` 準拠、ランタイム依存ゼロ、Node.js latest 対応）。

## リポジトリ構成

- `/` — `vvoxd` Rust ゲートウェイクレート（`publish = false`）
- `packages/n8n-nodes-vvoxd/` — `n8n-nodes-vvoxd` npm パッケージ
- `docs/adr/` — アーキテクチャ決定記録（ADR）
- `GLOSSARY.md` — ドメイン用語集

## API（v0.1 スコープ）

| Method | Path | 説明 |
| --- | --- | --- |
| `GET` | `/healthz` | ヘルスチェック（`200 {"status":"ok"}`） |
| `GET` | `/v1/voices` | 上流 `/speakers` をフラット化した話者一覧 |
| `POST` | `/v1/audio/dialogue` | 単話・複数話者対談の音声合成（`audio/mpeg` または `audio/wav`） |

## リリース

GitHub Release（`vX.Y.Z`）を公開すると [`.github/workflows/release.yml`](.github/workflows/release.yml) が実行され、両成果物を同一バージョン（lockstep）で配布します（[ADR 0001](docs/adr/0001-monorepo-layout-and-distribution.md)）。

- マルチアーキ OCI イメージ（`ghcr.io/9renpoto/vvoxd`、SBOM・build provenance attestation 付き）
- コンパニオン npm パッケージ（`n8n-nodes-vvoxd`、OIDC Trusted Publishing による `--provenance` 公開・`NPM_TOKEN` 不要）。初回の Trusted Publishing 設定手順は [`packages/n8n-nodes-vvoxd/README.md`](packages/n8n-nodes-vvoxd/README.md) を参照してください。

## ライセンス

[MIT](LICENSE)

</details>
