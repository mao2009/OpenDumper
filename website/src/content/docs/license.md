---
title: "License"
description: "OpenDumper is MIT-licensed; third-party tools keep their own licenses."
---

OpenDumper itself is released under the **MIT License**. The full text is in
[LICENSE](https://github.com/mao2009/OpenDumper/blob/main/LICENSE).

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

See the repository `LICENSE` file for the complete, authoritative text.

## What the MIT license allows

Under the MIT license you may use, copy, modify, merge, publish, distribute,
sublicense and sell copies of OpenDumper, provided the copyright notice and
permission notice are included in all copies or substantial portions. The software is
provided **without warranty**, as stated in the license.

## Third-party components

Third-party software keeps its own license. OpenDumper's MIT license does not replace
those terms.

| Component | Role | License | Bundled? |
| --- | --- | --- | --- |
| cdrdao | Dumping backend, called as an external process | GPL-2.0 | **No** - installed by the user |
| toc2cue | TOC to CUE conversion, part of cdrdao | GPL-2.0 | **No** |
| Rust dependencies (`clap`, `serde`, `thiserror`, `nix`, ...) | Libraries linked into the binary | MIT / Apache-2.0 / MIT | Static link as recorded in `Cargo.lock` |
| Aaru / Redumper | Planned comparison backends; not started | GPL-3.0 per their projects | **No** |
| chdman | Planned CHD interoperability check | MAME project terms | **No** |

The runtime dumping backend in v0.1.0 is cdrdao. OpenDumper invokes it as a separate
program; it does not link cdrdao into the OpenDumper binary. Distribution obligations
for external tools are evaluated separately and are not assumed to disappear because
the tool runs as a separate process.

See [docs/dependencies.md](https://github.com/mao2009/OpenDumper/blob/main/docs/dependencies.md)
for the recorded dependency evaluation and license notes.

## Redistribution

If you redistribute OpenDumper, keep `LICENSE` with the binary and do not add
third-party programs to the same distribution without checking their terms. GPL tools
such as cdrdao are deliberately not bundled. Their obligations depend on how they are
combined or distributed, which is evaluated separately.

## What this page is not

This page summarizes project licensing for convenience. It is not legal advice, and
it does not state a legal conclusion about combined works or redistribution. Consult a
qualified professional for legal questions.

For how to contribute under the MIT license, see [Contributing](/OpenDumper/contributing/).
