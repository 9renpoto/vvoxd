---
status: accepted
---

# Async Synthesis Jobs, Pure-Rust ID3v2.3 Chapters, and Per-Segment WebVTT

To support long-form dialogue episodes (initially targeting ~12 minutes, scaling to ~30+ minutes) with chapter navigation and transcripts while preserving `readOnlyRootFilesystem: true`, `FROM scratch`, and minimal dependencies, `vvoxd` introduces asynchronous synthesis jobs, pure-Rust ID3v2.3 chapter embedding, and per-segment WebVTT transcript output.

## Decisions

### 1. Asynchronous Synthesis Job API (from the start)

We introduce async job endpoints now rather than deferring them behind a synchronous JSON/base64 bundle, while keeping synchronous `POST /v1/audio/dialogue` non-breaking:

- `POST /v1/audio/dialogue/jobs`: validates the request, enqueues a **Synthesis Job**, and returns `202 Accepted` with `{ job_id, status: "queued", total_chunks, created_at }`.
- `GET /v1/audio/dialogue/jobs/{id}`: returns status JSON (`status`: `"queued" | "running" | "succeeded" | "failed" | "cancelled"`, `completed_chunks`, `total_chunks`, `duration_ms`, `chapters`, `error`).
- `GET /v1/audio/dialogue/jobs/{id}/audio`: returns the raw MP3 or WAV binary (avoiding base64 payload inflation).
- `GET /v1/audio/dialogue/jobs/{id}/transcript`: returns the generated WebVTT transcript (`text/vtt; charset=utf-8`).
- `DELETE /v1/audio/dialogue/jobs/{id}`: cancels a queued/running job or immediately evicts retained artifacts for a finished job.

Async jobs share the existing single-permit **Synthesis Queue** ([ADR 0004](0004-serialized-synthesis-queue-and-cancellation.md)). Unlike synchronous requests, disconnecting an HTTP polling client does **not** cancel an async job; cancellation occurs only via `DELETE` or `SYNTHESIS_TIMEOUT_MS` expiry.

### 2. In-Memory Job and Artifact Retention

Job state and finished artifacts (audio binary, chapters metadata, WebVTT text) are retained strictly in memory:

- `MAX_RETAINED_JOBS` (default `4`): bounds concurrent/retained finished jobs in memory (rejecting or evicting oldest completed jobs per policy when full).
- `JOB_TTL_SECS` (default `1800`, 30 minutes): automatically evicts finished jobs and frees their buffers after completion.
- Process restart drops in-memory jobs; callers resubmit failed or missing jobs.

This keeps `vvoxd` compatible with `readOnlyRootFilesystem: true` with no PVC or `/tmp` mount and prevents sensitive audio/transcript text from persisting on disk.

### 3. Segment Metadata, ID3v2.3 Chapters, and Per-Segment WebVTT

Extend dialogue request **Segments** (on both sync `POST /v1/audio/dialogue` and async `POST /v1/audio/dialogue/jobs`) with three optional fields:

- `chapter_title`: marks the start of a **Chapter** at this segment's first synthesized sample. Each chapter ends at the next chapter's start or at total `duration_ms`. `vvoxd` stays language-neutral and does **not** invent a synthetic `0ms` chapter when omitted; callers supply a leading `chapter_title` if desired.
- `chapter_url`: optional `http://` or `https://` link associated with the chapter (accepted only when `chapter_title` is set).
- `voice_name`: optional human-readable display label used for WebVTT voice tags, falling back to the `voice` ID string when omitted.

Media and transcript outputs:

- **ID3v2.3 Chapters (MP3)**: when one or more chapters are present and `response_format` is `mp3`, prepend a pure-Rust ID3v2.3 tag containing `CTOC` and `CHAP` frames (`TIT2` UTF-16 title and optional `WXXX` URL) with zero new external crates. This maximizes compatibility with podcast clients that rely on embedded MP3 chapter markers.
- **Per-Segment WebVTT**: generate one **Transcript Cue** per authored **Segment** (not per internal 120-character **Chunk**), starting at the segment's first synthesized sample and ending at the segment's last spoken sample (excluding any trailing silence pause), formatted as `<v {voice_name}>{text}` under a `WEBVTT` header.

## Considered Options

- **Synchronous-only extension with a JSON base64 bundle**: rejected because base64 inflates 12–30 minute MP3 payloads by ~33%, increases memory/parsing overhead for callers, and leaves long-running synthesis vulnerable to HTTP connection drops.
- **Disk-backed job store (`emptyDir`/PVC)**: deferred because keeping artifacts in memory preserves `readOnlyRootFilesystem: true`, avoids atomic file lifecycle complexity, and leaves no private audio or text on disk.
- **External ID3 crate**: deferred because writing deterministic ID3v2.3 `CTOC`/`CHAP` frames in pure Rust is small and avoids adding dependencies to `Cargo.toml`.

## Follow-Up Implementation

Tracked under #21:

