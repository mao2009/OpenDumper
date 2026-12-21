# インストール

- 状態: `install.sh` 実装済み (Issue #60)。v0.1.1 の配布物として準備中。
- 対象: Linux x86_64。公開済み成果物は `x86_64-unknown-linux-gnu` のみ。
- 正本: リポジトリ直下の `install.sh`。公式サイトの
  `https://mao2009.github.io/OpenDumper/install.sh` はビルド時に同じファイルを公開する。

## 1. ワンコマンドインストール

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh
```

内容を確認してから実行する場合:

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh -o install.sh
less install.sh
sh install.sh
```

POSIX `sh` で動作し、Bash 固有機能は使わない。対話入力は一切要求しない。

## 2. 環境変数

| 変数 | 既定 | 内容 |
| --- | --- | --- |
| `OPENDUMPER_VERSION` | 最新安定版 | `X.Y.Z`。先頭の `v` は除去する。Draft / Pre-release は自動選択しない。 |
| `OPENDUMPER_INSTALL_DIR` | `$HOME/.local/bin` | 絶対パス。`..` や制御文字は拒否する。 |
| `OPENDUMPER_NONINTERACTIVE` | 未設定 | 互換性のため検証するのみ。もともと対話しない。 |
| `OPENDUMPER_DRY_RUN` | false | リリースを解決して計画を stdout に出す。ダウンロード・作成・変更はしない。 |
| `OPENDUMPER_FORCE` | false | 不明な既存ファイルの上書き、同一バージョンの再インストール。 |

真偽値は `0/1`, `false/true`, `no/yes`, `off/on`。

## 3. 終了コード

| コード | 意味 |
| --- | --- |
| 0 | 成功 (インストール済みで何もしなかった場合を含む) |
| 1 | 想定外のエラー (必須ツール不足など) |
| 2 | 不正な引数・環境変数 |
| 3 | 未対応の OS / CPU アーキテクチャ |
| 4 | ネットワーク・HTTP・GitHub のエラー (403, 429, 5xx, 接続失敗) |
| 5 | リリース・成果物・チェックサムの欠落、または不正なメタデータ |
| 6 | SHA-256 不一致 |
| 7 | インストール先・権限・既存ファイルとの競合 |
| 8 | 不正または危険なアーカイブ |
| 9 | バイナリ検証の失敗（ステージ時またはインストール後） |

進捗・警告・エラーは stderr、最終結果と dry-run の計画は stdout に出す。

## 4. 処理の流れ

1. 環境変数と引数を検証する。
2. `uname` で Linux / x86_64 を確認する。それ以外は終了コード 3。
3. `curl`, `tar`, `mktemp`, `awk`, `sed`, `grep`, `uname`, `find`, `od`, `sha256sum` (または代替) を確認する。
4. glibc のバージョンを警告目的で確認する (ゲートではない)。
5. `https://github.com/mao2009/OpenDumper/releases/latest` のリダイレクトから安定版タグを解決する。
   GitHub API は使わない。レート制限や JSON 解析の脆さを避けるため。
   `OPENDUMPER_VERSION` 指定時はタグページの存在を確認する。
6. `SHA256SUMS` を取得し、対象アーカイブのエントリがちょうど 1 件あることを確認する。
7. アーカイブを取得し、SHA-256 を比較する。不一致は終了コード 6。
8. アーカイブを展開前に検査する。
9. 既存の `opendumper` を確認する。同一バージョンなら何もせず終了 0。認識できる別バージョンは置換。
   不明なファイル・シンボリックリンク・非通常ファイルは `OPENDUMPER_FORCE` なしでは拒否する。
10. インストール先と同じファイルシステムにステージし、`--version` と `--help` を実行する。
    既存バイナリがある場合はハードリンク (不可ならコピー) でバックアップしてから `mv` で置換し、
    置換後にもう一度 `--version` を確認する。失敗時はバックアップを復元する。
11. PATH と実行時依存関係 (cdrdao, toc2cue) を確認し、案内を表示する。

## 5. セキュリティ要件

- HTTPS のみ (`--proto '=https' --proto-redir '=https'`)、`~/.curlrc` を無効化 (`-q`)、
  TLS 検証は無効化しない。
- `SHA256SUMS` が無い、対象エントリが無い、ハッシュが一致しない場合は中止する。
- 一時ディレクトリは `mktemp -d` で作成し、EXIT トラップで削除する。
- 展開前に以下を拒否する: 絶対パス、`..`、想定外のトップレベル、シンボリックリンク、
  ハードリンク、デバイス、FIFO。展開後も通常ファイルであることを確認する。
- アセット名は固定の `opendumper-<version>-x86_64-unknown-linux-gnu.tar.gz`。
- `eval` を使わない。環境変数は検証して引用し、コマンド位置に展開しない。
- 不明な既存ファイルを無断で上書きしない。失敗時は既存バイナリを保持する。復元自体に失敗した
  場合は、既存バイナリが残るバックアップのパスを stderr に報告する。
- ダウンロードしたスクリプトを連鎖実行しない。秘密情報は扱わない。
- 既存の対象ファイルは、ELF 形式と確認できた場合だけ `--version` のために実行する
  (dry-run では実行しない)。

SHA-256 は整合性の確認であり、配布元の真正性を独立に保証するものではない。
署名付きリリース、Sigstore、GitHub Artifact Attestations は未提供で、後続 Issue で管理する。

## 6. 実行時依存関係

| ツール | 必要機能 | 方針 |
| --- | --- | --- |
| `cdrdao` 1.2.x | `dump` | 必須だがインストーラーは導入しない。不足を警告。 |
| `toc2cue` | `dump --format bin-cue` | 通常 cdrdao パッケージに同梱。不足を警告。 |

インストーラーは `sudo` 実行、パッケージ導入、グループ変更、udev ルール変更、
光学ドライブ権限の変更を行わない。案内は `/etc/os-release` の `ID` / `ID_LIKE` から
パッケージマネージャーを推定して表示するのみ。

## 7. テスト

```sh
python3 -m unittest discover -s tools/installer/tests -p 'test_*.py'
shellcheck -s sh install.sh
```

テストはネットワークを使わず、`PATH` 上の偽 `curl` と fixture アーカイブで実行する。
正常系 (最新版、固定版、再実行、更新、ダウングレード、カスタム先、非対話、dry-run、PATH 案内、
依存関係案内) と異常系 (HTTP 403/404/429/500、接続失敗、不正メタデータ、リリース/成果物/
チェックサム欠落、ハッシュ不一致、未対応 OS/アーキテクチャ、権限不足、不正アーカイブ、
パストラバーサル、シンボリックリンク、ハードリンク、不正な環境変数、既存ファイル競合、
ステージ検証失敗) を含む。異常系では既存インストールが破壊されないことと、
一時ファイルが残らないことを検証する。

実ネットワークでの匿名ダウンロード検証は、既存の正式リリース v0.1.0 に対して手動で行う。
テスト用 fixture と実 Release を混同しない。

## 8. 更新・アンインストール

更新・ダウングレードは同じコマンドの再実行:

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | OPENDUMPER_VERSION=0.1.0 sh
```

アンインストールはバイナリの削除のみ:

```sh
rm "$HOME/.local/bin/opendumper"
```

## 9. 未実施・後続

- 署名付きリリース / Sigstore / Artifact Attestations
- AM, AppMan, crates.io, cargo-binstall, Homebrew, AUR, deb / rpm
- 自己更新・自己アンインストール用 CLI サブコマンド
- musl ビルド、aarch64 成果物
