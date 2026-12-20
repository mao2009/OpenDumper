# OpenDumper 要件定義

- 文書状態: Phase 0 草案
- 更新日: 2026-12-19
- 正本: 本文書は要件 ID の一覧であり、確定方針は `docs/open-questions.md` の Owner 裁定と合わせて読む。

## 1. 目的と範囲

OpenDumper は、レトロゲームを中心とする光学ディスクの吸い出し・検証・形式変換・保存を行う OSS ツールである。
高精度吸い出しツールが要求する特殊なドライブ機能や機種制約を緩和し、一般的な内蔵・USB 光学ドライブで
実用的な保存を行えることを目指す。既存ツールの技術は尊重し、必要に応じて再利用・相互運用する。

初期範囲は CD 系媒体 (CD-ROM / CD-DA / Mixed Mode / PC Engine CD-ROM² / PlayStation CD-ROM)。
DVD・Blu-ray・GUI・本格的な吸い出しエンジンは Phase 0 の対象外である。

### 1.1 初期正式対応対象 (PRD-012)

| 区分 | 内容 |
| --- | --- |
| 対象媒体 | CD-ROM、CD-DA、Mixed Mode CD、関連トラック構造 |
| 対象プラットフォーム | PC Engine CD-ROM² / Super CD-ROM² / Arcade CD-ROM²、初代 PlayStation (PS1) |

初期対象外: PlayStation 2 以降、DVD、Blu-ray、GD-ROM、カートリッジ ROM、
フロッピーディスク、その他の光学媒体・ゲーム機、GUI、Windows/macOS。

対象として指定されたことは実機検証済みを意味しない。未承認の媒体・プラットフォームの
先行実装は行わない。後続拡張は妨げない。

## 2. 状態の表記

| 状態 | 意味 |
| --- | --- |
| `OWNER_CONFIRMED` | Owner の指示で確定済み。再裁定しない。 |
| `PROPOSED` | 設計上の提案。Owner 裁定待ち。 |
| `VERIFIED` | このリポジトリで実行・確認済みの事実。 |
| `UNVERIFIED` | 公開情報のみ、または未確認。 |

要件 ID の接頭辞:

| 接頭辞 | 種別 | 定義場所 |
| --- | --- | --- |
| `PRD` | 製品方針 | 本文書 |
| `FR` | 機能要件 | 本文書 |
| `NFR` | 非機能要件 | 本文書 |
| `SAFE` | 安全・セキュリティ要件 | 本文書 |
| `Q` | 品質状態モデル | 本文書 / `docs/architecture.md` |
| `OQ` | 未決事項 | `docs/open-questions.md` |

## 3. Owner 確定方針

