# OpenDumper アーキテクチャ設計

- 文書状態: Phase 0 設計 (OD-001〜OD-017 は Owner 裁定済み)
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
| Optical Disc Reading Backend | 既存ツール/ライブラリの統合と能力判定 | Phase 2 |
| External Tool Backend | cdrdao/Aaru/Redumper/chdman 等の隔離実行と監視 | Phase 1-3 |
| Image Format Backend | BIN/CUE, CHD, ISO 等 | Phase 2-3 |
| Verification Engine | ハッシュ、DAT 照合、品質判定 | Phase 3 |
| Archive Management | 出力先、上書き防止、中断/再開 | Phase 2-3 |
| Configuration | 設定ファイルと環境変数 | Phase 1 |
| Structured Logging | 人間ログと機械可読イベント | Phase 1 |

## 3. Crate 構成 (Phase 0)

```text
opendumper-core             ドメインのみ。OS/CLI/MCP 依存なし。
opendumper-app              Application API とポート。OS 固有のデバイス I/O なし。移植可能な std::fs によるパス検証は許容。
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
契約の interface レイヤーにはバイナリターゲット名 `opendumper` を列挙する。
パッケージ名は `opendumper-cli` だが、アナライザーはターゲット名でモジュールを解決するため、
パッケージ名だけでは未分類になる。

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

Reuse First (PRD-011) に基づく想定:

```text
CLI/MCP -> Application API (DumpUseCase)
        -> DriveService (能力検出, 排他制御)
        -> BackendRegistry (cdrdao / Aaru / Redumper / ...)
        -> ExternalProcess (引数配列, timeout, cancel, stderr log)
        -> ArtifactValidator (TOC/CUE/ハッシュ/セクタ数)
        -> QualityEvaluator -> JobReport { job_state, quality }
