# Engineering build and data-only tests

No hardware restore is part of these build or test steps. Keep the Mac disconnected when reviewing the package.

## Pure-data tests

From the repository root, with GCC or Clang:

```sh
cc -std=c11 -Wall -Wextra -Werror -O2 engine/crates/restorekit-sys/vendor/usbmuxd/tests/restore_identity_fixtures.c -o fixtures
cc -std=c11 -Wall -Wextra -Werror -O2 tests/target_identity_oracle.c -o oracle
./fixtures
./oracle
```

The oracle checks 60,000 deterministic cases against two synthetic target identities. It compares independent acceptance decisions and buffer canaries. It does not link libusb, call a device API, install a driver or alter trust. The Linux CI jobs additionally enable AddressSanitizer and UndefinedBehaviorSanitizer; the Windows CI job uses MSVC through `tests/run-windows-engine.cmd`.

## Windows executable

Security review on 26 October found that the locked optional OpenSSL source is 3.6.3, which predates later upstream security fixes. For this evaluation, the explicit `OPENSSL_NO_VENDOR=1` path below must use a verified, updated installation (the reviewed Windows environment uses OpenSSL 3.6.5). Omitting this setting can silently select the older bundled source. See [the native dependency finding](SECURITY-TRIAGE-ENGINE-2026-10-26.md); a clean RustSec audit does not cover it.

The native stack requires **MSYS2 UCRT64**, the **Rust Windows GNU host toolchain** and a C/autotools/CMake build environment. A Rust MSVC host with only a GNU target installed is insufficient for this build's native tooling. Required packages include UCRT64 GCC, CMake, Ninja, pkg-config, libusb and OpenSSL, plus autoconf, automake, libtool, make, patch and Perl. Consult `engine/crates/restorekit-sys/build.rs` for the actual dependency configuration. Rust dependencies are locked in `engine/Cargo.lock`; the native source is flattened in `engine/crates/restorekit-sys/vendor`.

In an MSYS2 UCRT64 shell, after installing the toolchain and dependencies:

```sh
rustup toolchain install stable-x86_64-pc-windows-gnu
cd engine
export RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu
export OPENSSL_NO_VENDOR=1
export OPENSSL_STATIC=1
export OPENSSL_DIR=C:/msys64/ucrt64
export CC=gcc
export CXX=g++
export CMAKE_GENERATOR=Ninja
# Use a short, fresh absolute path outside the source tree for libzip.
export RESTOREKIT_ZIP_BUILD_DIR=C:/dssa-build/zip
cargo build --release --locked -p restorekit-cli --target x86_64-pc-windows-gnu
```

Adapt the OpenSSL and libzip paths to the actual MSYS2 installation and build directory. The tested local development build used existing cached Rust dependencies with `--offline`; a new machine needs to fetch the locked dependencies first. The native Windows configure calls explicitly use `--host=x86_64-w64-mingw32` to select the Windows backend. Do not copy an old native build cache from a different backend or source revision.

The binary is produced under `engine/target/x86_64-pc-windows-gnu/release/`. No binary or release installer is shipped for the generalized source; the executable in `bin/` is the original device-locked build. Keep build output out of Git.

## Operator-assisted restore pilot

On Windows, restores go through `restorekit dssa restore --ipsw <file>`. Only the pinned macOS 15.6.1 (24G90) file is accepted, checked before any USB access. The target is found on the bus, the first SoC after PortDFU is pinned by the rules in `restorekit/src/identity.rs`, and PID1905 is authorized only at the stop before erasing. This is not hardware validation.

Read the CLI's `restore --help` and the technical notes. Do not run a restore or `dssa driver install` until this has been authorized for that PC: the driver helper adds a temporary trusted certificate and a driver package. The generic upstream `setup-driver` route is disabled. `dssa-driver-helper` has only been run on disposable GitHub machines with no Mac attached, so whether it binds to a Mac is not known. This document intentionally supplies build and test steps rather than an unchecked end-user restore command.

[PROCEDURE.md](PROCEDURE.md) documents the earlier two-ECID workflow from `main` (`restore --ecid --target-soc-ecid`). On this branch that entry point is refused on Windows and replaced by `restorekit dssa driver install`, `restorekit dssa restore` and `restorekit dssa cleanup`.
