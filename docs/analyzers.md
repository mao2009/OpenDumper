# 開発支援アナライザー

Owner が開発する OSS アナライザーを、製品本体とは分離して導入する。
Phase 0 の Issue は #1。アナライザーは開発・CI 用であり、OpenDumper の実行時依存にはならない。

## 1. 対象ツール

| ツール | リポジトリ | ライセンス | 役割 | 固定 SHA (2026-12-19) |
| --- | --- | --- | --- | --- |
| architecture-analyzer-rs | mao2009/architecture-analyzer-rs | MIT | 依存方向・禁止 API・unsafe の検証 | `1c87a5bdec8d645c907eab63ad36a72be1028b6c` |
| documentation-analyzer-rs | mao2009/documentation-analyzer-rs | MIT | 文書構造・リンク・保護パス・契約緩和の検証 | `bb6852b96e0a9584152c60ebc64f25c06f484b8b` |
| knowledge-base-rs | mao2009/knowledge-base-rs | MIT | 知識エントリの根拠・整合性・未確定事項の検証 | `a0188e05aa7c4535164df2c8f8d42519a81b5f65` |
| quality-scope-analyzer-rs | mao2009/quality-scope-analyzer-rs | MIT | 変更範囲・変更量・収束証拠の検証 | `db03067d4189d0e4e9002b0c8f13e9f65e4a5683` |

`ui-ux-analyzer-rs` は GUI 採用時に再検討する (Owner 指示)。現在の GUI は未決定・未実装。

取得元と完全 SHA の唯一の正本は
[`tools/analyzers/analyzers.lock`](../tools/analyzers/analyzers.lock)。

## 2. 構成

```text
architecture.contract.json      architecture-analyzer-rs の契約
documentation.contract.json     documentation-analyzer-rs の契約
knowledge-contract.toml         knowledge-base-rs の契約 (SSOT)
knowledge/*.md                  知識エントリ
quality-scope.toml              quality-scope-analyzer-rs の契約
tools/analyzers/analyzers.lock  取得元・完全 SHA・バイナリ・状態・ライセンス
tools/analyzers/lib.sh         lock 解析と検証の共有処理
tools/analyzers/setup.sh        固定 SHA の取得とビルド
tools/analyzers/run.sh         個別/一括実行と状態分類
tools/analyzers/tests/         オフラインのフィクスチャテスト (任意)
```

チェックアウトとバイナリは `target/analyzer-tools/` (git 管理外)、
実行レポートは `target/analyzer-reports/` に置く。
製品の Cargo workspace には含めないため、実行時依存・ビルド時間・MSRV に影響しない。

## 3. セットアップと実行

```sh
# 固定 SHA を取得してビルド (初回のみ。SHA を変えたら再実行)
tools/analyzers/setup.sh

# pin・導入済み SHA・--version の確認
tools/analyzers/run.sh --versions

# 一括実行 (base 必須: quality-scope が差分を見る)
tools/analyzers/run.sh --all --format json --base origin/main

# 個別実行
tools/analyzers/run.sh architecture-analyzer-rs
tools/analyzers/run.sh documentation-analyzer-rs --base origin/main
tools/analyzers/run.sh knowledge-base-rs
tools/analyzers/run.sh quality-scope-analyzer-rs --base origin/main
```

`setup.sh` は checkout 後の完全 HEAD SHA を lock と照合し、未コミット変更や
`target/` 以外の未追跡ファイルがあれば拒否する。既存の非 git ディレクトリや
ローカル変更を無断で削除しない。バイナリと stamp は一時ファイルに検証してから
原子的に置き換え、stamp にはソース SHA とバイナリの SHA-256 を記録する。

`run.sh` は実行前に stamp のソース SHA・バイナリ SHA-256・実行可能性を検証し、
一致しなければ `SETUP_REQUIRED` / `SETUP_FAILED` / `INTEGRITY_FAILURE` として
実行しない (古い・改変されたバイナリの暗黙使用を防ぐ)。

## 4. 状態の分類

`run.sh` は各ツールについて以下を区別し、`summary.tsv` / `summary.json` に記録する。
`PASS` 以外を `PASS` として扱わない。

