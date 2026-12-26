# 依存パッケージ評価

- 調査日: 2026-12-19
- データ源: crates.io API (バージョン・ライセンス・MSRV・リポジトリ) と GitHub API。
- 注意: バージョンは調査日時点の最新安定版。Cargo.lock で固定する。

## 1. 現在採用している依存

| クレート | 版 | ライセンス | MSRV | 用途 | 採用理由 |
| --- | --- | --- | --- | --- | --- |
| `clap` | 4.6.10 | MIT OR Apache-2.0 | 1.85 | CLI 引数解析 | 実績、derive、短いヘルプ。CLI 必須方針に適合。 |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | 1.71 | 構造化出力 | JSON 入出力の基盤。 |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | 1.71 | JSON 出力 | CLI/MCP の機械可読出力。 |
| `thiserror` | 2.0.21 | MIT OR Apache-2.0 | 1.77 | 構造化エラー | `std::error::Error` 実装の定型を削減。 |
| `nix` | 0.32.0 | MIT | 1.69 | Linux プロセスグループ制御 | `killpg` を safe API で使うため。`unsafe` を自前で書かない。`signal` / `process` / `fs` feature のみ。 |

いずれも MIT と両立し、静的リンク可能。実行時依存はすべて Rust バイナリに静的リンクされる。
推移的依存は Cargo.lock と `cargo deny` で監査する。

MSRV: Rust 1.88 (Owner 裁定 OD-002)。Edition 2024 (OD-003) で `cargo +1.88 check/test --workspace --locked` を確認済み (2026-12-19)。

## 2. 調査のみ・未採用

| クレート | 版 | ライセンス | MSRV | 評価 | 判断 |
| --- | --- | --- | --- | --- | --- |
| `rmcp` | 3.16.0 | Apache-2.0 | 1.88 | MCP 公式 Rust SDK。MSRV 1.88 が OD-002 に影響。 | MCP 実装時に採用判断 (OD-010) |
| `tokio` | 1.54.2 | MIT | - | MCP/長時間ジョブの非同期基盤候補。 | 未採用。MCP 実装時に必要機能だけ導入 |
| `tokio-util` | 0.7.20 | MIT | - | キャンセル・進捗に有用。 | 未採用 |
| `schemars` | 1.2.3 | MIT | - | MCP ツールスキーマ生成候補。 | 未採用。rmcp と合わせて評価 |
| `tracing` | 0.1.45 | MIT | 1.71 | 構造化ログ。 | 未採用。Phase 1 で導入予定 |
| `tracing-subscriber` | 0.3.24 | MIT | 1.71 | ログ出力。 | 未採用 |
| `toml` | 1.2.3 | MIT OR Apache-2.0 | 1.85 | 設定ファイル。 | 未採用。設定実装時 |
| `indicatif` | 0.18.6 | MIT | - | 人間向け進捗表示。 | 未採用。CLI 進捗実装時 |
| `tempfile` | 3.27.0 | MIT OR Apache-2.0 | - | 原子的書き込み・テスト。 | 未採用。書き込み実装時 |
| `uuid` | 1.29.3 | Apache-2.0 OR MIT | - | ジョブ ID。 | 未採用。ジョブ管理実装時 |
| `directories` | 6.0.0 | MIT OR Apache-2.0 | - | 設定・キャッシュ配置。 | 未採用。ポータブル方針と衝突しないか要検討 |

| `libc` | 0.2.191 | MIT OR Apache-2.0 | - | FFI 定義。 | 未採用。`unsafe` を最小化するため安易に使わない |

## 3. 光学ディスク関連候補

