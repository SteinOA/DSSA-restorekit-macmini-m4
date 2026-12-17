# Windows restore procedure — technical users

This guide brings the engineering workflow and the evidence together in this repository. It is for developers and operators who can build native Windows software, inspect USB identities and manage drivers.

**Demonstrated result:** Stein Aune restored a Mac mini M4 (Mac16,10) with an empty Expand Mac mini 2 TB module from a Windows x64 PC on 24 October 2026, without a second Mac. It reached macOS Setup Assistant. The original run used a device-specific build; this repository contains its generalized successor.

See [the case and source evidence](VERIFIED-CASE.md). The historical archive is a reference, not a required download for understanding this guide.

## 1. Prepare the Mac, account and backup

Full Restore erases the target Mac's installed SSD. Check a readable backup before removing the old module. Follow the module supplier's [installation guide](https://expandmacmini.com/pages/diy-guide) for the physical replacement.

Confirm that you can sign in to the Apple Account associated with the Mac. Where macOS is accessible, turn off Find My Mac before dismantling it, following [Apple's Activation Lock instructions](https://support.apple.com/en-gb/102541). If it is already offline, use Apple's instructions for your own device.

Activation Lock and FileVault are different: Activation Lock concerns activation of the Mac; FileVault protects access to its data. This workflow does not bypass either protection or recover encrypted data. It does not require an Apple Account password to be entered into RestoreKit. Disabling FileVault is not a prerequisite established by the documented empty-replacement-SSD case.

The validated hardware case is Mac16,10 with that 2 TB module. Other models, storage modules and macOS versions require their own tests.

## 2. Obtain and build the generalized source

Use a short Windows checkout path:

```powershell
git clone https://github.com/SteinOA/DSSA-restorekit-macmini-m4.git C:\src\dssa-m4
Set-Location C:\src\dssa-m4
git rev-parse HEAD
```

Save the revision with your test record. Follow [BUILD.md](BUILD.md) for MSYS2 UCRT64, the Rust Windows GNU host toolchain, native dependencies, build environment variables and the release build command. Use a fresh build directory; keep the flattened native source and local patches intact.

Run the documented pure-data fixtures and identity oracle before connecting a Mac. Those tests check parsing and target rejection; they do not exercise USB hardware. Prior build and test outcomes are in [VALIDATION.md](VALIDATION.md) and [engineering-validation.json](../evidence/engineering-validation.json).

After a successful build, from the repository root in PowerShell:

```powershell
$restoreExe = (Resolve-Path -LiteralPath '.\engine\target\x86_64-pc-windows-gnu\release\restorekit.exe').Path
& $restoreExe --help
& $restoreExe restore --help
Get-FileHash -LiteralPath $restoreExe -Algorithm SHA256
```

Record the hash of your own executable. Do not substitute the original successful executable's hash: it identifies a different, personalized build.

## 3. Obtain and verify the local firmware

The original restore used `UniversalMac_15.6.1_24G90_Restore.ipsw`. The [firmware reference](../evidence/firmware-reference.json) includes its Apple CDN URL, byte count and SHA-256. The firmware itself is not included.

The stored signing status is historical. Before a new attempt, verify that Apple still permits restoration of the selected firmware for the target. This repository does not establish current signing availability. A different firmware version is a new test combination.

After downloading the referenced file, set the real local path and compare both its size and SHA-256:

```powershell
$ipsw = 'C:\firmware\UniversalMac_15.6.1_24G90_Restore.ipsw'
(Get-Item -LiteralPath $ipsw).Length
Get-FileHash -LiteralPath $ipsw -Algorithm SHA256
```

Recorded size: **16,814,137,790 bytes**.
Recorded SHA-256: `3d87686b691ac765eb6a6b3082b2334e2af9710096a00432dd519af89ff2ea78`.

The CLI requires a local `--ipsw` in this Windows pilot. A matching filename alone is insufficient.

## 4. Resolve the two hardware prerequisites

### Target identity

The generalized code takes both identities explicitly, rather than compiling the owner's identity into the executable:

| Parameter | Meaning |
| --- | --- |
| `--ecid` | Initial PortDFU controller ECID. |
| `--target-soc-ecid` | Intended M4 SoC ECID for the same physical Mac. |

These are distinct, nonzero values. The operator must independently establish that they belong to the same Mac. A list of the initial PortDFU device does not establish the SoC identity. Automatic collection and pairing are not implemented here; there is no documented universal one-command recipe for obtaining the pair.

The pilot starts in controller PortDFU (`PID_F014`) and checks the selected M4 identity. Starting directly in SoC DFU/Recovery is rejected. Do not copy the original owner's values or disable the identity checks.

### Windows drivers

Prepare Apple Devices and the required Apple-native DFU/KIS/Recovery drivers on the test PC. The original case recorded Apple Devices **1.1540.24088.0 x64**; that is a tested version, not a minimum-version guarantee.

The later `VID_05AC&PID_1905` restore mode needs separately reviewed WinUSB handling. This repository does not contain a ready-to-install PID1905 package or an automated driver cleanup system. Its broad upstream `setup-driver` command is disabled.

The successful original case used this sequence:

1. Record the existing Apple driver packages and checksums.
2. With Apple USB devices disconnected, stage a package matching only PID1905. It used the built-in `winusb.sys`.
3. The original locally signed package required temporary certificate trust; its exact package and trust were recorded for removal.
4. Leave Apple's early-mode drivers and existing service in place throughout restoration.
5. After the restore process ended, remove only the temporary package/trust and verify cleanup.

A new operator must provide an equivalent reviewed driver lifecycle for their own PC, including failure and interruption handling. The original signing key is not distributed; this guide does not turn the historical certificate into a general distribution mechanism. No disabled signature enforcement, testsigning or disabled antivirus was used in the documented successful case.

**These two prerequisites are remaining engineering work, not hidden steps performed by the CLI.** If either is unresolved, the build and software tests can still be reviewed, but the hardware procedure is not ready to run.

## 5. Connect and enter DFU

Use a USB-C cable supporting data and charging, directly between the PC and the Mac's model-specific DFU port. Apple's [firmware recovery instructions](https://support.apple.com/en-us/108900) link to its port identification guide.

For a desktop Mac, disconnect power, hold the power button, reconnect power while holding it, and continue holding for up to ten seconds. A blank screen is expected in DFU. Apple's guide uses another Mac and Finder; this workflow checks detection from Windows:

```powershell
& $restoreExe --json list
```

Connect only the intended target. Verify the reported model, controller ECID and mode against the target you selected. Listing is a discovery check, not proof of the controller/SoC pairing.

Before proceeding, ensure that no other restore is active, that the private mux port `127.0.0.1:27016` is free, and that Apple's service on port 27015 is retained. Keep the PC awake and connected to power.

## 6. Run one supervised restore

Once the prerequisites above are satisfied, the generalized CLI invocation has this form. Replace the angle-bracket placeholders with your verified identities and actual paths:

```text
restorekit.exe --verbose restore --ecid <controller-ECID> --target-soc-ecid <SoC-ECID> --ipsw "<local-IPSW-path>" --cache-dir "<cache-directory>"
```

Use the executable built in step 2. A hexadecimal ECID should include `0x` to avoid ambiguity. **This command erases the target after confirmation.** The example keeps the interactive confirmation: it does not pass `--yes` or JSON restore mode.

The CLI checks the target before restoring. The implementation keeps the native C client on private port 27016 and checks the native device-list handshake before firmware transfer. See [TECHNICAL-NOTES.md](TECHNICAL-NOTES.md) for the fixes and [commands/restore.rs](../engine/crates/restorekit-cli/src/commands/restore.rs) for the orchestration.

Preserve the verbose output, error output, executable hash and source revision. Keep raw logs local because they can contain device identifiers. Do not disconnect the cable or change driver bindings during transfer. A stalled or failed run needs investigation; do not launch a second overlapping restore.

## 7. Verify boot and cleanup

The original successful run recorded exit code 0, device status `Restore Finished`, and 133 completed checkpoints with result 0. Stein then confirmed macOS Setup Assistant and language/user setup. The native restore took 10 minutes 55 seconds, excluding download, preparation, troubleshooting and cleanup.

For a new attempt, check the software outcome and the physical result separately:

- Confirm macOS boots into Setup Assistant and reports the intended storage capacity.
- After the restore process exits, verify that the private mux has stopped and Apple's service remains.
- Apply the cleanup plan from step 4, including after failure: remove only the temporary driver/trust introduced for this attempt.
- If a disconnected device entry holds a temporary package in use, identify that exact absent entry before removal. Do not remove unrelated devices or drivers.
- Record Windows and Apple driver versions, model/module, firmware version/hash, source revision, executable hash, stage failures and cleanup outcome.

The CLI alone does not verify all these Windows cleanup conditions.

## Evidence and next steps

The [verified-case page](VERIFIED-CASE.md) links the concise result, all completed checkpoints and their original source version. It distinguishes the recorded program results from the owner's boot confirmation and the generalized code's software tests.

A Windows wizard can turn this workflow into prompts such as “Connect the cable”, “Hold the power button”, “Mac detected” and “Restore finished”. It still needs automatic target discovery, the constrained driver lifecycle and physical validation of this generalized build. The technical guide and source remain available alongside that future interface.
