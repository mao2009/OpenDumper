---
title: "変更履歴"
description: "OpenDumper のリリース履歴。2026-12-21 の v0.1.0 から。"
---

OpenDumper は [Keep a Changelog](https://keepachangelog.com/) とセマンティックバージョニングに
従います。ここにはリリース済みのバージョンだけを記載します。

- [GitHub Releases](https://github.com/mao2009/OpenDumper/releases)
- [CHANGELOG.md](https://github.com/mao2009/OpenDumper/blob/main/CHANGELOG.md) (英語)
- [v0.1.0 リリースノート](https://github.com/mao2009/OpenDumper/blob/main/docs/release-notes-v0.1.0.md) (英語)

## v0.1.0 - 2026-12-21

最初の MVP リリースです。cdrdao を通じて光ディスクを保存し、TOC/BIN または検証済みの CUE/BIN の
成果物を書き出す Linux CLI です。

### ハイライト

- **2 つの出力形式**: `dump --format bin-toc` (TOC + raw BIN) と
  `dump --format bin-cue` (`toc2cue` 経由の CUE + BIN)。
- **CD-DA 音声の変換** (CUE 出力のみ): `--format bin-cue` では cdrdao のビッグエンディアンの
  バイト順をリトルエンディアンの 16-bit PCM に変換します。既定の `--format bin-toc` は
  cdrdao の元のバイト列を保持します。データトラックは変更せず、変換は可逆です。
- **検証済みの CUE**: トラック数、モード、開始位置、プリギャップを TOC と比較し、最終的な CUE は
  コミット前にステージング済みの BIN の隣で再検証します。
- **安全な出力**: 既存の出力パスは上書きせず、失敗した吸い出しは最終成果物をコミットしません。
- **プラットフォーム識別**: TOC/BIN または CUE/BIN から PC Engine CD-ROM² と PlayStation を識別
  します (`inspect --input`)。
- **機械可読出力**: 文書化・テスト済みの `--json` 契約。

### 追加

- cdrdao による `dump`。TOC と 1 つの raw BIN を生成します。
- 検証済みの `toc2cue` 変換による CUE/BIN 出力。`--toc2cue PATH` と、CUE 専用の `inspect --input`
  対応を含みます。
- CD-DA 音声の変換。データトラックはバイト単位で保持し、変換は可逆です。
- 独立した音声範囲のオラクルと、証明されていないトラック境界、明示長の不一致、重複・奇数・
  オーバーフローする範囲、整列していない開始位置、未対応の TOC 形式を拒否するテスト。
- TOC/BIN と CUE/BIN の両方からの、PC Engine CD-ROM² と PlayStation のプラットフォーム識別。
- `DumpResult` の JSON 契約テスト: CUE 出力では `toc_path` が省略され、`cue_path` が含まれる。
- PC Engine CD-ROM² の Mixed Mode ディスク (5 トラック) と PlayStation のディスク (SLPS-01294、
  MODE2 データトラック 1 つ) での基本的な実媒体受け入れ。エミュレーターでの起動と再生は Owner が
  確認済み。

### 変更

- TOC 参照の文法をすべての解析経路で共有し、重複したオフセット、値の後ろのオフセット、余分な値、
  未知のトークンを拒否します。
- 最終的な CUE は、コミット前にステージング済みの BIN の隣で再検証します。
- `--format bin-cue` との `--subchannel`、および CUE 出力での `RW`/`RW_RAW` トラックは明示的に
  拒否します。TOC/BIN のサブチャネルの挙動は変わりません。

### 修正

- `bin-cue` が cdrdao のディスクヘッダー `CD_ROM`、`CD_DA`、`CD_I` を受け付けるようになりました。
- 作業ディレクトリの後片付けに失敗した場合、黙って無視せず `limitations` に報告します。

### 既知の制限

- 品質は `VERIFIED` ではなく `READ_COMPLETE`。
- オーディオオフセットは未補正、C2 エラーは未検出、Redump DAT 照合は未実装。
- PS1 の CD-DA 混在媒体と単独の CD-DA 媒体は未検証。
- サブチャネルの内容は未検証で、`--subchannel` は `bin-cue` と併用できない。
- PCE の BGM 供給元が CD-DA かどうか、定量的な再生比較、書き込み・焼き込みの互換性は未検証。
- CHD 出力、音楽メタデータ、MCP サーバー、GUI は未実装。
- `commit_directory` は、コピー中にプロセスが強制終了された場合の可視性の原子性を保証しない
  (Issue #9 で追跡)。