| クレート | 版 | ライセンス | MSRV | 評価 | 判断 |
| --- | --- | --- | --- | --- | --- |
| `opticaldiscs` | 0.16.3 | MIT (v0.15.0 以降。v0.14.0 以前は GPL-3.0) | 未記載 | イメージ読取・ファイルシステム閲覧・CHD (libchdman-rs 経由)。 | イメージ解析の有力候補。prebuilt 依存の再配布条件を確認 |
| `atlas_optical` | 26.1.1-a | MPL-2.0 | 1.88 | 光学メディア情報。 | 未採用。MPL-2.0 はファイル単位の条件に注意 |
| `cd-da-reader` | 1.0.0 | MIT | 未記載 | CD-DA 読み取り。 | 未採用。実機検証と品質根拠を確認してから |
| `libcdio-rs` | 0.1.0 | GPL-3.0-or-later | 1.90 | libcdio バインディング。 | 初期構成では直接リンク不要と評価 (POC-08)。GPL のためリンクは配布物全体のライセンスに影響。調査対象からは除外しない (OD-010) |

## 4. CHD・イメージ形式候補

| クレート | 版 | ライセンス | MSRV | 評価 | 判断 |
| --- | --- | --- | --- | --- | --- |
| `chd-rs` | 0.1.1 | BSD-3-Clause | 1.94.0 | CHD 読み書きの純 Rust 実装候補。MSRV が高い点に注意。 | 代替候補。libchdman-rs の MSRV/保守性と比較 (OD-006) |
| `rchdman` | 0.4.0 | BSD-3-Clause | 未記載 | chdman 相当の Rust 実装。 | OD-006 で比較 |
| `chdlady` | 0.5.1 | AGPL-3.0-or-later | 1.88 | CHD 操作。 | 初期採用は推奨しない。AGPL は配布・ネットワーク利用の条件に影響。ライセンスを理由に調査対象からは除外しない |

## 5. ハッシュ・データベース候補

`sha2` 0.11.3 (MIT/Apache-2.0) は成果物ハッシュ用に `opendumper-platform-linux` で採用済み。
`crc32fast` 1.5.6, `md-5` 0.11.0, `sha1` 0.11.0, `quick-xml` 0.42.0, `hex` 0.4.3, `zip` 9.10.0 は
一般的なライセンスだが未採用。DAT 照合の実装時に必要性を評価する。ライセンスは使用版のメタデータで再確認する。
`serde_json` は CLI に加え、識別結果の JSON 契約テスト用の dev-dependency として app でも使用する。

## 6. 外部ツール

| ツール | この環境 | ライセンス (参考) | 用途 | 判断 |
| --- | --- | --- | --- | --- |
| `cdrdao` | インストール済み (1.2.4) | GPL-2.0 | 吸い出し第一候補、TOC 読み取り、比較 | 外部プロセス。リンクしない。出力は上書きされるため OpenDumper 側で保護 |
| `aaru` | 未インストール (.NET 10 が必要) | GPL-3.0 (LICENSE) | 代替吸い出し・比較 | 初期必須にしない。同梱条件は要評価 |
| `toc2cue` | インストール済み | cdrdao に同じ (GPL-2.0) | TOC→CUE | 外部プロセス限定。CUE 出力時のみ必要。非同梱 |
| `chdman` | 未インストール | MAME の個別ライセンス要確認 | CHD 相互運用検証 | 検証用。同梱は別判断 |
| `redumper` | 未インストール (Clang 18 / Ninja / 対応ドライブが必要) | GPL-3.0 | 高精度の代替・比較 | 必須にしない。外部プロセス |
| `cdparanoia` | 未インストール | 要確認 | CD-DA 比較 | 要確認 |
| `sg3_utils` | 未インストール | GPL-2.0 | SCSI デバッグ | 開発時のみ |

外部ツールは実行時必須依存にしない。呼び出す場合はシェルを介さず、
引数配列と許可された操作のみを使う (SAFE-005)。

## 7. 開発ツール

