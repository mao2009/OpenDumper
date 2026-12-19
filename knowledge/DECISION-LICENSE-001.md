---
id: DECISION-LICENSE-001
kind: decision
title: MIT を維持する
status: confirmed
summary: OpenDumper 本体は MIT を維持する (OD-001)。第三者ツールの配布義務は技術構成と同梱形態に依存するため、GPL/AGPL/MPL も候補として評価する。初期構成では具体的な必要がない libcdio 等をリンクしない。
rationale: 既存設定を尊重しつつ、ライセンスを技術選定の早期除外理由にしない (PRD-011)。MIT コードは GPL プロジェクトに取り込めるが、GPL を含む配布物は GPL 条件を受ける。
refs:
  - { rel: relates_to, target: DECISION-PHASE0-WORKSPACE-001 }
---

Owner 裁定 OD-001 で OpenDumper 本体は MIT を維持。libcdio-rs (GPL) と chdlady (AGPL) はライセンスのみを理由に除外せず、技術的必要性と配布条件で評価する。
