# Design Principles

Durable decision rules for resolving design tradeoffs in this project. When two
principles conflict, the earlier one wins. Agents: load this file before
proposing options on any tradeoff. Humans approve changes to this file.

## P1 — Protect the upstream engine with strict serialization and immediate cancellation over concurrent throughput

**Rule:** To protect single-instance VOICEVOX-compatible engines from degradation or OOM, serialize all synthesis through a bounded single-permit FIFO queue (`MAX_QUEUE_DEPTH`, returning `503` when full). Start a total deadline (`SYNTHESIS_TIMEOUT_MS`, returning `504`) upon receipt covering both queue wait and execution, and abort upstream HTTP calls immediately to release the permit on deadline expiration or client disconnect. Only lightweight read endpoints (`GET /healthz`, `GET /v1/voices`) bypass the queue.

**Because:** Concurrent synthesis destabilizes the upstream engine, and cancelled or expired requests holding the permit stall every caller behind them.

**Example:** Reject worker pools and continuing synthesis after client disconnect; enforce a single-permit semaphore and never retry upstream `4xx` responses (retry only network errors, timeouts, and `5xx`) ([ADR 0004](docs/adr/0004-serialized-synthesis-queue-and-cancellation.md)).

## P2 — Prefer complete CBR audio or clean JSON errors over streaming partial responses

**Rule:** Favor seek accuracy and explicit error semantics over time-to-first-byte: perform PCM concatenation, silence insertion, and CBR MP3 (or unresampled 16-bit mono WAV) encoding incrementally in process without external CLIs or `/tmp`, then return the completed audio with an exact `Content-Length`. On any mid-synthesis failure, return an OpenAI-compatible JSON error (`502`/`504`) instead of a truncated `200` stream.

**Because:** Podcast clients (such as Overcast and iOS `AVFoundation`) suffer seek drift on VBR or inaccurate headers, and mid-stream failures silently deliver corrupted audio when streaming `200 OK`.

**Example:** Default to CBR 96 kbps mono MP3 (no `Xing`/`Info`/`VBRI` headers) and emit `200` only after every chunk encodes cleanly ([ADR 0002](docs/adr/0002-in-process-cbr-mp3-encoder-abstraction.md), [ADR 0003](docs/adr/0003-dialogue-first-http-api-contract.md)).

## P3 — Prefer a minimal `FROM scratch` static binary and MIT-clean dependencies over broad codec/resampling flexibility

**Rule:** Favor a statically linked `musl` binary packaged `FROM scratch` (non-root `65532:65532`, `readOnlyRootFilesystem: true`, no `/tmp`, MIT license) over native C libraries, copyleft encoders, external CLIs, or resampling. Hide the concrete encoder behind an internal streaming trait and validate upstream WAVs as 16-bit mono PCM matching the first chunk's sample rate without resampling.

**Because:** Eliminating OS layers, C toolchains, and copyleft obligations minimizes CVE surface, image size, and licensing risk.

**Example:** Reject bundling `ffmpeg` or statically linking `libmp3lame` (LGPL-3.0) without a dedicated ADR; evaluate and wrap pure-Rust Apache-2.0 `rusty_mp3` behind an internal trait ([ADR 0001](docs/adr/0001-monorepo-layout-and-distribution.md), [ADR 0002](docs/adr/0002-in-process-cbr-mp3-encoder-abstraction.md)).

## P4 — Keep the HTTP contract dialogue-first, strict, and fail-fast over premature compatibility aliases

**Rule:** In `v0.1`, unify both single- and multi-speaker requests on `POST /v1/audio/dialogue` (`segments`), reject unknown fields (`400`), enforce body/character/segment limits (`413`), and validate configuration fail-fast at startup. Assume a trusted network/ingress boundary and defer `/v1/audio/speech` and auth until concretely needed, while preserving the path and OpenAI-compatible error JSON (`{"error":{"message","type","code"}}`) for non-breaking future extension.

**Because:** A single canonical model reduces branching and contract ambiguity, and fail-fast validation catches typos and misconfigurations immediately instead of hiding them.

**Example:** Do not silently ignore unknown JSON fields or fall back on invalid env vars, and defer `/v1/audio/speech` until a real OpenAI SDK client requires it ([ADR 0003](docs/adr/0003-dialogue-first-http-api-contract.md), [ADR 0004](docs/adr/0004-serialized-synthesis-queue-and-cancellation.md)).