| ツール | 状態 | 用途 |
| --- | --- | --- |
| `rustfmt` | toolchain に含む | 必須 |
| `clippy` | toolchain に含む | 必須 |
| `cargo test` | 標準 | 必須 |
| `cargo-deny` | 未導入 (CI で導入予定) | ライセンス・供給網 |
| `cargo-audit` | 未導入 (CI で導入予定) | 既知脆弱性 |
| `cargo-nextest` | 未導入 | 任意。速度が必要になったら |
| `cargo-llvm-cov` | 未導入 | 任意。カバレッジ |
| `cargo-machete` | 未導入 | 任意。未使用依存検出 |
| `cargo-geiger` | 未導入 | 任意。unsafe 監査 |
| `Miri` | 未導入 | 任意。unsafe を含むコードに必要 |
| `cargo-fuzz` | 未導入 | 任意。CUE/DAT パーサに有効 |
| `proptest` | 未導入 | 任意。プロパティテスト |
| `cargo-mutants` | 未導入 | 任意。重量級 |
| `actionlint` / `zizmor` | 未導入 | 任意。GitHub Actions 監査 |
| `ShellCheck` | 未導入 (要確認) | `tools/analyzers/*.sh` の検査 |

## 8. 供給網の方針

- 依存を追加するときは、この文書に用途・ライセンス・代替・保守負担を記録する。
- ライセンスは「リンク」「同梱」「外部プロセス」を区別して評価する。GPL を理由に調査対象から除外しないが、リンクすると配布物全体のライセンスに影響する。外部プロセス利用も ADR で扱い、義務が消えると仮定しない。
- `cargo deny` のライセンス許可リストは MIT/Apache-2.0/BSD/ISC/MPL-2.0 等の許容範囲に限定する。
- 未使用依存は `cargo machete` 等で削除する。

## 9. ライセンス互換性の正確な整理

| 形態 | 例 | 主な影響 |
| --- | --- | --- |
| 直接依存 (Rust) | clap, serde, libchdman-rs | 寛容型は表示義務中心。MPL はファイル単位。 |
| 静的リンク (GPL) | libcdio-rs → libcdio | 結合著作物と評価され得る。配布バイナリ全体が GPL の条件を受ける可能性。 |
| 動的リンク (LGPL) | LGPL ライブラリ | 再リンク可能な形態、通知、ライブラリのソース提供等の条件。 |
| FFI | Rust から C ライブラリ | リンクと同じ評価。バインディングのライセンスも別途確認。 |
| 外部プロセス | cdrdao, Aaru, Redumper, chdman | 独立プログラムと説明できる場合があるが、同梱・改変・データ交換の形態次第。 |
| 同梱配布 | ポータブル版に Aaru を含める | GPL のソース提供・通知義務が配布物に及ぶ可能性が高い。 |
| ソース改変 | MAME CHD ソースの vendoring | 元のライセンスと著作権表示を保持する必要。 |

- MIT のコードは GPL プロジェクトに取り込めるが、その逆は、配布される結合物のライセンスを変えずには行えない。
- MAME は全体として GPL だが、`src/tools/chdman.cpp` と `src/lib/util/chd*.cpp` は BSD-3-Clause と明記されている。バイナリの構成全体は別途確認する。
- Aaru は `LICENSE` が GPL-3.0、README が GPL v2 と記載しており不整合。公式の配布条件を確認する。
- Opticaldiscs と libchdman は現在 MIT/BSD-3 だが、過去版は GPL だった。採用バージョンを固定し、ライセンス履歴を混同しない。
- 法的判断 (結合著作物、独立プログラム、AGPL のネットワーク利用) は未確定であり、必要なら専門家確認を行う。

## 10. 採用構成 (Owner 裁定済み)

技術選定の詳細は `docs/research/reuse-evaluation.md`。

