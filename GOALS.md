# Project Goals

How success is measured, overall and per subsystem. Every goal has a metric,
a baseline, a target, a guardrail, and a measurement method. Ordering sets
priority when goals conflict; consult [PRINCIPLES.md](PRINCIPLES.md) when
resolving tradeoffs. Humans approve changes to project-level goals.

## Project goals

### G1 — Synthesize seek-accurate, spec-compliant CBR MP3 and WAV dialogue audio

- **Metric:** Pass rate of the Rust test suite (including `mp3_cbr_verification`: MPEG-2 Layer III, fixed CBR, no `Xing`/`Info`/`VBRI` headers, duration within ±1 frame / 24 ms, and round-trip decode), plus `rustfmt` and `clippy` warning counts.
- **Baseline:** Measured 2027-01-01 locally: `cargo fmt --check` passed; `cargo clippy --all-targets -- -D warnings` passed (0 warnings); `cargo test --all-targets` passed 38/38 tests (`src/lib.rs` 18/18, `http_api` 6/6, `mp3_cbr_verification` 5/5, `voicevox_queue` 9/9). Manual 5+ minute real-client seek verification was not run in this session.
- **Target:** 100% tests passing and 0 `clippy --all-targets -- -D warnings` warnings (standard).
- **Guardrail:** 0 external CLI (`ffmpeg`), `/tmp`, or copyleft dependencies (P2, P3); perform a manual 5+ minute seek check on Overcast or iOS `AVFoundation` whenever changing the encoder ([ADR 0002](docs/adr/0002-in-process-cbr-mp3-encoder-abstraction.md)).
- **Method:** `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --all-targets`.

### G2 — Protect the upstream engine under backpressure, timeouts, and disconnects without leaking input text

- **Metric:** Pass rate of `voicevox_queue` and `http_api` integration tests (single-permit serialization, `503`/`504`, permit release on client disconnect, `/v1/voices` queue bypass, sample-rate mismatch `502`, and non-leaking upstream errors), plus combined Octocov coverage.
- **Baseline:** Measured 2027-01-01 locally: `voicevox_queue` passed 9/9 and `http_api` passed 6/6. Combined `cargo llvm-cov` / Octocov coverage was not run locally in this session (measured in CI).
- **Target:** 100% integration tests passing and coverage maintained at or above baseline (standard).
- **Guardrail:** 0 retries on upstream `4xx` responses; 0 synthesis input text exposures in structured logs or error payloads (P1, P5).
- **Method:** `cargo test --test voicevox_queue --test http_api`, plus CI `cargo llvm-cov --all-targets --lcov --output-path coverage/rust-lcov.info` and Octocov.

### G3 — Distribute the `FROM scratch` OCI image and `n8n-nodes-vvoxd` in lockstep with provenance

- **Metric:** Pass rate of `n8n-nodes-vvoxd` lint, build, test, and pack verification, `.github/scripts/*.test.ts`, and the `FROM scratch` container build check.
- **Baseline:** Measured 2027-01-01 locally: `.github/scripts/*.test.ts` passed 14/14 (93.83% line coverage, 91.18% branch); `packages/n8n-nodes-vvoxd` (`dependencies: {}`) passed `lint` (0 errors, 5 warnings), `build`, `test:coverage` 5/5 (97.22% line coverage, 85.84% branch), and `verify-n8n-node-pack.ts` (13 publishable files verified). Container build (`docker` job) was not run locally in this session (verified in CI).
- **Target:** 100% passing CI `test` and `docker` jobs, and successful lockstep release publishing with SBOM and provenance (standard).
- **Guardrail:** 0 runtime dependencies in `packages/n8n-nodes-vvoxd`; keep `FROM scratch`, UID/GID `65532:65532`, and `readOnlyRootFilesystem: true` (P3, P6).
- **Method:** `node --test --experimental-test-coverage .github/scripts/*.test.ts`, in `packages/n8n-nodes-vvoxd`: `npm run lint && npm run build && npm run test:coverage && npm pack --dry-run --json | node ../../.github/scripts/verify-n8n-node-pack.ts`, plus the `docker` job in [`.github/workflows/ci.yml`](.github/workflows/ci.yml) and [`.github/workflows/release.yml`](.github/workflows/release.yml).

## Subsystem goals

### `src/splitter.rs`, `src/encoder/`, and `src/wav.rs` → serves G1

