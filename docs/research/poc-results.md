# Phase 0 Round 2 PoC 結果

- 実施日: 2026-12-19〜20（2026-12-20 の実媒体受入を追記）
- 環境: Zorin OS 18.2, x86_64, Rust 1.100.1, `/dev/sr0` = hp HLDS DVDRW GUD1N (LD04)
- 実媒体アクセス: **Owner の個別許可のもとで読み取り専用に実施** (2026-12-19〜20、`/dev/sr0`)
- 状態語彙: `DOCUMENTED`, `SOURCE_VERIFIED`, `BUILD_VERIFIED`, `SYNTHETIC_TEST_VERIFIED`,
  `REAL_MEDIA_VERIFIED`, `NOT_VERIFIED`, `UNSUPPORTED`, `BLOCKED_OWNER_PERMISSION`, `BLOCKED_ENVIRONMENT`

PoC は採用可否を判断するためのものであり、正式実装ではない。

## 一覧

| PoC | 内容 | 状態 | 根拠 |
| --- | --- | --- | --- |
| POC-01 | cdrdao で PC Engine CD | `REAL_MEDIA_VERIFIED` (基本) | 吸い出し・識別・DATA 比較・CD-DA 可逆性・libcdio・エミュレーター起動 (Owner) |
| POC-02 | cdrdao で PlayStation CD | `REAL_MEDIA_VERIFIED` (基本、DATA のみ) | 吸い出し・識別・libcdio・DuckStation 起動 (Owner)。CD-DA 混在は未検証 |
| POC-03 | Aaru との比較 | `BLOCKED_ENVIRONMENT` | 実媒体アクセスは個別許可済みだが、Aaru/Redumper と .NET 10 が未導入 |
| POC-04 | libchdman-rs で CHD 生成 | `BUILD_VERIFIED`, `SYNTHETIC_TEST_VERIFIED` | 合成 Mixed Mode BIN/CUE |
| POC-05 | 公式 chdman との相互運用 | `SYNTHETIC_TEST_VERIFIED` (合成のみ) | 公式 chdman 0.264 で 5 合成 fixture（single-data、MODE2/2352、POSTGAP、PREGAP directive、INDEX 00 stored-gap）を双方向確認。OpenDumper 生成 CHD は chdman verify/restore 通過、chdman 生成 CHD は OpenDumper で verify/restore 確認。BIN bytes とトラック/論理タイムライン gap セマンティクスを確認。実媒体/エミュレーターは NOT_RUN |
| POC-06 | opticaldiscs-rs で解析 | `BUILD_VERIFIED`, `SYNTHETIC_TEST_VERIFIED` | 合成 BIN/CUE と CHD |
| POC-07 | Redump DAT 照合 | `SYNTHETIC_TEST_VERIFIED` (機構のみ) / Redump 互換性 `NOT_VERIFIED` | `tools/poc/redump_dat_match.py` |
| POC-08 | libcdio 直接リンクの必要性 | `DOCUMENTED`, `SOURCE_VERIFIED` | 具体的不足を確認できず。ビルドなし |
| POC-09 | ポータブル配布 | 一部 `BUILD_VERIFIED` / 全体 `NOT_VERIFIED` | 現行バイナリのみ |
| POC-10 | ライセンス監査 | `DOCUMENTED` + CI `cargo deny` | 製品依存は CI で PASS |

## POC-01 / POC-02 / POC-03: 実媒体吸い出しと比較

**基本吸い出しは実媒体で成功 (2026-12-19)。プラットフォーム固有の検証は 2026-12-20 の追記で実施済み。Aaru 比較は未実施。**

