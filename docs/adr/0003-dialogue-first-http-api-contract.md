---
status: accepted
---

# Dialogue-First HTTP API Contract

`v0.1` exposes three unaliased endpoints:

- `GET /healthz` returning `200 {"status":"ok"}`.
- `GET /v1/voices` returning a flattened list from upstream VOICEVOX `/speakers`, bypassing the synthesis queue.
- `POST /v1/audio/dialogue` as the single synthesis endpoint for both single-speaker and multi-speaker scripts via `segments`.

OpenAI-compatible `POST /v1/audio/speech` and authentication are intentionally omitted in `v0.1` to keep the initial contract minimal and assume a trusted network/ingress boundary. We keep the `/v1/audio/dialogue` path and OpenAI-compatible error JSON (`{"error":{"message","type","code"}}`) so compatibility endpoints or opt-in auth can be added non-breakingly later.

Key request and media rules:

- **Schema & limits**: canonical `voice` field (integer or numeric string, default `DEFAULT_SPEAKER=3`); strict unknown-field rejection (`400`); `speed` in `0.5..=2.0` (`segment.speed` > top-level `speed` > `1.0`); `response_format` of `mp3` (default) or `wav`; limits of 256 KiB body, 10,000 total chars, and 200 segments (`413`).
- **Response buffering**: chunks are encoded incrementally, then returned with an exact `Content-Length` after synthesis completes so mid-stream failures always return a clean JSON error (`502`/`504`) instead of truncated `200` audio.
- **Japanese splitting & pauses**: normalize line breaks; empty lines emit paragraph pauses (`600 ms`) and single newlines emit sentence pauses (`250 ms`); hanging closing brackets/quotes (`」』）)】》"'`) stay attached to the preceding sentence; long sentences (`MAX_CHUNK_CHARS=120`) split at position `>= max_chunk_chars / 2` preferring `、，,` then whitespace else hard cut with `0 ms` intra-sentence pause. Segment-end pause precedence (when another segment follows) is `pause_after_ms` (`0..=5000`) > `topic_break` (`700 ms`) > speaker change (`400 ms`) > same speaker (`250 ms`); the final chunk always has `0 ms`.
- **Upstream WAV validation**: require 16-bit mono PCM with no resampling; adopt the first chunk's sample rate (must be valid MPEG-1/2 for MP3) and reject later mismatches with `502`.

## Considered Options

- **Shipping `/v1/audio/speech` in `v0.1`**: deferred until a concrete OpenAI-SDK client requirement exists; the internal pipeline is already unified around segments.
- **Fixed 24 kHz validation**: relaxed to locking the first chunk's sample rate so compatible engines using other MPEG-1/2 sample rates still work without resampling.

<details>
<summary>日本語</summary>

# 対談ベース HTTP API 契約

`v0.1` ではエイリアスなしの 3 エンドポイントのみを公開します。

- `GET /healthz`: `200 {"status":"ok"}` を返します。
- `GET /v1/voices`: 上流 VOICEVOX `/speakers` をフラット化した話者一覧を返します（合成キュー非経由）。
- `POST /v1/audio/dialogue`: `segments` により単話・複数話者対談の双方を扱う単一の合成エンドポイント。

初期契約を最小限に保ち、信頼されたネットワーク／Ingress 境界を前提とするため、`v0.1` では OpenAI 互換の `POST /v1/audio/speech` および認証は意図的に省略します。将来、互換エンドポイントやオプトイン認証を非破壊で追加できるよう、`/v1/audio/dialogue` パスと OpenAI 互換エラー JSON（`{"error":{"message","type","code"}}`）は維持します。

主なリクエストおよび音声ルールは次の通りです。

- **スキーマと上限**: 話者フィールドは `voice`（整数または数字文字列、既定 `DEFAULT_SPEAKER=3`）に統一し、未知フィールドは `400` で厳格に拒否します。`speed` は `0.5..=2.0`（`segment.speed` > トップレベル `speed` > `1.0`）、`response_format` は `mp3`（既定）または `wav`、上限はボディ 256 KiB・総文字数 10,000・セグメント数 200（超過 `413`）です。
- **レスポンス返却**: エンコードはチャンク単位で逐次実行しつつ、完了後に正確な `Content-Length` 付きで一括返却し、途中失敗時に壊れた `200` 音声ではなく `502`/`504` の JSON エラーを確実に返します。
- **日本語分割と無音ポーズ**: 改行を正規化し、空行は段落間（`600 ms`）、単一改行は文間（`250 ms`）とします。閉じ括弧・引用符（`」』）)】》"'`）は前の文にぶら下げます。長文（`MAX_CHUNK_CHARS=120`）は `max_chunk_chars / 2` 以上の位置で `、，,` 優先 → 空白 → 強制分割とし、文の途中分割間は `0 ms` とします。次セグメントがある場合のセグメント末尾優先順位は `pause_after_ms`（`0..=5000`）> `topic_break`（`700 ms`）> 話者交代（`400 ms`）> 同話者（`250 ms`）で、最終チャンク後は常に `0 ms` です。
- **上流 WAV 検証**: リサンプリングは行わず 16-bit mono PCM を必須とします。先頭チャンクのサンプルレート（MP3 時は MPEG-1/2 有効値）を採用し、後続チャンクと不一致の場合は `502` を返します。

## 検討した選択肢

- **`v0.1` での `/v1/audio/speech` 提供**: 具体的な OpenAI SDK クライアント要件が出るまで見送ります。内部パイプラインはセグメント単位で統一済みです。
- **24 kHz 固定検証**: リサンプリング不要のまま他の MPEG-1/2 対応レートを持つ互換エンジンも扱えるよう、先頭チャンクのサンプルレート採用へ緩和しました。

</details>