| ID | 項目 | 確定方針 | 状態 |
| --- | --- | --- | --- |
| PRD-001 | 対象 OS | Linux First。Linux を第一級環境とし、Windows/macOS は将来対応。 | OWNER_CONFIRMED |
| PRD-002 | AI 活用 | AI First。ただし AI/LLM/クラウドなしで全基本機能が動作する。AI の推測をデータ正確性の根拠にしない。 | OWNER_CONFIRMED |
| PRD-003 | MCP | MCP Server を正式な必須インターフェースとする。後付け拡張にしない。 | OWNER_CONFIRMED |
| PRD-004 | CLI | CLI を正式な必須インターフェースとし、GUI/AI なしで全基本機能を利用可能にする。 | OWNER_CONFIRMED |
| PRD-005 | 初期媒体 | CD First。DVD/Blu-ray 対応を初期必須条件にしない。 | OWNER_CONFIRMED |
| PRD-006 | ドライブ | Drive Compatibility First。特定の希少ドライブを必須にせず、能力検出と方式選択を行う。 | OWNER_CONFIRMED |
| PRD-007 | 保存思想 | Preservation First。欠損を推測で補完せず、品質根拠を明示する。 | OWNER_CONFIRMED |
| PRD-008 | ネットワーク | Offline First。外部データ取得は明示操作。無断テレメトリーなし。 | OWNER_CONFIRMED |
| PRD-009 | 配布 | Portable First, Package Friendly。ポータブル版とインストール版の両方を正式とする。 | OWNER_CONFIRMED |
| PRD-010 | UI | Headless First, GUI Ready。GUI 採用は未決定で、初期実装に含めない。 | OWNER_CONFIRMED |
| PRD-011 | 実装方針 | Reuse First。既存 OSS・ライブラリ・外部ツールを最大限活用し、成熟技術を再実装しない。独自吸い出しエンジンは必須目標としない。GPL/LGPL/AGPL/MPL 等も調査対象から除外しない。ライセンスは技術選定と配布条件の評価後に決める。 | OWNER_CONFIRMED |
| PRD-012 | 初期対応範囲 | CD-ROM と、対象ゲーム保存に必要な CD-DA・Mixed Mode・関連トラック構造。対象機種は PC Engine CD-ROM² / Super CD-ROM² / Arcade CD-ROM² と初代 PlayStation (PS1)。それ以外は初期対象外。 | OWNER_CONFIRMED |
| PRD-013 | 開発優先度 | MVP の完成と実用化を最優先する。汎用プロセス管理フレームワークや高度なジョブ管理の構築自体を目的としない。基盤の完成度やテスト件数ではなく、利用者が実際にできることを重視する。 | OWNER_CONFIRMED |

## 4. 機能要件

### 4.1 共通 Application API

| ID | 要件 | 状態 |
| --- | --- | --- |
| FR-001 | CLI・MCP・将来の GUI は同一の Application API を使用し、インターフェースごとに処理ロジックを重複実装しない。 | OWNER_CONFIRMED |
| FR-002 | Application API は構造化された結果・エラー・進捗を返し、表示形式を含まない。 | PROPOSED |
| FR-003 | ジョブは一意の ID を持ち、状態・進捗・キャンセル・再開情報を取得できる。 | PROPOSED |
| FR-004 | 同一ドライブに対する同時読み取りを排他制御し、二重オープンを防ぐ。 | PROPOSED |

### 4.2 ドライブ・媒体

| ID | 要件 | 状態 |
| --- | --- | --- |
| FR-010 | 光学ドライブを列挙し、デバイスパスと取得可能な機種情報を返す。 | VERIFIED (Linux, `/dev/sr0` で実装・実行済み) |
| FR-011 | ドライブの読み取り能力 (C2, サブチャンネル, 読み取り速度, キャッシュ等) を問い合わせ、取得できない能力を「非対応」と明示する。 | PROPOSED |
| FR-012 | 挿入媒体の TOC / Full TOC を取得し、トラック構成を返す。 | PROPOSED |
| FR-013 | 媒体種別を識別し、不明な場合は `unknown` として返す (推測で確定しない)。 | PROPOSED |
| FR-014 | ドライブ非対応機能がある場合、利用可能な方式へフォールバックし、その事実と品質影響を記録する。 | OWNER_CONFIRMED (方針) / 詳細 PROPOSED |

### 4.3 吸い出し

| ID | 要件 | 状態 |
| --- | --- | --- |
| FR-020 | 媒体を読み取り、トラック単位の生データとメタデータを保存する。 | PROPOSED |
| FR-021 | 読み取りエラー時にリトライし、最終的に取得できなかった範囲を明示的に記録する。 | PROPOSED |
| FR-022 | 取得できなかったデータを推測・補間して正常データとして扱わない。 | OWNER_CONFIRMED / SAFE-001 |
| FR-023 | 読み取り条件 (ドライブ情報、速度、リトライ回数、オフセット、エラー) をジョブレポートに記録する。 | OWNER_CONFIRMED (方針) / 詳細 PROPOSED |
| FR-024 | 中断したジョブを再開できる。再開時に既存データを破壊しない。 | PROPOSED |
| FR-025 | キャンセル要求を安全なチェックポイントで処理し、部分データと状態を失わない。 | PROPOSED |

