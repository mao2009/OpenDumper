# 既存技術の再利用評価 (Reuse First)

- 調査日: 2026-12-19
- 方針: PRD-011 Reuse First / Build Only What Is Missing
- 状態の定義:
  - `DOCUMENTED`: 公式文書・README で確認
  - `SOURCE_VERIFIED`: ソースコードを確認
  - `BUILD_VERIFIED`: この環境でビルド成功
  - `SYNTHETIC_TEST_VERIFIED`: 合成データで動作確認
  - `REAL_MEDIA_VERIFIED`: 実媒体で基本受入を確認 (2026-12-20、詳細は `poc-results.md`)
  - `NOT_VERIFIED`: 未確認
  - `UNSUPPORTED`: 要求を満たさないと確認

実機・実媒体の検証は Owner の個別許可のもと 2026-12-20 に実施した (基本受入)。
詳細な PoC 結果は `docs/research/poc-results.md`。

## 1. 確認したリポジトリと版

| プロジェクト | リポジトリ | 確認 SHA / 版 | ライセンス | 確認日 |
| --- | --- | --- | --- | --- |
| cdrdao | `cdrdao/cdrdao` | HEAD `be074845ddd89d4821253f3accbffff245a63876` / tag `rel_1_3_0`、導入版 1.2.4 | GPL-2.0 | 2026-12-19 |
| Aaru | `aaru-dps/Aaru` | HEAD `9798a85033c1969626d3f148ceddb69f7f0cc22b` / version 6.0.0-beta.4.1 | GPL-3.0 (`LICENSE`)、一部 LGPL-2.1 / MIT。README は GPL v2 と記載しており不整合 | 2026-12-19 |
| Redumper | `superg/redumper` | HEAD `758c13e021091e4cf96b53905c929109ff43e9e7` | GPL-3.0 | 2026-12-19 |
| libcdio | `libcdio/libcdio-C` | HEAD `04eff54b21c285052715b8d0f136c3254a133364` | GPL-3.0 | 2026-12-19 |
| opticaldiscs-rs | `danifunker/opticaldiscs-rs` | HEAD `fce3c1e...`, crates.io 0.16.3 | MIT (v0.15.0 以降)。v0.14.0 以前は GPL-3.0 | 2026-12-19 |
| libchdman-rs | `danifunker/libchdman-rs` | HEAD `c74747d0801e11d0203da6bc9213d03cc80b105c`, version 0.289.7 | BSD-3-Clause (v0.288.8 以降)。以前は GPL | 2026-12-19 |
| MAME chdman | `mamedev/mame` | sparse HEAD `ad5ea3d3b31e8d48cb6b6d3a73c96d843a761359` | MAME 全体 GPL。`src/tools/chdman.cpp`, `src/lib/util/chd.cpp`, `cdrom.cpp` はファイル先頭に BSD-3-Clause と明記 | 2026-12-19 |

**ライセンス履歴を現在のライセンスと混同しない。** opticaldiscs と libchdman は現在 MIT/BSD-3 だが、過去版は GPL である。

## 2. 候補比較

| 候補 | 吸い出し | イメージ解析 | CHD | ドライブ列挙 | 能力取得 | エラー回復 | サブチャンネル | C2 | オフセット | 自動操作 | 評価状態 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| cdrdao | ○ | TOC | × | 自前 MMC | 一部 | リトライ/paranoia | `rw`, `rw_raw` | `disc-health` のみ | 自動補正なし (要確認) | CLI のみ | DOCUMENTED / SOURCE_VERIFIED |
| Aaru | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | CLI あり | DOCUMENTED のみ (実行環境なし) |
| Redumper | ○ | ○ | × | ○ | ○ | ○ | ○ | ○ | ○ | CLI | DOCUMENTED のみ (実行環境なし) |
| libcdio | MMC 一般 | ○ | × | ○ | 一部 | CD-DA paranoia | 限定的 | 限定的 | 一部 | ライブラリ | DOCUMENTED / SOURCE_VERIFIED |
| opticaldiscs-rs | × | ○ | 読取 (libchdman 経由) | `drives` feature | 媒体情報 | 形式パーサ | 形式依存 | × | × | ライブラリ | BUILD / SYNTHETIC_TEST_VERIFIED |
| libchdman-rs | × | CHD のみ | 読書き | × | × | CHD エラー | CHD メタデータ | × | × | ライブラリ | BUILD / SYNTHETIC_TEST_VERIFIED |
| MAME chdman | × | CHD のみ | 読書き | × | × | CHD エラー | CHD メタデータ | × | × | CLI | SOURCE_VERIFIED のみ (未導入) |

