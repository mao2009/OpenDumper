---
title: "アーキテクチャ"
description: "OpenDumper の構造: 単一の Application API と分離されたプラットフォームコードを持つ小さな Rust ワークスペース。"
---

OpenDumper は 4 つのクレートからなる Rust ワークスペースです。設計は、ドメインロジックを
オペレーティングシステムや特定のインターフェースから独立させることを狙っています。

## 設計原則

1. **単一の Application API**: CLI、MCP サーバー、将来の GUI は同じユースケースを呼びます。
2. **依存は内側へ**: ドメインは OS、デバイス、CLI、MCP、GUI を知りません。
3. **OS 固有コードは分離**: Linux、Windows、macOS の差異はプラットフォームクレートに留めます。
4. **投機的な抽象化をしない**: クレートやトレイトは、必要性が示されたときに追加します。
5. **失敗を隠さない**: 利用できない機能、データ、品質は構造化された形で返します。

## クレート構成

| クレート | 責務 |
| --- | --- |
| `opendumper-core` | ドメインのみ: 媒体、トラック、品質、ジョブ状態、エラー。OS、CLI、MCP、GUI への依存はない。 |
| `opendumper-app` | Application API、ユースケース、ポート (デバイス抽象化を含む)。OS 固有のデバイス I/O はない。 |
| `opendumper-platform-linux` | Linux のデバイスバックエンド。`opendumper-app` のポートを実装する。 |
| `opendumper-cli` | `opendumper` バイナリ。app、core、platform を組み合わせる。 |

将来のクレートは必要になったときにのみ追加します。たとえば MCP サーバーを実装するときの
`opendumper-mcp`、Windows 対応を始めるときの `opendumper-platform-windows` です。

## 依存の方向

```text
core  <-  app  <-  platform-linux
  ^        ^             ^
  |        |             |
  +--------+------ cli --+
```

禁止: `core` が `app`、`platform-*`、`cli`、`mcp`、GUI に依存すること。`app` が `platform-*`、
`cli`、`mcp`、GUI に依存すること。`platform-*` が `cli`、`mcp`、GUI に依存すること。および依存の
循環。この方向は `architecture.contract.json` によって機械的に検査されます。

## 単一 API の上のインターフェース

CLI はアダプターの 1 つです。MCP サーバーは、実装される際には、別の実装ではなく同じ Application API
の上のもう 1 つのアダプターになります。MCP サーバーは v0.1.0 では**未実装**で、
`opendumper mcp serve` は `NOT_IMPLEMENTED` を返します。

インターフェースは引数の解析、人間向けまたは JSON の描画、終了コードを担当します。ユースケースの
ロジック、ジョブ状態、品質の判断はアプリケーション層とドメイン層に属します。

## 吸い出しパイプライン

v0.1.0 の吸い出し経路は、**cdrdao** を外部プロセスとして統合しています。

```text
CLI -> Application API -> Drive/backend services
    -> cdrdao (external process, no shell)
    -> artifact validation (TOC references, BIN size/alignment)
    -> quality evaluation (READ_COMPLETE)
```

外部プロセスはシェルを介さず、引数の配列で起動されます。プロセス層はタイムアウトとキャンセルを
適用し、stdout と stderr を分離し、終了時に子プロセスのプロセスグループを確認します。終了コード 0
だけでは成功としません。TOC のトラックと `DATAFILE` 参照を検証し、成果物は既存データを上書きせずに
コミットします。

MVP のバックエンド統合は cdrdao です。Aaru と Redumper は**計画中**で未着手、CHD 出力は**未対応**です。

## ジョブ状態と品質

ジョブ状態 (`QUEUED`、`RUNNING`、`COMPLETED`、`FAILED`、`CANCELLED`、`INTERRUPTED`) と保存品質
(`UNKNOWN`、`READ_COMPLETE`、`CONSISTENT`、`VERIFIED`、`DEGRADED`) は別の型です。`COMPLETED` は
ワーカーが終了したことだけを意味します。ディスク全体が信頼できる外部リファレンスと一致したことを
意味するのは `VERIFIED` だけです。

## プラットフォームの分離

ドライブの列挙とデバイスアクセスは `opendumper-platform-linux` にあります。アプリケーション層は
`/dev` ノードや sysfs ではなくポートと通信します。これによりドメインはポータブルなままで、将来の
Windows や macOS のバックエンドがユースケースのロジックを変えずに同じ契約を実装できます。

## さらに読む

以下のリポジトリ内文書は英語です。

- [docs/architecture.md](https://github.com/mao2009/OpenDumper/blob/main/docs/architecture.md)
- [docs/cli.md](https://github.com/mao2009/OpenDumper/blob/main/docs/cli.md)
- [docs/mcp.md](https://github.com/mao2009/OpenDumper/blob/main/docs/mcp.md)
- [docs/requirements.md](https://github.com/mao2009/OpenDumper/blob/main/docs/requirements.md)
- [CLI リファレンス](/OpenDumper/ja/cli-reference/)と[MCP リファレンス](/OpenDumper/ja/mcp-reference/)
