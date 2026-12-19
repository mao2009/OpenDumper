---
id: FACT-DEV-ENV-001
kind: fact
title: Phase 0 開発環境の実測値
status: draft
evidence_status: measured
summary: 2026-12-19 の開発機は Zorin OS 18.2 x86_64、Rust 1.100.1。光学ドライブは /dev/sr0 に hp HLDS DVDRW GUD1N (firmware LD04) が見えた。cdrdao 1.2.4 と toc2cue は導入済み、chdman/redumper/cdparanoia/sg3_utils は未導入。
rationale: 環境は変化しうるため、これは 1 台の開発機での実測であり一般化しない。
---

取得方法: `uname -m`, `rustc --version`, sysfs, `cdrdao drive-info --device /dev/sr0`, `command -v`。