- 吸い出し: cdrdao (初期主候補) + Aaru/Redumper (任意の代替)
- イメージ解析: opticaldiscs (MIT, 現行版)
- CHD: libchdman-rs (BSD-3, 現行版) + 公式 chdman での相互運用検証
- ドライブ列挙: 自前 sysfs / opticaldiscs `drives`
- MCP: `rmcp` (Apache-2.0) を実装時に採用判断
- ZMD パッケージング: `zmd-core` =0.2.0 (MIT, crates.io) をライブラリとして利用。crates.io 0.2.0 は `mao2009/zmd-rs` git sha `2929bb43011b48f6222188070a726d6baf0b239a` (tag `v0.2.0`) に対応。Issue #59 / round-1。ZMD 仕様ベースラインは `0.1.0-draft` (zmd-core 実装)。
- libcdio: 具体的な不足が確認されるまで直接リンクしない

OD-004, OD-006, OD-010 として Owner が承認済み。承認は実媒体での適合性確認を意味しない。

## 11. CR-05: ライセンス構成要素の分離管理

OpenDumper 本体のライセンスと、配布物に含まれる第三者要素の義務を分けて管理する。

| 構成要素 | 例 | ライセンス | 配布形態 | 管理上の扱い |
| --- | --- | --- | --- | --- |
| OpenDumper 本体 | `opendumper` バイナリ | **MIT** (Owner 裁定 OD-001) | ソース/バイナリ | `LICENSE` を維持。著作権表示 |
| Rust 依存ライブラリ | clap, serde, thiserror, libchdman-rs | MIT/Apache-2.0/BSD-3 等 | 静的リンク | `Cargo.lock` と `cargo deny`。通知を `THIRD-PARTY-NOTICES` に集約 (将来) |
| ネイティブ依存 | MAME CHD コア (libchdman 経由) | BSD-3-Clause (現行版) | 静的リンク | vendored 元の著作権表示を保持 |
| vendored コード | `mame-chd-src/` (libchdman の crate 内) | BSD-3-Clause | ソースに含まれる | 改変時は元の表示と条件を維持 |
| 外部実行プログラム | cdrdao, Redumper, Aaru, chdman | GPL-2.0 / GPL-3.0 等 | **当面非同梱** | 呼び出すのみ。同梱は別裁定 |
| ポータブル配布パッケージ | 将来の tar.gz | 構成全体で評価 | 配布物 | 同梱物のライセンス通知を必須とする |
| 改変した第三者コード | Upstream patch 等 | 元ライセンス | ソース/バイナリ | 元の条件と表示を維持し、変更を記録 |

### 11.1 GPL の版と互換性

- **GPL-2.0-only** と **GPL-3.0** は同一ではなく、単純に混在できない。
  cdrdao は GPL-2.0、Aaru/Redumper/libcdio は GPL-3.0。
- GPL-2.0-or-later は GPL-3.0 の条件を選べるが、GPL-2.0-only はそうではない。
- LGPL はリンク方法・再リンク可能性・通知などの追加条件を持つ。
- AGPL-3.0 はネットワーク越しの利用にソース提供条件を加える。MCP サーバー化では特に注意する。

### 11.2 単純集合配布と結合著作物

- 別々のプログラムを同一媒体に集めただけ (mere aggregation) と、
  一つのプログラムにリンク・統合した結合著作物は区別される。
- リンク、FFI、共有メモリ、密接なデータ交換は結合著作物と評価され得る。
- 外部プロセス起動は独立プログラムと説明できる場合があるが、
  **分離すれば GPL 義務が消滅するとは仮定しない**。同梱・改変・通信方法を含めて評価する。
- これは法的判断であり、確定事項として記述しない。必要なら専門家確認を行う。

### 11.3 本体 MIT の結論

- OpenDumper 本体は MIT を維持する (OD-001)。
- 配布物に GPL プログラムを同梱しない限り、本体の MIT ライセンスは変更しない。
- GPL ツールを同梱する場合は、その配布物全体の条件を別途評価し、Owner の承認を要する。
- MIT コードを GPL プロジェクトに取り込むことは可能だが、その逆は配布物全体のライセンス変更を伴う。

