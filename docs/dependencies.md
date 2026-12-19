# 依存パッケージ評価

- 調査日: 2026-12-19
- データ源: crates.io API (バージョン・ライセンス・MSRV・リポジトリ) と GitHub API。
- 注意: バージョンは調査日時点の最新安定版。Cargo.lock で固定する。

## 1. Phase 0 で採用した依存

| クレート | 版 | ライセンス | MSRV | 用途 | 採用理由 |
| --- | --- | --- | --- | --- | --- |
| `clap` | 4.6.10 | MIT OR Apache-2.0 | 1.85 | CLI 引数解析 | 実績、derive、短いヘルプ。CLI 必須方針に適合。 |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | 1.71 | 構造化出力 | JSON 入出力の基盤。 |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | 1.71 | JSON 出力 | CLI/MCP の機械可読出力。 |
| `thiserror` | 2.0.21 | MIT OR Apache-2.0 | 1.77 | 構造化エラー | `std::error::Error` 実装の定型を削減。 |

いずれも MIT と両立し、静的リンク可能。実行時依存はすべて Rust バイナリに静的リンクされる。
推移的依存は Cargo.lock と `cargo deny` で監査する。

MSRV: このツリーは `cargo +1.88 check --workspace --locked` で確認済み (2026-12-19)。
ただし 1.88 の採用自体は Owner 裁定 OD-002 待ちである。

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
| `nix` | 0.32.0 | MIT | 1.69 | Linux システムコール。 | 未採用。SG_IO 実装時に必要性を評価 |
| `libc` | 0.2.191 | MIT OR Apache-2.0 | - | FFI 定義。 | 未採用。`unsafe` を最小化するため安易に使わない |

## 3. 光学ディスク関連候補

| クレート | 版 | ライセンス | MSRV | 評価 | 判断 |
| --- | --- | --- | --- | --- | --- |
| `opticaldiscs` | 0.16.3 | MIT | 未記載 | イメージ読取・ファイルシステム閲覧・CHD (libchdman-rs 経由)。 | Phase 3 で再評価。prebuilt 依存の再配布条件を確認 |
| `atlas_optical` | 26.1.1-a | MPL-2.0 | 1.88 | 光学メディア情報。 | 未採用。MPL-2.0 はファイル単位の条件に注意 |
| `cd-da-reader` | 1.0.0 | MIT | 未記載 | CD-DA 読み取り。 | 未採用。実機検証と品質根拠を確認してから |
| `libcdio-rs` | 0.1.0 | GPL-3.0-or-later | 1.90 | libcdio バインディング。 | **不採用**。MIT と両立しない (リンク不可) |

## 4. CHD・イメージ形式候補

| クレート | 版 | ライセンス | MSRV | 評価 | 判断 |
| --- | --- | --- | --- | --- | --- |
| `chd-rs` | 0.1.1 | BSD-3-Clause | 1.94.0 | CHD 読み書きの純 Rust 実装候補。MSRV が高い点に注意。 | OD-006 の主候補。MSRV 再評価が必要 |
| `rchdman` | 0.4.0 | BSD-3-Clause | 未記載 | chdman 相当の Rust 実装。 | OD-006 で比較 |
| `chdlady` | 0.5.1 | AGPL-3.0-or-later | 1.88 | CHD 操作。 | **不採用**。AGPL は MIT プロジェクトと両立しない |

## 5. ハッシュ・データベース候補

`crc32fast` 1.5.6 (MIT/Apache-2.0), `md-5` 0.11.0, `sha1` 0.11.0, `sha2` 11.3,
`quick-xml` 0.42.0, `hex` 0.4.3, `zip` 9.10.0 はいずれも一般的なライセンス。
採用は検証・DAT 照合の実装時に行う。ライセンスは使用版のメタデータで再確認する。

## 6. 外部ツール

| ツール | この環境 | ライセンス (参考) | 用途 | 判断 |
| --- | --- | --- | --- | --- |
| `cdrdao` | インストール済み (1.2.4) | GPL-2.0 | TOC 読み取り、比較 | 外部プロセス限定。リンクしない |
| `toc2cue` | インストール済み | cdrdao に同じ | TOC→CUE | 同上 |
| `chdman` | 未インストール | MAME の個別ライセンス要確認 | CHD 相互運用検証 | 検証用。同梱は別判断 |
| `redumper` | 未インストール | GPL-3.0 | 比較・実機検証 | 外部プロセス限定 |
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
- GPL/AGPL のライブラリをリンクしない。外部プロセス利用は ADR で扱う。
- `cargo deny` のライセンス許可リストは MIT/Apache-2.0/BSD/ISC/MPL-2.0 等の許容範囲に限定する。
- 未使用依存は `cargo machete` 等で削除する。
