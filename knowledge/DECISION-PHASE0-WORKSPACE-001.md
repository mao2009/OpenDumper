---
id: DECISION-PHASE0-WORKSPACE-001
kind: decision
title: Phase 0 の Rust ワークスペース構成
status: confirmed
summary: core, app, platform-linux, cli の 4 クレートで開始する。MCP は Phase 1 に mcp クレートとして追加する。過剰な分割はしない。
rationale: 依存方向と OS 隔離を最小構成で実証し、必要が生じた時点で分割するため。
refs:
  - { rel: relates_to, target: RULE-LAYER-DIRECTION-001 }
---

ADR-0001 と ADR-0002 を参照。Owner 裁定 OD-009 で承認済み。
