# 未決事項・Owner 裁定事項

- 更新日: 2026-12-19 (Round 2)
- 状態: `OPEN` (裁定待ち), `PROPOSED` (推奨案あり), `DEFERRED` (後フェーズ), `RESOLVED` (Owner 確定)
- Owner 確定済みの方針 (`PRD-*`) は `docs/requirements.md` にあり、ここで再裁定しない。
- 今回の Owner 確定事項: Reuse First (PRD-011)。独自吸い出しエンジンは必須目標ではない。

## 1. 裁定一覧

| ID | 論点 | 選択肢 | 推奨案 | 根拠 | 影響 | 状態 |
| --- | --- | --- | --- | --- | --- | --- |
| OD-001 | OSS ライセンス | MIT 維持 / Apache-2.0 / MIT OR Apache-2.0 / MPL-2.0 / GPL-3.0-or-later / その他 | **技術選定後に決定**。現行 MIT を暫定維持。GPL ツールを同梱せず寛容型ライブラリのみなら MIT、GPL を同梱またはリンクするなら GPL-3.0-or-later を検討 | 既存 `LICENSE` は MIT (Copyright 2026 loach)。技術候補には GPL/AGPL/MPL が含まれる。MIT コードは GPL に取り込めるが、GPL コードを含む配布物は GPL 条件を受ける。 | 依存採用、配布条件、Upstream 還元 | PROPOSED |
| OD-002 | MSRV | 1.85 / 1.88 / 最新安定版 | 1.88 | `rmcp` 3.16 が 1.88、`clap`/`toml` が 1.85。Edition 2024 も 1.85 で使える。このツリーは `cargo +1.88 check --workspace --locked` で確認済み。 | CI、利用者環境 | PROPOSED |
| OD-003 | Rust Edition | 2021 / 2024 | **2021 を維持**し、Phase 1 で 2024 を再評価 | 2024 は MSRV 1.85 で利用可能。利点 (let chains、RPIT の lifetime capture 等) はあるが、現在のツリーは 2021 で CI 成功済み。Analyzer 群は 2021。移行コストと rustfmt 差分に対して Phase 0 では利益が小さい。 | 文法・lint・整形 | PROPOSED |
| OD-004 | 初期吸い出しバックエンド | cdrdao / Aaru / Redumper / 自作 / 複数統合 | **cdrdao を主候補**、Aaru・Redumper を任意の代替。バックエンド選択は能力ベース | cdrdao はこの環境に導入済みで MMC 汎用、raw・サブチャンネル・paranoia を持つ。Aaru は .NET 10 と GPL-3、Redumper は対応ドライブと GPL-3 の制約。実媒体比較は未実施。 | Phase 2 設計、作業量 | PROPOSED |
| OD-005 | 独自エンジン開発時期 | 必須 / 条件付き / 原則なし | **原則として開発しない**。既存バックエンドで解決できない具体的要件が確認された場合のみ別 Issue | Owner の Reuse First。既存技術の比較で不足が証明されていない。 | ロードマップ、保守 | PROPOSED (Owner 方針は確定) |
| OD-006 | CHD 実装方式 | libchdman-rs / chd-rs / rchdman / 公式 chdman / 併用 | **libchdman-rs を主**、公式 chdman を相互運用検証の基準。CHD 読み取りは opticaldiscs 経由も可 | libchdman-rs は BSD-3 (現行版)、合成 Mixed Mode で create/extract 往復一致を確認。MSRV 未記載、MAME 追従の保守負担。chd-rs は MSRV 1.94。 | 依存、検証、配布 | PROPOSED |
| OD-007 | ISO 等の追加出力形式 | ISO のみ / BIN/TOC も / WAV/FLAC も | Phase 3 で ISO (情報欠落時は拒否)、音声は WAV を先に | Mixed Mode の ISO 化は情報欠落を伴う。形式バックエンドを分離する。 | 形式設計 | PROPOSED |
| OD-008 | MCP transport | stdio / HTTP / 両方 | stdio を初期必須、HTTP は後回し | ローカルツールとして安全で、ポート公開を避けられる。 | MCP 実装 | PROPOSED |
| OD-009 | Workspace 構成 | 単一 / 4 クレート / 細分化 | 現行 4 クレート (core, app, platform-linux, cli) | 依存方向と OS 隔離を最小構成で実現。MCP は Phase 1 で追加。 | 保守性 | PROPOSED |
| OD-010 | 依存ライブラリ正式採用 | 最小 / 候補を一括採用 | Phase 0 は clap, serde, serde_json, thiserror のみ。以降は必要時。**ライセンスによる早期除外はしない** | 実際に使う依存だけを導入する。libcdio は具体的不足が確認されるまで直接リンクしない。 | Cargo、供給網 | PROPOSED |
| OD-011 | Redump 照合方式 | DAT 全体 / トラック単位 / ハッシュのみ | ローカル DAT をトラック単位で照合し、媒体全体の一致を要求 | 一部トラック一致を媒体全体の VERIFIED にしない。合成 DAT で機構のみ確認済み。 | 品質判定 | PROPOSED |
| OD-012 | 品質状態の定義 | 5 状態案 / 別用語 / より細分化 | **ジョブ状態 6 種と保存品質 5 種を分離**。品質は UNKNOWN/READ_COMPLETE/CONSISTENT/VERIFIED/DEGRADED | ジョブの正常終了と保存品質の保証は別。複数読み一致は真正性の証明ではない。 | API、レポート | PROPOSED |
| OD-013 | ポータブル版の同梱範囲 | バイナリのみ / 外部ツール同梱 / 依存 lib 同梱 | 自バイナリ + ライセンス通知。外部ツールは同梱条件とライセンスを満たす場合のみ別ディレクトリで任意同梱 | 再配布条件の異なる GPL ツールを混在させない。ポータブル配布を維持する。 | 配布物 | PROPOSED |
| OD-014 | 初期 CPU アーキテクチャ | x86_64 のみ / x86_64 + aarch64 | まず x86_64、aarch64 は CI または実機が用意でき次第 | 検証可能性を優先する。libchdman の aarch64 prebuilt は存在するが未検証。 | リリース | PROPOSED |
| OD-015 | CI と実機検証の必須条件 | CI のみ / 実機必須 / リリース時のみ実機 | PR は CI 必須、実機検証はリリース前と媒体対応宣言の根拠に必須。**Analyzer 4 種は required check 化を目指す** | 実機なしで開発を進めつつ、実機未検証を対応済みと主張しない。Required check 設定は Owner 承認が必要。 | 品質ゲート | PROPOSED |
| OD-016 | ドキュメント言語 | 英語のみ / 日本語のみ / 併用 | 公開文書は英語、設計・調査の詳細は日本語も許容 | Owner の言語は日本語、OSS の公開性は英語。確定は Owner。 | 文書保守 | PROPOSED |
| OD-017 | デバイス権限 | udev ルール / ユーザーグループのみ / root 必須 | 必要最小限の udev ルールまたは `cdrom` グループ、root 非必須 | NFR-001。実際の権限は実機で検証する。Plextor の一部読み取りには CAP_SYS_RAWIO が必要という既存報告がある。 | 利用者設定 | PROPOSED |