- **Metric:** Pass rate of unit tests in `splitter` and `wav`, plus `mp3_cbr_verification`.
- **Baseline:** Measured 2027-01-01: `splitter` 6/6, `wav` 4/4, and `mp3_cbr_verification` 5/5 passed (0 unit tests currently inside `src/encoder/`).
- **Target:** 100% passing (standard).
- **Guardrail:** 0 external CLIs, `/tmp` usage, resampling, or copyleft dependencies (P2, P3).
- **Method:** `cargo test --lib splitter && cargo test --lib encoder && cargo test --lib wav && cargo test --test mp3_cbr_verification`.

### `src/queue.rs`, `src/pipeline.rs`, `src/voicevox.rs`, and `src/api.rs` → serves G2

- **Metric:** Pass rate of `voicevox_queue` and `http_api` integration tests.
- **Baseline:** Measured 2027-01-01: `voicevox_queue` 9/9 and `http_api` 6/6 passed.
- **Target:** 100% passing (standard).
- **Guardrail:** 0 retries on `4xx` responses; 0 input text leaks in logs or error responses (P1, P5).
- **Method:** `cargo test --test voicevox_queue --test http_api`.

### `packages/n8n-nodes-vvoxd`, `Dockerfile`, and `.github/scripts` → serves G3

