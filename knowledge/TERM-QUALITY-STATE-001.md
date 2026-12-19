---
id: TERM-QUALITY-STATE-001
kind: term
title: 保存品質とジョブ状態
term: quality state
status: confirmed
summary: 保存品質は UNKNOWN, READ_COMPLETE, CONSISTENT, VERIFIED, DEGRADED で表し、ジョブ状態 QUEUED, RUNNING, COMPLETED, FAILED, CANCELLED, INTERRUPTED とは別の値とする。VERIFIED は媒体全体の外部参照一致を要求し、CONSISTENT は外部参照なしの相互一致に留める。
rationale: 成功/失敗の二値やジョブの完了では、読めたが欠損がある状態や、一部トラックだけ一致した状態を隠してしまうため。
refs:
  - { rel: relates_to, target: RULE-PRESERVATION-001 }
---

名称と分離は Owner 裁定 OD-012 で承認済み。実装は `opendumper-core::job` と `opendumper-core::quality`。
