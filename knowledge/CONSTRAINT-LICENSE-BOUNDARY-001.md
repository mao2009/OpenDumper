---
id: CONSTRAINT-LICENSE-BOUNDARY-001
kind: constraint
title: ライセンス境界の不確実性
status: draft
summary: MIT コードは GPL プロジェクトに取り込めるが、GPL コードを含む配布物は GPL の条件を受ける。リンク・FFI・同梱・外部プロセス・IPC で評価が異なり、外部プロセス分離だけで義務が消えるとは仮定しない。結合著作物の判断は法的に未確定である。
rationale: 既存候補には GPL-2.0 (cdrdao), GPL-3.0 (Aaru, Redumper, libcdio), AGPL-3.0 (chdlady), MPL-2.0 (atlas_optical), 複合 (MAME) がある。ライセンス履歴も版ごとに異なる。
refs:
  - { rel: relates_to, target: DECISION-LICENSE-001 }
---

OpenDumper 本体は MIT (OD-001)。第三者要素の義務は技術構成に依存し、必要なら専門家確認を行う。詳細は `docs/research/reuse-evaluation.md`。
