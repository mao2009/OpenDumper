---
id: DECISION-LICENSE-001
kind: decision
title: MIT を維持する (提案)
status: draft
summary: 既存 LICENSE は MIT (Copyright 2026 loach)。GPL/AGPL のライブラリをリンクせず、外部 GPL ツールは必要に応じて別プロセスで利用する方針とする。
rationale: 既存設定を尊重し、MIT と非互換な依存を避けるため。ライセンス変更は Owner の裁定事項。
refs:
  - { rel: relates_to, target: DECISION-PHASE0-WORKSPACE-001 }
---

Owner 裁定は OD-001。libcdio-rs (GPL) と chdlady (AGPL) は不採用候補。
