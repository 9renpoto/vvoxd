---
status: proposed
---

# In-Process CBR MP3 Encoder Abstraction and `rusty_mp3` PoC

`vvoxd` performs PCM concatenation, silence generation, and incremental chunk-by-chunk MP3 encoding entirely in process—without `ffmpeg`, external CLIs, or `/tmp` scratch files. Default output is constant-bitrate (CBR) 96 kbps mono MP3 (configurable via `MP3_BITRATE`, validated against MPEG-1/2 Layer III rates) to prevent seek drift on Overcast and iOS `AVFoundation` caused by VBR or inaccurate Xing/Info tables.

The concrete encoder is hidden behind an internal streaming trait accepting incremental `i16` PCM slices. We evaluate pure-Rust `rusty_mp3` (Apache-2.0, zero C dependencies) first so the repository remains MIT-licensed with no copyleft obligations on static `FROM scratch` binaries. `rusty_mp3` is accepted only if all three PoC criteria pass:

1. **Stream structure (automated)**: all frames are MPEG-2 Layer III, 24 kHz, mono, fixed 96 kbps CBR with no `Xing`, `Info`, or `VBRI` headers, total duration matches input PCM within ±1 frame (24 ms), and round-trip decoding succeeds.
2. **Real-client seek check (manual)**: a 5+ minute output seeks cleanly on Overcast or iOS `AVFoundation` with no position drift, clipped starts, or chunk-boundary artifacts.
3. **Memory and speed**: encoder working state stays constant relative to total audio length (excluding the output MP3 buffer) and encodes 5+ minutes of audio in practical time.

## Consequences

- If any PoC criterion fails, switching to `mp3lame-encoder` (`libmp3lame`, LGPL-3.0 static linking) requires a separate ADR covering LGPL compliance and binary distribution obligations before adoption.

<details>
<summary>日本語</summary>

# インプロセス CBR MP3 エンコーダ抽象化と `rusty_mp3` PoC

`vvoxd` は `ffmpeg` や外部 CLI、`/tmp` 一時領域に依存せず、PCM 結合・無音生成・チャンク単位の逐次 MP3 エンコードをすべてインプロセスで完結させます。既定出力は、VBR や不正確な Xing/Info テーブルに起因する Overcast・iOS `AVFoundation` でのシークズレを防ぐため、CBR 96 kbps mono MP3（`MP3_BITRATE` で変更可、MPEG-1/2 Layer III 有効値で検証）とします。

具体的なエンコーダ実装は `i16` PCM スライスを逐次投入できる内部ストリーミング trait の背後に隠蔽します。静的な `FROM scratch` バイナリ配布でコピーレフト義務を発生させずリポジトリ全体の MIT ライセンスを維持するため、まず Pure Rust・Apache-2.0・ゼロ C 依存の `rusty_mp3` を検証します。以下の 3 基準をすべて満たした場合のみ正式採用とします。

1. **ストリーム構造（自動検証）**: 全フレームが MPEG-2 Layer III・24 kHz・mono・固定 96 kbps CBR であり、`Xing` / `Info` / `VBRI` ヘッダを含まず、総再生時間が入力 PCM と ±1 フレーム（24 ms）以内で一致し、ラウンドトリップデコードが成功すること。
2. **実機シーク確認（手動）**: 5 分超の出力を Overcast または iOS `AVFoundation` で再生・シークし、位置ズレ・頭切れ・チャンク境界のノイズがないこと。
3. **メモリと処理速度**: 出力 MP3 バッファを除くエンコーダ作業メモリが総音声長に比例して増加せず、5 分超の音声を実用的な時間でエンコードできること。

## 影響

- いずれかの PoC 基準を満たさない場合、`mp3lame-encoder`（`libmp3lame` / LGPL-3.0 静的リンク）へ切り替える前に、LGPL 遵守とバイナリ配布義務を扱う別 ADR を作成して合意する必要があります。

</details>