## P5 — Keep synthesis input text out of logs and error responses over verbose debugging

**Rule:** When debugging convenience conflicts with input confidentiality, exclude synthesis input text from structured stdout logs and sanitize upstream error responses so echoed input text is never returned to callers.

**Because:** Scripts passed to a TTS gateway may contain private notes or operational summaries that must not leak through log pipelines or error payloads.

**Example:** Verify with `upstream_error_response_does_not_leak_echoed_input_text` that echoed upstream input never leaves the gateway ([ADR 0004](docs/adr/0004-serialized-synthesis-queue-and-cancellation.md)).

## P6 — Ship the gateway and `n8n-nodes-vvoxd` in lockstep with zero npm runtime dependencies during `v0.x`

**Rule:** During `v0.x`, prefer single-monorepo lockstep versioning (`v0.x.y`) and zero runtime dependencies with provenance publishing for `packages/n8n-nodes-vvoxd` over independent versioning or convenient npm runtime dependencies.

**Because:** Lockstep releases eliminate compatibility matrices between the gateway and its companion node while keeping the community node minimal and supply-chain clean.

**Example:** On publishing a GitHub Release (`vX.Y.Z`), release both the multi-arch OCI image (`ghcr.io/9renpoto/vvoxd`) and `n8n-nodes-vvoxd` (OIDC Trusted Publishing, `--provenance`) at the exact same version ([ADR 0001](docs/adr/0001-monorepo-layout-and-distribution.md)).

## Changelog

- 2027-01-01 — Initial set (P1–P6), derived from ADRs 0001–0004 and approved by the maintainer.

<details>
<summary>日本語</summary>

# 設計原則

このプロジェクトで設計上のトレードオフを判断するための恒久的なルール。原則が競合する場合は上から順に優先する。変更には運用者の明示的な承認を得る。

## P1 — 上流エンジンの安定稼働のため、並列スループットより直列化と即時キャンセルを優先する

**Rule:** 単一インスタンスの VOICEVOX 互換エンジンを性能劣化や OOM から守るため、すべての音声合成は上限付き単一 permit FIFO キュー（`MAX_QUEUE_DEPTH`、超過時 `503`）で直列化する。受付時点でキュー待機と実行の双方に適用される全体期限（`SYNTHESIS_TIMEOUT_MS`、超過時 `504`）を開始し、期限超過またはクライアント切断時には上流 HTTP 呼び出しを即座に中断して permit を解放する。軽量な参照（`GET /healthz`・`GET /v1/voices`）のみキューをバイパスする。

**Because:** 並列合成は上流エンジンの不安定化を招き、切断済みや期限超過のリクエストが permit を握り続けると後続呼び出しを詰まらせるため。

**Example:** 並列ワーカープールや切断後の処理続行は採らず、単一 permit セマフォと `4xx` 非リトライ（ネットワーク／タイムアウト／`5xx` のみ選択リトライ）を徹底する（[ADR 0004](docs/adr/0004-serialized-synthesis-queue-and-cancellation.md)）。

## P2 — 途中失敗の隠蔽やシークズレを防ぐため、チャンク配信より完全な CBR 音声または明示的 JSON エラーを優先する

**Rule:** 初回バイトまでの応答時間よりシーク精度と明確なエラー契約を優先し、PCM 結合・無音生成・CBR MP3（または未リサンプリングの 16-bit mono WAV）エンコードを外部 CLI や `/tmp` なしでインプロセス逐次実行したうえで、全チャンク完了後に正確な `Content-Length` 付きで一括返却する。途中失敗時は壊れた `200` 音声ではなく OpenAI 互換 JSON エラー（`502`/`504`）を返す。

**Because:** ポッドキャストクライアント（Overcast・iOS `AVFoundation` 等）は VBR や不正確なヘッダでシーク位置がずれ、ストリーム途中の失敗は呼び出し元に破損音声を黙って渡してしまうため。

**Example:** 既定出力を CBR 96 kbps mono MP3（`Xing`/`Info`/`VBRI` なし）とし、チャンク単位でエンコードしつつ完了後のみ `200` を返す（[ADR 0002](docs/adr/0002-in-process-cbr-mp3-encoder-abstraction.md)・[ADR 0003](docs/adr/0003-dialogue-first-http-api-contract.md)）。

