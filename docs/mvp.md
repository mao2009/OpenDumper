# OpenDumper MVP: 利用手順・既知制約・受入チェックリスト

- バージョン: `0.1.0` (2026-12-21 JST)
- 対象: Linux x86_64
- 本文書は実装済みの機能のみを扱う。将来対応は「未対応」と明記する。

## 1. 対応環境

| 項目 | 内容 |
| --- | --- |
| OS | Linux。開発・検証は Zorin OS 18.2 x86_64 で実施。他のディストリビューションは未検証。 |
| CPU | x86_64 (初期対象)。aarch64 は未対応。 |
| Rust | 1.88 以上 (MSRV)、Rust Edition 2024。 |
| 外部ツール | cdrdao (吸い出し)。CUE 出力には toc2cue (cdrdao パッケージ)。OpenDumper には同梱しない。 |
| 光学ドライブ | MMC 準拠の CD 読み取り可能ドライブ。検証済みは `/dev/sr0` の hp HLDS DVDRW GUD1N (LD04)。 |
| 権限 | root は原則不要。`/dev/sr0` を読めること (例: `cdrom` グループ)。 |
| 対応媒体 | CD-ROM、CD-DA、Mixed Mode CD を実装。**実媒体で検証済み: PC Engine CD-ROM² の Mixed Mode 1 媒体 (CD-DA 含む) と PS1 の DATA のみ 1 媒体**。PS1 の CD-DA 混在媒体と単独 CD-DA 媒体は未検証。PC Engine CD-ROM² 系と PS1 が対象。DVD/Blu-ray は未対応。 |

Windows / macOS は未対応。GUI は未定・未実装。

## 2. インストール

配布は GitHub Release の Linux x86_64 tar.gz、またはソースからのビルド。deb/rpm と crates.io は提供していない。

```sh
git clone https://github.com/mao2009/OpenDumper.git
cd OpenDumper
cargo build --release --locked
mkdir -p "$HOME/.local/bin"
install -m 0755 target/release/opendumper "$HOME/.local/bin/opendumper"
```

`$HOME/.local/bin` が PATH に含まれていることを確認する。

```sh
echo "$PATH" | tr ':' '\n' | grep -F "$HOME/.local/bin"
command -v opendumper
opendumper --version
```

含まれていない場合は、利用者自身のシェル設定で PATH を追加する (OpenDumper は設定ファイルを変更しない)。

```sh
export PATH="$HOME/.local/bin:$PATH"
```

cdrdao は OS のパッケージマネージャーで別途導入する (例: Debian/Ubuntu 系 `apt install cdrdao`)。OpenDumper は GPL 外部ツールを同梱しない。

### ドライブの権限

```sh
ls -l /dev/sr0
id
```

`/dev/sr0` が `root:cdrom 660` の場合、ユーザーを `cdrom` グループに追加し、再ログインする。

```sh
sudo usermod -aG cdrom "$USER"
```

root 実行を必須にしない。udev 設定の変更は必要最小限とし、無断で行わない。

### アンインストール

```sh
rm -f "$HOME/.local/bin/opendumper"
```

現時点でシステムへのインストールは行っていないため、他に削除するものはない。

## 3. CLI

### 3.1 環境確認

```sh
opendumper doctor
opendumper drives
opendumper --json drives
```

`doctor` は環境チェックを表示する。現状は `device-read` / `mcp-server` を `SKIP` と表示する既知の表示制約があり、実際の読み取り可否は `drives` と `dump` で確認する。

### 3.2 吸い出し

```sh
mkdir -p "$HOME/dumps"
opendumper dump \
  --drive /dev/sr0 \
  --format bin-toc \
  --output "$HOME/dumps/game-01" \
  --allow-root "$HOME/dumps"
```

