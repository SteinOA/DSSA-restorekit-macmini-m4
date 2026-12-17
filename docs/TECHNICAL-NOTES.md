# Windows changes and remaining work

## Changes used in the successful case

1. **USB modes and drivers.** The early controller DFU/KIS/Recovery stages used the native Apple Windows interfaces. WinUSB was confined to the later Apple `VID_05AC&PID_1905` restore mode, with the restore interface class/subclass/protocol and bulk endpoints checked. The original broad `setup-driver` route must not be used.
2. **Strict identity decoding.** The observed USB serial descriptor advertised language 0x0409 and contained a valid CPID/ECID string followed by complete UTF-16 zero padding. The parser checks descriptor length/type, ASCII hex shape, optional separator, CPID and the selected ECID. It tolerates only a wholly zero suffix; it rejects embedded zeroes, nonzero suffix junk, truncation and another target's identity. The clean tests use synthetic identities.
3. **Native mux connection.** The Rust process and native C runtime did not observe environment changes in the same way. A Rust TCP check of the private listener could pass while native `libusbmuxd` still selected Apple's port. The Windows private build now directs the native C client to **127.0.0.1:27016** explicitly. A native C device-list request, with server-side acceptance evidence, is checked before firmware transfer. Apple's own listener on 127.0.0.1:27015 is retained.
4. **Transitions.** Device removal/arrival predicates were corrected for controller PortDFU to SoC Recovery. A valid restore serial is preserved when the final restore-mode device appears. There is no automatic physical restore retry loop.
5. **Cleanup.** For the verified case, the temporary driver and certificate were removed after the final boot and USB disconnection. The generated private key was also confirmed absent. No testsigning or signature-enforcement bypass was used. Defender real-time and tamper protection were confirmed enabled at the end.

Microsoft documents that [`getenv` reads CRT environment state](https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/getenv-wgetenv?view=msvc-170). This was relevant to the native connection bug. WinUSB's inability to change the device configuration after the initial configuration is a [documented Windows limitation](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/configuring-usb-devices); repeated configuration-change attempts are not a reason to change unrelated Apple drivers.

## Clean engineering revision

The original one-device build is kept separately. This package removes that owner's hardcoded device identities. The Windows pilot requires the operator to supply both the initial controller ECID and the intended M4 SoC ECID, plus a local IPSW. It starts only with the M4 PortDFU controller (`PID_F014`) and a distinct target SoC identity. Starting directly in SoC DFU/Recovery is rejected. The CLI and library both check the initial controller before the private mux starts; zero does not mean wildcard. A PortDFU transition remains restricted to that explicit pair.

Only one target Mac should be connected. The operator must independently verify that the supplied controller and SoC identities belong to the same Mac; PortDFU alone does not prove that relationship. This is deliberately an operator-assisted pilot: automatic safe discovery of the SoC identity is still a product task.

The fixed native port and strict descriptor behavior are retained. A fresh Windows build must select the MinGW Windows backend explicitly when configuring the native libraries. The generic upstream driver installer is disabled in this pilot.

## Work needed before a customer release

- Validate the generalized executable on a separate physical Mac mini M4 and Windows PC; CI cannot simulate a successful DFU hardware restore.
- Complete a reviewed driver installation and crash-recovery flow confined to PID_1905, with explicit consent and verifiable cleanup. No reusable personal signing certificate is shipped here.
- Test Windows versions, Apple Devices driver versions, Secure Boot/HVCI and first-use mode transitions.
- Improve target selection without accepting arbitrary Apple devices during mode changes.
- Validate firmware availability and compatibility at execution time; the successful case used 15.6.1/24G90, not a claim about every macOS version.

There is no validated Mac Studio/Ultra or 4/8 TB implementation in this package. Any such hardware collaboration requires the exact model and a compatible module to be confirmed by the supplier.
