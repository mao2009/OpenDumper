---
id: UNCERTAIN-DRIVE-COMPAT-001
kind: uncertain
title: ドライブ互換性は未検証
status: draft
summary: 一般的なドライブでの C2、サブチャンネル、オフセット、リードイン/リードアウト取得可否は未検証である。開発機の 1 台 (/dev/sr0, hp HLDS DVDRW GUD1N) で列挙できただけでは対応を証明できない。
rationale: 公開情報や他ドライブの能力から推測してはならない (Drive Compatibility First)。実測には Owner の許可が必要。
open_questions: [OD-004, OD-017, OQ-HW-001]
refs:
  - { rel: relates_to, target: FACT-DEV-ENV-001 }
---

実機検証は Phase 4。それまでは能力を「不明」と表示し、対応済みと主張しない。