| オプション | 意味 |
| --- | --- |
| `--drive PATH` | ドライブ (既定 `/dev/sr0`) |
| `--format bin-toc` | cdrdao の TOC + BIN（既定） |
| `--output DIR` | 新規出力ディレクトリ。既存パスは拒否 |
| `--allow-root PATH` | 出力を許可する信頼済みルート。省略時はカレントディレクトリ |
| `--subchannel` | R-W サブチャンネル読み取りを要求（`bin-cue` とは併用不可） |
| `--read-speed N` | 読み取り速度 |
| `--timeout-seconds N` | 1〜86400 (既定 1800) |
| `--cdrdao PATH` | cdrdao の明示パス。信頼できる運用者入力のみ |
| `--toc2cue PATH` | CUE 出力時の toc2cue。省略時は PATH から検出 |

`bin-cue` は `toc2cue` を用いて実装済み（TOC との意味的同等性を検証）。
CD-DA 音声トラックは 16bit PCM サンプル単位で little-endian へ変換し、データトラックはバイト単位で維持する。
`--subchannel` との併用は拒否する（サブチャンネルは CUE/BIN で表現できない）。
`chd` 出力は `dump --format bin-toc` の検証済み中間成果物を `libchdman-rs` で変換する構成（`toc2cue` が必要）。
`convert` は `CUE/BIN` または `TOC/BIN` -> `CHD`、および `CHD` -> `CUE/BIN` をサポートする（`BIN` 単体は拒否）。
`verify <file.chd>` は `libchdman-rs` の `Chd::verify()` によるライブラリ整合性検証（メタデータ読み取り + raw SHA 検証）を行う。公式 `chdman --verify` 相互運用ではない。
公式 chdman 0.264 との双方向相互運用は、5 つの合成 fixture（single-data、MODE2/2352、POSTGAP、PREGAP ディレクティブ、INDEX 00 格納ギャップ）で検証済み。OpenDumper 生成 CHD を chdman verify/restore、chdman 生成 CHD を OpenDumper verify/restore の両方向を確認し、BIN のバイト一致とトラック/タイムラインのギャップ意味論も確認した。実媒体およびエミュレータでの検証は NOT_RUN であり、含意しない。通常 CLI での自動検証を意味しない。

### 3.3 保存済みイメージの解析

```sh
opendumper inspect --input "$HOME/dumps/game-01"
opendumper --json inspect --input "$HOME/dumps/game-01"
```

出力例:

```text
platform:  PC_ENGINE_CD_ROM2
media:     MIXED_MODE
status:    IDENTIFIED
detector:  1
evidence:  pce-ipl: PC Engine CD-ROM SYSTEM signature at user-data offset 0x20 of LBA 1
```

プラットフォームは `PC_ENGINE_CD_ROM2` / `PLAYSTATION` / `UNKNOWN`。識別できなくても吸い出しは成功のまま。

### 3.4 終了コード

| コード | 意味 |
| --- | --- |
| 0 | 成功 |
| 1 | 内部エラー |
| 2 | 引数・設定エラー |
| 3 | 未対応・未実装 |
| 4 | デバイス・権限・I/O エラー |

`--json` 指定時は失敗も 1 つの JSON 文書で返す。

## 4. 出力ファイル

```text
bin-toc:
<output>/
  disc.toc
  disc.bin

bin-cue:
<output>/
  disc.cue
  disc.bin   # 音声トラックは little-endian PCM に変換済み
```

- 出力ディレクトリは新規のみ。既存成果物を上書きしない。
- 事前検証エラー (既存出力、許可ルート外、不正なタイムアウト等) は `INVALID_ARGUMENT` で、作業ディレクトリを作らない。
- cdrdao 実行・成果物検証の失敗時は作業ディレクトリを保持し、cdrdao の stderr 末尾を含む診断を表示する。
- `disc.toc` の参照は相対パスで、作業ディレクトリ外を指さないことを検証する。

## 5. 検証と再現性

```sh
sha256sum "$HOME/dumps/game-01/disc.bin"
opendumper dump --drive /dev/sr0 --format bin-toc --output "$HOME/dumps/game-02" --allow-root "$HOME/dumps"
sha256sum "$HOME/dumps/game-02/disc.bin"

cmp "$HOME/dumps/game-01/disc.bin" "$HOME/dumps/game-02/disc.bin"
cmp "$HOME/dumps/game-01/disc.toc" "$HOME/dumps/game-02/disc.toc"
```