| 状態 | 意味 |
| --- | --- |
| PASS | 完全な検証が成立し、規約違反なし |
| PASS_WORKTREE_ONLY | working tree 検証のみ成功。base 差分・trusted 契約の検証は未完了。PASS ではない |
| VIOLATION | 規約違反あり |
| INCOMPLETE_SCOPE | 対象の一部しか検証できていない。PASS ではない |
| APPROVAL_REQUIRED | quality-scope が承認を要求している (変更量・範囲・収束証拠)。PASS ではない |
| ERROR | 設定・解析・実行エラー、または機械可読結果が不正・不明 |
| SETUP_REQUIRED | 未セットアップ、または導入済み SHA が lock と不一致 |
| SETUP_FAILED | 直近のセットアップが失敗し、以前の成果物は保持されているが無効 |
| INTEGRITY_FAILURE | stamp・バイナリハッシュ・ソース SHA の不整合 |
| TOOL_FAILURE | バイナリ実行失敗 (クラッシュ・不正な引数など) |
| UNSUPPORTED | 固定リビジョンに利用可能な CLI/契約がない |
| NO_TARGET | 検証対象がない (quality-scope の base 未指定を含む) |

終了コードの集約: インフラ/ツール失敗 `3` > エラー `2` > 違反 `1` > 未対応/対象なし `4` > 成功 `0`。
`PASS_WORKTREE_ONLY` は `0`。`QUALITY-SCOPE` の `APPROVAL_REQUIRED` は違反クラスとして扱う。

空文字のツール指定や、選択が 1 件にも一致しない実行は `CONFIG_ERROR` (exit 2) とし、
何も実行せずに成功を返さない。

## 5. quality-scope の base

`quality-scope check --base REV --head REV` は比較対象を要求する。
`--base` がない実行では `NO_TARGET` (`base-required`) とし、PASS にしない。
CI ではイベントの base SHA を渡す。初回 push や force push で base が null SHA の場合は
`--base-unavailable` として理由を記録する。

## 6. 契約の更新

- `architecture.contract.json`: レイヤー追加時は `docs/architecture.md` と同時に更新する。
- `documentation.contract.json`: 保護パスを緩める変更は独立レビューで確認する。
- `knowledge-contract.toml`: 使用する kind のみ宣言する。
- `quality-scope.toml`: 予算の引き上げは理由と Issue を記録する。

## 7. pin の更新手順

1. upstream の対象 main を取得し、CI が成功していることを確認する。
2. `analyzers.lock` の完全 SHA・バイナリ・パッケージを更新する。
3. `docs/analyzers.md` の SHA 表を更新する。
4. `tools/analyzers/setup.sh` を実行し、`run.sh --versions` で検証する。
5. `run.sh --all --base origin/main` を実行し、結果を記録する。
6. 理由と結果を Issue/PR に書く。

アナライザー側のリポジトリは無断で変更しない。不足機能・不具合はこのリポジトリに記録し、
改善 Issue 候補として Owner に提示する。

## 8. Phase 0 の実行結果 (Round 2)

2026-12-19、base `origin/main` (`0d048598c87bcab8d8d7fe40249e6f581f966a91`) に対して実行:

| ツール | 状態 | 診断/未解決 | 備考 |
| --- | --- | --- | --- |
| architecture-analyzer-rs | PASS | diagnostics 6 / UNRESOLVED 6 | すべて `#[cfg(test)]` モジュール。未解析範囲は適合の証明ではない |
| documentation-analyzer-rs | PASS_WORKTREE_ONLY | - | base に契約がない bootstrap。PASS ではない |
| knowledge-base-rs | PASS | 0 | 16 entries |
| quality-scope-analyzer-rs | PASS | 0 | HEAD はコミット後に記録 |

レポートは `target/analyzer-reports/summary.tsv` / `summary.json` に保存される。
未実行のアナライザーを PASS と書かない。

解析結果は実行時 HEAD に紐づく。この記録を更新するコミット自体が次の HEAD になるため、
更新後の最終 HEAD での結果は PR コメントにも記録する。`target/` は git 管理外であり、
恒久的な証跡は本文書と PR コメントに残す。

`quality-scope.toml` の `approval` / `convergence.require_approval` は、Owner のマージ承認の
代替ではない。Phase 0 では `converge` を使わず `check` のみを実行するため `false` とし、
マージ承認は PR レビューで別途行う。

### 初回導入時の protected path

`documentation.contract.json` の `protected.paths` は、base に契約がない初回導入では
DOC206 (protected path modified without trusted-contract verification) を避けられないため、
Phase 0 では `LICENSE` のみを保護する。契約ファイル自体の保護は、契約が main に存在する
状態になった後のフォローアップ Issue #3 で追加する。これは保護範囲の意図的な段階導入であり、
保護を恒久的に外すものではない。


## 9. 正式品質ゲート (Issue #3)

### 9.1 CI 構成