○ は README/ソース上の対応、× は主目的でない、- は未評価を意味する。
○ は実機検証ではない。

## 3. 各候補の評価

### 3.1 cdrdao (第一候補の吸い出し)

確認できた事実 (公式 README / man page / ソース):

- MMC 準拠デバイスを `generic-mmc` で扱う。ATAPI/USB は OS が SCSI として見せる限り対象。
- `read-cd` は全トラックを 1 つのイメージに読み、TOC ファイルを生成する。
- `read-toc` は TOC のみを作る。
- `--read-raw` で 2352 バイト生セクタ (ヘッダ/L-EC 含む) を保存。
- `--read-subchan rw|rw_raw` で R-W サブチャンネルを保存 (指定時のみ)。
- 音声は Paranoia ライブラリを使用 (`--paranoia-mode` 0〜3、既定 3)。
- 先頭トラックの pregap を読む。読めない場合はドライバオプションが必要。
- C2 エラーポインタは `disc-health` で利用。通常の `read-cd` で C2 を品質根拠にしているとは確認できない。
- 出力ファイルは `O_TRUNC` で開かれる。既存ファイルを上書きするため、OpenDumper 側の安全策が必要。
- 自動オフセット補正は確認できていない (Paranoia はジッタ補正であり、ドライブの絶対オフセットとは別)。
- 中断・再開の専用機構は確認できない。QUIT シグナルで中止する案内がある。
- 構造化された進捗・JSON は `disc-health` 以外では確認できない。終了コードはコマンドごとに限定的。

評価: **初期の主バックエンド候補として妥当**。ただし cdrdao の正常終了を `VERIFIED` にしてはならない。
C2、オフセット、サブチャンネル、再開、構造化出力、上書き防止は OpenDumper 側で補う必要がある。
`read-cd` の pregap 表現は、PC Engine CD-ROM² の実媒体で TOC/CUE の構造整合性を確認した範囲に限る。物理媒体上の pregap 内容・境界の完全性、サブチャンネルの正確性、読み取りオフセット補正は未検証であり、cdrdao の全媒体に対する完全な pregap 対応を保証しない。PS1 の CD-DA 混在も未検証。

### 3.2 Aaru

- .NET 10 製 (version 6.0.0-beta.4.1)。この環境に .NET ランタイムはない。
- 多様な媒体・形式・ファイルシステムに対応。CD 吸い出し、変換、比較の CLI/GUI がある。
- ライセンス: `LICENSE` は GPL-3.0。README は GPL v2 と書いており、**公式文書間で不整合**。LGPL-2.1/MIT のコンポーネントもある。
- self-contained 配布の可否・サイズ・再配布条件は未確認 (公式配布物の確認が必要)。
- 初期必須にしない。cdrdao で不足する高度な機能や将来の媒体拡張の代替として評価を継続する。
- 同梱する場合は GPL の義務が OpenDumper の配布物に及ぶ可能性がある。外部ツールとして分離する場合も法的評価が必要。

評価: `DOCUMENTED` のみ。**BUILD_VERIFIED ではない**。

### 3.3 Redumper

- GPL-3.0。C++20 modules。Linux ビルドには LLVM/Clang 18 と Ninja が必要 (公式 README)。
- `/dev/sgN` を推奨。ドライブデータベースを持ち、PLEXTOR / MediaTek 系を対象とする。
- 汎用 MMC ドライブは「実験的」で、完全なダンプができない場合があると明記。
- C2、リトライ、生サブチャンネル、オフセット検出、リードイン/リードアウト、再開可能な dump state を持つ。
- 既存出力は `--overwrite` なしで保護される。
- この環境に実行ファイルはない。ビルドは未実施。

評価: 高精度バックエンドとして有用。**必須にはしない**。対応ドライブが限られるため、
Drive Compatibility First の主経路は cdrdao 側に置く。`DOCUMENTED` のみ。

### 3.4 GNU libcdio / libcdio-paranoia

- GPL-3.0。MMC の汎用インターフェース、デバイス検出、ファイルシステム、CD-DA paranoia を含む。
- Rust binding `libcdio-rs` 0.1.0 は GPL-3.0-or-later、MSRV 1.90、ダウンロード数は非常に少ない。
- この環境には libcdio の開発パッケージがない。

直接リンクでしか得られない具体的な情報は、現時点では確認できていない。

