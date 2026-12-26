---
title: "Compatibility"
description: "Platforms, drives and quality states verified for OpenDumper v0.1.0, including known limitations."
---

Compatibility is reported only from what was actually observed. A platform being
listed here does not mean every disc for it is supported or verified.

## Platforms and media

| Platform | Status | Evidence |
| --- | --- | --- |
| PC Engine CD-ROM² | **Real-media verified** | One Mixed Mode disc (5 tracks). DATA integrity, CD-DA reversibility and a libcdio comparison were checked. The Owner confirmed boot, control and BGM/voice playback in Geargrafx. The BGM source being CD-DA and a quantitative comparison are **Real-media unverified**. |
| PlayStation | **Real-media verified** for one data-only disc | Bushido Blade 2 (SLPS-01294), DATA only. The Owner confirmed boot, audio and control in DuckStation. PS1 **CD-DA mixed media is Real-media unverified**. |
| Other platforms | **Not supported** | No platform identification or media handling. |
| DVD / Blu-ray / PS2 / GD-ROM | **Not supported** | CD-family media only. |

The verified discs are not bundled or reproduced. Only the results are recorded in
`docs/mvp.md`.

## Drive compatibility

| Item | Value |
| --- | --- |
| Drive tested | `hp HLDS DVDRW GUD1N (LD04)` at `/dev/sr0` |
| Number of drives tested | **One** |
| Requirement | MMC-compliant CD-capable optical drive |
| Other drives | **Real-media unverified**. Drive-dependent limitations are expected. |

:::caution[One drive is not a compatibility matrix]
Capabilities are not inferred from a spec sheet or from another drive. Different
drives may behave differently, especially for audio offset and error reporting.
:::

## Quality states

Job state and preservation quality are separate. A completed job is not a verified
image.

| State | Meaning |
| --- | --- |
| `UNKNOWN` | No quality evidence, or the state cannot be determined. |
| `READ_COMPLETE` | The backend exited successfully and basic artifact checks passed. It does not guarantee sector accuracy, the absence of C2 errors, subchannel contents or agreement with an external reference. |
| `CONSISTENT` | Multiple reads agreed. This is not proof of authenticity. |
| `VERIFIED` | The whole disc matched an external trusted reference. |
| `DEGRADED` | Information is missing or a documented fallback was used. |

The current cdrdao path reaches **`READ_COMPLETE`**, not `VERIFIED`.

## Known limitations

| Limitation | Status |
| --- | --- |
| Audio read offset | Uncorrected (accepted by the Owner). |
| C2 error detection | Not implemented. |
| Redump DAT matching | Not implemented. |
| Aaru / Redumper comparison | Not performed. |
| Drive coverage | One drive measured. |
| Subchannel | Requestable with `bin-toc` only; content not validated. |
| PS1 CD-DA mixed media | Unverified. |
| PCE BGM source and playback quantification | Unverified. |
| Write / burn compatibility | Unverified. |
| Clean OS environment | Unverified. |
| CHD output | Not implemented. |
| MCP server, GUI | Not implemented / not decided. |
| SCSI replay | Not implemented (Owner-approved deferral). |

## Platform support

The current official support is **Linux x86_64 with glibc**; the installer also supports only that
platform. Linux First does not mean Linux only: Linux ARM64, Linux musl, Windows WSL2, native
Windows and macOS are design goals in the backlog, not supported or verified platforms. No
timeline is promised, and WSL2 drive access would be evaluated separately from file
conversion/analysis. See the repository's `docs/platform-support.md` for the policy.

## What is verified in v0.1.0

- Basic dump, platform identification and emulator acceptance for PCE Mixed Mode and
  PS1 data-only media.
- TOC/BIN and CUE/BIN output.
- PCE CD-DA conversion reversibility.
- External libcdio comparison: 36,642,984 PCE audio samples matched with 0 differences,
  and PS1 raw sectors matched.
- Repeatability on the same drive and media.

Not verified: PS1 CD-DA mixed media, PCE BGM source kind and quantitative comparison,
write compatibility, subchannel integrity, multiple drives, a clean OS environment and
Aaru/Redumper comparison. Deferred items are tracked in Issue #41; a deferral is not a
verification success.

OpenDumper does **not** guarantee Redump compliance or complete dumping quality.
`READ_COMPLETE` and basic real-media acceptance are not proof of data authenticity.

See [Supported Formats](/OpenDumper/supported-formats/) for format details and
[Getting Started](/OpenDumper/getting-started/) for usage.
