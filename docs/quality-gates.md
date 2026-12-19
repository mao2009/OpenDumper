# 品質ゲート定義

- 状態: Phase 0 提案
- 原則: すべてのツールを無条件に必須ゲートにしない。必須と助言を区別する。

## 1. 必須ゲート (PR)

| ID | ゲート | コマンド | 失敗時 |
| --- | --- | --- | --- |
| QG-001 | 整形 | `cargo fmt --all -- --check` | ブロック |
| QG-002 | Lint | `cargo clippy --workspace --all-targets -- -D warnings` | ブロック |
| QG-003 | テスト | `cargo test --workspace` | ブロック |
| QG-004 | ビルド | `cargo build --workspace --locked` | ブロック |
| QG-005 | アナライザー (必須 4 種) | `tools/analyzers/run.sh --all --format json` | 推奨: ブロック (Owner 裁定待ち) |
| QG-006 | 依存ライセンス・供給網 | `cargo deny check` | ブロック |
| QG-007 | 既知脆弱性 | `cargo audit` | ブロック (修正不能なら明示記録) |
| QG-008 | 独立レビュー | 別エージェント/セッション、read-only | ブロック |

QG-005 の必須化は Owner 裁定 (アナライザーの CI 必須化) を待つ。Phase 0 では助言扱いで結果を記録する。

## 2. 助言ゲート

| ID | ツール | 用途 | 必須化条件 |
| --- | --- | --- | --- |
| QA-001 | `cargo nextest` | 高速テスト | CI 時間が問題になったら |
| QA-002 | `cargo llvm-cov` | カバレッジ | 指標として定期的に |
| QA-003 | `cargo machete` | 未使用依存 | 依存追加時 |
| QA-004 | `cargo geiger` | unsafe 監査 | unsafe 追加時 |
| QA-005 | Miri | UB 検出 | unsafe を含むコード |
| QA-006 | `cargo fuzz` | パーサ耐性 | CUE/DAT/TOC 実装後 |
| QA-007 | `proptest` | 不変条件 | パーサ・TOC |
| QA-008 | `cargo mutants` | テスト強度 | リリース前の任意実行 |
| QA-009 | `actionlint`, `zizmor` | Actions 監査 | workflow 変更時 |
| QA-010 | ShellCheck | シェルスクリプト | `tools/analyzers` 変更時 |
| QA-011 | `cargo cyclonedx` | SBOM | リリース時 |

重量級 (Miri, fuzz, mutants) は Nightly または手動ジョブに分離し、PR の必須にしない。

## 3. アナライザーゲート

`tools/analyzers/run.sh` の状態:

| 状態 | ゲートでの扱い |
| --- | --- |
| `PASS` | 通過 |
| `PASS_WORKTREE_ONLY` | PASS 扱いしない。base 未指定時の参考値 |
| `VIOLATION` | ブロック候補 |
| `INCOMPLETE_SCOPE` | ブロック候補 (未検証を成功にしない) |
| `ERROR` / `TOOL_FAILURE` / `SETUP_FAILED` | ブロック候補。設定不備を隠さない |
| `SETUP_REQUIRED` | セットアップして再実行 |
| `UNSUPPORTED` / `NO_TARGET` | 対象がない理由を記録 |
| `INTEGRITY_FAILURE` | ブロック。古い/改変バイナリを使わない |

必須アナライザー:

1. `architecture-analyzer-rs`
2. `documentation-analyzer-rs`
3. `knowledge-base-rs`
4. `quality-scope-analyzer-rs`

`ui-ux-analyzer-rs` は GUI 採用時に再検討する。

## 4. 禁止事項

- Lint の一括無効化 (`#![allow(...)]` でまとめて消す)、テスト削除、ゲートの無断緩和。
- 失敗を `|| true` や `continue-on-error` で隠す。
- 未実行のジョブを PASS と報告する。
- 実機未検証の機能を「対応済み」と表示する。

例外的な lint 抑制は、局所的な理由コメントと ADR/Issue を伴う場合のみ。

## 5. Owner 裁定が必要な項目

- Analyzer を required status check にするか (QG-005)
- 実機検証をリリースゲートにどう組み込むか (OD-015)
- 重量級ツールの導入範囲 (NFR-010)
