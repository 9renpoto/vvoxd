---
status: accepted
---

# Serialized Synthesis Queue and Cancellation Control

Single-instance VOICEVOX Engine processes degrade or OOM under concurrent synthesis. `vvoxd` serializes all synthesis work through a single-permit FIFO semaphore bounded by `MAX_QUEUE_DEPTH=32` (returning `503` when full), while lightweight `GET /healthz` and `GET /v1/voices` requests bypass the queue.

Each synthesis request starts a total deadline (`SYNTHESIS_TIMEOUT_MS=900000`, returning `504`) upon receipt, covering both queue wait time and execution time. When the deadline expires or the client disconnects, queued and in-flight work is cancelled immediately, upstream HTTP requests are aborted, and the permit is released.

Per-call upstream requests (`/audio_query` and `/synthesis`) use `VOICEVOX_TIMEOUT_MS=120000` clamped to the remaining total deadline. Only network errors, timeouts, and `5xx` responses are retried (default `MAX_RETRIES=2`, `RETRY_DELAY_MS=500` backoff); `4xx` responses fail fast with `502`. Configuration is validated fail-fast at startup, structured stdout logs exclude synthesis input text, and `SIGTERM`/`SIGINT` trigger graceful shutdown.

<details>
<summary>日本語</summary>

# 直列合成キューとキャンセル制御

単一インスタンスの VOICEVOX Engine は並列合成時に性能劣化や OOM を起こしやすいため、`vvoxd` はすべての合成処理を `MAX_QUEUE_DEPTH=32` 上限（超過時は `503`）付きの単一 permit FIFO セマフォで直列化します。軽量な `GET /healthz` および `GET /v1/voices` はキューを経由しません。

各合成リクエストは受付時点で全体期限（`SYNTHESIS_TIMEOUT_MS=900000`、超過時は `504`）を開始し、キュー待機時間と実行時間の双方に適用します。期限超過またはクライアント切断時には、待機中・実行中の処理を即座に中断し、上流 HTTP 呼び出しをキャンセルして permit を解放します。

上流の単発呼び出し（`/audio_query`・`/synthesis`）には残り全体期限でクランプした `VOICEVOX_TIMEOUT_MS=120000` を適用します。ネットワークエラー・タイムアウト・`5xx` のみをリトライ（既定 `MAX_RETRIES=2`、`RETRY_DELAY_MS=500` バックオフ）し、`4xx` はリトライせず即座に `502` を返します。設定値は起動時に fail-fast 検証し、構造化 stdout ログには入力テキスト本文を出力せず、`SIGTERM`/`SIGINT` で Graceful Shutdown を行います。

</details>