Owner 承認 (Issue #4) のもと、`/dev/sr0` (hp HLDS DVDRW GUD1N, LD04) と cdrdao 1.2.4 で
OpenDumper CLI の `dump --format bin-toc` を実行した。

- 媒体: Mixed Mode CD (5 tracks: AUDIO, MODE1_RAW, AUDIO, AUDIO, MODE1_RAW)。
  タイトルは未取得。プラットフォームは後述の識別処理で **PC Engine CD-ROM²** と判定 (UNKNOWN から更新)。
- 出力: `$HOME/dumps/opendumper-validation/run3-*` と `run4-*`。
- BIN: 505,807,008 bytes (215,054 sectors x 2352、整列済み)。
- SHA-256: `8c444f38a7c2686f755803bddb78be340f81605754fae1ececf29d79985d25a2`
- 2 回の独立した吸い出しで BIN の SHA-256・サイズ・TOC が一致。
- TOC: 5 tracks、`disc.bin` への複数参照 (FILE/DATAFILE) とオフセットを含む。
  最終データ参照の終端は BIN サイズと一致。
- 品質: `READ_COMPLETE`。`REAL_MEDIA_VERIFIED` は「実媒体で基本機能が動作した」の意味に限定し、
  データの真正性の保証 (`VERIFIED`) には使わない。
- プラットフォーム識別 (2026-12-20, 読み取り専用): `opendumper inspect --input` が
  `PC_ENGINE_CD_ROM2` と判定。根拠は LBA 1 のユーザーデータ offset 0x20 の
  `PC Engine CD-ROM SYSTEM` 署名。識別前後で BIN/TOC のハッシュは不変。
- 未実施: C2、音声オフセット補正、Redump 照合、Aaru/Redumper 比較。

実媒体検証で発見した cdrdao 互換性の不具合は Issue #21 で修正した。
許可なくドライブから媒体を読まない。

実施可能になった時に確認すること:

- 複数回読みの一致、C2、サブチャンネル、ドライブ互換性
- PS1 の CD-DA 混在媒体
- Aaru との同一媒体・同一ドライブ比較 (トラック、セクタサイズ、ハッシュ、メタデータ、エラー、時間、サイズ)

異なる読み取り方式の差を、根拠なく不具合と判定しない。

### 2026-12-20 実媒体受入の追記

Owner 許可のもと読み取り専用で再吸い出しと検証を行った。光学媒体への書き込みはない。
「OpenDumper の検証」と「Owner のエミュレーター確認」を区別して記録する。

#### 検証環境と証跡

| 項目 | 値 |
| --- | --- |
| 検証日 | 2026-12-20 |
| OpenDumper | 0.1.0 |
| 検証対象 main | `d4626372673f91584bc20068558092ca0e270aae` |
| 検証バイナリ SHA-256 | `faa8832cb84cd75d0d8542cdc3f6e38508dc12661c727cd3259ca44de8405c81` |
| ドライブ | `/dev/sr0` hp HLDS DVDRW GUD1N, firmware LD04 |
| cdrdao / toc2cue | 1.2.4 / 1.2.4 |
| libcdio | 2.1.0 (`libcdio.so.19`) |
| 実媒体読み取り許可 | Owner の個別許可（対象ドライブ・媒体限り、読み取り専用、2026-12-20）。恒久許可ではない |
| エミュレーター | Geargrafx / DuckStation。バージョンは証跡から確認できず未記載 |
| 証跡の区別 | 「OpenDumper 検証」は保存済み成果物・ログに基づく。「Owner 確認」は Owner の報告による |

#### PC Engine CD-ROM²

- OpenDumper `dump --format bin-cue` 成功。5 tracks (AUDIO, MODE1_RAW, AUDIO, AUDIO, MODE1_RAW)。
- BIN 505,807,008 bytes。品質 `READ_COMPLETE`。
- BIN SHA-256: `6bc3fc9afeadf7d6b6a24cf59c3af18fb2c24cd75238b6cc4fa5ee41cb051105`（保存済み `SHA256SUMS` と照合済み）
- CUE SHA-256: `94291daae5d6b5cbcce532ef72ea02726699a83102d8b40c2ff6213d99dd4080`（照合済み）
- 逆変換後 SHA-256: `8c444f38a7c2686f755803bddb78be340f81605754fae1ececf29d79985d25a2`（`verify.log` に記録）
- 観測された警告: `cdrdao read-toc` が Q サブチャンネルの CRC エラーを報告した（セッション出力で 1 件および 3 件と表示。生ログは保存していない）。2352 bytes/sector のデータ・音声読み取りは成功し、DATA 比較と CD-DA 変換検証も成功した。**サブチャンネルの内容・完全性は未検証**であり、CRC エラーの原因・影響は断定しない。
- OpenDumper 検証:
  - `inspect --input` (出力ディレクトリ / CUE 単独) が `pc_engine_cd_rom2`。
  - DATA 区間は保存済み元 BIN とバイト一致。
  - CD-DA 区間のみバイトペア交換。逆変換で元 SHA-256 `8c444f38a7c2686f755803bddb78be340f81605754fae1ececf29d79985d25a2` を復元。
  - libcdio の BIN/CUE 読み込みで 36,642,984 サンプルを比較し差分 0、チャンネル順維持。
- Owner 確認: Geargrafx でゲーム起動・操作、BGM/セリフ再生。
- 未検証: BGM 音源が CD-DA であることの明示確認、定量的な実再生比較、書き込み互換性。
- 当初音声が出ず、YouTube 再生後に正常化した。原因は未確定で、OpenDumper の不具合とは断定しない。

#### PlayStation

- 対象: ブシドーブレード弐、シリアル SLPS-01294。
- TOC: 1 track `MODE2_FORM_MIX`。`--read-raw` で `MODE2_RAW`、292,895 sectors。CD-DA なし。
- OpenDumper `dump --format bin-toc` と `--format bin-cue` が成功。両 BIN の SHA-256 は一致 (`2c3f73c6ed6fe5854cebfab345381934f1d249b23c990c89cf254e3626fd54e5`)。BIN 688,889,040 bytes。
- BIN SHA-256: `2c3f73c6ed6fe5854cebfab345381934f1d249b23c990c89cf254e3626fd54e5`（保存済み `SHA256SUMS` と照合済み）
- CUE SHA-256: `775ac604f9d1d1e94540275a9a08c25ed2c149a3bb2d5b5406e41d3cd3f804f7`（照合済み）
- TOC SHA-256: `04330091faa700fd2c6d7e03e5901c8551f5825aee555eb9d745c098d7dfee48`（照合済み）
- OpenDumper 検証:
  - `inspect --input` が `playstation` / `identified` (SYSTEM.CNF + BOOT cdrom:)。
  - libcdio が CUE を直接解釈し、全 raw セクタのハッシュがファイルと一致。
- Owner 確認: DuckStation で起動・音声再生・操作。
- 未検証: PS1 の CD-DA 混在媒体、書き込み互換性。
- 当初コントローラーが反応せず、アナログコントローラー設定の変更で解消した。

#### 読み取り再現性の区別（CR-95）

| 種別 | PC Engine CD-ROM² | PlayStation |
| --- | --- | --- |
| 独立した複数回の物理読み取りによる一致 | 今回セッションでは未実施 | TOC/BIN と CUE/BIN は別々の 2 回の cdrdao 実行（同一ドライブ）。BIN SHA-256 が一致 |
| 同一媒体の異なる出力形式による一致 | 1 回の読み取りから CUE/BIN を生成 | TOC/BIN と CUE/BIN で一致 |
| 保存済み成果物との比較 | 2026-12-19 の保存物と一致（逆変換で `8c444f38...` を復元） | 該当なし（同一セッションの 2 回読み） |
| 同一成果物の変換・逆変換による一致 | 一致 | CD-DA なしのため該当しない |
| libcdio 外部読み取りとの一致 | 36,642,984 サンプル差分 0 | 全 raw セクタのハッシュ一致 |

いずれも `READ_COMPLETE` の範囲であり、`VERIFIED`（媒体全体の外部参照一致）ではない。

#### 未実施・未検証（維持）

- Aaru / Redumper との比較、C2 エラー、音声オフセット補正、Redump DAT 照合、サブチャンネル、複数ドライブ、クリーン OS 環境。
- 品質は `READ_COMPLETE` であり、媒体全体の真正性を示す `VERIFIED` ではない。

## POC-04: libchdman-rs による CHD 生成

対象: `danifunker/libchdman-rs` version 0.289.7 (HEAD `c74747d...`), BSD-3-Clause。

実施:

1. 新規 Cargo プロジェクトから path 依存でソースビルド (`cc` が MAME CHD サブセットを C++ コンパイル)。
2. 合成 2 トラック BIN/CUE を生成: Mode 1 raw 300 セクタ + 150 セクタ pregap + 音声 150 セクタ。
3. `cd::create_from_cue` で CHD 生成。
4. `Chd::open` + `cd::list_tracks`。
5. `cd::extract_to_cue` で BIN/CUE に戻し、SHA-256 を比較。

結果:

```text
chd size: 20724
is_cd=true tracks=2
track 1 type=Mode1Raw frames=300 pregap=0 postgap=0
track 2 type=Audio frames=300 pregap=150 postgap=0
source bin sha256: 5543efddde9c847340ddf9a625ee40455924fac6bf62e572b61f9fcb5cb77e79
output bin sha256: 5543efddde9c847340ddf9a625ee40455924fac6bf62e572b61f9fcb5cb77e79
source size=1411200 output size=1411200
```

抽出 CUE は `INDEX 00 00:04:00` / `INDEX 01 00:06:00` を保持した。

確認できたこと:

- Linux x86_64 でソースビルドできる (C++ コンパイラが必要)。
- CD CHD の生成・トラック列挙・抽出が動作する。
- 合成 Mixed Mode で論理データが往復一致する。
- 公開 API は `create_from_cue`, `extract_to_cue`, `list_tracks`, `Chd::info`。

POC-04時点では未確認: MSRV (Cargo.toml に未記載)、公式 chdman との互換性、実媒体、aarch64。

## POC-05: 公式 chdman との相互運用

**`SYNTHETIC_TEST_VERIFIED`（合成のみ）。実媒体/エミュレーターは NOT_RUN（未実施であり、示唆しない）。**

初回 POC 時点ではこの環境に `chdman` がなく未実施だった（当時 `BLOCKED_ENVIRONMENT`）。その後の最終統合ラウンドで、公式 chdman 0.264 を用いた合成 fixture による相互運用確認を実施した（新規実行の報告ではなく、既存の確認結果の整合反映）。

確認内容（合成 fixture 5 件）:

- fixture: single-data、MODE2/2352、POSTGAP、PREGAP directive、INDEX 00 stored-gap
- 双方向: OpenDumper 生成 CHD を chdman で `verify` / `restore`（抽出）できることを確認。chdman 生成 CHD を OpenDumper で verify / restore できることを確認
- 比較: BIN bytes の一致、およびトラック/論理タイムラインの gap セマンティクス（pregap/postgap/INDEX 00 stored-gap）の一致を確認

未実施・制約:

- 実媒体での相互運用は NOT_RUN
- エミュレーターでの再生/起動確認は NOT_RUN
- 上記は合成 fixture に限定された確認であり、実媒体互換性やエミュレーター互換性を保証しない

## POC-06: opticaldiscs-rs による解析

対象: `danifunker/opticaldiscs-rs` 0.16.3 (HEAD `fce3c1e...`), MIT。

実施: `default-features = false` + `toc`, `chd`, `drives` feature で合成 BIN/CUE と POC-04 の CHD を `DiscImageInfo::open`。

結果 (BIN/CUE):

```text
format=BinCue filesystem=Unknown tracks=2
track number=1 type=Mode1Raw start_lba=0 length_sectors=450
track number=2 type=Audio start_lba=450 length_sectors=150
toc first=1 last=2 lead_out=750 offsets=[150, 600]
```

結果 (CHD):

```text
format=Chd tracks=2
track number=1 type=Mode1Raw start_lba=0 length_sectors=300
track number=2 type=Audio start_lba=300 length_sectors=300
toc offsets=[150, 450] lead_out=750
```

結果 (drives feature):

```text
drives: 1 entries
OpticalDrive { device_path: "/dev/sr0", display_name: "hp HLDS DVDRW  GUD1N", is_loaded: true }
```

重要な発見:

- BIN/CUE 経路では、次トラックの pregap が前トラックの長さに含まれ、`DiscTrack` に pregap フィールドがない。
- CHD 経路では pregap が次トラックの長さに含まれる。
- **形式によってトラックの意味が異なる。** `DiscTrack` だけを保存品質の根拠にしない。
- `is_loaded: true` は媒体の有無を意味するか未検証。媒体存在の判定に使わない。
- 異常入力はエラーになった (存在しない CUE/BIN、不正モード)。

## POC-07: Redump DAT 照合

対象: 合成 2 トラックイメージと簡易 DAT。`tools/poc/redump_dat_match.py` (研究用、製品コードではない)。

結果:

```text
full DAT              : {1: 'MATCH', 2: 'MATCH'} ALL_TRACKS_MATCH
one audio byte changed: {1: 'MATCH', 2: 'MISMATCH'} NOT_VERIFIED
DAT without track 2   : {1: 'MATCH'} PARTIAL
not registered        : {} UNREGISTERED
```

確認できたこと (機構のみ):

- CRC32 / MD5 / SHA-1 をトラック単位で照合できる。
- 1 トラック一致だけでは媒体全体の成功にしない (`PARTIAL`)。
- DAT 未登録を成功にしない。

**未確認**: 実際の Redump DAT 形式、音声オフセットの影響、Redump のトラックハッシュ定義、
実媒体での互換性。商用媒体の実測なしに Redump 互換性を保証しない。

## POC-08: libcdio 直接リンクの必要性

実施: 公式リポジトリ・ライセンス・API の確認 (`libcdio/libcdio-C` HEAD `04eff54...`, GPL-3.0)。
ビルドは行っていない (開発パッケージなし)。

評価:

| 要求 | libcdio 直接リンク | 代替 |
| --- | --- | --- |
| ドライブ検出 | `cdio_get_devices*` | sysfs (`/dev/sr*`) / opticaldiscs `drives` |
| ドライブ能力 | MMC ヘルパー | 自前 MMC か既存バックエンド |
| 媒体情報 | TOC / MMC | opticaldiscs / cdrdao / 将来のバックエンド |
| CD-ROM セクタ読み取り | `cdio_read_data` | cdrdao / Aaru / Redumper |
| CD-DA 読み取り | paranoia | cdrdao の paranoia |
| OS 抽象化 | 対応 | 現行は Linux のみ。将来プラットフォームクレート |

直接リンクでしか得られない具体的な情報は、現時点では確認できていない。
追加の FFI、GPL リンクの影響、C ライブラリの保守負担に対して利益が不明確である。

**推奨: 初期構成では直接リンクしない。** 具体的な不足が確認された場合に再評価する。
GPL であること自体を理由に調査対象から除外はしない。

## POC-09: ポータブル配布

現行バイナリのみ確認:

```text
target/release/opendumper  1.3M
ldd: linux-vdso, libgcc_s.so.1, libc.so.6, ld-linux-x86-64.so.2
```

任意ディレクトリ `/tmp/opd-r2/portable` にコピーして:

```sh
./bin/opendumper doctor   # exit 0
./bin/opendumper drives   # /dev/sr0 ...
```

確認できたこと:

- 実行ファイル単体で動作する。
- 相対配置に依存しない。
- glibc と libgcc_s に動的依存する (完全静的ではない)。

未確認:

- 外部バックエンドを同梱した場合の依存と再配布条件
- .NET (Aaru) の self-contained 配布
- CHD ライブラリのネイティブ依存を同梱した場合のサイズ・ライセンス
- デバイス権限 (udev なしで非 root が読めるか)
- システムインストール済みツールとの共存
- ライセンス通知の内容

## POC-10: ライセンス監査

製品依存 (clap, serde, serde_json, thiserror と推移的依存):

- CI の `cargo deny` が PASS (許可リスト: MIT, Apache-2.0, BSD, ISC, MPL-2.0 等)。
- `cargo audit` も CI で PASS。
- `tools/analyzers` は開発専用で製品バイナリに含めない。

候補:

- cdrdao: GPL-2.0 (外部プロセス)
- Aaru: GPL-3.0 (LICENSE)。README の GPL v2 表記と不整合
- Redumper: GPL-3.0
- libcdio: GPL-3.0
- opticaldiscs: MIT (0.15.0 以降)
- libchdman-rs: BSD-3-Clause (0.288.8 以降)
- MAME CHD 関連ファイル: BSD-3-Clause (MAME 全体は GPL)

**ライセンス履歴**を版ごとに確認した。現行版のライセンスだけで過去版を判断しない。

法的な結合著作物の判断は未確定。外部プロセス分離だけで義務が消えるとは仮定しない。