### 4.3a バックエンド再利用

| ID | 要件 | 状態 |
| --- | --- | --- |
| FR-026 | 吸い出しバックエンドは既存 OSS (cdrdao, Aaru, Redumper 等) を候補として評価し、ドライブ能力・媒体・ライセンス・保守性に基づいて選択する。 | OWNER_CONFIRMED (方針 PRD-011) |
| FR-027 | 複数バックエンドを統合できる抽象を設け、バックエンドが対応しない機能を共通 API が保証しない。 | PROPOSED |
| FR-028 | 外部バックエンドはシェルを介さず、引数配列・許可リスト・タイムアウト・キャンセル・子プロセス終了管理・stdout/stderr 分離で実行する。 | OWNER_CONFIRMED (SAFE-005) / 詳細 PROPOSED |
| FR-029 | バックエンドの検出・バージョン・能力を確認し、未対応機能とフォールバックによる品質低下を明示する。 | PROPOSED |
| FR-029a | 既存バックエンドで要求を満たせない場合に限り、技術的根拠・代替案・保守負担を示して Owner に自前実装を提案する。 | OWNER_CONFIRMED (PRD-011) |

### 4.4 出力形式

| ID | 要件 | 状態 |
| --- | --- | --- |
| FR-030 | 吸い出しエンジンと出力形式を分離する。 | OWNER_CONFIRMED |
| FR-031 | 初期必須形式は BIN/CUE と CHD とする。 | OWNER_CONFIRMED (目標) / 実装 PROPOSED |
| FR-032 | ISO, BIN/TOC, WAV, FLAC, CCD/IMG/SUB 等の追加形式は調査対象とし、正式対応範囲は技術調査後に決定する。 | OWNER_CONFIRMED (調査対象) |
| FR-033 | 複数出力形式の同時指定を検討する。 | PROPOSED |
| FR-034 | 既存イメージからの形式変換を提供する。 | PROPOSED |
| FR-035 | 情報欠落を伴う変換 (例: Mixed Mode CD の ISO 化) は明示的な拒否または警告・確認を必須とする。 | OWNER_CONFIRMED |
| FR-036 | トラック単位・ディスク単位のハッシュと、変換前後の整合性検証を提供する。 | PROPOSED |
| FR-037 | pregap, index, 音声トラック, サブチャンネル等の表現可否を形式ごとに明示する。 | PROPOSED |

### 4.4a ジョブ状態と保存品質

| ID | 要件 | 状態 |
| --- | --- | --- |
| FR-045 | ジョブ状態 (`QUEUED`/`RUNNING`/`COMPLETED`/`FAILED`/`CANCELLED`/`INTERRUPTED`) と保存品質 (`UNKNOWN`/`READ_COMPLETE`/`CONSISTENT`/`VERIFIED`/`DEGRADED`) を独立した値として表現する。 | OWNER_CONFIRMED (OD-012) |
| FR-046 | ジョブの正常終了を保存品質の保証とみなさない。`COMPLETED` と `VERIFIED` を混同しない。 | OWNER_CONFIRMED (品質思想) / モデル PROPOSED |
| FR-047 | 品質レポートは判定根拠、照合範囲、読み取り不能箇所、未取得情報、制約を含む。 | OWNER_CONFIRMED |
| FR-048 | CLI JSON と MCP スキーマでジョブ状態と品質状態を別フィールドとして返す。 | OWNER_CONFIRMED (分離) / スキーマ詳細 PROPOSED |

### 4.5 検証・レポート

