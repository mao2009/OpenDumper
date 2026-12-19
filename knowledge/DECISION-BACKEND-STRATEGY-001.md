---
id: DECISION-BACKEND-STRATEGY-001
kind: decision
title: ハイブリッドバックエンド戦略 (提案)
status: confirmed
summary: 吸い出しは cdrdao を初期主候補、Aaru/Redumper を任意の代替とし、イメージ解析は opticaldiscs、CHD は libchdman-rs、ドライブ列挙は sysfs/opticaldiscs を使う。libcdio は具体的不足が確認されるまで直接リンクしない。
rationale: 既存 OSS の統合で要求を満たせる可能性が高く、libcdio の GPL リンクと FFI のコストに対する具体的利益が確認できていないため。
refs:
  - { rel: relates_to, target: RULE-REUSE-FIRST-001 }
---

Owner 裁定 (OD-004, OD-006, OD-010) で承認済み。実媒体比較は未実施 (Issue #4)。
