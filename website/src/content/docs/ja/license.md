---
title: "ライセンス"
description: "OpenDumper は MIT ライセンスです。サードパーティのツールはそれぞれのライセンスを保ちます。"
---

OpenDumper 自体は **MIT License** で公開されています。全文は
[LICENSE](https://github.com/mao2009/OpenDumper/blob/main/LICENSE) にあります。

以下はライセンス原文 (英語) です。法的な文言のため翻訳せず、そのまま引用します。

```text
MIT License

Copyright (c) 2026 loach

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

完全で正式な文言はリポジトリの `LICENSE` ファイルを参照してください。

## MIT ライセンスでできること

MIT ライセンスの下では、著作権表示と許諾表示をすべてのコピーまたは主要な部分に含めることを条件に、
OpenDumper のコピーを使用、複製、変更、結合、公開、配布、サブライセンス、販売できます。ソフトウェアは
ライセンスに記載のとおり、**無保証**で提供されます。

## サードパーティのコンポーネント

サードパーティのソフトウェアはそれぞれのライセンスを保ちます。OpenDumper の MIT ライセンスが
それらの条件を置き換えることはありません。

| コンポーネント | 役割 | ライセンス | 同梱 |
| --- | --- | --- | --- |
| cdrdao | 吸い出しバックエンド。外部プロセスとして呼び出す | GPL-2.0 | **いいえ** - 利用者が導入 |
| toc2cue | TOC から CUE への変換。cdrdao の一部 | GPL-2.0 | **いいえ** |
| Rust の依存 (`clap`、`serde`、`thiserror`、`nix` など) | バイナリにリンクされるライブラリ | MIT / Apache-2.0 / MIT | `Cargo.lock` に記録されたとおりに静的リンク |
| Aaru / Redumper | 計画中の比較用バックエンド。未着手 | 各プロジェクトにより GPL-3.0 | **いいえ** |
| chdman | 計画中の CHD 相互運用確認 | MAME プロジェクトの条件 | **いいえ** |

v0.1.0 の実行時の吸い出しバックエンドは cdrdao です。OpenDumper はこれを別のプログラムとして起動し、
cdrdao を OpenDumper のバイナリにリンクしません。外部ツールの配布上の義務は別途評価され、別プロセスで
動くという理由で消えると仮定はしません。

依存関係の評価とライセンスの記録は
[docs/dependencies.md](https://github.com/mao2009/OpenDumper/blob/main/docs/dependencies.md) (英語) を
参照してください。

## 再配布

OpenDumper を再配布する場合は、`LICENSE` をバイナリと一緒に保ち、サードパーティのプログラムを同じ
配布物に加える前にその条件を確認してください。cdrdao のような GPL ツールは意図的に同梱していません。
その義務はツールをどう組み合わせ、どう配布するかによって変わり、別途評価されます。

## このページが扱わないこと

このページは便宜のためにプロジェクトのライセンスを要約したものです。法的助言ではなく、結合著作物や
再配布について法的結論を示すものでもありません。法的な疑問は専門家に相談してください。

MIT ライセンスの下でのコントリビューションの方法は[コントリビューション](/OpenDumper/ja/contributing/)
を参照してください。