| ID | 要件 | 状態 |
| --- | --- | --- |
| FR-040 | 既存イメージを検証し、構造・ハッシュ・外部参照との照合結果を返す。 | PROPOSED |
| FR-041 | Redump DAT 等はローカルファイルとして照合し、照合対象 (トラック、オフセット、ハッシュ種別、範囲) を明示する。 | PROPOSED |
| FR-042 | 一部トラックのみ一致した場合、媒体全体を `VERIFIED` としない。 | OWNER_CONFIRMED (品質思想) / 詳細 PROPOSED |
| FR-043 | 2 回の読み取りが一致しても真正データとの一致は保証しないため、`CONSISTENT` と `VERIFIED` を区別する。 | PROPOSED |
| FR-044 | 品質レポートに取得できなかった情報と制約を含める。 | OWNER_CONFIRMED |

### 4.6 AI・MCP

| ID | 要件 | 状態 |
| --- | --- | --- |
| FR-050 | MCP Server を実装し、初期 transport は stdio を有力候補とする。 | OWNER_CONFIRMED (MCP 必須) / transport PROPOSED |
| FR-051 | MCP は長時間ジョブ、進捗取得、中断、再開、エラー診断を扱える設計とする。 | OWNER_CONFIRMED (方針) |
| FR-052 | MCP ツールは型付き入力・出力スキーマを持ち、任意コマンド実行や任意 SCSI コマンド実行を公開しない。 | OWNER_CONFIRMED (方針) / SAFE-010 |
| FR-053 | AI 機能は任意であり、AI なしで CLI/MCP の基本機能が動作する。 | OWNER_CONFIRMED |

### 4.7 CLI

| ID | 要件 | 状態 |
| --- | --- | --- |
| FR-060 | 人間向け出力と機械可読出力 (JSON) を提供する。 | OWNER_CONFIRMED (方針) / 実装一部 VERIFIED |
| FR-061 | 安定した終了コードと構造化エラーを提供する。 | PROPOSED / 実装一部 VERIFIED |
| FR-062 | `doctor`, `drives`, `inspect`, `identify`, `plan`, `dump`, `status`, `cancel`, `resume`, `verify`, `compare`, `convert`, `report`, `mcp serve` を検討対象とする。 | PROPOSED |

## 5. 非機能要件

| ID | 要件 | 状態 |
| --- | --- | --- |
| NFR-001 | 原則として root 権限を要求しない。デバイスアクセスに必要な権限を文書化する。 | OWNER_CONFIRMED (方針) |
| NFR-002 | オフラインで基本機能が動作する。 | OWNER_CONFIRMED |
| NFR-003 | ポータブル版は任意ディレクトリに配置・移動でき、相対パスで依存関係を解決できる。 | OWNER_CONFIRMED (方針) |
| NFR-004 | 複数バージョンの共存を妨げない。 | OWNER_CONFIRMED (方針) |
| NFR-005 | 純 Rust・静的リンク・単一バイナリを強制しない。成熟した C/C++ ライブラリ、FFI、外部コマンドを許容する。 | OWNER_CONFIRMED |
| NFR-006 | Core は AI、MCP、GUI、OS 固有 API に直接依存しない。 | OWNER_CONFIRMED (方針) / 構成 PROPOSED |
| NFR-007 | OS 固有処理を共通処理から分離する。 | OWNER_CONFIRMED |
| NFR-008 | 初期段階で過剰なクレート分割・抽象化・プラグイン機構を導入しない。 | OWNER_CONFIRMED |
| NFR-009 | マルチプラットフォーム対応のために初期開発を不必要に遅延させない。 | OWNER_CONFIRMED |
| NFR-010 | 重量級解析は必要に応じて Nightly 等へ分離し、全ツールを無条件の必須ゲートにしない。 | OWNER_CONFIRMED (方針) / 詳細 PROPOSED |

## 6. 安全・セキュリティ要件