`cmp` は一致時に 0、不一致時に非 0 を返す。両コマンドが 0 であることを確認する。
SHA-256 の出力は証跡として保存する。

同一ドライブ・同一媒体での一致は再現性の根拠であり、データの真正性や Redump 準拠の証明ではない。

同じ媒体・同じドライブで BIN の SHA-256、サイズ、TOC が一致することを確認する。音声オフセットは未補正のため、ドライブや条件が変われば差異が出得る。差異を無条件に実装不具合と断定しない。

## 6. 品質状態

| 状態 | 意味 |
| --- | --- |
| `UNKNOWN` | 品質根拠なし、または識別不能 |
| `READ_COMPLETE` | バックエンドが正常終了し、OpenDumper の成果物基本検証 (TOC のトラック/参照、BIN の存在・サイズ・2352 整列・最小サイズ) を通過した状態。全セクタの正確性、C2 エラーの不存在、サブチャンネルの内容、外部参照との一致は保証しない。 |
| `CONSISTENT` | 複数回の読み取りが一致。真正性の証明ではない |
| `VERIFIED` | 媒体全体が外部の信頼できる参照と一致 |
| `DEGRADED` | 情報欠落または文書化されたフォールバック |

`READ_COMPLETE` は `VERIFIED` ではない。現在の cdrdao 経路は `READ_COMPLETE` まで。

## 7. 既知制約