ドライブ列挙は sysfs または opticaldiscs の `drives` feature で実現でき、
吸い出しは cdrdao、イメージ解析は opticaldiscs が担える。
Mixed Mode のトラック情報も opticaldiscs で取得できる (ただし pregap の表現に差がある)。

評価: **初期構成では直接リンクしないことを推奨**。必要性が生じた場合に再評価する。
GPL であること自体を理由に調査対象からは除外しない。

### 3.5 opticaldiscs-rs

- crates.io 0.16.3、MIT。
- `SectorReader` で ISO / BIN/CUE / CHD / CloneCD / NRG / MDS/MDF / CDI / MDX 等を読む。
- `DiscImageInfo` はトラック一覧、TOC、ファイルシステム、ゲーム ID を返す。
- `drives` feature は物理ドライブを列挙する。
- `bincue::write_single_bin_cue` は限定的な書き込み機能。読み取り中心のライブラリである。
- CHD は `libchdman-rs` (既定は prebuilt ダウンロード) に依存する。
- MSRV は `Cargo.toml` に明記されていない。
- 合成 BIN/CUE のテストで、トラック 1 の長さに次トラックの pregap が含まれ、DiscTrack に pregap フィールドがないことを確認した。CHD 経由では pregap がトラック 2 の長さに含まれた。**形式によってトラック意味が異なるため、DiscTrack だけを保存根拠にしない。**
- 異常入力 (存在しない CUE、存在しない BIN、不正モード) はエラーになった。

評価: **イメージ解析の有力候補** (`BUILD_VERIFIED`, `SYNTHETIC_TEST_VERIFIED`)。CHD 読み取りには libchdman の取得方法が絡むため配布条件を確認する。

### 3.6 libchdman-rs

- version 0.289.7、BSD-3-Clause。MAME 0.289 の CHD コアを vendored で含む。
- `cc` crate で C++ をビルドする。prebuilt static archive を GitHub Releases から取得する feature もある。
- `cd::create_from_cue`, `cd::extract_to_cue`, `list_tracks` 等の公開 API を確認。
- 合成 2 トラック BIN/CUE で create → list_tracks → extract を実行。
  - 元 BIN と抽出 BIN の SHA-256 が一致 (`5543efdd...`)。
  - トラック 1 Mode1Raw 300 フレーム、トラック 2 Audio 300 フレーム (pregap 150)。
  - 抽出 CUE は INDEX 00/01 と pregap を保持。
- 公式 chdman との相互運用は未実施 (chdman 未導入)。

評価: **CHD 実装の主候補** (`BUILD_VERIFIED`, `SYNTHETIC_TEST_VERIFIED`)。MSRV は未記載で、CHD の MAME 版追従という保守負担がある。

### 3.7 MAME 公式 chdman

- `createcd`, `extractcd`, `verify`, `info` を確認。
- MAME 全体は GPL だが、`chdman.cpp`, `chd.cpp`, `cdrom.cpp` は BSD-3-Clause とファイル先頭に明記。
- バイナリとして配布する場合は、リンクされる他のコードを含めた全体のライセンス確認が必要。
- この環境には chdman がない。ビルドは未実施。
- libchdman-rs を採用しても、公式 chdman での検証を比較基準として維持する。

評価: `SOURCE_VERIFIED` のみ。POC-05 は `BLOCKED_ENVIRONMENT`。

## 4. アーキテクチャ案の比較

| 観点 | 案A 外部バックエンド中心 | 案B 既存ライブラリ中心 | 案C ハイブリッド |
| --- | --- | --- | --- |
| 吸い出し | cdrdao/Aaru/Redumper | libcdio + paranoia で自前統合 | 外部ツール |
| ドライブ検出 | sysfs / opticaldiscs | libcdio | sysfs / opticaldiscs |
| イメージ解析 | opticaldiscs | opticaldiscs | opticaldiscs |
| CHD | libchdman / chdman | libchdman | libchdman |
| 実装量 | 最小 | 大きい | 最小〜中 |
| ライセンス | 外部ツールの扱い次第 | GPL リンクの影響大 | 外部ツール + MIT ライブラリ |
| ドライブ互換性 | バックエンド次第で切替可能 | libcdio の MMC 実装に依存 | バックエンド切替可能 |
| 保守 | 外部ツールの追従 | FFI と C ライブラリの保守 | バランス型 |
| 推奨 | ○ | 現時点では× | **◎** |

推奨は **案C (ハイブリッド)**:

