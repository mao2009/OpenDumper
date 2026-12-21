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
| `OPENDUMPER_FORCE` | false | 検証済み OpenDumper と確認できない既存ファイルの置換、同一バージョンの再インストール。手動インストールからの初回移行にも必要。 |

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
| 10 | 他のインストールがロックを保持している |

進捗・警告・エラーは stderr、最終結果と dry-run の計画は stdout に出す。

## 4. 処理の流れ

1. 環境変数と引数を検証する。
2. `uname` で Linux / x86_64 を確認する。それ以外は終了コード 3。
3. 必須ツール (§7) を確認する。
4. glibc のバージョンを警告目的で確認する (ゲートではない)。
5. `https://github.com/mao2009/OpenDumper/releases/latest` のリダイレクトから安定版タグを解決する。
   GitHub API は使わない。レート制限や JSON 解析の脆さを避けるため。
   `OPENDUMPER_VERSION` 指定時はタグページの存在を確認する。
6. `SHA256SUMS` を取得し、対象アーカイブのエントリがちょうど 1 件あることを確認する。
7. アーカイブを取得し、SHA-256 を比較する。不一致は終了コード 6。
8. アーカイブを展開前に検査し、上限内で展開する (§5)。
9. インストール先を正規化し、`flock` で排他ロックを取得する。取得できない場合は終了コード 10。
10. 既存の `opendumper` を**実行せずに**確認する。内容の SHA-256 が展開済みリリース
    バイナリと一致すればインストール済みとして終了 0。一致せず、管理情報
    (`.opendumper.install`) のバージョンとハッシュが実ファイルと整合すれば更新・
    ダウングレードを許可する。どちらでもなければ `OPENDUMPER_FORCE` なしでは拒否する。
11. インストール先と同じファイルシステムにステージし、`timeout` 付きで `--version` と
    `--help` を実行する。
12. 既存バイナリがあればハードリンク (不可ならコピー) でバックアップし、`mv -T` 相当で置換、
    置換後にもう一度 `timeout` 付きで `--version` を確認する。失敗時はバックアップを復元する。
13. 成功後に管理情報をアトミックに更新する。
14. PATH と実行時依存関係 (cdrdao, toc2cue) を確認し、案内を表示する。

## 5. セキュリティ要件

- HTTPS のみ (`--proto '=https' --proto-redir '=https'`)、`~/.curlrc` を無効化 (`-q`)、
  TLS 検証は無効化しない。
- `SHA256SUMS` が無い、対象エントリが無い・重複する、大文字や短縮ダイジェスト、ハッシュ不一致
  の場合は中止する。
- 一時ディレクトリは `mktemp -d` で作成し、EXIT トラップで削除する。
- 展開前に以下を拒否する: 絶対パス、`..`、想定外のトップレベル、シンボリックリンク、
  ハードリンク、デバイス、FIFO。展開後も通常ファイルであることを確認する。
- 上限: 圧縮アーカイブ 256 MiB、展開後 512 MiB、エントリ数 10000。
- アセット名は固定の `opendumper-<version>-x86_64-unknown-linux-gnu.tar.gz`。
- `eval` を使わない。環境変数は検証して引用し、コマンド位置に展開しない。PATH 案内は
  単一引用符で安全に引用する。
- **既存の対象ファイルを一切実行しない。** ELF マジックだけでは正規品と判断できないため。
  識別は内容ハッシュと、実ファイルのハッシュと照合した管理情報のみで行う。
  `OPENDUMPER_FORCE=1` でも実行しない。dry-run でも実行しない。
- 管理情報だけを信頼しない。管理情報が欠落・破損・不整合なら「不明」として扱い、
  `OPENDUMPER_FORCE` なしでは上書きしない。
- 不明な既存ファイルを無断で上書きしない。失敗時は既存バイナリを保持する。復元自体に失敗した
  場合は、既存バイナリが残るバックアップのパスを stderr に報告する。