| 制約 | 状態 |
| --- | --- |
| PC Engine 実媒体検証 | 1 媒体で成功 (Mixed Mode、5 トラック)。DATA 完全性・CD-DA 可逆性・libcdio 比較を確認。Geargrafx で起動・操作・BGM/セリフ再生 (Owner 確認)。**BGM 音源が CD-DA であることの明示確認と定量比較は未実施** |
| PS1 実媒体検証 | ブシドーブレード弐 (SLPS-01294、DATA のみ) で成功。DuckStation で起動・音声・操作 (Owner 確認)。**CD-DA 混在媒体は未検証** |
| 音声読み取りオフセット | **未補正**。既知制約として許容 (Owner 裁定) |
| C2 エラー検出 | 未対応 |
| Redump DAT 照合 | 未対応 |
| Aaru / Redumper 比較 | 未実施 |
| ドライブ互換性 | 1 ドライブのみ実測。ドライブ依存の制約あり |
| サブチャンネル | 要求はできる (`bin-toc` のみ)。`bin-cue` とは併用不可。内容は未検証 |
| 対応媒体 | CD 系のみ。DVD/Blu-ray、PS2、GD-ROM、他機種は未対応 |
| 外部ツール | cdrdao が必要。バージョン・出力形式に依存 |
| SCSI replay | 未実装 (Owner 承認済みの延期) |
| 高度な TOC 文法 | 後続 (#25/#28) |

**Redump 準拠や完全な吸い出し品質を保証しない。** `READ_COMPLETE` / 基本 `REAL_MEDIA_VERIFIED` はデータの真正性保証ではない。

## 8. トラブルシューティング

| 症状 | 対処 |
| --- | --- |
| `cdrdao was not found` | cdrdao を導入するか `--cdrdao PATH` を指定 |
| `Unit not ready` / 媒体なし | CD を挿入し、`cdrdao disk-info --device /dev/sr0` で確認 |
| 権限エラー | `/dev/sr0` の所有グループを確認し、`cdrom` グループへ追加して再ログイン |
| `output path already exists` | 新しい出力ディレクトリを指定。既存データは削除しない |
| `output path is outside the allowed roots` | `--allow-root` を出力先の親に合わせる |
| `output parent does not exist` | 出力先の親ディレクトリを作成する |
| `allowed output root does not exist` | `--allow-root` のディレクトリを作成する |
| TOC 検証失敗 | 表示された作業ディレクトリの `disc.toc`、`disc.bin`、stderr を確認 |
| 識別が `UNKNOWN` | 吸い出し自体は成功。プラットフォーム未識別として扱う |
| 2 回のハッシュが不一致 | ドライブ・媒体・オフセット・読み取りエラーを調査。直ちに不具合と断定しない |

## 9. MVP 受入チェックリスト

| 条件 | 状態 |
| --- | --- |
| クリーン環境でビルド可能 | 開発機では確認済み。クリーン環境は未検証 |
| CLI が正常起動 | 確認済み |
| `dump` / `inspect` が利用可能 | 確認済み |
| 実媒体の基本吸い出し | 確認済み (PC Engine CD-ROM²、PlayStation) |
| 成果物の再現性 | 複数回読みの一致 (PCE、2026-12-19) と PS1 の TOC/BIN・CUE/BIN 一致を確認。保存済み成果物比較・変換逆変換・libcdio 外部比較は別種として `docs/research/poc-results.md` に記録 |
| PC Engine 識別 | 確認済み |
| PS1 識別の自動テスト | 確認済み |
| PS1 実媒体 | 基本受入 PASS (Owner が DuckStation で確認)。CD-DA 混在媒体は未検証 |
| 既存成果物を破壊しない | 単体テスト済み |
| エラー時に適切な終了コード | 実装・テスト済み |
| Analyzer 全件成功 | main / 各 PR の CI で確認 |
| Required CI 全件成功 | branch protection 適用後の PR で確認 |
| branch protection | 適用済み (2026-12-20) |
| 利用手順が実装と一致 | 本文書 |
| 既知制約の明文化 | 本文書 |
| 音声オフセット未補正・Redump 未照合 | **既知制約として許容** (Owner 裁定) |

## 10. 初回リリース準備 (調査・準備のみ)

| 項目 | 現状 | 初回リリース案 |
| --- | --- | --- |
| バージョン | `0.1.0` | v0.1.0 (2026-12-21 JST) |
| GitHub Releases | 公開状態の正本 | タグ・成果物・チェックサム・リリースノート |
| バイナリ形式 | Linux x86_64 `tar.gz` (ポータブル) | 同左 |
| deb/rpm | 未実装 | 初期リリース後の候補 |
| 対応 OS | Linux x86_64 | 同じ |
| ライセンス | MIT | `LICENSE` と第三者通知 |
| 外部依存 | cdrdao (非同梱) | 利用者導入。同梱は別裁定 |
| チェックサム | なし | `SHA256SUMS` |
| SBOM | なし | リリース時に生成 |
| CI 成果物生成 | なし | リリース workflow を別途設計 |

正式リリース、タグ作成、公開操作は Owner の個別承認なしに行わない。

## 11. v0.1.0 検証状況の分類 (2026-12-20)

延期承認は検証成功を意味しない。未検証・未実装は既知制約として公開する。

### 検証済み

- PCE Mixed Mode の基本吸い出し・識別・エミュレーター受入 (Geargrafx、Owner 確認)
- PS1 DATA のみの基本吸い出し・識別・エミュレーター受入 (DuckStation、Owner 確認)
- TOC/BIN・CUE/BIN 出力
- CD-DA データ変換の可逆性 (PCE)
- libcdio による外部比較 (PCE 36,642,984 サンプル差分 0、PS1 全 raw セクタ一致)

### 未検証 (Owner 承認により v0.1.0 のブロッカーから除外。Issue #41 で後続管理)

- PS1 CD-DA 混在媒体
- PCE CD-DA 実再生の定量比較、BGM 音源が CD-DA であることの明示確認
- 光学媒体への書き込み互換性
- サブチャンネル完全性
- 複数ドライブ互換性
- 独立したクリーン OS 環境での検証
- Aaru / Redumper 比較

### 未実装

- C2 エラー検出
- 音声オフセット補正
- Redump DAT 照合
- 手動ファイル命名
- Web メタデータ取得
- 自動ファイル命名
- 音楽 CD リッピング
- MCP サーバー
- GUI

品質状態は `READ_COMPLETE` であり `VERIFIED` ではない。
