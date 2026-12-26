# CLI 設計

- 状態: Phase 0 提案。実装済みの範囲のみ「実装済み」と記す。
- 正本: コマンド名・オプションは Owner 裁定前であり、確定仕様ではない。

## 1. 原則

1. CLI は GUI/AI なしで全基本機能を提供する (PRD-004)。
2. CLI と MCP は同じ Application API を呼ぶ (FR-001)。
3. 人間向け出力と機械可読出力 (`--json`) を提供する。
4. 画像形式の選択 (`--format`) と出力エンコード (`--json`) を混同しない。
5. 破壊的操作は明示的な確認・上書き許可を要求する。
6. 未実装の操作は成功を装わず `NOT_IMPLEMENTED` (exit 3) を返す。

## 2. コマンド一覧

| コマンド | 目的 | Phase 0 状態 |
| --- | --- | --- |
| `doctor` | 環境・ドライブ・未実装機能の診断 | 実装済み |
| `drives` | 光学ドライブ列挙 | 実装済み (Linux) |
| `inspect --input PATH` | 保存済み TOC/BIN/CUE または ZMD (`ZmdArchive::probe`, 拡張子に依存しない) の識別 | 実装済み |
| `inspect --drive PATH` | ドライブと媒体情報 | スタブ |
| `identify --source SRC` | 媒体識別 | スタブ |
| `plan --drive PATH` | 書き込みなしの計画表示 | スタブ |
| `dump --drive PATH --format bin-toc --output DIR` | cdrdao による吸い出し | MVP 実装。実媒体 (Mixed Mode 1 媒体) で成功 |
| `dump --drive PATH --format bin-cue --output DIR` | TOC/BIN + toc2cue による CUE/BIN 出力 | 実装。TOC/CUE の意味的同等性を検証 |
| `dump --drive PATH --format chd --output FILE.chd` | TOC/BIN 中間生成後に CHD へ変換 | 実装。`zmd` は dump 出力形式としては未実装 |
| `status JOB_ID` | ジョブ状態 | スタブ |
| `cancel JOB_ID` | キャンセル | スタブ |
| `resume JOB_ID` | 再開 | スタブ |
| `verify IMAGE` | イメージ検証 | ZMD (`.zmd`) は probe + CRC32/SHA-256 検証を実装。CHD (`.chd`) はメタデータ/内部ハッシュ検証を実装。他形式はスタブ |
| `compare LEFT RIGHT` | 比較 | スタブ |
| `convert IMAGE --format FMT [--output PATH]` | 形式変換 / ZMD パッケージ化 | `--format zmd` は既存メディア (CUE/TOC/ISO/CHD/ディレクトリ) から ZMD 生成を実装。CHD は `CUE/TOC/BIN -> CHD` と `CHD -> BIN/CUE` を実装。他形式はスタブ |
| `archive package/validate/verify/extract` | ZMD アーカイブ操作 | 実装 (既存メディアからの生成、検証、展開) |
| `report JOB_ID` | レポート表示 | スタブ |
| `mcp serve` | MCP stdio サーバー | スタブ (Phase 1) |

## 3. グローバルオプション

| オプション | 意味 |
| --- | --- |
| `--json` | 機械可読 JSON を stdout に出す。 |
| `--help`, `--version` | 標準のヘルプ・バージョン。 |

`--format` は画像形式 (`bin-toc`, `bin-cue`, `chd`, `zmd`) の選択に使う。`dump` では `bin-toc`/`bin-cue`/`chd` を実装し、`zmd` は未実装。`convert` では `zmd` パッケージ化と CHD 変換を実装。出力エンコードは `--json` で選ぶ。
この区別は MCP のスキーマでも維持する。

`--json` 指定時の引数解析エラー (例: `--format bogus`) は `INVALID_ARGUMENT` の
JSON 文書と終了コード 2 を返す。`--help` / `--version` は通常の人間向け出力のままである。

## 4. 終了コード

| コード | 意味 |
| --- | --- |
| 0 | 成功 |
| 1 | 内部エラー |
| 2 | 引数・設定エラー |
| 3 | 未対応・未実装 |
| 4 | デバイス・権限・I/O エラー |

終了コードは `ErrorCode` から決定的に導出される
(`crates/opendumper-cli/src/commands.rs`)。将来の変更は CLI 契約の変更として扱う。

## 5. JSON 出力 (提案)

成功:

```json
{
  "schema_version": 1,
  "ok": true,
  "data": {}
}
```

失敗:

```json
{
  "schema_version": 1,
  "ok": false,
  "error": {
    "code": "INVALID_ARGUMENT",
    "message": "dump requires --output",
    "context": null
  }
}
```

- `schema_version` は出力契約の版。
- `data` はコマンドごとの型付き結果。失敗文書では、そのエラーを説明する部分結果
  (例: 異常な doctor レポート) がある場合にのみ省略可能な `data` を含む。
  失敗文書は常に 1 つの JSON 文書であり、成功文書を先に出力してから失敗文書を
  続けてはならない。