```

- バックエンドは能力を宣言し、持たない能力を共通 API が保証しない (FR-027, FR-029)。
- 吸い出しと出力形式は分離する (ADR-0003)。
- 既存バックエンドで不足が確認されるまで自前の SCSI/MMC エンジンを作らない
  (PRD-011, ADR-0010)。

### 4.3a Application API 基盤 (Issue #5)

`opendumper-app` の共通 API は、インターフェースに依存しない最小限の型で構成する。

- `API_SCHEMA_VERSION`: 結果契約の版。
- `MediaSummary::from_toc(&Toc)`: 媒体種別、トラック数、データ/音声セクタ数、
  リードアウト、表現できない情報を返す。セクタ数は **TOC のトラック長の合計** であり、
  保存済み・検証済みセクタ数ではない。pregap/INDEX 00 の包含はバックエンド/形式依存で
  未確定であることを limitations に明記する。TOC にない情報を捏造しない。
- `plan_output(&OutputRequest, &OutputPolicy) -> OutputPlan`: 出力パスの事前検証。
  - `OutputPolicy` は Application 側の信頼できる設定から構築し、CLI/MCP の出力パスを
    許可ルートとして採用しない。未設定なら拒否する。
  - 許可ルートは存在・ディレクトリ性を検証し、正規化する。
  - 出力先の親を正規化し、許可ルートとの包含をパスコンポーネント単位で検証する
    (文字列 prefix 比較はしない)。
  - 親のシンボリックリンクは正規化して解決し、許可ルート外へ出る場合は拒否する。
  - リーフのシンボリックリンク (dangling を含む) は常に拒否する。
  - 既存パスは明示的な上書き許可がない限り拒否し、種別の一致を要求する。
  - `OutputPlan` は private フィールドと読み取り専用アクセサーを持ち、`plan_output` 以外
    からは生成できない。上書き方針を保持して後続の書き込み処理へ渡す。
  - ファイルの作成・変更・削除は行わない。スナップショットであり、書き込み時の
    TOCTOU 対策 (Issue #8) を代替しない。
- `AppService::doctor` / `drives`: 既存のドライブ診断・列挙。

バックエンド固有の引数解釈や OS 固有処理はこの層に置かない。
能力モデルは Issue #6、外部プロセス管理は Issue #8、ジョブ管理は Issue #9 で追加する。

### 4.3b 能力モデル (Issue #6)

`opendumper-app::capability` は、以下を **別の型** として扱う。

| 区分 | 型 | 意味 |
| --- | --- | --- |
| A バックエンド能力 | `BackendCapabilities` | 外部ツール自体が提供する機能 |
| B ドライブ能力 | `DriveCapabilities` | 使用する光学ドライブ依存の機能 |
| C 媒体特性 | `MediaCharacteristics` | TOC から確認できた構造。index/pregap/subchannel は取得できるまで `Unknown` |
| D 実行環境 | `EnvironmentCapabilities` | ツールの有無・版、デバイスアクセス、権限 |
| E 実測結果 | `ObservedCapability` | 特定環境で実際に得られた結果 |

- 支持状態は `Supported` / `Unsupported` / `Unknown` / `Conditional`。
- 根拠は公式文書・ソース・ビルド・合成データ・実媒体を区別する。
- `Supported` は根拠を必須とし、`Unknown` / `Conditional` を対応済みとして扱わない。
- `assess()` は必須能力に不足・未確認・条件付きがあれば不成立とする。
- 能力情報は `JobState` や `QualityState` を昇格させない。品質は別途、実測と検証で決める。

能力の宣言は、特定のドライブ・媒体・環境での成功を意味しない。

`opendumper-app::backend` は最小の `Backend` ポートと実行結果
(`RunOutcome`, `ArtifactState`, `BackendRun`) を定義し、`opendumper-app::mock` が
テスト用の決定論的実装を提供する。Mock の成功は実媒体の検証ではない。
SCSI replay は具体的な必要性が確認されるまで実装しない (`docs/testing.md`)。
過剰な型分割を避け、現在の対象 CD 媒体と Phase 1 の利用先に必要な範囲に限定する。

### 4.3c プラットフォーム識別 (Issue #26)

`opendumper-app::identify` は、データトラックの開始位置とモードから必要なセクタのみを読み、
プラットフォームを識別する。cdrdao 固有ではない。

- 結果: `platform`, `media_type`, `status` (IDENTIFIED/UNKNOWN/AMBIGUOUS/UNSUPPORTED),
  `evidence`, `detector_version`。フィールドは private で Serialize のみ。
- 媒体種別とプラットフォームは別の型。
- 識別できなくても吸い出しは成功のまま。識別は `QualityState` を変更しない。
- 署名の根拠:
  - PC Engine: LBA 1 ユーザーデータ offset 0x20 の `PC Engine CD-ROM SYSTEM`
  - PS1: ISO 9660 root の `SYSTEM.CNF;1` と `BOOT ... cdrom:`
- ISO 9660 は PVD・root directory・SYSTEM.CNF の最小読み取りのみ。汎用パーサーではない。
  `opticaldiscs` の導入は CHD 依存等を伴うため、この限定用途では行っていない (OD-010 の範囲で再評価)。
- 読み取りは `ImageSource` 経由で行い、BIN 全体をメモリに載せない。
- `DataTrack` は開始位置に加えて終了状態 (`Confirmed` / `FileEnd` / `Unknown`) を保持する。
  読み取りはトラック境界と BIN 境界の両方で検証する。
  - 後続トラックの境界が確定できる場合は `Confirmed`。
  - 最終トラックでファイル末尾が当該トラックに属すると確定できる場合は `FileEnd`。
  - 後続トラックが存在するが境界を確定できない場合は `Unknown` とし、読み取らない。
  別ファイルのオフセットを同一 BIN の境界として使わない。
- `SYSTEM.CNF` は `key=value` として厳密に解析する。PS1 は `BOOT` が `cdrom:`、
  PS2 は `BOOT2` が `cdrom0:`。`BOOT_INVALID` 等の部分一致は使わず、
  `BOOT` と `BOOT2` の競合は PS1 と断定しない。
- 吸い出し経路では識別を best-effort とする。識別失敗は `UNKNOWN` と limitations に記録し、
  正常な成果物の検証・ハッシュ・確定を妨げない。

### 4.4 外部プロセス管理

外部バックエンドを呼ぶ場合は以下を必須とする。

- 実行ファイルは絶対パスまたは明示的に検証した `PATH` エントリ。
- シェルを介さず `Command` に引数配列を渡す。媒体情報やファイル名を連結しない。
- stdout/stderr を分離し、プロトコル出力とログを混ぜない。
- タイムアウト、協調キャンセル、子プロセスとプロセスグループの終了確認。
- 一時ディレクトリと部分成果物の扱いを決め、既存データを上書きしない。
- ディスク交換検出とドライブ排他制御。
- 出力の検証 (TOC、トラック数、セクタ数、ハッシュ) なしに成功としない。
- バックエンド固有の再開と、ジョブの安全な再実行を区別する。

実装 (Issue #8):

- `opendumper-app::process`: `ExecutablePolicy` (許可リスト・絶対パス・正規化比較) が返す
  `ResolvedExecutable` だけが `CommandSpec` を構築できる、
  `CommandSpec` (シェルなしの引数配列)、`CancelToken`、`ProcessLimits`、
  `ProcessOutput`、`ProcessRunner`、`OutputValidator`、`run_checked`。
  `run_checked` は終了コード 0 だけでは成功とせず、タイムアウト・キャンセル・
  出力上限・検証フックの失敗を拒否する。失敗時も `CheckedProcessError` が出力を保持する。
- `opendumper-platform-linux::process`: `LinuxProcessRunner`。プロセスグループを分離し、
  stdout/stderr を非ブロッキングで並行読み取りし、タイムアウト/キャンセル時にグループへ SIGKILL。
  終了後もグループが消滅するまで確認する (`group_terminated`)。
  `setsid` 等で別セッションへ逃げた子孫がパイプを保持しても、停止フラグで読み取りスレッドを
  有限時間で終了させる。逃げた子孫自体の追跡は残存リスクとする。
- `opendumper-platform-linux::artifact`: 排他的な作業ディレクトリと成果物の確定。
  既存成果物を上書きしない。ファイルは一時ファイル + hard link で原子的に確定する。
  ディレクトリは排他的作成後にコピーし、失敗時は今回作成した分のみ削除する。
  親ディレクトリの差し替えを含む完全な TOCTOU 対策ではなく、残存リスクは Issue #9 で扱う。

### 4.5 ジョブ状態と保存品質

ジョブ状態 (`JobState`) と保存品質 (`QualityState`) は別の型である
(`opendumper-core::job`, `opendumper-core::quality`)。

- `COMPLETED` は「ワーカーが終わった」だけであり、`VERIFIED` ではない。
- `CONSISTENT` は複数読みの一致であり、真正性の保証ではない。
- `VERIFIED` は媒体全体の外部参照一致を要求する。
- `DEGRADED` / `UNKNOWN` は制約を必ず伴う。

CLI JSON/MCP では別フィールドとして返す (FR-045, FR-048)。

## 5. ジョブモデル (提案)

| 項目 | 内容 |
| --- | --- |
| `job_id` | UUID 等の一意 ID。ディレクトリ名に直接使わない。 |
| ジョブ状態 | `QUEUED` / `RUNNING` / `COMPLETED` / `FAILED` / `CANCELLED` / `INTERRUPTED`（`opendumper-core::job`） |
| 保存品質 | `UNKNOWN` / `READ_COMPLETE` / `CONSISTENT` / `VERIFIED` / `DEGRADED`（`opendumper-core::quality`） |
| 進捗 | フェーズ、処理セクタ、総セクタ、速度、エラー数、経過時間 |
| 成果物 | 出力パス、ハッシュ、品質レポート、ログ |
| 再開情報 | 入力媒体指紋、設定、完了範囲、読み取り戦略の版 |
| 排他 | 同一デバイスの同時ジョブを拒否 |

ジョブ ID やパスは信頼できない入力として検証する。
既存ファイルの上書きは明示許可がある場合のみ行う (SAFE-002)。

## 6. 品質モデル

`opendumper-core::quality` に品質状態と根拠、`opendumper-core::job` にジョブ状態を置く。
`VERIFIED` は媒体全体の外部参照一致を要求し、`CONSISTENT` は外部参照なしの相互一致に留める。
状態の分離は OD-012 で承認済み。個別状態の判定条件は実装と検証で確定する。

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

## 8. ライセンス境界

- リンク (静的/動的/FFI) は結合著作物になり得る。GPL ライブラリをリンクする場合は
  OpenDumper の配布ライセンスに影響する。
- 外部プロセスとしての利用は別プログラムになり得るが、同梱・改変・データ受け渡しの
  形態によっては義務が生じる。「分離すれば義務が消える」とは仮定しない。
- MPL はファイル単位、LGPL は動的リンク等の条件、AGPL はネットワーク利用の条件を持つ。
- MAME は全体 GPL だが、CHD 関連ファイルは BSD-3-Clause と明記されている。
  バイナリ配布時は構成全体のライセンスを個別に確認する。
- 法的判断は未確定であり、必要なら専門家確認を要する (`docs/research/reuse-evaluation.md`)。

## 9. MCP 配置

MCP は Application API のアダプタであり、Core やデバイスへ直接依存しない。
プロトコル出力 (stdout) とログ (stderr) を分離する。
詳細は `docs/mcp.md`。

## 10. 設定・ログ

- 設定は明示的に渡す。`std::env::set_var` は禁止 (architecture contract)。
- ログは `tracing` 候補。Phase 0 では未導入。
- パスは `Path` で扱い、文字列連結で組み立てない。

## 11. 決定済み事項と残る詳細

OD-001〜OD-017 は Owner 裁定済み (`docs/open-questions.md`)。本文書に関係する確定事項:

- Workspace は現行 4 クレート構成 (OD-009)
- MCP transport は stdio (OD-008)
- 吸い出しは cdrdao 主候補、Aaru/Redumper は任意 (OD-004)
- CHD は libchdman-rs 主候補、公式 chdman を検証基準 (OD-006)
- JobState と QualityState の分離 (OD-012)

残る実装詳細: プラットフォームクレートをさらに分割する時期、MCP ツールのスキーマ、
進捗通知方式。必要になった時点で Issue 化する。
