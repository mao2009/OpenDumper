# 配布・リリース戦略

- 状態: Phase 0 提案。リリースは存在しない。
- 制約: パッケージ公開・レジストリ登録・アカウント作成は Owner の別途承認なしに行わない。

## 1. 正式な配布形態

| 形態 | 形式 | 方針 |
| --- | --- | --- |
| ポータブル版 | `tar.gz` (Linux), 将来 `zip` | 展開して任意ディレクトリで実行。相対パス解決。 |
| インストール版 | `deb`, `rpm`, 将来の各 OS 形式 | システム統合、man page、補完。 |
| ソース | GitHub Releases / crates.io (承認後) | `cargo install` 可能にする。 |

単一バイナリ化は必須ではない。必要な共有ライブラリや外部ツールの同梱は許容するが、
ライセンスと再配布条件を満たす場合に限る。

## 2. ポータブル版の構成 (提案)

```text
opendumper-<version>-<target>/
  bin/opendumper
  share/doc/opendumper/README.md
  share/doc/opendumper/LICENSE
  share/doc/opendumper/THIRD-PARTY-NOTICES
  share/man/man1/opendumper.1        (将来)
  completions/                      (将来)
```

- 実行ファイルは相対パスで同梱物を探せるようにする。
- 設定・キャッシュは既定でポータブルディレクトリ内を使えるようにし、
  `XDG_*` を尊重するオプションも設ける (OD-013)。
- GPL の外部ツール (cdrdao, chdman 等) は同梱しないことを既定とする。
  同梱する場合は別ディレクトリ・別ライセンス通知とし、Owner の承認を要する。

## 3. リリースチャンネル

| チャンネル | 目的 | 品質基準 |
| --- | --- | --- |
| Nightly | 開発ビルド | CI 成功。実機保証なし。 |
| Preview | 次期機能の試用 | 必須 CI + 既知の制限一覧。 |
| Stable | 正式版 | 必須 CI + 独立レビュー + 実機検証 (OD-015) + SBOM |

- バージョンは SemVer を基本とする。初期は `0.x`。
- 変更履歴 (CHANGELOG) をリリースごとに維持する。

## 4. リリース成果物

- バイナリ (対象ターゲット別)
- `SHA256SUMS` と署名 (可能なら)
- SBOM (CycloneDX)
- ライセンス通知 (`LICENSE`, `THIRD-PARTY-NOTICES`)
- ビルド情報 (コミット SHA、Rust バージョン、ターゲット)
- 対応 OS / CPU アーキテクチャ表
- ポータブル版とインストール版

## 5. 配布経路 (調査候補)

| 経路 | 状態 | 条件 |
| --- | --- | --- |
| GitHub Releases | 有力 | リポジトリは既存。 |
| crates.io | 有力 | パッケージ名の空き確認が必要。Owner 承認必須。 |
| MCP Registry | 調査 | 登録要件・名前空間を確認。Owner 承認必須。 |
| AUR | 将来 | パッケージ名・メンテナ確認。 |
| Fedora COPR | 将来 | アカウントと spec が必要。 |
| Ubuntu PPA | 将来 | Launchpad アカウント。 |
| APT リポジトリ | 将来 | 署名鍵とホスティング。 |
| Homebrew / WinGet | 将来 | macOS/Windows 対応後。 |
| ディストリ公式 | 長期目標 | パッケージング規約に従う。 |

**パッケージ名の空き状況は未調査**。`opendumper` の crates.io / AUR / COPR 等での可用性を確認する必要がある。

## 6. リリースチェックリスト (ドラフト)

1. `main` の対象 SHA が CI と独立レビューを通過している。
2. 実機検証の結果と未検証範囲が記録されている。
3. `cargo deny` / `cargo audit` が成功、または例外が明示されている。
4. SBOM とライセンス通知を生成した。
5. ポータブル版をクリーンなディレクトリで展開し、相対パスで動作確認した。
6. `deb`/`rpm` をクリーンなコンテナでインストール・アンインストールした。
7. チェックサムを生成・検証した。
8. Owner が承認した。

## 7. 未決事項

- 同梱範囲 (OD-013)
- 初期 CPU アーキテクチャ (OD-014)
- リリース署名方式
- crates.io パッケージ名
- MCP Registry 登録の是非
