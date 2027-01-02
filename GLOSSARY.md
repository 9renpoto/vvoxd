# vvoxd Glossary

Domain vocabulary for the `vvoxd` speech synthesis gateway and its companion n8n node.

## Language

**Voice**:
A selectable synthetic speaking identity and style identified by a non-negative integer ID exposed by the upstream engine.
_Avoid_: Speaker, character, model

**Segment**:
A single authored unit in a synthesis request with its own text, voice, optional voice name, optional speed override, optional trailing pause control, and optional chapter marker (`chapter_title`, `chapter_url`).
_Avoid_: Utterance, line, turn

**Chunk**:
A synthesis-ready subdivision of a segment's text produced by paragraph, sentence, and maximum-length splitting rules, paired with its trailing silence duration.
_Avoid_: Sentence, fragment

**Topic Break**:
An intentional thematic transition marker at the end of a segment that requests a longer pause before the next segment.
_Avoid_: Section break, chapter break

**Synthesis Queue**:
The single-slot admission queue that ensures only one synthesis job hits the upstream engine at a time.
_Avoid_: Worker pool, job queue

**Synthesis Job**:
An asynchronous, identifiable synthesis execution tracked from queuing through completion, cancellation, or failure, retaining its generated audio, chapter metadata, and transcript in memory until evicted or expired.
_Avoid_: Background task, batch

**Chapter**:
A named timeline range embedded in MP3 output (ID3v2.3 `CHAP`/`CTOC`) and exposed in job metadata, optionally paired with a reference URL.
_Avoid_: Topic break, section

**Transcript Cue**:
A single timed WebVTT entry corresponding to one authored Segment, carrying its measured speech start/end timestamps and optional voice display label.
_Avoid_: Chunk subtitle, caption fragment

<details>
<summary>日本語</summary>

# vvoxd 用語集

`vvoxd` 音声合成ゲートウェイおよびコンパニオン n8n ノードのドメイン用語定義です。

## 用語

**Voice（ボイス）**:
上流エンジンが公開する非負整数 ID で識別される、選択可能な合成音声のキャラクター・スタイル。
_避ける語_: Speaker（話者）、character、model

**Segment（セグメント）**:
本文・Voice・任意の表示名（`voice_name`）・任意の速度上書き・任意の末尾無音制御・任意のチャプター指定（`chapter_title` / `chapter_url`）を持つ、合成リクエスト内の 1 つの指定単位。
_避ける語_: Utterance、line、turn

**Chunk（チャンク）**:
段落・文・最大文字数の分割規則によって Segment の本文から生成される、後続の無音長を伴った合成実行単位。
_避ける語_: Sentence、fragment

**Topic Break（トピックブレイク）**:
次の Segment までに長めの無音を挿入することを表す、Segment 末尾の話題転換マーカー。
_避ける語_: Section break、chapter break

**Synthesis Queue（合成キュー）**:
上流エンジンに対する合成処理が常に 1 件だけ実行されるよう制御する単一スロットの待機列。
_避ける語_: Worker pool、job queue

**Synthesis Job（合成ジョブ）**:
投入から完了・キャンセル・失敗まで識別子付きで追跡され、生成した音声・チャプター情報・トランスクリプトを解放または期限切れまでメモリ上に保持する非同期合成単位。
_避ける語_: Background task、batch

**Chapter（チャプター）**:
MP3 出力（ID3v2.3 `CHAP`/`CTOC`）への埋め込みおよびジョブメタデータとして公開される、任意の参考 URL を伴う名前付きの時間区間。
_避ける語_: Topic break、section

**Transcript Cue（トランスクリプトキュー）**:
1 つの Segment に対応する WebVTT の時刻付きエントリで、実測した発話開始・終了時刻と任意の Voice 表示名を持つ。
_避ける語_: Chunk subtitle、caption fragment

</details>