- **Metric:** Pass rate of n8n node lint/build/test/pack checks, script tests, and CI `docker` build job.
- **Baseline:** Measured 2027-01-01 locally: scripts 14/14 (93.83% line), `n8n-nodes-vvoxd` `lint` (0 errors, 5 warnings), `build`, `test:coverage` 5/5 (97.22% line), and pack check (13 files) passed. `docker` job not run locally (verified in CI).
- **Target:** 100% passing across all checks (standard).
- **Guardrail:** Keep `dependencies: {}` (0 runtime dependencies), `FROM scratch`, and non-root `65532:65532` (P3, P6).
- **Method:** Verification commands in `packages/n8n-nodes-vvoxd`, `node --test .github/scripts/*.test.ts`, and the `docker` job in [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

## Met goals

<!-- Move achieved goals here with the date and final number. Don't delete
     them; they are the evidence the system works. -->

<details>
<summary>日本語</summary>

# プロジェクト目標

全体およびサブシステムごとの成功指標。すべての目標は指標（Metric）・基準値（Baseline）・目標値（Target）・ガードレール（Guardrail）・測定方法（Method）の 5 要素を持つ。目標が競合する場合は上から順に優先し、判断には [設計原則](PRINCIPLES.md) を参照する。プロジェクト目標の変更には運用者の明示的な承認を得る。

## Project goals

### G1 — シーク精度と仕様準拠を満たす CBR MP3 / WAV 対談音声を合成できる

- **Metric:** Rust の全テスト（特に `mp3_cbr_verification`: MPEG-2 Layer III、固定 CBR、`Xing`/`Info`/`VBRI` なし、再生時間誤差 ±1 フレーム = 24 ms 以内、ラウンドトリップデコード）の合格率、および `rustfmt` / `clippy` 警告数。
- **Baseline:** 2027-01-01 ローカル実測: `cargo fmt --check` 合格、`cargo clippy --all-targets -- -D warnings` 合格（警告 0 件）、`cargo test --all-targets` 38/38 件合格（`src/lib.rs` 18/18、`http_api` 6/6、`mp3_cbr_verification` 5/5、`voicevox_queue` 9/9）。5 分超音声の手動実機シーク確認はこのセッションでは未実施。
- **Target:** テスト 100% 合格・`clippy --all-targets -- -D warnings` 警告 0 件（標準）。
- **Guardrail:** 外部 CLI（`ffmpeg`）・`/tmp`・コピーレフト依存ゼロ（P2、P3）。エンコーダ変更時は 5 分超音声の実機シーク確認（Overcast または iOS `AVFoundation`）を実施する（[ADR 0002](docs/adr/0002-in-process-cbr-mp3-encoder-abstraction.md)）。
- **Method:** `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --all-targets`。

### G2 — 高負荷・タイムアウト・切断時でも上流エンジンを保護し入力本文を漏らさない

- **Metric:** `voicevox_queue` および `http_api` 結合テストの合格率（単一 permit 直列化、`503`/`504`、クライアント切断時の permit 解放、`/v1/voices` のキューバイパス、サンプルレート不一致 `502`、上流エラー時の入力本文非露出）と Octocov 合算カバレッジ。
- **Baseline:** 2027-01-01 ローカル実測: `voicevox_queue` 9/9 件、`http_api` 6/6 件合格。`cargo llvm-cov` / Octocov 合算カバレッジはこのセッションではローカル未実行（CI で計測）。
- **Target:** 結合テスト 100% 合格、カバレッジがベースラインを下回らないこと（標準）。
- **Guardrail:** 上流 `4xx` に対するリトライ 0 回、構造化ログ・エラー応答への入力テキスト露出 0 件（P1、P5）。
- **Method:** `cargo test --test voicevox_queue --test http_api` および CI の `cargo llvm-cov --all-targets --lcov --output-path coverage/rust-lcov.info` + Octocov。

### G3 — `FROM scratch` OCI イメージと `n8n-nodes-vvoxd` を provenance 付きで lockstep 配布できる

- **Metric:** `n8n-nodes-vvoxd` の lint・build・test・pack 検証、`.github/scripts/*.test.ts`、および `FROM scratch` コンテナビルドの合格率。
- **Baseline:** 2027-01-01 ローカル実測: `.github/scripts/*.test.ts` 14/14 件合格（行カバレッジ 93.83%、ブランチ 91.18%）。`packages/n8n-nodes-vvoxd`（`dependencies: {}`）は `lint`（エラー 0 件・警告 5 件）、`build`、`test:coverage` 5/5 件合格（行カバレッジ 97.22%、ブランチ 85.84%）、`verify-n8n-node-pack.ts`（公開対象 13 ファイル検証済み）に合格。コンテナビルド（`docker` ジョブ）はこのセッションではローカル未実行（CI で確認）。
- **Target:** CI `test` / `docker` 100% 合格、リリース時の lockstep 公開（SBOM / provenance 付き）成功（標準）。
- **Guardrail:** `packages/n8n-nodes-vvoxd` の実行時依存 0 件、`FROM scratch`・UID/GID `65532:65532`・`readOnlyRootFilesystem: true` を維持（P3、P6）。
- **Method:** `node --test --experimental-test-coverage .github/scripts/*.test.ts`、`packages/n8n-nodes-vvoxd` の `npm run lint && npm run build && npm run test:coverage && npm pack --dry-run --json | node ../../.github/scripts/verify-n8n-node-pack.ts`、および [`.github/workflows/ci.yml`](.github/workflows/ci.yml) の `docker` ジョブ・[`.github/workflows/release.yml`](.github/workflows/release.yml)。

## Subsystem goals

### `src/splitter.rs`・`src/encoder/`・`src/wav.rs` → serves G1

- **Metric:** `splitter`・`wav` 単体テストおよび `mp3_cbr_verification` の合格率。
- **Baseline:** 2027-01-01 実測: `splitter` 6/6、`wav` 4/4、`mp3_cbr_verification` 5/5 件合格（`src/encoder/` 内の単体テストは現時点で 0 件）。
- **Target:** 100% 合格（標準）。
- **Guardrail:** 外部 CLI・`/tmp`・リサンプリング・コピーレフト依存ゼロ（P2、P3）。
- **Method:** `cargo test --lib splitter && cargo test --lib encoder && cargo test --lib wav && cargo test --test mp3_cbr_verification`。

### `src/queue.rs`・`src/pipeline.rs`・`src/voicevox.rs`・`src/api.rs` → serves G2

- **Metric:** `voicevox_queue` および `http_api` 結合テストの合格率。
- **Baseline:** 2027-01-01 実測: `voicevox_queue` 9/9、`http_api` 6/6 件合格。
- **Target:** 100% 合格（標準）。
- **Guardrail:** `4xx` リトライ 0 回、入力テキストのログ・エラー応答露出 0 件（P1、P5）。
- **Method:** `cargo test --test voicevox_queue --test http_api`。

### `packages/n8n-nodes-vvoxd`・`Dockerfile`・`.github/scripts` → serves G3

- **Metric:** lint・build・test・pack 検証、スクリプトテスト、および `docker` ジョブの合格率。
- **Baseline:** 2027-01-01 ローカル実測: スクリプト 14/14 件合格（行カバレッジ 93.83%）、`n8n-nodes-vvoxd` の `lint`（エラー 0 件・警告 5 件）・`build`・`test:coverage` 5/5 件合格（行カバレッジ 97.22%）・pack 検証（13 ファイル）合格。`docker` ジョブはローカル未実行（CI で確認）。
- **Target:** 全チェック 100% 合格（標準）。
- **Guardrail:** `dependencies: {}`（実行時依存 0 件）、`FROM scratch`・non-root `65532:65532` を維持（P3、P6）。
- **Method:** `packages/n8n-nodes-vvoxd` の検証コマンド一式、`node --test .github/scripts/*.test.ts`、および [`.github/workflows/ci.yml`](.github/workflows/ci.yml) の `docker` ジョブ。

## Met goals

<!-- 達成した目標は削除せず、日付と最終値を添えてここへ移動する -->

</details>
