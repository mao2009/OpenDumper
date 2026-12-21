---
title: "コントリビューション"
description: "OpenDumper のビルド、テスト、変更の提出方法。必須チェックとレビューのルールを含む。"
---

小さく、根拠があり、Issue に紐づくコントリビューションを歓迎します。根拠のない大きな変更は
推奨しません。

## 始める前に

1. 受け入れ条件が明確な Issue を作成するか、担当を表明してください。
2. **その Issue 用のブランチを 1 つ**作成してください。
3. 変更は範囲内に収め、無関係なリファクタリングを混ぜないでください。
4. ローカルのチェックを実行してください。
5. 検証したことと検証していないことを明記した Draft PR を作成してください。
6. 独立したレビューと Owner の承認を待ってください。マージはしないでください。

AI と人間のコントリビューターに共通するリポジトリ全体のルールは
[AGENTS.md](https://github.com/mao2009/OpenDumper/blob/main/AGENTS.md) (英語) にあります。一般的な
ワークフローは
[CONTRIBUTING.md](https://github.com/mao2009/OpenDumper/blob/main/CONTRIBUTING.md) (英語) にあります。

## 開発環境

| 要件 | 補足 |
| --- | --- |
| Linux | 主な開発プラットフォーム。 |
| Rust 1.88 以上 | MSRV、Rust Edition 2024。 |
| Git | - |
| cdrdao | ビルドとテストには任意。実際の吸い出しや明示的な統合テストにのみ必要。 |

cdrdao、chdman、redumper などの外部ツールは、プロジェクトのビルドやテストに決して必要ありません。

```sh
cargo build --workspace --locked
cargo test --workspace --locked
```

## 必須チェック

PR を作成する前に以下を実行してください。

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
tools/analyzers/run.sh --all --format json --base origin/main
```

| ゲート | コマンド | 失敗時 |
| --- | --- | --- |
| フォーマット | `cargo fmt --all -- --check` | ブロック |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` | ブロック |
| テスト | `cargo test --workspace` | ブロック |
| ビルド | `cargo build --workspace --locked` | ブロック |
| アナライザー | `tools/analyzers/run.sh --all --format json --base origin/main` | 必須チェック。失敗を隠さないこと |
| 依存ライセンス | `cargo deny check` | ブロック |
| 既知の脆弱性 | `cargo audit` | ブロック、または明示的な例外の記録 |
| 独立レビュー | 別の読み取り専用セッション | ブロック |

アナライザーの設定は
[docs/analyzers.md](https://github.com/mao2009/OpenDumper/blob/main/docs/analyzers.md) (英語) に
あります。リントをまとめて無効化したり、テストを削除したり、ゲートを弱めたり、
`|| true` / `continue-on-error` で失敗を隠したりしないでください。

## ウェブサイトのチェック

ウェブサイトは `website/` 配下の独立した Astro/Starlight プロジェクトです。

```sh
cd website
pnpm install
pnpm build
pnpm check:links
pnpm check:i18n
pnpm check:machine
```

`pnpm generate` は CLI と MCP のリファレンスページを実装と設計文書から再生成し、
`pnpm verify:docs` はそのずれがあれば失敗します。詳しくは
[website/README.md](https://github.com/mao2009/OpenDumper/blob/main/website/README.md) (英語) を
参照してください。

## Pull Request の内容

- 紐づく Issue と目的。
- 挙動の変更と影響するインターフェース (CLI、MCP、ライブラリ)。
- 実際に行った検証と、そのコマンド・結果。
- 既知の制限と未検証の領域。
- まだ必要な Owner の判断。

## レビューとマージのルール

- PR を準備完了とみなす前に、**独立した読み取り専用レビュー**が必要です。
- 実装者が自分の変更の独立レビューを行うことはありません。
- **マージには Owner の承認が必要です。** エージェントがデフォルトブランチへマージすることは
  ありません。
- Draft を ready にする前に、必須 CI チェックが最終 HEAD で成功している必要があります。

## コミットメッセージ

命令形の分かりやすいメッセージを使い、プロジェクトの慣習が求める場合は Issue を参照してください。

## ライセンス

Issue に別段の記載がない限り、コントリビューションはリポジトリの MIT ライセンスの下で受け入れます。
