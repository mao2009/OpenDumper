# 競合・既存技術調査

- 調査日: 2026-12-19
- 方法: GitHub API でリポジトリの実在・ライセンス・最終 push を確認し、公式 README を取得して機能記述を確認した。
- 限界: ソースコードの詳細比較、実機での出力比較、Redump 互換性の実測は行っていない。
  README の主張は **プロジェクトの主張** であり、OpenDumper での検証結果ではない。

## 1. 確認済みリポジトリ情報

| プロジェクト | リポジトリ | ライセンス (GitHub API) | 最終 push | Stars |
| --- | --- | --- | --- | --- |
| Redumper | `superg/redumper` | GPL-3.0 | 2026-12-18 | 607 |
| DiscImageCreator | `saramibreak/DiscImageCreator` | Apache-2.0 | 2026-12-16 | 709 |
| Aaru | `aaru-dps/Aaru` | GPL-3.0 (`LICENSE`; README は GPL v2 と記載) | 2026-12-12 | 649 |
| MPF (Media Preservation Frontend) | `SabreTools/MPF` | MIT | 2026-12-19 | 779 |
| cdrdao | `cdrdao/cdrdao` | GPL-2.0 | 2026-12-12 | 108 |
| GNU libcdio | `libcdio/libcdio-C` | GPL-3.0 | 2026-12-18 | 66 |
| MAME (chdman) | `mamedev/mame` | 全体 GPL。CHD 関連ファイルは BSD-3-Clause | 2026-12-19 | 10827 |
| DVD2CHD | `Itsgopnik/DVD2CHD` | MIT | 2026-03-11 | 0 |
| opticaldiscs-rs | `danifunker/opticaldiscs-rs` | MIT | 2026-11-15 | 1 |

cdparanoia の公式 GitHub リポジトリは今回特定できなかった。libcdio 系の `libcdio-paranoia` は別プロジェクトであり、
公式配布 (xiph.org) の確認が必要である。MiSTer Disc Tools も今回の検索では公式リポジトリを特定できなかった。
**推測で URL を確定しない。**

## 2. 各プロジェクトの位置付け (README に基づく)

### Redumper (`superg/redumper`, GPL-3.0)

- 低レベル CD ダンパー。Redump の既定ツール。C++ 製で Windows/Linux/macOS。
- README の主張: SCSI/C2 エラー検出・リトライ・修復、生サブチャンネル保存、
  音声オフセット自動補正、リードイン/リードアウト取得、保護解析、DVD/Blu-ray/ゲーム機媒体。
- **互換性の注意**: README は PLEXTOR / MediaTek 系ドライブとの組み合わせを挙げている。
  一般的なドライブで同等の機能が使えるとは限らない。
- GPL-3.0 のため、リンクすると配布物全体が GPL の条件を受ける。MIT のまま配布できるかは
  技術選定と配布形態の後の裁定 (OD-001)。外部プロセスとして呼ぶ場合も、同梱・データ交換を
  含めて ADR で扱い、義務が消えると仮定しない。
- 再利用候補: Redump 互換の出力仕様、オフセット検出手法の考え方、比較対象としての出力。
- 差別化: Redumper が要求するドライブ能力を前提とせず、能力検出と段階的フォールバックを前面に出す。

### DiscImageCreator (`saramibreak/DiscImageCreator`, Apache-2.0)

- CD/GD を含む多様な媒体。Windows と Unix 系。ドライブ + ディスクの合成オフセットを考慮。
- README は PLEXTOR や特定 MediaTek ドライブを推奨し、scrambled mode / リードアウト / リードインの
  読み取り能力を要求する。
- Apache-2.0 は MIT と両立可能。ただしコード流用時は NOTICE 等の条件を確認する。
- 再利用候補: ドライブ能力検出の考え方、プラットフォーム別 I/O、エラー報告。

### Aaru (`aaru-dps/Aaru`)

- 多様な媒体・ドライブ・形式を扱う保存スイート。独自アーカイブ形式 AaruFormat、GUI あり。
- ライセンスは `LICENSE` が GPL-3.0、README は GPL v2 と記載しており不整合。.NET 10 が必要。
  実際の配布条件を確認するまで採用・同梱判断をしない。
- 再利用候補: 形式メタデータ、JSON サイドカー、保存ワークフローの考え方。
- 差別化: OpenDumper は CD に集中し、CLI/MCP を必須にした軽量な保存ツールを目指す。

### MPF (Media Preservation Frontend, `SabreTools/MPF`, MIT)

- Redumper / Aaru / DiscImageCreator の UI・CLI ラッパー。バックエンドの出力を扱う。
- README の重要な記述: Linux では Redumper や DiscImageCreator の一部の読み取りに
  `CAP_SYS_RAWIO` が必要となる場合がある (Plextor reads 等)。
- 再利用候補: バックエンド出力の正規化、Redump 提出情報の扱い。
- 注意: MPF はバックエンドの能力を超えられない。OpenDumper の互換性課題の解決にはならない。

### cdrdao (`cdrdao/cdrdao`, GPL-2.0)

- MMC 準拠デバイスを `generic-mmc` ドライバで扱う。読み取り・書き込み・TOC 操作。
- `read-cd` は先頭トラックの pregap も読む。ドライブが読めない場合はドライバオプションが必要。
- `disc-health` は音声セクタの C2 エラーポインタを要求し、JSON レポートを出す。
  C2 非対応ドライブは `"c2Supported": false` と明示する (README 記述)。
