# Start here — technical evaluation

## What you are receiving

This guide is for developers, technically experienced users and SSD suppliers evaluating the Windows restore implementation. The intended end user is an ordinary Windows PC owner who has fitted a compatible replacement storage module to a Mac mini M4 and needs to restore macOS without the USB-driver failures encountered in this case.

**Generalized source package:** `engine/` in this repository.
**Original case archive:** `source/`, `bin/`, `ops/` and `results/` in this repository, containing the original device-restricted executable, its source and the records of the successful attempt.
**Beginner-facing application:** a requested next deliverable, not an existing validated installer.

**Practical reading path:** follow [PROCEDURE.md](PROCEDURE.md) for the complete documented sequence, then use [BUILD.md](BUILD.md) and [TECHNICAL-NOTES.md](TECHNICAL-NOTES.md) for implementation details. The procedure identifies the two unresolved hardware prerequisites rather than presenting them as automated features.

## 1. Understand the demonstrated result

Read [the verified case and its evidence](VERIFIED-CASE.md), including the recorded result from Stein Aune's restore and the extract of all 133 completed checkpoints. One physical Mac mini M4 (Mac16,10), fitted with the owner's Expand Mac mini 2 TB module, was restored from Windows to macOS 15.6.1 / 24G90. The restore completed in 10 minutes 55 seconds, excluding preparation and download. The owner confirmed Setup Assistant.

Read [validation scope](VALIDATION.md) before interpreting any test result. The generalized revision builds and passes the documented software checks, but has not completed a physical restore on a second Mac. Other storage modules, capacities, firmware versions or Mac models are not validated here.

The later [single storage measurement session](STORAGE-TEST-AND-USER-PACKAGE.md) documents normal post-restore storage access and its limits; it is not another restore validation.

## 2. Review the changes that matter

Read [technical notes](TECHNICAL-NOTES.md), especially:
- Preserve native Apple Windows interfaces through the early USB modes.
- Confine any reviewed WinUSB handling to the intended later PID_1905 restore interface.
- Keep native libusbmuxd on the intended private local listener; a Rust-only connection check is insufficient.
- Enforce the selected controller and SoC identities across device-mode transitions.
- Clean up temporary driver/trust changes, including interrupted runs.

The old broad upstream driver setup route is disabled. Do not substitute it for the missing product installer.

## 3. Build without connecting a Mac

Follow [BUILD.md](BUILD.md) in an MSYS2 UCRT64 environment with the Rust Windows GNU host toolchain. It lists dependencies, environment variables, the locked release build command and the produced binary directory.

Start with the pure-data tests and benign CLI checks. No physical restore is part of those tests. Use a fresh build directory; do not reuse native build artifacts from a different backend.

## 4. Decide whether an operator-assisted hardware pilot can proceed

Use a Mac mini M4 (Mac16,10) that you own or are authorized to restore, a confirmed compatible module, a suitable USB data cable and a Windows test PC with the reviewed Apple driver prerequisites. Protect any needed data before the test: Restore erases the target Mac.

Two items are still engineering prerequisites, not beginner instructions:
1. A reviewed, consented PID_1905 driver-deployment and cleanup plan for that Windows PC.
2. Independently verified initial controller and intended SoC ECIDs belonging to the same Mac. Automatic safe discovery of this relationship is not implemented.

Do not guess ECIDs or borrow another device's identity. Do not disable Windows security, weaken identity checks or bypass Activation Lock. Read the CLI's restore help and use the explicitly supported local IPSW for the evaluation.

Both prerequisites must be resolved before a hardware restore. The build instructions and CLI help describe the generalized interface; the driver lifecycle and identity pairing require operator review.

## 5. Record the hardware result

For every pilot, record the source revision and executable hash, Windows/Apple-driver versions, target model, module capacity/supplier, IPSW version/hash, stage outcomes, errors and cleanup result. Keep device identities, credentials and raw inventories private.

A successful log is not enough on its own: verify that the Mac boots into Setup Assistant, storage capacity is correct and Windows driver cleanup is complete.

## 6. Turn the pilot into the user product

The customer should download a reviewed package, open a simple wizard, connect the correct Mac, follow DFU prompts and explicitly approve erasure. The application should handle the validated USB transitions, driver deployment and cleanup, progress and useful error reporting. Supply a short start guide and the full explanation.

Before promising plug-and-play behavior:
- Implement and physically test safe target discovery and the constrained driver lifecycle.
- Validate clean first-use and interrupted-run behavior on additional Windows PCs and Macs.
- Define the supported Windows/model/module/firmware matrix.
- Package dependencies and licensing correctly and define a supported signing/distribution route.

Compatibility with other suitable replacement modules is plausible but unproven; test each added combination. This does not imply that generic PC M.2 SSDs fit the proprietary Mac module connector.

## Technical feedback

Return non-sensitive findings against the exact revision reviewed. Include the relevant build or test result and distinguish software checks from physical restore outcomes. Keep device identities, credentials, raw logs and sensitive security reports out of public issues; follow [SECURITY.md](../SECURITY.md) for private reporting. The original device-specific build and its records are kept in the same repository, separate from `engine/`.
