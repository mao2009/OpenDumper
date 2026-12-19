---
id: DECISION-ANALYZERS-001
kind: decision
title: 開発支援アナライザーの導入方針
status: draft
summary: architecture/documentation/knowledge-base/quality-scope の 4 アナライザーを tools/analyzers 配下で完全 SHA 固定し、製品 Cargo workspace に含めない。required check 化は OD-015 で方針承認済みで、main 統合後に Issue #3 で設定する。
rationale: 製品の実行時依存とビルド時間を増やさず、取得元を固定して再現性を確保するため。違反・設定エラー・取得失敗は失敗として可視化し、無条件の成功扱いにしない。
refs:
  - { rel: relates_to, target: RULE-LAYER-DIRECTION-001 }
---

`ui-ux-analyzer-rs` は GUI 採用時に再検討する (Owner 指示)。
