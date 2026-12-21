---
title: "ホーム"
description: "OpenDumper は、レトロゲーム媒体を中心としたオープンソースの AI 対応光ディスク保存ツールです。"
template: splash
hero:
  title: OpenDumper
  tagline: cdrdao を基盤にした、レトロゲーム媒体のオープンソース光ディスク保存。
  actions:
    - text: はじめに
      link: /OpenDumper/ja/getting-started/
      variant: primary
    - text: v0.1.0 をダウンロード
      link: /OpenDumper/ja/download/
      variant: minimal
---

OpenDumper は、レトロゲーム媒体を中心としたオープンソースの AI 対応光ディスク保存ツールで、
吸い出し・検証・フォーマット変換・アーカイブを扱います。中心となる目標は、希少なドライブ機種を
必要とせず、一般的な内蔵・USB 光学ドライブで正確な保存を実用的にすることです。妥当な箇所では
既存のオープンソースツールを再利用し、独自の吸い出しエンジンはプロジェクトの目標ではありません。

## 主な機能

- **Linux 優先の CLI**。人間が読める出力と、`--json` による機械可読出力。
- **cdrdao による吸い出し**。TOC/BIN と、検証済みの CUE/BIN。
- **CD-DA 音声の扱い**: CUE 出力 (`--format bin-cue`) ではオーディオトラックをリトルエンディアン
  16-bit PCM に変換し、既定の TOC 出力は cdrdao の元のバイト列を保持します。データトラックは
  バイト単位でそのまま保持します。
- **安全な出力**: 既存の出力パスを上書きしません。
- **プラットフォーム識別**: PC Engine CD-ROM² と PlayStation のイメージを識別します
  (`inspect --input`)。
- **CLI と MCP を第一級インターフェース**として、単一の Application API の上に置きます。
  MCP サーバーはまだ実装されていません。

## v0.1.0 時点の状態

| 領域 | 状態 |
| --- | --- |
| CLI `dump` (`bin-toc`, `bin-cue`) | 実装済み、実媒体で検証済み (2 枚のディスク) |
| `inspect --input` によるプラットフォーム識別 | 実装済み、実媒体で検証済み |
| `doctor`, `drives`, `--json` 出力 | 実装済み |
| `verify`, `convert`, `resume`, `cancel`, `identify`, `plan`, `status`, `compare`, `report` | 未実装 |
| `mcp serve` | 未実装 |
| CHD 出力、ISO 出力 | 未対応 |
| GUI | 未決定、未着手 |

:::caution[成功だけでなく品質]
現在の cdrdao 経路が到達する品質は `READ_COMPLETE` であり、`VERIFIED` では**ありません**。
オーディオオフセットは補正されず、C2 エラーは検出されず、Redump DAT との照合も行われません。
吸い出しが完了したことは、データの真正性の証明ではありません。
:::

## クイックスタート

最新の安定版をインストールします（Linux x86_64、`sudo` 不要）。

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh
```

続いて環境を確認し、ディスクを吸い出します。

```sh
# 任意: ディストリビューションの cdrdao を導入する例:
# sudo apt install cdrdao

opendumper doctor
opendumper drives

mkdir -p "$HOME/dumps"
opendumper dump \
  --drive /dev/sr0 \
  --format bin-toc \
  --output "$HOME/dumps/game-01" \
  --allow-root "$HOME/dumps"

opendumper inspect --input "$HOME/dumps/game-01"
```

ビルド済みバイナリは Linux x86_64 と glibc 2.39 以上を必要とします。前提条件、権限、
トラブルシューティングは[はじめに](/OpenDumper/ja/getting-started/)を参照してください。

## さらに読む

- [ダウンロード](/OpenDumper/ja/download/) - v0.1.0 のリリース成果物とインストール手順。
- [はじめに](/OpenDumper/ja/getting-started/) - インストール、吸い出し、inspect、診断。
- [CLI リファレンス](/OpenDumper/ja/cli-reference/) - 生成されたコマンドリファレンス。
- [MCP リファレンス](/OpenDumper/ja/mcp-reference/) - 提案中の MCP インターフェース (未実装)。
- [GitHub リポジトリ](https://github.com/mao2009/OpenDumper)
- [リリース](https://github.com/mao2009/OpenDumper/releases)
- [Issues](https://github.com/mao2009/OpenDumper/issues)

## AI 対応

OpenDumper は、人間だけでなく AI エージェントからも使えるように設計されています。サイトでは
機械可読の概要を [llms.txt](/OpenDumper/llms.txt) として公開し、英語ドキュメント全体は
[llms-full.txt](/OpenDumper/llms-full.txt) にまとめています。あわせて
[CLI リファレンス](/OpenDumper/ja/cli-reference/)と
[MCP リファレンス](/OpenDumper/ja/mcp-reference/)も参照してください。
