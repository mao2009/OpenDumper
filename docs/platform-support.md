# プラットフォーム対応方針

- 状態: 方針 (Issue #60, CR-09)。実装は Linux x86_64 のみ。
- 原則: **Linux First / AI First / MCP First / Cross-platform by Design**。
- Linux First は Linux Only を意味しない。ただし、対応予定を対応済みと表現しない。

## 1. 現在の正式対応範囲

| 項目 | 状態 |
| --- | --- |
| OS | Linux |
| CPU | x86_64 |
| libc | glibc 2.39 以上 (ビルド済みバイナリ) |
| インストーラー | Linux x86_64 のみ |
| 実媒体検証 | Zorin OS 18.2 x86_64、光学ドライブ 1 台 |

これ以外は未対応であり、未検証である。

## 2. 将来の対応候補 (未対応・未検証・期限なし)

| 対象 | 状態 | 主な調査事項 |
| --- | --- | --- |
| Linux ARM64 | バックログ | 光学ドライブ接続、クロスビルド、配布アセット |
| Linux musl | バックログ | cdrdao 連携、静的リンク、配布アセット |
| Windows WSL2 | バックログ | 下記 §3 |
| Windows ネイティブ | バックログ | SPTI / IOCTL、cdrdao の代替、ドライブ権限 |
| macOS | バックログ | IOKit、ドライブ権限、cdrdao の入手方法 |

対応順序・バックエンド・配布方式は調査と Owner の裁定による。ロードマップ上の記載は
約束ではない。

## 3. WSL2 の評価分離

WSL2 は次の 2 つを別々に評価する。片方の成功で他方を対応済みとしない。

1. **ファイル変換・解析機能**: 既存のダンプイメージ (TOC/BIN, CUE/BIN) の `inspect`、
   プラットフォーム識別、変換など。Linux バイナリが動くかとは別に、Windows 側の
   パス変換・改行・大文字小文字・ファイルロックを確認する。
2. **物理光学ドライブアクセス**: WSL2 から USB 光学ドライブや内蔵 SATA ドライブを
   見せる方法、RAW セクター読み取り、サブチャネル取得、排他制御、ドライブ権限を確認する。
   実媒体での検証なしに対応を宣言しない。

## 4. アーキテクチャ分離

- 共通処理は `opendumper-core` と `opendumper-app` に置き、OS API へ依存させない。
- OS 固有の光学ドライブ操作は `opendumper-platform-<os>` に閉じる。
- CLI / MCP / 将来の GUI は Application API のアダプタとし、プラットフォーム固有処理を
  重複実装しない。
- インストーラーも同様に、共通部分 (検証・展開・配置) と OS 固有部分 (ロック、バイナリ形式、
  パッケージマネージャー案内) を分ける。現在のロックは Linux の `flock` を使っており、
  他 OS では別の排他機構が必要になる。

## 5. 配布候補 (将来)

| 対象 | 候補 |
| --- | --- |
| Linux | GitHub Releases、AM、AppMan、Topgrade 連携、AUR、deb / rpm、crates.io、cargo-binstall、Homebrew for Linux |
| Windows | WinGet、Scoop、WSL2 向けの Linux 手順 |
| macOS | Homebrew |

外部サービスへの登録・公開は Owner の明示承認なしに行わない。現時点の後続管理は #62。

## 6. 誠実性のルール

- 未対応の OS・アーキテクチャ・ドライブ経路を対応済みと表示しない。
- 実媒体検証のない WSL2 / Windows / macOS 対応を宣言しない。
- glibc 2.39 制約など、既知の制約をマルチプラットフォーム化の説明で隠さない。
- 対応プラットフォームを増やす場合も、既存の Linux x86_64 の品質ゲートを弱めない。