1. Record ADR 0005 and glossary updates (#23).
2. Implement pure-Rust ID3v2.3 chapter embedding, chapter timing, and per-segment WebVTT generation (#24).
3. Add async dialogue synthesis job endpoints with in-memory TTL retention (#25).
4. Add async dialogue job and artifact support to `packages/n8n-nodes-vvoxd` (#26).

<details>
<summary>日本語</summary>

# 非同期合成ジョブ・純 Rust ID3v2.3 チャプター・セグメント単位 WebVTT

`readOnlyRootFilesystem: true`・`FROM scratch`・最小依存方針を維持したまま、チャプター移動とトランスクリプトを備えた長尺対談（まず 12 分目安、将来 30 分以上へ拡張可能）を支えるため、`vvoxd` は非同期合成ジョブ、純 Rust ID3v2.3 チャプター埋め込み、およびセグメント単位の WebVTT トランスクリプト出力を導入します。

## 決定事項

### 1. 非同期合成ジョブ API（最初から導入）

同期の JSON / base64 バンドル案を挟まず最初から非同期ジョブ API を導入します。既存の同期 `POST /v1/audio/dialogue` は非破壊で維持します。

- `POST /v1/audio/dialogue/jobs`: リクエストを検証して **Synthesis Job** を投入し、`202 Accepted`（`{ job_id, status: "queued", total_chunks, created_at }`）を返します。
- `GET /v1/audio/dialogue/jobs/{id}`: 状態 JSON（`status`: `"queued" | "running" | "succeeded" | "failed" | "cancelled"`、`completed_chunks`、`total_chunks`、`duration_ms`、`chapters`、`error`）を返します。
- `GET /v1/audio/dialogue/jobs/{id}/audio`: 生の MP3 または WAV バイナリを返します（base64 膨張を回避）。
- `GET /v1/audio/dialogue/jobs/{id}/transcript`: 生成した WebVTT トランスクリプト（`text/vtt; charset=utf-8`）を返します。
- `DELETE /v1/audio/dialogue/jobs/{id}`: 待機中・実行中ジョブをキャンセルするか、完了済み成果物を即座に解放します。

非同期ジョブは既存の単一 permit **Synthesis Queue**（[ADR 0004](0004-serialized-synthesis-queue-and-cancellation.md)）を共用します。同期リクエストとは異なり、ポーリングクライアントの HTTP 切断では非同期ジョブをキャンセルせず、`DELETE` または `SYNTHESIS_TIMEOUT_MS` の期限超過時のみ中断します。

### 2. インメモリでのジョブ・成果物保持

ジョブ状態および完了成果物（音声バイナリ・チャプター情報・WebVTT 本文）はメモリ上のみに保持します。

- `MAX_RETAINED_JOBS`（既定 `4`）: 保持件数の上限を制限します（上限到達時はポリシーに従い完了済みの古いジョブを解放または拒否）。
- `JOB_TTL_SECS`（既定 `1800`、30 分）: 完了後の成果物を自動的に解放します。
- プロセス再起動時はメモリ上のジョブは消滅するため、呼び出し元が再投入します。

これにより、PVC や `/tmp` マウントなしに `readOnlyRootFilesystem: true` を維持でき、機密性の高い音声・テキストをディスクへ残留させずに済みます。

### 3. Segment メタデータ・ID3v2.3 チャプター・セグメント単位 WebVTT

同期 `POST /v1/audio/dialogue` および非同期 `POST /v1/audio/dialogue/jobs` の **Segment** に、次の 3 つの任意フィールドを追加します。

- `chapter_title`: この Segment の先頭合成サンプルから新しい **Chapter** を開始します。終了時刻は次の Chapter 開始時刻または全体の `duration_ms` とします。`vvoxd` は言語中立性を保つため省略時に `0ms` のダミーチャプターを自動生成せず、必要なら呼び出し元が先頭 Segment にも指定します。
- `chapter_url`: Chapter に紐づく任意の `http://` または `https://` リンク（`chapter_title` 指定時のみ有効）。
- `voice_name`: WebVTT のボイスタグに使用する任意の表示ラベル（未指定時は `voice` ID 文字列を使用）。

音声・トランスクリプト出力:

- **ID3v2.3 チャプター（MP3）**: Chapter が 1 件以上存在し `response_format` が `mp3` の場合、新規外部クレートを増やさずに純 Rust で `CTOC`・`CHAP` フレーム（`TIT2` UTF-16 タイトル＋任意の `WXXX` URL）を含む ID3v2.3 タグを MP3 先頭へ付与します。埋め込み MP3 チャプターに依存するポッドキャストクライアントとの高い互換性を確保します。
- **セグメント単位 WebVTT**: 内部の 120 文字 **Chunk** ではなく、指定された **Segment** 単位で 1 つの **Transcript Cue** を生成します。開始時刻は Segment の先頭合成サンプル、終了時刻は末尾の無音ポーズを除いた発話終了サンプルとし、`WEBVTT` ヘッダ配下に `<v {voice_name}>{text}` 形式で出力します。

## 検討した選択肢

- **同期 API 拡張＋JSON base64 バンドル**: base64 化による 12〜30 分 MP3 の約 33% 膨張、呼び出し元のメモリ／パース負荷増加、および長時間合成中の HTTP 接続断に対する脆弱性から見送りました。
- **ディスク保存（`emptyDir` / PVC）**: `readOnlyRootFilesystem: true` の維持、ファイル管理の単純化、および非公開音声・テキストのディスク非残留のため見送りました。
- **外部 ID3 クレート**: 純 Rust での ID3v2.3 `CTOC`/`CHAP` 書き込みは小規模かつ決定的であり、`Cargo.toml` の依存増加を避けられるため見送りました。

## 後続の実装項目

#21 配下で追跡します。

1. ADR 0005 と用語集の更新（#23）。
2. 純 Rust ID3v2.3 チャプター埋め込み・チャプター時刻計測・セグメント単位 WebVTT 生成の実装（#24）。
3. インメモリ TTL 保持付きの非同期対談合成ジョブエンドポイント追加（#25）。
4. `packages/n8n-nodes-vvoxd` への非同期ジョブ・成果物取得サポート追加（#26）。

</details>
