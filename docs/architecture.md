# OpenDumper アーキテクチャ設計

- 文書状態: Phase 0 提案 (Owner 裁定待ちの項目を含む)
- 更新日: 2026-12-19

## 1. 設計原則

1. **一つの Application API**: CLI・MCP・将来の GUI は同じユースケースを呼ぶ。
2. **依存方向は内側へ**: ドメインは OS・デバイス・CLI・MCP・GUI を知らない。
3. **OS 固有処理の隔離**: Linux/Windows/macOS の違いはプラットフォームクレートに閉じる。
4. **根拠のない抽象化をしない**: 必要が実証された時点でクレートや trait を増やす。
5. **失敗を隠さない**: 取得できなかった能力・データ・品質は構造化して返す。

## 2. 論理構成

| 論理コンポーネント | 責務 | Phase 0 の実体 |
| --- | --- | --- |
| CLI | 引数解析、人間/JSON 表示、終了コード | `opendumper-cli` |
| MCP Server | MCP transport、ツールスキーマ、進捗/キャンセル | 未実装 (Phase 1) |
| GUI (将来) | 表示のみ。共通 API を利用 | 未決定 |
| Application API | ユースケース、ジョブ管理、ポート定義 | `opendumper-app` |
| Job Management | ジョブ ID、状態、進捗、キャンセル、再開 | Phase 1 |
| Core Domain | 媒体・トラック・品質・エラーの値オブジェクトと不変条件 | `opendumper-core` |
| Device Abstraction | ドライブ列挙・能力取得・読み取りのポート | `opendumper-app::ports` |
| OS-specific Device Backend | Linux のデバイス実装 | `opendumper-platform-linux` |
| Optical Disc Reading Backend | SCSI/MMC 読み取り戦略 | Phase 2 |
| External Tool Backend | chdman 等の隔離実行 | Phase 3 |
| Image Format Backend | BIN/CUE, CHD, ISO 等 | Phase 2-3 |
| Verification Engine | ハッシュ、DAT 照合、品質判定 | Phase 3 |
| Archive Management | 出力先、上書き防止、中断/再開 | Phase 2-3 |
| Configuration | 設定ファイルと環境変数 | Phase 1 |
| Structured Logging | 人間ログと機械可読イベント | Phase 1 |

## 3. Crate 構成 (Phase 0)

```text
opendumper-core             ドメインのみ。OS/CLI/MCP 依存なし。
opendumper-app              Application API とポート。OS I/O なし。
opendumper-platform-linux   Linux デバイスバックエンド。app のポートを実装。
opendumper-cli              CLI。app/core/platform を組み立てる。
```

依存方向:

```text
core  <-  app  <-  platform-linux
  ^        ^             ^
  |        |             |
  +--------+------ cli --+
```

禁止:

- `core` → `app` / `platform-*` / `cli` / `mcp` / GUI
- `app` → `platform-*` / `cli` / `mcp` / GUI
- `platform-*` → `cli` / `mcp` / GUI
- 循環依存

これは `architecture.contract.json` で機械的に検証する。
契約の interface レイヤーにはパッケージ名 `opendumper-cli` と、そのバイナリターゲット名
`opendumper` の両方を列挙する。アナライザーはターゲット名でモジュールを解決するため、
ターゲット名を省略すると未分類になる。

### クレートを増やす条件

以下が実際に必要になった時点で分割する (ADR-0002)。

- MCP 実装開始時: `opendumper-mcp` (app のみに依存)
- Windows/macOS 対応時: `opendumper-platform-windows` 等
- 出力形式が複数実装された時: 形式バックエンドの分割を再評価
- 実機依存の統合テストが増えた時: テスト支援クレート

## 4. 主要フロー

### 4.1 ドライブ列挙 (`drives`)

```text
CLI -> AppService::drives() -> DriveEnumerator port
    -> LinuxDriveEnumerator (/dev/sr*, sysfs identity)
    -> Vec<DriveInfo> -> CLI 表示
```

OS 固有コードは `opendumper-platform-linux` のみに存在する。
列挙できない場合は空リストではなくエラーを返す (権限・I/O 障害を隠さない)。

### 4.2 診断 (`doctor`)

`AppService::doctor()` は実チェックと未実装チェックを区別する。
Phase 0 ではドライブ列挙のみ実行し、デバイス読み取りと MCP は `SKIP` と明示する。

### 4.3 吸い出し (Phase 2 以降、未実装)

想定:

```text
CLI/MCP -> Application API (DumpUseCase)
        -> DriveService (能力検出, 排他制御)
        -> ReadStrategy (C2/サブチャンネル/速度/リトライ)
        -> ImageWriter (BIN/CUE, CHD, ...)
        -> QualityEvaluator -> JobReport
```

吸い出しエンジンと出力形式は分離する (ADR-0003)。

## 5. ジョブモデル (提案)

| 項目 | 内容 |
| --- | --- |
| `job_id` | UUID 等の一意 ID。ディレクトリ名に直接使わない。 |
| 状態 | `queued` / `running` / `cancelling` / `cancelled` / `completed` / `failed` / `interrupted` |
| 進捗 | フェーズ、処理セクタ、総セクタ、速度、エラー数、経過時間 |
| 成果物 | 出力パス、ハッシュ、品質レポート、ログ |
| 再開情報 | 入力媒体指紋、設定、完了範囲、読み取り戦略の版 |
| 排他 | 同一デバイスの同時ジョブを拒否 |

ジョブ ID やパスは信頼できない入力として検証する。
既存ファイルの上書きは明示許可がある場合のみ行う (SAFE-002)。

## 6. 品質モデル

`opendumper-core::quality` に状態と根拠を置く。
`VERIFIED` は媒体全体の外部参照一致を要求し、`CONSISTENT` は外部参照なしの相互一致に留める。
判定条件は OD-012 で確定する。

## 7. エラーと終了コード

`opendumper-core::error::ErrorCode` が安定した分類を持つ。
Phase 0 CLI の対応 (提案):

| ErrorCode | exit |
| --- | --- |
| 成功 | 0 |
| `INTERNAL` | 1 |
| `INVALID_ARGUMENT` | 2 |
| `UNSUPPORTED`, `NOT_IMPLEMENTED` | 3 |
| `DEVICE_UNAVAILABLE`, `PERMISSION_DENIED`, `IO` | 4 |

MCP では同じコードを構造化エラーとして返し、CLI の数値終了コードに依存しない。

## 8. MCP 配置

MCP は Application API のアダプタであり、Core やデバイスへ直接依存しない。
プロトコル出力 (stdout) とログ (stderr) を分離する。
詳細は `docs/mcp.md`。

## 9. 設定・ログ

- 設定は明示的に渡す。`std::env::set_var` は禁止 (architecture contract)。
- ログは `tracing` 候補。Phase 0 では未導入。
- パスは `Path` で扱い、文字列連結で組み立てない。

## 10. 未決事項

- Workspace 構成の正式承認 (OD-009)
- MCP transport (OD-008)
- 初期吸い出しバックエンド (OD-004)
- CHD 実装方式 (OD-006)
- 品質状態の正式定義 (OD-012)
- プラットフォームクレート分割の時期 (OD-009)

一覧は `docs/open-questions.md`。
