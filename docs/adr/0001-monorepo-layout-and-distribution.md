---
status: accepted
---

# Monorepo Layout and Lockstep Distribution

`vvoxd` houses the Rust HTTP TTS gateway and the `n8n-nodes-vvoxd` TypeScript community node in a single MIT-licensed repository. The Rust crate stays at the repository root with `publish = false`, while the n8n package lives under `packages/n8n-nodes-vvoxd/` targeting Node.js latest with zero runtime dependencies and `n8n-community-node-package` compliance.

We ship both artifacts in lockstep as `v0.x.y`, triggered when a GitHub Release is published:

- **OCI image (`ghcr.io/9renpoto/vvoxd`)**: statically linked `musl` binary packaged `FROM scratch` as non-root (`65532:65532`), `readOnlyRootFilesystem: true`, no `/tmp`, multi-arch (`linux/amd64`, `linux/arm64`) with provenance attestation.
- **npm package (`n8n-nodes-vvoxd`)**: published from GitHub Actions with `--provenance`.

## Considered Options

- **Cargo workspace (`crates/vvoxd/`)**: deferred because a single binary crate keeps `cargo test`, `Dockerfile`, and lockstep version bumping simpler until a second Rust crate is justified.
- **Independent versioning**: deferred because keeping the gateway and its companion node on one version eliminates compatibility matrices during `v0.x`.

<details>
<summary>日本語</summary>

# モノレポ構成と Lockstep 配布方針

`vvoxd` は Rust 製 HTTP TTS ゲートウェイと `n8n-nodes-vvoxd` TypeScript コミュニティノードを、単一の MIT ライセンスリポジトリで管理します。Rust クレートは `publish = false` としてリポジトリルートに配置し、n8n パッケージは Node.js latest 対応・ランタイム依存ゼロ・`n8n-community-node-package` 準拠で `packages/n8n-nodes-vvoxd/` に配置します。

両成果物は GitHub Release の公開をトリガーに、同一バージョン `v0.x.y`（lockstep）で配布します。

- **OCI イメージ（`ghcr.io/9renpoto/vvoxd`）**: `musl` 静的リンクバイナリを `FROM scratch`・non-root（`65532:65532`）・`readOnlyRootFilesystem: true`・`/tmp` 不要でパッケージ化し、`linux/amd64` / `linux/arm64` マルチアーキおよび provenance attestation 付きで公開します。
- **npm パッケージ（`n8n-nodes-vvoxd`）**: GitHub Actions から `--provenance` 付きで公開します。

## 検討した選択肢

- **Cargo workspace（`crates/vvoxd/`）**: 単一バイナリの段階では `cargo test`・`Dockerfile`・lockstep バージョン更新が単純なルート単一クレート構成を優先し、2 つ目の Rust クレートが必要になるまで見送ります。
- **独立バージョニング**: `v0.x` 期間中は互換性マトリクスの管理コストを避けるため、lockstep バージョニングを採用します。

</details>
