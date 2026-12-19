---
id: RULE-PRESERVATION-001
kind: rule
title: 欠損を推測で補完しない
status: confirmed
summary: 読み取り不能なデータを推測・補間して正常な吸い出しとして報告してはならない。取得できなかった情報は明示的に記録する。
rationale: Owner の Preservation First 方針 (PRD-007, SAFE-001)。保存物の正確性と再現性を最優先し、見かけの成功を防ぐ。
---

品質状態は単純な成功/失敗ではなく、根拠と制約を伴う状態で表現する。
