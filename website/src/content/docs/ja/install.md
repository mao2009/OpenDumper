---
title: "インストール"
description: "Linux x86_64 向け OpenDumper のワンコマンドインストール。バージョン固定、更新、アンインストール、依存関係、トラブルシューティング。"
---

OpenDumper は GitHub Releases のポータブルアーカイブとして配布されています。インストーラーは
最新の安定版リリースをダウンロードし、SHA-256 チェックサムを検証して、`sudo` なしで
`$HOME/.local/bin` に `opendumper` を配置します。

:::caution[対応プラットフォーム]
インストーラーは公開成果物に合わせて **Linux x86_64 のみ**に対応します。ビルド済みバイナリは
**glibc 2.39 以上**を必要とします。それ以外の OS・アーキテクチャはインストール前に拒否されます。
:::

## ワンコマンドインストール

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh
```

このサイトのコードブロックにはコピーボタンがあります。インストーラーは対話入力を求めないため、
スクリプトや AI エージェントからも安全に実行できます。

### 実行前に内容を確認する

ダウンロードしたスクリプトをシェルに渡すと、自分のユーザー権限で実行されます。先に読む場合:

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh -o install.sh
less install.sh
sh install.sh
```

インストーラーのソースはリポジトリの
[`install.sh`](https://github.com/mao2009/OpenDumper/blob/main/install.sh) です。

## オプション

すべて環境変数で指定します。

| 環境変数 | 用途 |
| --- | --- |
| `OPENDUMPER_VERSION` | インストールする安定版（例 `0.1.0`）。既定は最新安定版。先頭の `v` も可。 |
| `OPENDUMPER_INSTALL_DIR` | 絶対パスのインストール先。既定は `$HOME/.local/bin`。 |
| `OPENDUMPER_NONINTERACTIVE` | 互換性のため受け付けます。インストーラーはもとより対話しません。 |
| `OPENDUMPER_DRY_RUN` | リリースを解決して計画だけを表示し、ダウンロードも変更もしません。 |
| `OPENDUMPER_FORCE` | 既存の不明なファイルの上書き、または同一バージョンの再インストール。 |

真偽値は `1/0`、`true/false`、`yes/no`、`on/off` を受け付けます。

```sh
# バージョンを固定する
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | OPENDUMPER_VERSION=0.1.0 sh

# 別のディレクトリへ入れる
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | OPENDUMPER_INSTALL_DIR="$HOME/bin" sh

# 何が起きるかだけ確認する
OPENDUMPER_DRY_RUN=1 sh install.sh
```

## 更新・ダウングレード・再インストール

同じコマンドをもう一度実行します。インストーラーは既存ファイルを内容のハッシュと小さな管理情報
(実行は一切しない) で識別し、インストール先単位のロックを取得してから、バイナリをアトミックに
置き換えます。ダウンロード、検証、ステージ済みバイナリの確認のいずれかが失敗した場合は既存の
バイナリが残ります。インストール後の確認に失敗した場合は、以前のバイナリを復元します。

手動インストールなど管理情報がない場合は、初回だけ `OPENDUMPER_FORCE=1` で移行します。
以後の更新・ダウングレードは不要です。

```sh
# 最新安定版へ更新
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh

# 明示的なダウングレードまたは再インストール
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | OPENDUMPER_VERSION=0.1.0 OPENDUMPER_FORCE=1 sh
```

Draft や Pre-release が自動で選ばれることはありません。受け付けるのは `X.Y.Z` 形式の安定版のみです。
GitHub に接続できない場合や、リリース・成果物・チェックサムが欠けている場合は、別バージョンへ
暗黙にフォールバックせず停止します。

## PATH

`$HOME/.local/bin` が `PATH` にない場合、インストーラーは案内を表示しますが、
**シェル設定ファイルは変更しません**。

```sh
export PATH="$HOME/.local/bin:$PATH"
```

永続化したい場合は自分でシェルプロファイルに追記してください。

## アンインストール

インストーラーが書き込むのはバイナリと小さな管理情報なので、削除はファイル削除で完了します。

```sh
rm "$HOME/.local/bin/opendumper" "$HOME/.local/bin/.opendumper.install"
rm -f "$HOME/.local/bin/.opendumper.lock"
```

カスタムディレクトリへ入れた場合は `$OPENDUMPER_INSTALL_DIR/opendumper` を削除してください。
一時ファイルは失敗時を含めて終了時に削除されます。

## 実行時の依存関係

OpenDumper のバイナリはこれらのツールと独立してインストールできます。不足しているツールは
警告として報告され、自動インストールされることはありません。

| ツール | 必要な機能 | 備考 |
| --- | --- | --- |
| `cdrdao` 1.2.x | `dump` | ディスク読み取りに必要。 |
| `toc2cue` | `dump --format bin-cue` | 通常は cdrdao に同梱。 |

インストーラーは `sudo` の実行、パッケージのインストール、ユーザーグループの変更、udev ルールや
光学ドライブ権限の変更を一切行いません。cdrdao は自分で導入してください。

```sh
# Debian / Ubuntu
sudo apt install cdrdao

# Fedora / Nobara
sudo dnf install cdrdao

# Arch Linux
sudo pacman -S cdrdao

# openSUSE
sudo zypper install cdrdao
```

パッケージ名は各ディストリビューションの cdrdao パッケージに従っています。異なる場合は
そのディストリビューションのパッケージ検索を使ってください。

ドライブへのアクセスには `cdrom` グループなどの権限が必要な場合があります。変更前に
[はじめに](/OpenDumper/ja/getting-started/) を確認してください。

## AI エージェントと MCP

インストーラーは非対話利用を前提に設計されています。プロンプトなし、GUI なし、`sudo` なし、
バージョン固定可能、終了コードが安定、stderr に明確なエラー。冪等なので再試行も安全です。

```text
0 成功（インストール済みを含む）          6 SHA-256 不一致
1 想定外のエラー                          7 インストール先・権限・既存ファイル競合
2 不正な引数・環境変数                    8 不正または危険なアーカイブ
3 未対応の OS・アーキテクチャ             9 バイナリ検証の失敗
4 ネットワーク・GitHub エラー            10 他のインストールがロックを保持
5 リリース・成果物・チェックサムなし
```

MCP サーバーは v0.1.0 では**未実装**です（`opendumper mcp serve` は `NOT_IMPLEMENTED` を返します）。
そのため現時点で MCP クライアント側の設定はありません。実装後に stdio 設定をここおよび
[MCP リファレンス](/OpenDumper/ja/mcp-reference/) に記載します。

## トラブルシューティング

| 症状（終了コード） | 原因と対処 |
| --- | --- |
| `unsupported operating system` / `unsupported CPU architecture` (3) | 公開成果物は Linux x86_64 のみです。何もインストールされていません。 |
| `network error`、HTTP 403/429/5xx (4) | 接続やプロキシを確認し、レート制限は時間をおいて再試行してください。 |
| `not found (HTTP 404)` (5) | そのバージョンのリリース・成果物・`SHA256SUMS` がありません。バージョンまたは [Releases](https://github.com/mao2009/OpenDumper/releases) を確認してください。 |
| `SHA-256 mismatch` (6) | ダウンロードが破損または改変されています。再試行し、続く場合は報告してください。既存バイナリは変更されません。 |
| `install directory ... not writable` (7) | 書き込み可能な `OPENDUMPER_INSTALL_DIR` を指定してください。 |
| `refusing to overwrite` (7) | 対象パスに別のファイルがあります。残すか、確信がある場合のみ `OPENDUMPER_FORCE=1` を設定してください。 |
| `invalid or unsafe archive` (8) | アーカイブの検証に失敗しました。改変したアーカイブで再試行せず報告してください。 |
| バイナリ検証の失敗 (9) | glibc 不一致、バイナリ破損、ハング (20 秒上限)、アーキテクチャ不一致など。置換前なら既存のインストールは変更されません。置換後ならバックアップの復元を試み、失敗時はバックアップの場所を報告します。 |
| 他のインストールがロックを保持 (10) | 同じインストール先で別の `install.sh` が動作中です。終了後に再試行してください。クラッシュ時もロックは自動解放されます。 |

## セキュリティ

- ダウンロードは証明書検証ありの HTTPS のみです。TLS 検証を無効化しません。
- 展開前にリリースの `SHA256SUMS` による SHA-256 検証を行い、欠落・不一致なら中止します。
- 展開前にアーカイブを検査し、絶対パス、`..` によるパストラバーサル、リンク、デバイス、
  想定外のトップレベル項目を拒否します。
- 既存の対象を**一切実行しません** (`OPENDUMPER_FORCE=1` や dry-run でも同様)。SHA-256 と、
  実ファイルのハッシュと照合した管理情報だけを使います。
- バイナリは対象と同じディレクトリにステージし、`timeout` 付きの `--version` と `--help` が
  成功した後にだけ置き換えます。インストール先単位の `flock` で同時実行を直列化します。
- インストーラーはバイナリに加えて管理情報 (`.opendumper.install`) を書き込み、空の
  `.opendumper.lock` を残します。

`curl | sh` は `curl -f` で HTTP エラーを検出しますが、転送途中の切断を完全には検出できません。
シェルは構文エラーで停止しますが、コマンド境界で切れると途中まで実行される可能性があります。
重要な環境ではダウンロードし、内容を確認してから実行してください。

SHA-256 検証は公開されたチェックサムに対する整合性の確認であり、リリースの発行元を独立に
証明するものではありません。暗号署名、Sigstore、GitHub Artifact Attestations はまだ提供して
いません。セキュリティ問題の報告方法は
[セキュリティポリシー](https://github.com/mao2009/OpenDumper/blob/main/SECURITY.md) を参照してください。