- 吸い出し: cdrdao を初期主候補、Aaru/Redumper を任意の代替。
- ドライブ・媒体情報: 自前 sysfs + opticaldiscs。
- イメージ解析: opticaldiscs。
- CHD: libchdman-rs、公式 chdman で相互運用検証。
- libcdio の直接リンク: 具体的な不足が証明されるまで行わない。

## 5. 自前実装が必要な箇所

| 領域 | 内容 | 根拠 |
| --- | --- | --- |
| オーケストレーション | バックエンド選択、能力判定、フォールバック記録 | 既存ツールは個別機能で、統合層がない |
| 安全なプロセス管理 | 引数配列、タイムアウト、キャンセル、子プロセス終了、上書き防止 | cdrdao は出力を `O_TRUNC` で開く |
| ジョブ管理 | ID、状態、進捗、中断・再開、排他 | cdrdao に汎用ジョブ管理なし |
| 品質評価 | 根拠、制約、DAT 照合、VERIFIED と CONSISTENT の区別 | 既存ツールの成功終了 ≠ 検証済み |
| 構造化診断 | JSON、エラーコード、MCP スキーマ | cdrdao は限定的 |
| Redump 照合 | DAT のトラック単位照合 | 専用の統合機能がない |
| 出力形式選択 | 吸い出しと形式の分離 | 既存ツールごとに異なる |
| MCP インターフェース | AI エージェント向けの安全な API | 既存ツールにない |

**新規の SCSI/MMC 吸い出しエンジンは含めない。** 既存バックエンドで具体的な不足が確認された場合のみ別 Issue とする。

## 6. ライセンス比較 (技術選定に基づく)

| 候補 | 内容 | 主な義務 | OpenDumper 本体への影響 |
| --- | --- | --- | --- |
| MIT (現行) | 寛容 | 著作権・許諾表示 | 最も制約が少ない |
| Apache-2.0 | 寛容 + 特許条項 | 表示、NOTICE、特許終了 | MIT と両立可能 |
| MIT OR Apache-2.0 | 利用者が選択 | 選択した条件 | 一般的 |
| MPL-2.0 | ファイル単位の弱いコピーレフト | 改変した MPL ファイルの公開 | 全体は他ライセンスにできる |
| LGPL-2.1/3.0 | 弱いコピーレフト | 動的リンク、再リンク可能な形態、通知等 | リンク方法次第 |
| GPL-2.0-only | 強いコピーレフト | 全体のソース提供 | GPL-3 のコードと混在不可 |
| GPL-3.0-or-later | 強いコピーレフト | 全体のソース提供、特許許諾 | リンクすると全体が GPL |
| AGPL-3.0 | GPL + ネットワーク条件 | ネットワーク利用時もソース提供 | MCP サーバー化で特に注意 |

### 正確な整理

- MIT のコードは GPL のプロジェクトに取り込める (MIT の表示を保持)。
- GPL のコードを MIT プロジェクトに取り込む場合、**配布される結合物は GPL でなければならない**。
  「MIT と GPL が単純に非互換」ではなく、「OpenDumper 本体を MIT のまま配布できるか」が問題である。
- GPL ライブラリをリンクすると、一般には OpenDumper のバイナリ全体が GPL の条件を受ける。
- 外部プロセスは独立したプログラムと説明できる場合があるが、同梱・改変・データ交換の形態によっては
  結合著作物と評価され得る。**分離すれば義務が消えると仮定しない。**
- GPL-2.0-only と GPL-3.0 の互換性は限定的で、単純に混在できない。
- MAME は全体 GPL だが、CHD 関連ファイルは BSD-3 と明記されている。バイナリ配布時の構成全体を確認する必要がある。

### 推奨

技術選定が「外部バックエンド + MIT/BSD ライブラリ」に収まるなら **MIT を維持**。
Aaru 等の GPL ツールを同梱する、または GPL ライブラリをリンクする場合は、
**GPL-3.0-or-later への変更**を Owner が検討する必要がある。
どちらも最終決定ではない (OD-001)。

**法的判断は未確定である。** 必要に応じて専門家確認を記録する。

## 7. 未検証事項

- cdrdao による PC Engine / PS1 実媒体の読み取り結果
- Aaru のビルド・実行 (.NET 10 環境がない)
- Redumper のビルド・実行 (Clang/Ninja と対応ドライブが必要)
- 公式 chdman との相互運用
- 各ツールの音声オフセットの実測
- cdrdao の C2 取得範囲 (通常読み取りでは未確認)
- USB 接続ドライブでの挙動
- 実ドライブでの SG_IO 権限
