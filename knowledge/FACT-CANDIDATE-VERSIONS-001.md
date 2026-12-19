---
id: FACT-CANDIDATE-VERSIONS-001
kind: fact
title: 候補技術の確認版とライセンス (2026-12-19)
status: draft
evidence_status: documented
summary: cdrdao は GPL-2.0 (導入版 1.2.4)、Aaru は GPL-3.0 (LICENSE、6.0.0-beta.4.1)、Redumper は GPL-3.0、libcdio は GPL-3.0、opticaldiscs 0.16.3 は MIT (0.15.0 以降)、libchdman-rs 0.289.7 は BSD-3-Clause (0.288.8 以降)。MAME 全体は GPL だが CHD 関連ファイルは BSD-3-Clause と明記。
rationale: 現在のライセンスと過去版のライセンスを混同しないため。公式リポジトリ・LICENSE・crates.io で確認した。
refs:
  - { rel: relates_to, target: CONSTRAINT-LICENSE-BOUNDARY-001 }
---

完全 SHA と出典は `docs/research/reuse-evaluation.md` に記録する。
