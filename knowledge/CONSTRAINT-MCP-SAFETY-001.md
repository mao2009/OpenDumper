---
id: CONSTRAINT-MCP-SAFETY-001
kind: constraint
title: MCP に公開しない操作
status: confirmed
summary: 任意コマンド実行、任意 SCSI コマンド実行、ディスク書き込み、ファームウェア更新、破壊的操作を MCP ツールとして公開しない。stdio 以外へ無条件に公開しない。
rationale: Owner の MCP/セキュリティ方針 (PRD-003, SAFE-003, SAFE-004, SAFE-007, SAFE-010)。MCP は Application API の高水準ユースケースのみを公開する。
---

詳細は `docs/mcp.md`。
