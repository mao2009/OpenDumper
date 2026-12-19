---
id: RULE-REUSE-FIRST-001
kind: rule
title: Reuse First
status: confirmed
summary: 既存 OSS・ライブラリ・外部ツールを最大限活用し、成熟した技術を再実装しない。独自の吸い出しエンジンは必須目標としない。既存技術で要求を満たせないことが確認された場合に限り、根拠・代替案・保守負担を示して Owner に提案する。
rationale: Owner の PRD-011。OpenDumper の価値は統合、ドライブ互換性、安全なジョブ管理、品質評価、CLI/MCP、照合、形式選択、配布、AI 適合に置く。
---

ライセンスは技術選定の早期除外理由にしない。技術選定と配布条件を合わせて評価する。