| ID | 要件 | 状態 |
| --- | --- | --- |
| SAFE-001 | 読み取り不能データを推測で補完せず、欠損を正常な吸い出しとして報告しない。 | OWNER_CONFIRMED |
| SAFE-002 | 既存データの無断上書き・削除を禁止する。出力先が存在する場合は明示的な上書き許可を要求する。 | OWNER_CONFIRMED (方針) / 実装 PROPOSED |
| SAFE-003 | ディスクへの書き込み、ファームウェア更新、破壊的 SCSI コマンドを初期対象外とし、外部インターフェースに公開しない。 | OWNER_CONFIRMED |
| SAFE-004 | 任意コマンド実行を外部インターフェースに公開しない。 | OWNER_CONFIRMED |
| SAFE-005 | 外部ツール実行時にシェルを介さず、引数を配列で渡し、シェルインジェクションを許容しない。 | OWNER_CONFIRMED (方針) |
| SAFE-006 | 媒体情報、ファイル名、CUE、DAT、外部ツール出力を信頼できない入力として扱う。 | OWNER_CONFIRMED (方針) |
| SAFE-007 | MCP をネットワークへ無条件に公開しない。 | OWNER_CONFIRMED |
| SAFE-008 | ユーザーデータを無断で外部送信しない。テレメトリーを実装しない。 | OWNER_CONFIRMED |
| SAFE-009 | 外部ツールを無断でダウンロード・実行しない。 | OWNER_CONFIRMED |
| SAFE-010 | 任意 SCSI コマンド実行を MCP/CLI の一般操作として公開しない。 | OWNER_CONFIRMED (方針) |
| SAFE-011 | setuid 等の危険な権限付与を安易に採用しない。udev ルールは必要最小限とする。 | OWNER_CONFIRMED |
| SAFE-012 | ファイルパス、シンボリックリンク、上書き、競合を考慮する。 | OWNER_CONFIRMED |
| SAFE-013 | 商用ゲーム ROM、ディスクイメージ、BIOS を無断でリポジトリに含めない。 | OWNER_CONFIRMED |

## 7. 品質状態モデル

単純な成功/失敗ではなく、根拠に基づく状態を表現する。JobState と QualityState の分離は OD-012 で承認済み。個別状態の判定条件は実装と検証で確定する。

| ID | 状態 | 暫定条件 |
| --- | --- | --- |
| Q-001 | `UNKNOWN` | 品質根拠がない、または結果が使用不能。 |
| Q-002 | `READ_COMPLETE` | バックエンドが正常終了し、OpenDumper の成果物基本検証 (TOC のトラック/参照、BIN の存在・サイズ・2352 整列・最小サイズ) を通過した状態。全セクタの正確性、C2 エラーの不存在、サブチャンネルの内容、外部参照との一致は保証しない。 |
| Q-003 | `CONSISTENT` | 独立した複数回の読み取りが互いに一致したが、外部参照は未照合。 |
| Q-004 | `VERIFIED` | 媒体全体が信頼できる外部参照と一致した。 |
| Q-005 | `DEGRADED` | 情報の一部が取得できず、文書化されたフォールバックで読み取った。 |

`CONSISTENT` は `VERIFIED` ではない。状態は必ず根拠と制約を伴う。
`FAILED` / `CANCELLED` はジョブ状態であり、保存品質ではない (`crates/opendumper-core/src/job.rs`)。

## 8. スコープ外 (Phase 0)

- 本格的な吸い出しエンジンの実装
- GUI 実装、GUI フレームワークの正式採用
- DVD・Blu-ray 対応
- Windows・macOS 固有機能の本格実装
- 未承認の外部パッケージ公開、default branch へのマージ
- Owner の他プロジェクトへの変更

## 9. トレーサビリティ

- 未決事項: `docs/open-questions.md`
- アーキテクチャ: `docs/architecture.md`
- 検証: `docs/testing.md`, `docs/quality-gates.md`
- 技術根拠: `docs/research/technical.md`, `docs/research/competitors.md`
