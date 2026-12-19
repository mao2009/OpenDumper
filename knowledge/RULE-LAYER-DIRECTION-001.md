---
id: RULE-LAYER-DIRECTION-001
kind: rule
title: 依存方向は内側のみ
status: draft
summary: CLI・MCP・将来の GUI は Application API を呼び、Application はポートを定義し、プラットフォームがそれを実装する。Core は OS・デバイス・CLI・MCP・GUI に依存しない。
rationale: Owner のアーキテクチャ指示。`architecture.contract.json` で機械的に強制する。
---

依存方向の詳細は `docs/architecture.md` と ADR-0002 を正本とする。