- ダウンロードしたスクリプトを連鎖実行しない。秘密情報は扱わない。
- バイナリ実行検証は `timeout -k 5 20` で有限時間にする。ハングは終了コード 9。
  出力は先頭 1 行・最大 200 バイトだけを読み、制御文字を除去する。
- インストール先の排他は `flock` (util-linux) を使う。ロックファイルは残るが、ロック状態は
  カーネルが保持し、プロセス終了 (SIGKILL を含む) で自動解放される。他プロセスのロックを
  手動で削除しない。
- 置換直前に対象パスの状態 (シンボリックリンク・ディレクトリ) を再確認し、`mv -T` が使える
  場合は必ずファイルとして置換する。同一ユーザーの任意プロセスによる差し替えまでは防止
  できない (TOCTOU の残余リスク)。

`curl | sh` は `curl -f` により HTTP エラーを検出するが、転送途中の切断を完全には検出できない。
シェルは構文エラーで停止するが、完全なコマンド境界で切れた場合は途中まで実行され得る。
重要な環境ではダウンロード・内容確認・実行の順で使う。

SIGKILL や電源断は捕捉できない。その場合、未検証の新バイナリや
`.opendumper.backup.*` が残り得る。再実行で回復し、必要な場合はバックアップを手動で戻す。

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

## 7. 必須ツール

インストーラー自身が使う外部コマンド: `curl`, `tar`, `mktemp`, `awk`, `sed`, `grep`,
`uname`, `find`, `head`, `tr`, `rm`, `mkdir`, `cp`, `chmod`, `mv`, `ln`, `wc`, `timeout`,
`flock`、および `sha256sum` (`shasum` または `openssl` で代替可)。
`ldd` は任意 (glibc の警告のみ)。不足時は終了コード 1 と不足名を表示する。

## 8. テスト

```sh
python3 -m unittest discover -s tools/installer/tests -p 'test_*.py'
shellcheck -s sh install.sh
```

テストはネットワークを使わず、`PATH` 上の偽 `curl`、`timeout`、`mv` と fixture アーカイブで
実行する。正常系 (最新版、固定版、再実行、更新、ダウングレード、カスタム先、非対話、dry-run、
PATH 案内、依存関係案内) と異常系 (HTTP 403/404/429/500、接続失敗、不正メタデータ、
リリース/成果物/チェックサム欠落・重複・大文字・短縮、ハッシュ不一致、未対応 OS/アーキテクチャ、
権限不足、不正アーカイブ、パストラバーサル、シンボリックリンク、ハードリンク、不正な環境変数、
既存ファイル競合、未知 ELF の非実行、バージョン偽装、管理情報の破損、ロック競合、
シグナルによる中断、`--version`/`--help` のハング、ロールバック失敗) を含む。
異常系では既存インストールが破壊されないことと、一時ファイルが残らないことを検証する。

実ネットワークでの匿名ダウンロード検証は、既存の正式リリース v0.1.0 に対して手動で行う。
テスト用 fixture と実 Release を混同しない。

## 9. 更新・アンインストール

更新・ダウングレードは同じコマンドの再実行:

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | OPENDUMPER_VERSION=0.1.0 sh
```

インストーラーはバイナリに加えて、小さな管理情報
`$HOME/.local/bin/.opendumper.install` を書き込む (バージョン・SHA-256・アセット名)。
これは更新可否の判定に使う助言情報であり、常に実バイナリのハッシュと照合される。
ロックファイル `.opendumper.lock` は空のまま残る。

アンインストール:

```sh
rm "$HOME/.local/bin/opendumper" "$HOME/.local/bin/.opendumper.install"
# ロックファイルは削除しても安全 (保持中のロックはない)
rm -f "$HOME/.local/bin/.opendumper.lock"
```

## 10. 未実施・後続

- 署名付きリリース / Sigstore / Artifact Attestations
- AM, AppMan, crates.io, cargo-binstall, Homebrew, AUR, deb / rpm
- 自己更新・自己アンインストール用 CLI サブコマンド
- musl ビルド、aarch64 成果物
- Windows / macOS / WSL2 対応 ([`docs/platform-support.md`](platform-support.md))
