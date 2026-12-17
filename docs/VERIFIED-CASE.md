# Verified case — Stein Aune's Mac mini M4 restore

Stein Aune / DSSA completed the following restore from a Windows PC without using a second Mac. This page identifies the recorded result and the evidence retained in this repository.

| Item | Confirmed value |
| --- | --- |
| Target computer | Apple Mac mini M4 (2024), Mac16,10 / j773gap |
| Internal replacement | Empty 2 TB removable SSD expansion module |
| Product name on invoice | SSD expansion module for Mac mini M4, 2 TB |
| Supplier | Expand Mac mini |
| Supplier operator | Fyde Innovations LTD |
| Host | Windows x64 PC, native Windows restore executable |
| Apple Devices package observed | 1.1540.24088.0, x64; this is the tested configuration, not a minimum-version claim |
| Firmware | UniversalMac_15.6.1_24G90_Restore.ipsw |
| Installed macOS | Sequoia 15.6.1, build 24G90 |
| Restore date | 24 October 2026, Europe/Oslo |
| Native restore interval | 21:13:03–21:23:58, 10 minutes 55 seconds |
| Program result | Exit 0; device reported Restore Finished |
| Completed checkpoints | 133; all reported result 0 |
| Normal boot | Owner's photos showed keyboard/mouse Setup Assistant; owner then began language/user setup |
| PC cleanup | Temporary RestoreKit driver package, certificate trust and private key removed; Apple drivers and service retained |

The module uses the Mac mini's proprietary removable-module format. The invoice does not identify the NAND manufacturer or a separate manufacturer part number; neither is inferred here. The seller describes the M4 module as incompatible with M4 Pro. Its [product page](https://expandmacmini.com/collections/all/products/ssd-m4) and [DIY guide](https://expandmacmini.com/pages/diy-guide) provide the seller's current specifications and restore guidance.

The 10:55 figure measures the final native restore process only. It excludes troubleshooting, firmware download, preparation, cleanup and macOS user setup. No storage performance, long-term reliability or other-capacity claim is made.

## Evidence included in this repository

| Evidence | What it establishes |
| --- | --- |
| [Compact case record](../evidence/verified-case.json) | Recorded machine/module, firmware, successful executable hash, restore outcome, boot confirmation and cleanup summary. |
| [Completed restore checkpoints](../evidence/physical-restore-checkpoints.json) | All 133 completed checkpoint records from the original result, in source order, with names, IDs and result codes; native start/end times, exit code and final status. |
| [Firmware reference](../evidence/firmware-reference.json) | Historical firmware filename, size, SHA-256 and Apple download URL. Historical signing status is not confirmation of current availability. |
| [Generalized-source validation](VALIDATION.md) | Separate build and software-test evidence for the later source revision; not a repeat physical restore. |

The checkpoint extract preserves the selected source values. In-progress events, device identities and certificate/device cleanup identifiers were omitted. The extract records its source repository, commit, file path and Git blob SHA.

**Program evidence:** the recorded native process returned exit code 0 and reported `Restore Finished`; all 133 completed checkpoints had result 0.

**Boot evidence:** the original record says Stein supplied photos of macOS keyboard/mouse Setup Assistant and confirmed language/user setup and audio. The photos themselves are not attached here. This is identified as the owner's confirmation, not a new independent observation.

These records document the original successful case. A repository link or checksum alone is not an independent hardware certification.

## Original archive and provenance

The original files are kept in this repository under `source/`, `bin/`, `ops/` and `results/`. They are the source archive for this case, not the generalized implementation to build for a different Mac. That is in `engine/`.

The evidence was extracted from the original [attempt 9 result at commit `01cfadcc`](https://github.com/SteinOA/DSSA-restorekit-macmini-m4/blob/01cfadcc32183a6acd63f4a220a91cf89d0b6ed5/results/attempt9-restore-result.json). The source Git blob is `28474e2089fab294d0aacaf3c8a15dcfa1b99446`. These fixed references keep the provenance identifiable if the archive's main branch changes.

The successful executable SHA-256 is `B59206BC8E7046FF696A87DF029BD919BCD6659E06E82D11DD940F67126D2F93`. The personalized executable is kept in `bin/windows-x64/` as a record. It accepts only the original Mac. The later source revision requires its own hardware validation.

For the engineering workflow, read [PROCEDURE.md](PROCEDURE.md).
