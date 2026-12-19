---
id: UNCERTAIN-REAL-MEDIA-001
kind: uncertain
title: 実媒体・実機の吸い出しは未検証
status: draft
summary: cdrdao による PC Engine / PS1 媒体の読み取り、Aaru/Redumper との比較、C2・サブチャンネル・音声オフセットは未検証である。実媒体アクセスには Owner の個別許可が必要。
rationale: ドライブの存在だけでは吸い出し能力を証明できない。実測なしに対応を主張しない。
open_questions: [OQ-HW-001, OQ-DRIVE-001]
refs:
  - { rel: relates_to, target: UNCERTAIN-DRIVE-COMPAT-001 }
---

合成データとライブラリのビルド検証だけを実機対応の証明にしない (POC-01/02/03 は BLOCKED_OWNER_PERMISSION)。