- Workflow: `Analyzers`
- Job / Required Check 名: **`Analyzers`**
- トリガー: `pull_request` (opened/synchronize/reopened)、`main` への push、`workflow_dispatch`
- `continue-on-error` と `|| true` は使用しない。
- 4 種のうち 1 つでも失敗・異常終了・未実行・結果不正ならジョブを失敗させる。
- `run.sh` の集約終了コード: 0 成功、1 違反、2 設定/解析エラー、3 セットアップ/実行失敗、4 未対応/対象なし。
- `PASS_WORKTREE_ONLY` は PASS ではない。
- `NO_TARGET` / `UNSUPPORTED` は理由を記録し、成功扱いにしない。

### 9.2 証跡 SHA

`target/analyzer-reports/context.txt` に以下を記録する (artifact として保存)。

- `event`
- `checked_out_sha` (実際に checkout された SHA)
- `github_sha`
- `pr_head_sha` / `pr_base_sha`
- `analyzers_lock_sha256`

PR の Required Check は GitHub が生成する merge commit に対して実行される。
Owner が承認するのは PR HEAD SHA であり、両者は同一ではない。
品質レポートは実際に checkout された SHA (`checked_out_sha`) に紐づけ、PR HEAD・merge SHA・main SHA を混同しない。
過去 HEAD の PASS を現在 HEAD の PASS として再利用しない。

### 9.3 UNRESOLVED ベースライン

- 正本: `tools/analyzers/architecture-baseline.json`
- 比較: `tools/analyzers/architecture_baseline.py`
- 単純な件数比較ではなく、`rule_id|package|module|file|message|precision` のマルチセットで比較する。
- 新規または増加した UNRESOLVED はゲートを失敗させる。
- 解消された古いエントリは `STALE` として表示する (自動削除しない)。
- ベースラインの更新は明示的な `--update` 実行とレビューを必要とする。CI は自動更新しない。
- 実際の規約違反をベースラインに入れて隠蔽しない。
- 新規ベースライン項目の採用は Owner 裁定を要する。

現在のベースラインは 40 件で、cfg-gated テスト項目と re-export cycle 警告を含む。
`UNRESOLVED` は「適合確認済み」ではない。

今回の +6 件 (ZMD 1 / CHD 4 / CLI 1) は AA-RS-008 の cfg 解析限界による UNRESOLVED であり、実際のアーキテクチャ違反の証拠ではない。
対象は `crates/opendumper-app/src/zmd.rs` (`#[cfg(test)]`)、`crates/opendumper-platform-linux/src/chd.rs` (`is_executable_file` 内の `#[cfg(unix)]` / `#[cfg(not(unix))]` 分岐、`#[cfg(test)]` モジュール、`#[cfg(unix)]` テスト)、`crates/opendumper-cli/src/commands.rs` (`#[cfg(test)]`)。
pinned architecture-analyzer-rs `check` は format/strict/manifest-path/contract のみを受け付け、cfg/feature 指定オプションがない (wrapper も渡さない)。
同一公式コマンド・同一 pinned ツール/設定で base `e998c13b9d45565a93235e242c0e7bf5c790d3e6` は 34 件 PASS、candidate `5a37757f296af42030ac8ea379b1745a4ff92231` は 40 件 (上記 6 件の増分のみ) だった。
これは適合証明ではなく、今回差分由来の当該 6 件以外の診断を吸収したものではない。更新後の正式 analyzer 実行はコミット後に supervisor が行う。

### 9.3.1 アナライザー側のベースライン機能

architecture-analyzer-rs の pinned revision は baseline モデルを持つが、`check` CLI はベースライン
ファイルを読まない (upstream `docs/known-limitations.md`)。そのため本リポジトリの
`architecture_baseline.py` で比較する。upstream が CLI 対応した時点で置き換えを検討する。

### 9.4 Branch protection 設定 (適用済み)

2026-12-20: `main` の branch protection を適用済み (Owner 承認)。設定は API で確認済み:
PR 必須、strict、Required Checks 5 件 (app_id 15368 = github-actions)、管理者 bypass 無効、
force push / branch deletion 無効、必須レビュー承認 0、未解決会話の解決必須。
適用前は保護なし・ruleset なしだった。証跡はリポジトリ外に保存している。

追加を提案する Required Checks:

- `Rust (fmt, clippy, test, build)`
- `MSRV (1.88)`
- `cargo deny (licenses, bans, sources)`
- `cargo audit (known vulnerabilities)`
- `Analyzers`

適用は Owner の個別承認後に行う。新規チェックが main で正常に実行されることを確認する前に登録しない。

----
