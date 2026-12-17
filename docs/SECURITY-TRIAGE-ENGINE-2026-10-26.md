# Dependency triage — 26 October 2026

This review concerns the maintained supplier evaluation source. Both repositories remain private. No driver, certificate, firmware, account setting or physical restore is changed by this work.

## Baseline and remediation

The baseline is commit `e164adcee50f50b068a7e26c04ddc509998a69ac` and [scheduled security run 40339232573](https://github.com/SteinOA/DSSA-Mac-mini-M4-Restore/actions/runs/40339232573). Its RustSec JSON reports 13 vulnerability matches in `engine/Cargo.lock`, plus the Tokio unsoundness warning and an unmaintained `number_prefix` warning. The two standalone dongle lockfiles have zero vulnerability matches. Secret and ClamAV scans passed within their documented limits.

| Dependency | Baseline → candidate | Assessment |
| --- | --- | --- |
| plist / quick-xml | 1.9.0 / 0.39.4 → 1.10.3 / 0.42.0 | plist parses firmware metadata and private-mux responses. Upgrade through plist's supported dependency range rather than forcing an incompatible quick-xml version. XML CPU/memory exhaustion advisories: RUSTSEC-2026-0194 and -0195. |
| rustls | 0.23.41 → 0.23.46 | reqwest uses rustls for HTTPS metadata/downloads; TLS handshake handling matters. Brotli is not enabled in the CLI feature tree, and no custom session-store Debug logging is present in application source. Update all four findings rather than suppressing conditional findings: RUSTSEC-2026-0285, -0346, -0348, -0349. |
| rustls-webpki | 0.103.13 → 0.103.16 | Certificate verification is used by HTTPS. Treat distrust handling as relevant: RUSTSEC-2026-0382. |
| webpki-roots | 1.0.8 → 1.0.11 | HTTPS uses these bundled trust anchors. Removes the affected root: RUSTSEC-2026-0381. |
| quinn-proto | 0.11.15 → 0.11.19 | Present in the lockfile but absent from the active default Windows CLI dependency tree: reqwest's HTTP/3 feature is not enabled. Still update the locked optional dependency to cover RUSTSEC-2026-0338 through -0342. |
| tokio | 1.52.3 → 1.54.1 | RUSTSEC-2026-0386 concerns Unix AsyncFd, not this Windows path. Update nevertheless to remove the unsoundness warning for other builds. |

`number_prefix` 0.4.0 remains a transitive dependency of the CLI's indicatif 0.17.11 progress display. RUSTSEC-2025-0119 is an unmaintained-package warning with no patched version, not one of the 13 vulnerability matches. Replacing the progress-display dependency is separate compatibility work; this warning remains visible and is not ignored in audit configuration.

The two separate dongle firmware lockfiles also retain unmaintained-package warnings for `bare-metal` 0.2.5 (RUSTSEC-2026-0110), `paste` 1.0.15 (RUSTSEC-2024-0436), and `proc-macro-error2` 2.0.1 (RUSTSEC-2026-0173). They are not dependencies of the Windows CLI. No dongle firmware is built or distributed by this change. Any future dongle release needs its own maintenance migration and hardware validation. The audit summary now lists warnings explicitly, even when the vulnerability audit exits zero.

GitHub's repository-level Dependabot alert #1 independently identifies rustls GHSA-2mjx-qc3c-rqvc (medium severity), fixed from 0.23.45. The candidate selects 0.23.46. The alert on the default branch remains open until the fix reaches that branch; a clean PR audit does not close it by itself.

Sources: [XML CPU exhaustion](https://rustsec.org/advisories/RUSTSEC-2026-0194.html), [XML namespace allocations](https://rustsec.org/advisories/RUSTSEC-2026-0195.html), [certificate distrust](https://rustsec.org/advisories/RUSTSEC-2026-0382.html), [root certificates](https://rustsec.org/advisories/RUSTSEC-2026-0381.html), [Tokio I/O safety](https://rustsec.org/advisories/RUSTSEC-2026-0386.html). All advisory IDs and patched ranges were taken from the downloaded baseline RustSec report. Reachability comments are source/feature-tree assessments, not exploit tests.

## Original archive

`SteinOA/DSSA-restorekit-macmini-m4` is a historical archive of the original successful restore, not the maintained distribution source. Its original Rust and JavaScript lockfiles retain known findings. Do not rewrite those lockfiles, suppress alerts, or present its old executable as fixed by this supplier-source change. The archived desktop JavaScript application is absent from the supplier package.

## Validation and remaining boundaries

Candidate build, regression tests and a fresh audit must be recorded before calling remediation complete. The identity oracle remains synthetic; no CI run or dependency-only rebuild validates a physical restore.

RustSec covers Rust package advisories, not the flattened native C stack, a separately installed OpenSSL/libusb build, Windows drivers or an eventual downloadable executable. These need separate version/provenance review and artifact checks before a customer release. A successful audit means no matching known vulnerability in that audit database, not proof that the whole product is secure.

**Additional native dependency finding:** the locked optional `openssl-src` package is `300.6.1+3.6.3`. A targeted Cargo update found no newer compatible package on 26 October. [OpenSSL's 3.6 release notes](https://openssl-library.org/news/openssl-3.6-notes/) record security fixes after OpenSSL 3.6.3, including releases 3.6.4 and 3.6.5. Do not treat a clean RustSec report as clearing this fallback. The documented Windows build explicitly sets `OPENSSL_NO_VENDOR=1` and uses an installed OpenSSL 3.6.5; the actual openssl-sys build output records `version_number=30600050` and static ssl/crypto linkage. Builds that omit that environment setting may select the older bundled source and are not approved for distribution by this review. Deciding whether to remove vendoring or integrate a newer verified OpenSSL source requires a separate native-build change and regression review. This remains a customer-release blocker.

The generalised source has still never completed a physical restore. Publication of experimental source and release of a customer restore tool are different decisions; this change grants neither automatic release approval nor permission to make a repository public.