## 2. Rust Edition 2024 の評価 (OD-003 補足)

| 観点 | 2021 | 2024 |
| --- | --- | --- |
| MSRV | 1.56 | 1.85 |
| 現行 MSRV 1.88 | 対応 | 対応 |
| 主な利点 | 成熟・既存ツールと一致 | let chains、RPIT lifetime capture、unsafe extern、gen 予約語、if-let rescope |
| 主なコスト | なし | 移行差分、rustfmt 差分、チーム習熟、Analyzer での検証 |
| Analyzer 群 | 2021 で運用 | 解析自体は別プロセス。対応は未検証 |
| 依存クレート | 対応 | 対応 (各クレートの edition とは独立) |

推奨: **Phase 0 は 2021 を維持し、Phase 1 で 2024 移行を再評価する。**
MSRV 1.88 は 2024 より高いため、MSRV の理由で 2021 を選ぶ必要はない。

## 3. Owner への確認依頼 (裁定ではない)

| ID | 依頼 | 必要な理由 | 状態 |
| --- | --- | --- | --- |
| OQ-ASSET-001 | `dump.sh`, `redump_rename.py` 等の既存資産の場所・アクセス方法の提示 | 既存仕様を推測で復元しないため。このワークスペースには該当ファイルが見つかっていない。 | OPEN |
| OQ-HW-001 | 実機検証に使用してよいドライブ・媒体の範囲 | 実媒体アクセスは Owner 許可範囲でのみ行う。Issue #4 で依頼中。 | OPEN |
| OQ-DRIVE-001 | 現在の開発機のドライブ (`/dev/sr0`, hp HLDS DVDRW GUD1N, firmware LD04) を検証に使ってよいか | 実機情報は確認できたが、読み取り検証の許可は未取得。 | OPEN |

## 4. 現時点で確認済みの環境事実

- Linux (Zorin OS 18.2), x86_64, Rust 1.100.1 (2026-12-19 時点)。
- `/dev/sr0` が存在し、`hp HLDS DVDRW GUD1N` firmware `LD04` と列挙された (cdrdao drive-info / sysfs)。
- `cdrdao` と `toc2cue` はインストール済み。`chdman`, `redumper`, `cdparanoia`, `sg3_utils`, `dotnet` は未インストール。
- これらは **この開発機での事実** であり、他のドライブや OS に一般化しない。

## 5. 裁定の進め方

1. Owner が ID 単位で決定する。
2. 決定は `docs/adr/` に記録し、本表を `RESOLVED` にする。
3. 実装は決定後に開始する。未承認事項を承認済みとして扱わない。
