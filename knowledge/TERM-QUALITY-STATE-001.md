---
id: TERM-QUALITY-STATE-001
kind: term
title: 品質状態
term: quality state
status: draft
summary: 吸い出し・検証の結果を VERIFIED, CONSISTENT, READ_COMPLETE, DEGRADED, FAILED, CANCELLED で表す暫定モデル。VERIFIED は媒体全体の外部参照一致を要求し、CONSISTENT は外部参照なしの相互一致に留める。
rationale: 成功/失敗の二値では、読めたが欠損がある状態や、一部トラックだけ一致した状態を隠してしまうため。
refs:
  - { rel: relates_to, target: RULE-PRESERVATION-001 }
---

名称と判定条件は Owner 裁定待ち (OD-012)。実装は `opendumper-core::quality`。
