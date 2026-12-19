---
id: DECISION-LICENSE-001
kind: decision
title: MIT を維持する (提案)
status: confirmed
summary: 既存 LICENSE は MIT (Copyright 2026 loach) を暫定維持する。技術選定後に最終ライセンスを決め、GPL/AGPL/MPL も候補として評価する。初期構成では具体的な必要がない libcdio 等をリンクしない。外部ツールの利用形態ごとに義務を評価する。
rationale: 既存設定を尊重しつつ、ライセンスを技術選定の早期除外理由にしない (PRD-011)。MIT コードは GPL プロジェクトに取り込めるが、GPL を含む配布物は GPL 条件を受ける。
refs:
  - { rel: relates_to, target: DECISION-PHASE0-WORKSPACE-001 }
---

Owner 裁定 OD-001 で OpenDumper 本体は MIT を維持。libcdio-rs (GPL) と chdlady (AGPL) はライセンスのみを理由に除外せず、技術的必要性と配布条件で評価する。
