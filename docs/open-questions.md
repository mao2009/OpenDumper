# 未決事項・Owner 裁定事項

- 更新日: 2026-12-19 (Round 3)
- OD-001〜OD-018 は **Owner が正式裁定済み** (`RESOLVED`)。理由なく再裁定しない。
- Owner 確定済みの方針 (`PRD-*`) は `docs/requirements.md` にあり、ここで再裁定しない。
- 実装・検証が未完了の事項は裁定と区別して記録する。

## 1. Owner 正式裁定 (Round 3)

| ID | 論点 | 確定内容 | 補足 | 状態 |
| --- | --- | --- | --- | --- |
| OD-001 | OSS ライセンス | **OpenDumper 本体は MIT を維持** | 外部 GPL ツールは当面非同梱。配布形態ごとの義務は `docs/dependencies.md` で管理 | RESOLVED |
| OD-002 | MSRV | **Rust 1.88** | Edition 2024 と両立。ローカル・CI で検証 | RESOLVED |
| OD-003 | Rust Edition | **Edition 2024** | `resolver = "3"`。MSRV 1.88 でビルド・テスト成功 | RESOLVED |
| OD-004 | 初期吸い出しバックエンド | **cdrdao を初期主候補、Aaru・Redumper を任意の代替** | 実媒体での比較は未実施 | RESOLVED |
| OD-005 | 独自エンジン | **原則として開発しない** | 具体的不足が証明された場合のみ別 Issue | RESOLVED |
| OD-006 | CHD 実装 | **libchdman-rs を主候補、公式 chdman を相互運用検証基準** | 公式 chdman は未導入 | RESOLVED |
| OD-007 | 出力形式 | **BIN/CUE・CHD を優先し、ISO・WAV は後続** | 情報欠落時は拒否/警告 | RESOLVED |
| OD-008 | MCP transport | **stdio を初期必須** | HTTP は後回し | RESOLVED |
| OD-009 | Workspace | **現行 4 クレート構成を維持** | MCP は Phase 1 で追加 | RESOLVED |
| OD-010 | 依存関係 | **必要最小限。ライセンスのみを理由とした早期除外は行わない** | 実際に使う依存のみ導入 | RESOLVED |
| OD-011 | Redump 照合 | **ローカル DAT によるトラック単位照合** | 全トラック一致を要求 | RESOLVED |
| OD-012 | 品質状態 | **JobState と QualityState を分離** | `opendumper-core::job` / `quality` | RESOLVED |
| OD-013 | ポータブル配布 | **当面 GPL 外部ツールを同梱しない** | 同梱条件は将来の裁定 | RESOLVED |
| OD-014 | CPU | **Linux x86_64 を初期対象、aarch64 は後続** | | RESOLVED |
| OD-015 | CI・実機 | **PR は CI 必須。正式リリース・対応宣言は対応範囲の実機検証を要求** | 実媒体 PoC は前倒し | RESOLVED |
| OD-016 | 文書言語 | **公開文書は英語を基本、内部詳細は日本語も許容** | | RESOLVED |
| OD-017 | デバイス権限 | **最小権限。root 実行を必須としない** | 実機で権限を確認 | RESOLVED |
| OD-018 | 開発優先度 | **MVP 完成・実用化を最優先**。基盤・抽象化・品質改善自体を目的にしない | Round 3 (2026-12-19) の Owner 指示。詳細は `docs/roadmap.md` | RESOLVED |

候補技術の評価・採用方針の承認は、実媒体での適合性確認済みを意味しない。
`REAL_MEDIA_VERIFIED` は実測が得られるまで使用しない。

## 2. Edition 2024 移行の記録 (OD-003)

| 項目 | 結果 |
| --- | --- |
| workspace edition | 2021 → **2024** |
| resolver | 2 → **3** (Edition 2024 の既定)。`Cargo.lock` に差分なし |
| toolchain | 1.100.1 (開発)、MSRV 1.88 |
| `cargo +1.88 check --workspace --locked` | 成功 |
| `cargo +1.88 test --workspace --locked` | 26 tests passed |
| `cargo fmt --check` / clippy / test / build | 成功 |
| 追加の依存更新・機能追加 | なし |

MSRV 非互換は発生していない。MSRV の引き上げは行っていない。

## 3. 未解決の確認依頼 (裁定ではない)

| ID | 依頼 | 必要な理由 | 状態 |
| --- | --- | --- | --- |
| OQ-ASSET-001 | `dump.sh`, `redump_rename.py` 等の既存資産の場所・アクセス方法 | 既存仕様を推測で復元しないため | OPEN |
| OQ-HW-001 | 実機検証に使用してよいドライブ・媒体の範囲 | 実媒体アクセスは Owner 許可範囲でのみ行う。Issue #4 | OPEN |
| OQ-DRIVE-001 | 開発機の `/dev/sr0` (hp HLDS DVDRW GUD1N, LD04) を検証に使ってよいか | 2026-12-20 の実媒体受入で対象ドライブ・媒体について個別許可を取得。**恒久許可ではなく、今後のアクセスには都度 Owner 承認が必要** | RESOLVED (個別許可) |

## 4. 確認済みの環境事実

- Linux (Zorin OS 18.2), x86_64, Rust 1.100.1 (2026-12-19)。
- `/dev/sr0`: `hp HLDS DVDRW GUD1N` firmware `LD04`。
- `cdrdao` 1.2.4、`toc2cue` 導入済み。`chdman`, `redumper`, `cdparanoia`, `sg3_utils`, `dotnet` は未導入。
- これらは 1 台の開発機での事実であり、他のドライブや OS に一般化しない。

## 5. 裁定の扱い

- 裁定済み事項を再照会しない。新しい証拠がある場合のみ、理由を添えて再評価する。
- 実装は裁定に従うが、未検証事項を検証済みとして報告しない。
- ライセンス・法務の不確実性は `docs/dependencies.md` に残す。
