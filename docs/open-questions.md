# 未決事項・Owner 裁定事項

- 更新日: 2026-12-19
- 状態: `OPEN` (裁定待ち), `PROPOSED` (推奨案あり), `DEFERRED` (後フェーズ), `RESOLVED` (Owner 確定)
- Owner 確定済みの方針 (`PRD-*`) は `docs/requirements.md` にあり、ここで再裁定しない。

## 1. 裁定一覧

| ID | 論点 | 選択肢 | 推奨案 | 根拠 | 影響 | 状態 |
| --- | --- | --- | --- | --- | --- | --- |
| OD-001 | OSS ライセンス | MIT を維持 / Apache-2.0 / MPL-2.0 / GPL 系へ変更 | MIT を維持 | 既存 `LICENSE` が MIT (Copyright 2026 loach)。GPL の libcdio / Redumper をリンクせず、外部プロセス利用に留めれば MIT を維持できる。 | 依存採用の可否、配布条件 | PROPOSED |
| OD-002 | MSRV | 1.85 / 1.88 / 最新安定版 | 1.88 | `rmcp` 3.16 が 1.88、`clap`/`toml` が 1.85 を要求。MCP を必須とする方針に合わせる。 | CI、利用者環境 | PROPOSED |
| OD-003 | Rust Edition | 2021 / 2024 | 2021 | Owner の Analyzer 群と揃い、MSRV 1.88 で確実。2024 は移行コストのみ。 | 文法・lint | PROPOSED |
| OD-004 | 初期吸い出しバックエンド | Linux SG_IO 自前実装 / cdrdao / Redumper / DiscImageCreator / Aaru 連携 | Phase 2 は SG_IO + MMC 自前実装を主、既存ツールは比較・フォールバック | Drive Compatibility First と品質根拠の制御を両立。GPL ツールは外部プロセスに限定。 | Phase 2 設計、作業量 | PROPOSED |
| OD-005 | 独自エンジン開発時期 | Phase 2 から / 既存ツール検証後 / 延期 | Phase 2 で最小エンジン、Phase 4 で実機比較して拡張 | 既存技術調査と実機検証を先に行い、根拠なく SCSI 仕様を実装しない。 | ロードマップ | PROPOSED |
| OD-006 | CHD 実装方式 | `chd-rs` ライブラリ / `rchdman` / 外部 `chdman` / 複数併用 | `chd-rs` を主、MAME `chdman` との相互運用テストを必須 | `chd-rs` は BSD-3-Clause で MIT と両立。`chdlady` は AGPL のため不採用。 | 依存、検証 | PROPOSED |
| OD-007 | ISO 等の追加出力形式 | Phase 3 で ISO のみ / BIN/TOC も / WAV/FLAC も | Phase 3 で ISO (情報欠落時は拒否)、音声は WAV を先に | Mixed Mode の ISO 化は情報欠落を伴うため明示拒否が必要。 | 形式設計 | PROPOSED |
| OD-008 | MCP transport | stdio / HTTP / 両方 | stdio を初期必須、HTTP は後回し | ローカルツールとして安全で、ポート公開を避けられる。 | MCP 実装 | PROPOSED |
| OD-009 | Workspace 構成 | 単一クレート / 4 クレート / さらに細分化 | 現行 4 クレート (core, app, platform-linux, cli) | 依存方向と OS 隔離を最小構成で実現。MCP は Phase 1 で追加。 | 保守性 | PROPOSED |
| OD-010 | 依存ライブラリ正式採用 | 最小 / 候補を一括採用 | Phase 0 は clap, serde, serde_json, thiserror のみ | 実際に使う依存だけを導入する。`rmcp` は MCP 実装時に採用判断。 | Cargo、供給網 | PROPOSED |
| OD-011 | Redump 照合方式 | DAT 全体 / トラック単位 / ハッシュのみ | ローカル DAT をトラック単位で照合し、媒体全体の一致を要求 | 一部トラック一致を媒体全体の VERIFIED にしない。 | 品質判定 | PROPOSED |
| OD-012 | 品質状態の定義 | 6 状態案 / Redump 互換の別用語 / より細分化 | 6 状態案を基準に、判定条件を実機検証で確定 | 成功/失敗の二値では欠損を隠す。 | API、レポート | PROPOSED |
| OD-013 | ポータブル版の同梱範囲 | バイナリのみ / 外部ツール同梱 / 依存 lib 同梱 | 自バイナリ + ライセンス通知。外部ツールは任意の追加物として分離 | 再配布条件の異なる GPL ツールを混在させない。 | 配布物 | PROPOSED |
| OD-014 | 初期 CPU アーキテクチャ | x86_64 のみ / x86_64 + aarch64 | まず x86_64、aarch64 は実機/CI が用意でき次第 | 検証可能性を優先する。 | リリース | PROPOSED |
| OD-015 | CI と実機検証の必須条件 | CI のみ必須 / 実機必須 / リリース時のみ実機 | PR は CI 必須、実機検証はリリース前と媒体対応宣言の根拠に必須 | 実機なしで開発を進めつつ、実機未検証を対応済みと主張しない。 | 品質ゲート | PROPOSED |
| OD-016 | ドキュメント言語 | 英語のみ / 日本語のみ / 併用 | 公開文書は英語、設計・調査の詳細は日本語も許容 | Owner の言語は日本語、OSS の公開性は英語。確定は Owner。 | 文書保守 | PROPOSED |
| OD-017 | デバイス権限 | udev ルール導入 / ユーザーグループのみ / root 必須 | 必要最小限の udev ルールまたは `cdrom` グループ、root 非必須 | NFR-001。実際の権限は実機で検証する。 | 利用者設定 | PROPOSED |

## 2. Owner への確認依頼 (裁定ではない)

| ID | 依頼 | 必要な理由 | 状態 |
| --- | --- | --- | --- |
| OQ-ASSET-001 | `dump.sh`, `redump_rename.py` 等の既存資産の場所・アクセス方法の提示 | 既存仕様を推測で復元しないため。このワークスペースには該当ファイルが見つかっていない。 | OPEN |
| OQ-HW-001 | 実機検証に使用してよいドライブ・媒体の範囲 | 実媒体アクセスは Owner 許可範囲でのみ行う。 | OPEN |
| OQ-DRIVE-001 | 現在の開発機のドライブ (`/dev/sr0`, hp HLDS DVDRW GUD1N, firmware LD04) を検証に使ってよいか | 実機情報は確認できたが、読み取り検証の許可は未取得。 | OPEN |

## 3. 現時点で確認済みの環境事実

- Linux (Zorin OS 18.2), x86_64, Rust 1.100.1 (2026-12-19 時点)。
- `/dev/sr0` が存在し、`hp HLDS DVDRW GUD1N` firmware `LD04` と列挙された (cdrdao drive-info / sysfs)。
- `cdrdao` と `toc2cue` はインストール済み。`chdman`, `redumper`, `cdparanoia`, `sg3_utils` は未インストール。
- これらは **この開発機での事実** であり、他のドライブや OS に一般化しない。

## 4. 裁定の進め方

1. Owner が ID 単位で決定する。
2. 決定は `docs/adr/` に記録し、本表を `RESOLVED` にする。
3. 実装は決定後に開始する。未承認事項を承認済みとして扱わない。