- この開発機に cdrdao 1.2.4 がインストール済み (実測)。
- GPL-2.0 のためリンクしない。外部ツールとしての比較・フォールバック候補。
- 再利用候補: MMC コマンドの実装参考、TOC 形式、C2 診断の考え方。

### GNU libcdio (`libcdio/libcdio-C`, GPL-3.0)

- CD の入力・制御ライブラリ。ISO9660/UDF 等のファイルシステムも扱う。
- GPL-3.0。リンクは配布物全体のライセンスに影響する。具体的な不足が確認されるまで直接リンクしない (POC-08)。
- `libcdio-rs` (crates.io, GPL-3.0-or-later) は MSRV 1.90。ライセンスを理由に調査対象からは除外しない。
- 再利用候補: 仕様と TOC 構造の参照、外部ツール `cd-info` としての比較。

### cdparanoia / libcdio-paranoia

- CD-DA の読み取りとエラー回復。公式リポジトリは今回特定できず、ライセンスも未確認。
- 再利用候補: 音声読み取りのリトライ戦略の考え方。コード流用はライセンス確認後。

### MAME chdman (`mamedev/mame`)

- CHD の公式実装。`chdman createcd`, `verifycd`, `extractcd` 等。
- MAME 全体は GPL。`chdman.cpp` と CHD コアのファイルは BSD-3-Clause と明記されている。バイナリ配布時は構成全体を監査する。
- OpenDumper では `chd-rs` (BSD-3-Clause) を主候補とし、chdman との相互運用検証を必須にする (OD-006)。
- chdman を外部プロセスとして使う場合も、シェルを介さず引数配列で実行する。

### DVD2CHD (`Itsgopnik/DVD2CHD`, MIT)

- Rust 製の GUI 中心ツール。DVD/CD を CHD 化。Linux/Windows のデバイス吸い出し、
  PS1/PS2/汎用 CD プロファイル、`chdman` を同梱するパッケージもある。
- 再利用候補: CHD 化とドライブ読み取りの Rust 実装例。ただし設計・品質は別途レビューが必要。

### opticaldiscs-rs (`danifunker/opticaldiscs-rs`, MIT)

- 光学ディスクイメージの読み取りとファイルシステム閲覧。ISO, BIN/CUE, CHD, CloneCD 等。
- CHD サポートは `libchdman-rs` 経由 (prebuilt バイナリを取得する機能がある)。
- ドライブ列挙機能 (`drives` feature) もある。
- 再利用候補: イメージ形式の抽象化、TOC/DiscID、ファイルシステム閲覧。
- 注意: prebuilt 依存の取得方法・再配布条件を確認する。ポータブル配布との相性を評価する。

## 3. 比較概要 (README 記述ベース)

| 観点 | Redumper | DiscImageCreator | Aaru | cdrdao | opticaldiscs-rs |
| --- | --- | --- | --- | --- | --- |
| 主目的 | 高精度ダンプ | 高精度ダンプ | 汎用保存 | CD 読み書き | イメージ読取 |
| CD | 対応 | 対応 | 対応 | 対応 | 対応 |
| DVD/BD | 対応 | 対応 | 対応 | 限定的 | 対応 (CHD 等) |
| C2/サブチャンネル | 対応 | 対応 | 対応 | C2 診断 | 形式次第 |
| Redump 互換 | 強み | 強み | 間接的 | なし | なし |
| Rust | いいえ | いいえ | いいえ | いいえ | はい |
| MCP | 未確認 | 未確認 | 未確認 | 未確認 | 未確認 |
| ライセンス | GPL-3.0 | Apache-2.0 | 要確認 | GPL-2.0 | MIT |

この表は README と API で確認できた範囲であり、機能の完全性を保証しない。

## 4. OpenDumper の差別化候補

1. **一般的なドライブでの実用性**: 能力検出・段階的フォールバック・品質の明示。
2. **CLI と MCP の共通 API**: AI エージェントからも人間からも同じ操作。
3. **欠損を隠さない品質モデル**: `VERIFIED` と `CONSISTENT` の区別。
4. **Rust 実装**: メモリ安全なデバイス・形式処理 (ただし unsafe は最小化)。
5. **オフライン・ポータブル**: テレメトリーなし。

## 5. 協業・Upstream 還元の可能性

- Redump の DAT/オフセット情報はローカル照合に利用する (データ自体の再配布条件を確認)。
- ドライブ互換性の知見は Redump wiki 等と相互参照する。
- 既存 OSS へのバグ報告・パッチは、ライセンスと Owner の承認範囲で行う。
- 既存プロジェクトを再実装すること自体を目的にしない。

## 6. Round 2 の追記

Reuse First (PRD-011) に基づく詳細な比較、ビルド/合成データ PoC、ライセンス履歴は
[`docs/research/reuse-evaluation.md`](reuse-evaluation.md) と
[`docs/research/poc-results.md`](poc-results.md) に記録した。
本節の README ベースの記述は、それらの一次確認結果で置き換えない。

## 7. 未確認事項

- Aaru の README と LICENSE の不一致 (GPL v2 表記 vs GPL-3.0)
- MAME/chdman の個別ライセンス
- cdparanoia と MiSTer Disc Tools の公式リポジトリ
- 各ツールの MCP 対応状況
- 実機・同一媒体での出力比較