- エラーはスタックトレースではなく安定したコードとメッセージを返す。
- ログ・進捗は JSON 出力に混ぜない (MCP では stdout を汚さない)。

### 5.1 ジョブ結果 (提案)

吸い出し系コマンドの `data` はジョブ状態と保存品質を別フィールドで返す。

```json
{
  "job_id": "01J...",
  "job_state": "COMPLETED",
  "quality": {
    "state": "CONSISTENT",
    "evidence": [
      { "kind": "double-read", "obtained": true, "detail": "2 reads agreed" }
    ],
    "limitations": ["no Redump DAT match was performed"]
  },
  "backend": { "name": "cdrdao", "version": "1.2.4" }
}
```

`job_state: "COMPLETED"` は品質を意味しない。`quality.state` が `VERIFIED` でない限り
検証済みと表示しない。`FAILED` / `CANCELLED` は `job_state` にのみ現れる。

## 6. 人間向け出力

- `doctor`: チェックごとに `PASS/WARN/FAIL/SKIP` と理由。
- `drives`: デバイスパス、ベンダー、モデル、ファームウェア。
- 値が取得できない場合は `unknown` と表示し、推測値を出さない。

## 7. パスと上書き

- 出力先が既存の場合は拒否し、明示的な `--overwrite` (将来) を要求する。
- シンボリックリンクを辿る操作は明示的に扱う。
- 保存先はユーザーが指定したディレクトリに限定し、MCP では許可リストを設ける。
- ジョブ ID をそのままパスに連結しない。

## 8. 例

```sh
opendumper doctor
opendumper --json drives
opendumper inspect --drive /dev/sr0
opendumper dump --drive /dev/sr0 --format bin-toc --output ./out/game
opendumper dump --drive /dev/sr0 --format bin-toc --output ./out/game --subchannel --read-speed 8
opendumper dump --drive /dev/sr0 --format bin-cue --output ./out/game-cue
opendumper --json dump --drive /dev/sr0 --format bin-toc --output ./out/game
opendumper verify game.cue
opendumper convert game.cue --format chd --output game.chd
opendumper inspect --input ./out/game
opendumper mcp serve
```

## 8.1 dump (MVP)

`dump --format bin-toc` は cdrdao を呼び出す。

| オプション | 意味 |
| --- | --- |
| `--drive PATH` | ドライブ (既定 `/dev/sr0`) |
| `--output DIR` | 出力ディレクトリ。既存なら拒否 |
| `--allow-root PATH` | 出力を許可する信頼済みルート。省略時はカレントディレクトリ |
| `--subchannel` | R-W サブチャンネル読み取りを要求 |
| `--read-speed N` | 読み取り速度 |
| `--timeout-seconds N` | バックエンドのタイムアウト (既定 1800、範囲 1〜86400) |
| `--cdrdao PATH` | cdrdao 実行ファイル。省略時は PATH から検出。信頼できる運用者入力であり、MCP クライアント等の値を渡してはならない |
| `--toc2cue PATH` | CUE 出力時の toc2cue。省略時は PATH から検出 |

- `bin-toc` は cdrdao の TOC + BIN。
- `bin-cue` は `toc2cue` で CUE を生成し、最終成果物を `disc.cue` + `disc.bin` とする (TOC は最終成果物に含めない)。CUE は TOC とトラック数・モード・開始位置・pregap を比較して検証する。
- `bin-cue` は `toc2cue` (cdrdao パッケージ) を必要とする。`bin-toc` は不要。
- toc2cue は音声トラックのバイトオーダーに関する警告を出す。toc2cue 自身は BIN を変更しないが、OpenDumper は後段で CD-DA 音声を little-endian に変換する。
- CD-DA 音声トラックは 16bit PCM サンプル単位で little-endian へ変換する。データトラックはバイト単位で維持し、変換前後でデータ領域の完全一致・音声の逆変換一致を検証する。
- `--subchannel` と `bin-cue` は併用できない（早期に拒否する）。
- toc2cue の警告は DumpResult の limitations に含める。
- cdrdao の終了コード 0 だけでは成功にしない。TOC のトラックと DATAFILE 参照を検証し、
  上書きなしで確定する。
- 品質は `READ_COMPLETE` であり `VERIFIED` ではない。C2・オフセット・Redump 照合は未実施。
- 実媒体の基本吸い出しは PC Engine CD-ROM² と PS1 (DATA のみ) で成功済み。PS1 CD-DA 混在・C2・オフセット・Redump 照合は未検証。

## 9. 未決事項

- コマンド名・引数の最終確定 (Owner)
- バックエンド選択の構文 (`--backend auto|cdrdao|aaru|redumper` は提案)
- バックエンド固有オプションをどこまで公開するか (任意 SCSI は公開しない)
- `--output` のファイル/ディレクトリ規則
- 複数形式同時出力の構文
- 進捗表示と TTY 検出
- 設定ファイルの形式と場所