## P3 — `FROM scratch` 静的バイナリと MIT クリーンな依存をコーデック／音声変換の網羅性より優先する

**Rule:** ネイティブ C ライブラリ、コピーレフトなエンコーダ、外部コマンド、リサンプリングの利便性より、`musl` 静的リンクの `FROM scratch` コンテナ（non-root `65532:65532`、`readOnlyRootFilesystem: true`、`/tmp` 不要、MIT ライセンス）を優先する。エンコーダは内部ストリーミング trait の背後に隠蔽し、上流 WAV はリサンプリングせず 16-bit mono PCM および先頭チャンクのサンプルレート一致で検証する。

**Because:** OS レイヤーや C 依存を持たない最小コンテナにより CVE 露出・イメージサイズ・ライセンス義務を最小化できるため。

**Example:** `ffmpeg` 同梱や専用 ADR なしの `libmp3lame`（LGPL-3.0）静的リンクを避け、Pure Rust・Apache-2.0 の `rusty_mp3` を内部 trait 経由で採用する（[ADR 0001](docs/adr/0001-monorepo-layout-and-distribution.md)・[ADR 0002](docs/adr/0002-in-process-cbr-mp3-encoder-abstraction.md)）。

## P4 — 対談ベースで厳格・fail-fast な HTTP 契約を早期の互換エイリアスより優先する

**Rule:** `v0.1` では単話・複数話者対談の双方を `POST /v1/audio/dialogue`（`segments`）へ統一し、未知フィールド拒否（`400`）・文字数／セグメント数上限（`413`）・起動時設定の fail-fast 検証を徹底する。信頼されたネットワーク／Ingress 境界を前提とし、`/v1/audio/speech` や認証は具体要件が出るまで抱えない一方、将来非破壊で拡張できるパスと OpenAI 互換エラー JSON（`{"error":{"message","type","code"}}`）を維持する。

**Because:** 単一の正規モデルにより実装の分岐と契約の曖昧さを減らし、設定ミスや呼び出し側のタイポをサイレントに無視せず即座に検出できるため。

**Example:** 未知 JSON フィールドの黙殺や不正環境変数の既定値フォールバックを許さず、具体的な OpenAI SDK 要件が出るまで `/v1/audio/speech` を追加しない（[ADR 0003](docs/adr/0003-dialogue-first-http-api-contract.md)・[ADR 0004](docs/adr/0004-serialized-synthesis-queue-and-cancellation.md)）。

## P5 — 合成入力テキストの非露出をデバッグログの詳細さより優先する

**Rule:** 調査のしやすさと入力内容の秘匿が競合するときは、構造化 stdout ログから合成入力テキスト本文を除外し、上流エラー応答に含まれる入力エコーもサニタイズして返却しない。

**Because:** TTS ゲートウェイへ渡される台本には非公開メモや運用要約が含まれ得るため、ログ基盤やエラー応答経由で漏えいさせてはならないため。

**Example:** 上流エラー時に入力テキストをエコーしないことを結合テスト（`upstream_error_response_does_not_leak_echoed_input_text`）で検証する（[ADR 0004](docs/adr/0004-serialized-synthesis-queue-and-cancellation.md)）。

## P6 — `v0.x` ではゲートウェイと `n8n-nodes-vvoxd` をランタイム依存ゼロ・lockstep で配布する

**Rule:** `v0.x` 期間中は独立バージョニングや便利なランタイム npm 依存より、単一モノレポでの同一バージョン配布（`v0.x.y` lockstep）と `packages/n8n-nodes-vvoxd` の実行時依存ゼロ・provenance 付き公開を優先する。

**Because:** ゲートウェイとコンパニオンノード間の互換性マトリクス管理をなくし、コミュニティノードの軽量性とサプライチェーン安全性を保てるため。

**Example:** GitHub Release（`vX.Y.Z`）を契機にマルチアーキ OCI イメージ（`ghcr.io/9renpoto/vvoxd`）と `n8n-nodes-vvoxd`（OIDC Trusted Publishing、`--provenance`）を同一バージョンで公開する（[ADR 0001](docs/adr/0001-monorepo-layout-and-distribution.md)）。

## 変更履歴

- 2027-01-01 — 既存の ADR（0001〜0004）と運用方針をもとに、運用者の承認を得て P1〜P6 の初版を作成。

</details>
