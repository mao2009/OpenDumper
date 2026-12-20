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
| QG-005 | アナライザー (必須 4 種) | `tools/analyzers/run.sh --all --format json --base origin/main` | 必須。workflow は失敗を隠さない。Required Check 登録は #3 / Owner 承認待ち |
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

## 6. Analyzer 必須化計画 (Round 2)

### 6.1 現状

- 4 種 (architecture, documentation, knowledge-base, quality-scope) は `tools/analyzers/` で完全 SHA 固定。
- GitHub Actions の `Analyzers` は実行される。**required status check への登録は未実施** (branch protection 未設定)。
- 2026-12-19 の結果:
  - architecture: PASS (UNRESOLVED あり)
  - documentation: PASS_WORKTREE_ONLY (base に契約なし)
  - knowledge-base: PASS
  - quality-scope: PASS

### 6.2 必須化の手順 (OD-015 で方針承認済み。設定は #3 で行う)

1. この PR をマージし、`main` に契約ファイルを導入する。
2. 次の PR から documentation analyzer が base 契約を使った差分検証を行えることを確認する。
3. フォローアップ Issue #3 で `documentation.contract.json` の `protected.paths` に契約ファイル自身を戻す。
4. Analyzer の job 名 `Analyzers` を Required Check として登録する (改名は完了済み)。
5. GitHub の branch protection / ruleset で以下の required checks を設定する (Owner 承認後):
   - Rust (fmt, clippy, test, build)
   - MSRV (1.88)
   - cargo deny (licenses, bans, sources)
   - cargo audit (known vulnerabilities)
   - Analyzers
6. required check を有効にした後、Draft を解除する前に全 check が最終 HEAD で成功していることを確認する。

2026-12-20 時点: workflow と job 名は `Analyzers` に変更済み。branch protection は未設定 (main は無保護)。#3 は Required Check 適用までクローズしない。

**この PR の PASS_WORKTREE_ONLY は bootstrap 例外であり、恒久的な回避策にしない。**
branch protection の変更はこのリポジトリからは行っていない。

### 6.3 architecture-analyzer の UNRESOLVED

2026-12-20 のベースラインでは 34 件。`#[cfg(test)]` モジュール由来の項目と
re-export cycle 警告を含む。`tools/analyzers/architecture-baseline.json` で管理し、
新規・増加はゲートを失敗させる。UNRESOLVED は適合確認済みではない。

| 対象ファイル | 原因 | cfg 条件 | 未解析範囲 |
| --- | --- | --- | --- |
| `crates/opendumper-app/src/service.rs` | テストモジュールが cfg-gated | `cfg(test)` | cfg 解決。両分岐を書かれた通りに解析するが、有効化条件は未解決 |
| `crates/opendumper-core/src/disc.rs` | 同上 | `cfg(test)` | 同上 |
| `crates/opendumper-core/src/error.rs` | 同上 | `cfg(test)` | 同上 |
| `crates/opendumper-core/src/job.rs` | 同上 | `cfg(test)` | 同上 |
| `crates/opendumper-core/src/quality.rs` | 同上 | `cfg(test)` | 同上 |
| `crates/opendumper-platform-linux/src/lib.rs` | 同上 | `cfg(test)` | 同上 |

- 解析対象範囲: ワークスペースの全 Rust ターゲット。
- 未解析範囲: cfg 条件の真偽解決。テスト用コードは本番ビルドに含まれない。
- 対応方針: テストモジュールを小さく保ち、`cargo test` / `clippy --all-targets` で別途検証する。
  `--strict` は UNRESOLVED をエラー化するが、テストモジュールが存在する限り常に失敗するため
  Phase 0 では使わない。これは UNRESOLVED を「適合確認済み」にするものではない。

### 6.4 documentation bootstrap

- 初回導入では base revision に `documentation.contract.json` が存在しないため、
  trusted-contract 検証は `not-applicable` となり `PASS_WORKTREE_ONLY` になる。
- これは PASS ではない。`main` に契約が入った後の PR で正式な差分検証を行う。
- 初回導入の DOC206/DOC401 例外は `documentation.contract.json` と `docs/analyzers.md` に記録している。
  例外を恒久的な回避手段にしない。
