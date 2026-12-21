---
title: "はじめに"
description: "OpenDumper のインストール、ドライブの確認、ディスクの吸い出し、イメージの inspect、よくあるエラーの対処。"
---

このページは `docs/mvp.md` にある v0.1.0 MVP の利用手順に沿っています。明示的に別段の記載が
ない限り、以下のコマンドはすべて実装済みです。

## 前提条件

| 要件 | 補足 |
| --- | --- |
| Linux x86_64 | 開発と検証は Zorin OS 18.2 x86_64 で行いました。他のディストリビューションは未検証です。 |
| glibc 2.39 以上 | ビルド済みバイナリを使う場合のみ。 |
| Rust 1.88 以上 | ソースからビルドする場合のみ (MSRV、Rust Edition 2024)。 |
| cdrdao 1.2.x | `dump` に必要。同梱していません。 |
| toc2cue | `dump --format bin-cue` に必要。cdrdao パッケージに含まれます。 |
| 光学ドライブ | MMC 準拠の CD 読み取り可能ドライブ。検証済みは 1 台のみ: `/dev/sr0` の `hp HLDS DVDRW GUD1N (LD04)`。 |
| ドライブの権限 | 実行ユーザーがデバイスを読めること (例: `cdrom` グループ)。root 権限は不要です。 |

対応媒体は CD-ROM、CD-DA、Mixed Mode CD です。DVD/Blu-ray は未対応です。リリース成果物と検証済みの
インストール手順は[ダウンロード](/OpenDumper/ja/download/)を参照してください。

## インストール

[ダウンロード](/OpenDumper/ja/download/)からビルド済みアーカイブを導入するか、ソースからビルドします。

```sh
set -euo pipefail
git clone https://github.com/mao2009/OpenDumper.git
cd OpenDumper
cargo build --release --locked
mkdir -p "$HOME/.local/bin"
install -m 0755 target/release/opendumper "$HOME/.local/bin/opendumper"
```

`$HOME/.local/bin` が `PATH` に含まれていることを確認し、バイナリを確認します。

```sh
command -v opendumper
opendumper --version
```

OpenDumper はシェルの設定を変更しません。`PATH` にディレクトリがない場合は、利用者自身で
`export PATH="$HOME/.local/bin:$PATH"` をシェルの設定に追加してください。

## cdrdao と toc2cue の導入

cdrdao は別個の GPL プログラムで、OpenDumper には同梱されません。ディストリビューションの
パッケージマネージャーで導入してください。

```sh
# Debian/Ubuntu の例
sudo apt install cdrdao
```

`toc2cue` は cdrdao パッケージの一部です。`dump --format bin-toc` は cdrdao のみを必要とし、
`dump --format bin-cue` は両方を必要とします。

## ドライブの権限

```sh
ls -l /dev/sr0
id
```

`/dev/sr0` が `root:cdrom`、モード `660` の場合、ユーザーを `cdrom` グループに追加して
再ログインします。

```sh
sudo usermod -aG cdrom "$USER"
```

明確な理由がない限り udev ルールは変更しないでください。

## 環境の確認

```sh
opendumper doctor
opendumper drives
```

`doctor` は各チェックについて `PASS`、`WARN`、`FAIL`、`SKIP` のいずれかを出力します。v0.1.0 では
ドライブが正常に動作していても `device-read` と `mcp-server` が `SKIP` と表示されます。これは既知の
表示上の制限です。実際に読み取れるかどうかは `drives` と吸い出しで確認してください。

## ディスクの吸い出し

```sh
mkdir -p "$HOME/dumps"
opendumper dump \
  --drive /dev/sr0 \
  --format bin-toc \
  --output "$HOME/dumps/game-01" \
  --allow-root "$HOME/dumps"
```

主なオプション:

| オプション | 意味 |
| --- | --- |
| `--drive PATH` | 読み取るドライブ。既定値: `/dev/sr0`。 |
| `--format bin-toc\|bin-cue` | 出力イメージ形式。既定値: `bin-toc`。`chd` は未実装。 |
| `--output DIR` | 新規の出力ディレクトリ。既存のパスは拒否されます。 |
| `--allow-root PATH` | 出力を許可する信頼済みルート。既定値: カレントディレクトリ。 |
| `--subchannel` | R-W サブチャネルの読み取りを要求。`bin-toc` との組み合わせのみ。 |
| `--timeout-seconds N` | バックエンドのタイムアウト (1-86400)。既定値: 1800。 |

CUE 出力には `--format bin-cue` を使います。CUE は `toc2cue` で生成し、TOC と照合して検証します
(トラック数、モード、開始位置、プリギャップ)。

:::caution[読み取りであって、検証済みではない]
吸い出しが成功しても品質は `READ_COMPLETE` であり、`VERIFIED` ではありません。セクタの正確性、
C2 エラーの不在、サブチャネルの内容、外部リファレンスとの一致を証明するものではありません。
オーディオオフセットは補正されていません。
:::

## 保存済みイメージの inspect

```sh
opendumper inspect --input "$HOME/dumps/game-01"
opendumper --json inspect --input "$HOME/dumps/game-01"
```

`inspect --input` は TOC/BIN または CUE/BIN を受け付けます。出力例:

```text
platform:  PC_ENGINE_CD_ROM2
media:     MIXED_MODE
status:    IDENTIFIED
detector:  1
evidence:  pce-ipl: PC Engine CD-ROM SYSTEM signature at user-data offset 0x20 of LBA 1
```

プラットフォームは `PC_ENGINE_CD_ROM2`、`PLAYSTATION`、`UNKNOWN` のいずれかです。`UNKNOWN` と
識別されても吸い出しは失敗しません。

## 出力の構成

```text
bin-toc:
<output>/
  disc.toc
  disc.bin

bin-cue:
<output>/
  disc.cue
  disc.bin   # オーディオトラックはリトルエンディアン PCM に変換
```

- 出力ディレクトリは新規である必要があります。既存の成果物は上書きしません。
- 事前検証のエラー (`INVALID_ARGUMENT`) では作業ディレクトリを作成しません。
- cdrdao バックエンドの失敗または cdrdao 実行中の成果物検証の失敗では、作業ディレクトリは診断用に
  保持され、cdrdao の stderr の末尾が表示されます。
- `--format bin-cue` では、cdrdao 成功後の失敗 (toc2cue、CUE またはレイアウトの検証) は作業
  ディレクトリを削除します。toc2cue の失敗では stderr の末尾が表示されます。
- `disc.toc` の参照は相対パスで、作業ディレクトリの外を指してはなりません。

## 終了コード

| コード | 意味 |
| --- | --- |
| 0 | 成功 |
| 1 | 内部エラー |
| 2 | 引数または設定のエラー |
| 3 | 未対応または未実装 |
| 4 | デバイス、権限、または I/O のエラー |

`--json` 指定時は、失敗も単一の JSON ドキュメントとして返されます。

## トラブルシューティング

| 症状 | 対処 |
| --- | --- |
| `cdrdao was not found` | cdrdao を導入するか、`--cdrdao PATH` を指定します。 |
| `Unit not ready` / 媒体なし | ディスクを入れ、`cdrdao disk-info --device /dev/sr0` で確認します。 |
| 権限エラー | `/dev/sr0` の所有グループを確認し、ユーザーを `cdrom` に追加して再ログインします。 |
| `output path already exists` | 新規の出力ディレクトリを選びます。既存データを削除しないでください。 |
| `output path is outside the allowed roots` | `--allow-root` を出力パスの親ディレクトリに設定します。 |
| `output parent does not exist` | 親ディレクトリを作成します。 |
| `allowed output root does not exist` | `--allow-root` に渡したディレクトリを作成します。 |
| TOC の検証に失敗 | 表示された作業ディレクトリの `disc.toc`、`disc.bin`、stderr を確認します。 |
| 識別結果が `UNKNOWN` | 吸い出し自体は成功しています。プラットフォームは未識別として扱います。 |
| 2 回の吸い出しでハッシュが異なる | バグと判断する前に、ドライブ、媒体、オフセット、読み取りエラーを調査します。 |
