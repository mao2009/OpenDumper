# 開発ロードマップ

- 状態: Phase 0 Round 3 (2026-12-19) の Owner 方針変更を反映
- 方針: **MVP 完成と実用化を最優先** (PRD-013, OD-018)
- 原則: Reuse First (PRD-011)。既存 OSS を組み合わせ、独自の吸い出しエンジンを作らない。
- 進捗評価: 基盤の完成度やテスト件数ではなく、**利用者が実際にできること**で評価する。

## 1. 現在地

- Phase 0: 完了 (PR #2 統合済み)。
- Phase 1 基盤: #5 (Application API), #6 (能力モデル), #7 (Mock backend), #8 (外部プロセス), #19 (cdrdao) 統合済み。
- #26 プラットフォーム識別: 統合済み。PC Engine CD-ROM² と PS1 の実媒体を識別済み。
- #3 Analyzer 必須化: 完了。branch protection 適用済み。
- 実媒体の基本吸い出し・識別・基本エミュレーター受入は到達済み (PCE Mixed Mode、PS1 DATA のみ)。
- PS1 実媒体は DATA のみ検証済み（**CD-DA 混在は未検証**）。C2・オフセット・Redump は未実装または Owner 裁定による延期。

## 2. 優先順位

### Priority 0: 最初の実用的な吸い出し

最初の目標: **1 種類の対応媒体を、既存 OSS (cdrdao) を使って正常に吸い出せること。**

- cdrdao の検出 (実行ファイル、バージョン)。
- ドライブの指定。
- 既存 CLI からの吸い出し実行。
- 進捗・終了状態の取得。
- 成果物の保存 (作業ディレクトリ → 検証 → 上書きなし確定)。
- 最低限の成果物検証 (TOC/トラック数/サイズ/ハッシュ)。
- 失敗時の診断 (構造化エラー、stderr ログ)。

関連 Issue: #8 (外部プロセス管理)、新規 cdrdao 統合 Issue、#10 (CLI dump)、
#12 (最小診断)、#4 (実媒体検証。Owner の対象指定が必要)。

### Priority 1: バックエンド拡張

- Aaru 連携。
- Redumper 連携。
- 対応媒体とドライブ能力に応じたバックエンド選択。

関連 Issue: #4 (比較), #6 (能力モデル・完了)。

### Priority 2: 変換

- chdman 連携。
- 既存形式から CHD への変換。
- 公式ツールとの相互運用確認。

関連 Issue: #13。

### Priority 3: CLI の実用化

- `dump`, `verify`, `convert`, `doctor`, `drives`。
- 必要最低限のジョブ状態・構造化診断。

関連 Issue: #10, #12, #9 (最小部分のみ)。

### Priority 4: MCP

- 実用化済み Application API の公開。
- CLI と同じ機能の再利用。
- 安全な引数検証。
- 必要最低限の MCP stdio 実装。

関連 Issue: #11。

### Priority 5: 品質改善

- 高度なジョブ管理、永続化。
- 詳細な構造化診断。
- Analyzer ルール拡張（required check 化は MVP）。
- 高度なファイルシステム安全対策。
- 実利用で確認された問題の改善。

関連 Issue: #3, #9 (高度部分), #14。
必須安全要件 (データ破壊防止、上書き防止、任意コマンド非公開) は後回しにしない。

## 2.1 MVP スコープ (Owner 確定 2026-12-19)

### MVP 必須

- Linux CLI
- cdrdao による実媒体吸い出し
- BIN/TOC 出力
- 成果物の基本構造検証
- 異常終了時の安全性
- 再吸い出しによる再現性確認
- プラットフォーム識別
- Analyzer required check 化 (#3)
- 品質状態・既知制約の明示
- 利用手順および受入条件の整備

### Phase 2 以降

- ドライブ固有の音声読み取りオフセット自動検出・補正 (#24)
- C2 エラー検出
- Redump DAT 照合
- AccurateRip 照合
- Aaru/Redumper 比較・対応
- CHD 変換
- 高度な TOC 文法対応

### 将来拡張

- GUI
- Windows/macOS 対応
- MCP
- 音楽 CD リッピング
- DVD リッピング

`READ_COMPLETE` と `VERIFIED` は厳密に区別する。
高精度吸い出し機能は MVP 完成条件から分離するが、データ破壊防止などの必須安全要件は後回しにしない。

## 3. クリティカルパス

1. PR #18 の最小修正とマージ承認。
2. cdrdao バックエンド統合 Issue の実装。
   - 実行ファイル検出・バージョン確認
   - 引数配列の生成 (シェルなし)
   - 作業ディレクトリと成果物確定
   - TOC/BIN/CUE の検証
   - 進捗とエラーの構造化
3. CLI `dump` の最小実装 (#10 の一部)。
4. Owner 指定の実媒体で最初の吸い出し検証 (#4)。
5. 1 媒体の成功を確認して MVP と宣言する。
6. 媒体のプラットフォームを識別し、利用手順と受入条件を整備する。
7. Analyzer required check 化 (#3) を完了する。

#9 の全面的なジョブ管理基盤は、最初の吸い出しの前提にしない。
同期実行 + 既存の `JobState` / `QualityState` 型で開始し、必要になった時点で拡張する。

## 4. ガントチャート (目安)

```mermaid
gantt
    title OpenDumper MVP critical path (dates are estimates)
    dateFormat  YYYY-MM-DD
    axisFormat  %m-%d
    section Process foundation
    PR #18 minimal fixes            :active, p18, 2026-12-19, 2d
    Owner merge approval            :crit, p18m, after p18, 1d
    section First dump
    cdrdao backend integration      :crit, cd, after p18m, 5d
    Minimal dump CLI                :crit, cli, after cd, 3d
    Real media validation           :crit, rm, after cli, 3d
    MVP first dump                  :milestone, m1, after rm, 0d
    section Later
    CHD conversion                  :chd, after m1, 5d
    MCP stdio                       :mcp, after chd, 5d
```

- 実媒体検証は Owner が媒体・ドライブ・出力先を指定するまで開始できない。
- 上記の日数は約束ではなく、依存関係を示すための目安。

## 5. 削減・延期するスコープ

最初の吸い出しまでに以下を前提にしない。

- 高度なジョブ管理・永続化 (#9)
- MCP サーバー (#11)
- CHD 変換 (#13)
- Aaru / Redumper の統合
- Analyzer のルール拡張 (#3)。required check 化は MVP
- 完全な TOCTOU 対策、cgroup、独自サンドボックス
- GUI、Windows/macOS
- 新しい抽象化・汎用フレームワーク

既存 Issue は削除・クローズしない。優先順位と依存関係を更新する。

## 6. 実媒体トラック

Owner 指定後に実施する。

- PC Engine CD-ROM² / Super CD-ROM²
- PlayStation CD-ROM
- Mixed Mode CD、Audio Track
- INDEX 00/01、pregap、2352 生セクタ
- サブチャンネル、音声オフセット、C2
- 複数回読みの一致
- ドライブ互換性
- 中断・異常終了時の挙動

比較対象: cdrdao (主)、Redumper、Aaru (任意)。
許可がない間は `BLOCKED_OWNER_PERMISSION` と明記し、未検証を成功として扱わない。

2026-12-19: 基本 cdrdao 吸い出しは実媒体で成功し、2 回の読み取りが一致した
(媒体種別 UNKNOWN、`READ_COMPLETE` / `REAL_MEDIA_VERIFIED` は基本機能のみ)。
2026-12-20: プラットフォーム識別 (PC Engine CD-ROM² / PS1) とエミュレーターでの起動・基本操作・音声再生を確認。PS1 の CD-DA 混在、C2、オフセット、Redump 照合、バックエンド比較、複数ドライブは未実施。

## 7. Issue と優先度の対応

| 優先度 | Issue | 扱い |
| --- | --- | --- |
| P0 | #8 | 外部プロセス管理 (PR #18) |
| P0 | 新規 cdrdao 統合 Issue | 最初の吸い出し |
| P0 | #10 | CLI dump の最小部分 |
| P0 | #12 | 最小の構造化診断 |
| P0 | #4 | 実媒体検証 (Owner 指定待ち) |
| P1 | #4 | バックエンド比較 |
| P2 | #13 | chdman 相互運用 |
| P3 | #9 | ジョブ管理 (最小部分のみ先行可) |
| P4 | #11 | MCP |
| P5 | #3, #14 | Analyzer ルール拡張、文書整合性（required check 化は MVP） |

## 8. 完了条件 (MVP)

- 1 種類の対応媒体を cdrdao で吸い出せる。
- 成果物が検証され、既存データを上書きしない。
- 失敗時に構造化された診断が出る。
- 実媒体の結果が記録され、合成テストと区別されている。
- CLI から操作できる。
- MCP・CHD・複数バックエンドは MVP 後に追加する。
