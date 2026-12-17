use std::ffi::{c_void, CString};
#[cfg(target_os = "windows")]
use std::ffi::{c_int, c_uint};
use std::path::Path;
use std::sync::{Arc, Mutex};

use restorekit_sys as sys;

#[cfg(target_os = "windows")]
use crate::bus_guard::NusbBus;
use crate::error::{Error, Result};
#[cfg(target_os = "windows")]
use crate::pilot::{GateDecision, Session, Stop};
use crate::progress::{Event, ProgressFn};

/// How to restore the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Full restore, erasing all data (`FLAG_ERASE`).
    Erase,
    /// Update-style restore that preserves user data ("revive").
    Revive,
    /// Destroy the encryption (media) key and stop — the effaceable wipe runs
    /// but the OS is not reinstalled, leaving the Mac wiped and OS-less. Fast
    /// key destruction for decommissioning; requires a later restore to be
    /// usable again (`FLAG_ERASE | FLAG_OBLITERATE_ONLY`).
    Obliterate,
}

/// Outcome of the encryption-key obliteration check for an erase restore.
///
/// On Apple Silicon and T2 the media key that encrypts all user data lives in
/// effaceable storage managed by the SEP; an erase restore reformats that
/// region, destroying the key and cryptographically shredding the old data. The
/// key itself is never readable, so the strongest signal available is the
/// device's own report in the restore log — we scan for it and classify here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Obliteration {
    /// Revive restore — no erase requested, so nothing is obliterated.
    NotApplicable,
    /// The device reported the effaceable storage was formatted (media key
    /// destroyed). `evidence` is the log line that confirmed it.
    Confirmed { evidence: String },
    /// The device reported the effaceable format failed. `evidence` is the log
    /// line. The old key may still be present — treat the wipe as unproven.
    Failed { evidence: String },
    /// The erase restore itself succeeded but no obliteration signal appeared in
    /// the device log. The signal may simply not cross to the host on this
    /// model/OS; re-run with `--verbose` to inspect the full device log.
    Unconfirmed,
}

impl Obliteration {
    /// Machine-readable status tag (matches [`Event::Obliteration`]).
    pub fn status(&self) -> &'static str {
        match self {
            Obliteration::NotApplicable => "not_applicable",
            Obliteration::Confirmed { .. } => "confirmed",
            Obliteration::Failed { .. } => "failed",
            Obliteration::Unconfirmed => "unconfirmed",
        }
    }

    /// The device log line that produced this verdict, if any.
    pub fn evidence(&self) -> Option<&str> {
        match self {
            Obliteration::Confirmed { evidence } | Obliteration::Failed { evidence } => {
                Some(evidence)
            }
            _ => None,
        }
    }
}

/// Accumulates obliteration signals seen in the restore log stream. Failure
/// dominates success; the first line of each kind is kept as evidence.
#[derive(Default)]
struct ObliterationScan {
    confirmed: Option<String>,
    failed: Option<String>,
}

impl ObliterationScan {
    fn observe(&mut self, line: &str) {
        let l = line.to_ascii_lowercase();
        // Primary signal, verified on a real M1 (MacBookPro17,1) erase restore:
        // the device forwards its effaceable-media-key wipe to the host as a
        // restore checkpoint, e.g.
        //   Checkpoint completed id: 0x61F (format_effaceable_storage) result=0
        // `result=0` is success; any non-zero code is a failed wipe. The
        // "started" line has no `result=` and is ignored. This crosses the USB
        // link; `restored_update`'s on-device syslog string does not.
        if l.contains("format_effaceable_storage") {
            if let Some(code) = l
                .split("result=")
                .nth(1)
                .and_then(|s| s.split_whitespace().next())
            {
                if code == "0" {
                    self.confirmed.get_or_insert_with(|| line.to_string());
                } else {
                    self.failed.get_or_insert_with(|| line.to_string());
                }
            }
            return;
        }
        // Fallback: `restored_update`'s textual report, in case some model/OS
        // surfaces it to the host instead of (or before) the checkpoint.
        const FAIL: &[&str] = &[
            "failed to format effaceable storage",
            "error formatting effaceable storage",
        ];
        const OK: &[&str] = &["effaceable storage formatted successfully"];
        if self.failed.is_none() && FAIL.iter().any(|m| l.contains(m)) {
            self.failed = Some(line.to_string());
        } else if self.confirmed.is_none() && OK.iter().any(|m| l.contains(m)) {
            self.confirmed = Some(line.to_string());
        }
    }

    fn result(&self) -> Obliteration {
        if let Some(e) = &self.failed {
            Obliteration::Failed {
                evidence: e.clone(),
            }
        } else if let Some(e) = &self.confirmed {
            Obliteration::Confirmed {
                evidence: e.clone(),
            }
        } else {
            Obliteration::Unconfirmed
        }
    }
}

/// Human name for an idevicerestore progress step.
fn step_name(step: i32) -> &'static str {
    match step {
        sys::RESTORE_STEP_DETECT => "detecting device",
        sys::RESTORE_STEP_PREPARE => "preparing",
        sys::RESTORE_STEP_UPLOAD_FS => "uploading filesystem",
        sys::RESTORE_STEP_VERIFY_FS => "verifying filesystem",
        sys::RESTORE_STEP_FLASH_FW => "flashing firmware",
        sys::RESTORE_STEP_FLASH_BB => "flashing baseband",
        sys::RESTORE_STEP_FUD => "flashing firmware updater",
        sys::RESTORE_STEP_UPLOAD_IMG => "uploading image",
        _ => "restoring",
    }
}

static RESTORE_LOCK: Mutex<()> = Mutex::new(());

/// idevicerestore's restore path is stack-hungry (big local buffers, deep call
/// chains). That fits comfortably in the 8 MB main-thread stack on macOS/Linux
/// but overflows Windows' ~1 MB default, so we always run it on a thread with a
/// generous stack — and the same on every platform for consistency.
const RESTORE_STACK: usize = 64 * 1024 * 1024;

/// Bridges the C progress callback to a channel back to the caller's thread.
/// libidevicerestore runs on the restore worker thread; the caller's `progress`
/// closure (which may not be `Send`) stays on the calling thread.
unsafe extern "C" fn progress_trampoline(step: i32, step_progress: f64, userdata: *mut c_void) {
    if userdata.is_null() {
        return;
    }
    let tx = &*(userdata as *const std::sync::mpsc::Sender<Event>);
    let _ = tx.send(Event::RestoreStep {
        step: step.max(0) as u32,
        name: step_name(step).to_string(),
        progress: step_progress as f32,
    });
}

/// Total attempts for a restore that fails on a transient transport error (a
/// dropped USB write/read mid-transfer). Non-transport failures never retry.
/// A flaky USB-2 link can fully drop the device off the bus mid-ASR; each
/// attempt restarts from device detection, so allow a few of them.
#[cfg_attr(target_os = "windows", allow(dead_code))]
const RESTORE_ATTEMPTS: u32 = 5;

/// Pause between attempts, giving the target time to settle back into a
/// re-detectable state (recovery/DFU) after a failed restore. A full mid-ASR
/// disconnect reboots the Mac, which then falls back to DFU; 5s was too short
/// for that cycle, leaving the retry to fail with "Unable to discover device
/// mode" before the device reappeared.
#[cfg_attr(target_os = "windows", allow(dead_code))]
const RESTORE_RETRY_DELAY: std::time::Duration = std::time::Duration::from_secs(20);

/// Whether a failed restore is worth retrying: the log tail indicates the
/// device connection dropped mid-transfer rather than a real restore error
/// (bad firmware, TSS rejection, ...).
#[cfg_attr(target_os = "windows", allow(dead_code))]
fn is_transient_failure(err: &Error) -> bool {
    const MARKERS: &[&str] = &[
        // libimobiledevice property-list-service short write (e.g. -256).
        "Failed to send data",
        // restored read side dropped.
        "Could not read data",
        "Unable to receive message from FDR",
        "usb_bulk_transfer",
        // The target dropped off USB during the DFU→recovery reboot while the
        // stage-1 (iBEC/RestoreDCP) components were going over — almost always
        // recovers on another attempt once the device settles.
        "Unable to place device into recovery mode from DFU mode",
        "Unable to send iBoot stage 1 components",
    ];
    // The ASR filesystem push dropping mid-transfer (flaky USB) is transient, but
    // its signature gets buried: the device emits dozens of trailing errors (the
    // per-chunk send retries, then "Unable to discover device mode") that push
    // the real marker out of the short display tail. So scan a much larger slice
    // of the just-failed attempt's captured log for the ASR-drop signature.
    // These are specific to the transport push and never appear in a genuine
    // restore-operation failure, so they won't cause those to retry.
    const TRANSPORT_MARKERS: &[&str] = &["Unable to send data to ASR", "Unable to send filesystem"];
    let Error::RestoreFailed { log_tail, .. } = err else {
        return false;
    };
    MARKERS.iter().any(|m| log_tail.contains(m))
        || TRANSPORT_MARKERS
            .iter()
            .any(|m| sys::error_tail(500).contains(m))
}

#[cfg(target_os = "windows")]
pub(crate) fn probe_usbmux_endpoint(port: u16) -> Result<()> {
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, SocketAddr, TcpStream};
    use std::time::Duration;

    let probe = || -> std::result::Result<(), String> {
        if port != 27016 { return Err("only private loopback port27016 may be probed".into()); }
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let timeout = Duration::from_secs(3);
        let mut stream = TcpStream::connect_timeout(&address, timeout)
            .map_err(|e| format!("cannot connect to {address}: {e}"))?;
        stream.set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
        stream.set_write_timeout(Some(timeout)).map_err(|e| e.to_string())?;
        // usbmux protocol v1, plist message, tag 1. ListDevices is read-only;
        // an empty list is valid while the target is still in DFU.
        let request = br#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>MessageType</key><string>ListDevices</string><key>ClientVersionString</key><string>restorekit</string><key>ProgName</key><string>restorekit</string><key>kLibUSBMuxVersion</key><integer>3</integer></dict></plist>"#;
        let mut packet = Vec::with_capacity(16 + request.len());
        for word in [(16 + request.len()) as u32, 1, 8, 1] {
            packet.extend_from_slice(&word.to_le_bytes());
        }
        packet.extend_from_slice(request);
        stream.write_all(&packet).map_err(|e| e.to_string())?;
        let mut header = [0u8; 16];
        stream.read_exact(&mut header).map_err(|e| e.to_string())?;
        let word = |offset| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap());
        let size = word(0) as usize;
        if !(16..=1_048_576).contains(&size) || word(4) != 1 || word(8) != 8 || word(12) != 1 {
            return Err("invalid usbmux ListDevices response header".into());
        }
        let mut payload = vec![0; size - 16];
        stream.read_exact(&mut payload).map_err(|e| e.to_string())?;
        let reply = plist::Value::from_reader(std::io::Cursor::new(payload))
            .map_err(|e| format!("invalid usbmux response plist: {e}"))?;
        if reply.as_dictionary().and_then(|d| d.get("DeviceList")).and_then(plist::Value::as_array).is_none() {
            return Err("usbmux service did not return a DeviceList".into());
        }
        Ok(())
    };
    probe().and_then(|_| sys::probe_native_private_mux()).map_err(|message| Error::UsbmuxdFailed(format!(
        "private Windows usbmux protocol probe failed: {message}"
    )))
}

/// Check private mux startup, read-only ListDevices protocol, and guard teardown.
/// This does not erase or upload firmware. The unarmed target policy rejects all
/// PID1905 devices before opening them; this probes only the private server.
/// Run in a separate short-lived process: the Windows mux is single-use.
#[cfg(target_os = "windows")]
pub fn probe_private_mux(progress: ProgressFn) -> Result<()> {
    let _lock = RESTORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _mux = crate::usbmuxd::UsbmuxdGuard::start(progress)?;
    probe_usbmux_endpoint(27016)
}

/// Run a restore against the DFU device with the given ECID, streaming progress.
///
/// This links libidevicerestore statically; there is no external binary.
/// Retries transient transport failures from device detection. Windows refuses
/// this entry point, because restores there go through [`pilot_restore`].
pub fn restore(
    ipsw: &Path, ecid: u64, cache_dir: Option<&Path>, mode: Mode,
    verbose: bool, progress: ProgressFn,
) -> Result<Obliteration> {
    #[cfg(target_os = "windows")]
    {
        let _ = (ipsw, ecid, cache_dir, mode, verbose, progress);
        Err(Error::Usb("Windows restores go through `restorekit dssa restore`".into()))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _guard = RESTORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        // On Linux, start the embedded usbmuxd server so idevicerestore
        // can reach USB devices (restore mode) without an external daemon — unless a
        // parent process already started a shared one (parallel restores), which we
        // then reuse via the inherited USBMUXD_SOCKET_ADDRESS.
        #[cfg(target_os = "linux")]
        let _usbmuxd = if std::env::var_os("RESTOREKIT_SHARED_USBMUXD").is_some() {
            None
        } else {
            Some(crate::usbmuxd::UsbmuxdGuard::start(progress)?)
        };

        // Port DFU's controller ECID changes to the SoC ECID during the first
        // native pass. A retry must rediscover the target instead of pinning the
        // now-disconnected controller. Return a failure to the caller in that case.
        let max_attempts = {
            let port_dfu = crate::device::list()
                .map(|devices| devices.iter().any(|d| d.ecid == Some(ecid) && d.usb.pid == 0xf014))
                .unwrap_or(false);
            if port_dfu { 1 } else { RESTORE_ATTEMPTS }
        };
        let mut attempt = 1;
        loop {
            match restore_attempt(ipsw, ecid, cache_dir, mode, verbose, None, progress) {
                Ok(obliteration) => {
                    // The worker already emitted the Obliteration event (it fires on
                    // failure too); just close out the successful run.
                    progress(Event::Done);
                    return Ok(obliteration);
                }
                Err(e) if attempt < max_attempts && is_transient_failure(&e) => {
                    progress(Event::RestoreRetrying {
                        attempt,
                        max_attempts,
                        message: e.to_string(),
                    });
                    std::thread::sleep(RESTORE_RETRY_DELAY);
                    attempt += 1;
                }
                Err(e) => return Err(e),
            }
        }
    }
}

/// What the caller decides during a Windows pilot run.
#[cfg(target_os = "windows")]
pub struct PilotHooks<'a> {
    /// Asked before anything is sent to the device. Anything but true stops.
    pub confirm_cable: &'a mut dyn FnMut() -> bool,
    /// Asked on the restore thread at the stop in Recovery, before erasing.
    pub at_recovery: Box<dyn FnMut() -> GateDecision + Send + 'a>,
}

#[cfg(target_os = "windows")]
struct PilotContext<'a> {
    session: Session<NusbBus>,
    at_recovery: Mutex<Box<dyn FnMut() -> GateDecision + Send + 'a>>,
}

/// Judge a device arriving in the C engine. A panic must not cross into C.
#[cfg(target_os = "windows")]
unsafe extern "C" fn pilot_on_device(
    mode: c_int, cpid: c_uint, bdid: c_uint, ecid: u64, userdata: *mut c_void,
) -> c_int {
    let context = &*(userdata as *const PilotContext<'_>);
    let accepted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        context.session.on_device(
            u16::try_from(mode).unwrap_or(0),
            u16::try_from(cpid).unwrap_or(0),
            u8::try_from(bdid).unwrap_or(0),
            ecid,
        )
    }));
    c_int::from(accepted.unwrap_or(false))
}

/// The stop before erasing. The USB service may open PID 1905 only after this
/// has authorized one identity. Anything but 1 means stop.
#[cfg(target_os = "windows")]
unsafe extern "C" fn pilot_gate(ecid: u64, userdata: *mut c_void) -> c_int {
    let context = &*(userdata as *const PilotContext<'_>);
    let passed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut at_recovery = context.at_recovery.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(soc) = context.session.gate(ecid, &mut || (*at_recovery)()) else {
            return false;
        };
        if sys::restorekit_usb_set_target(0x8132, soc) != 0 {
            context.session.stop(Stop::UsbPolicyRefused);
            return false;
        }
        true
    }));
    c_int::from(passed.unwrap_or(false))
}

/// Restore the one Mac mini M4 on the bus from Windows, erasing it. One attempt
/// only, never repeated. Accepts only the pinned firmware, checked before any
/// USB access, and identifies the target as it goes (see [`crate::identity`]).
#[cfg(target_os = "windows")]
pub fn pilot_restore(
    ipsw: &Path, cache_dir: Option<&Path>, verbose: bool, hooks: PilotHooks<'_>, progress: ProgressFn,
) -> Result<Obliteration> {
    let _guard = RESTORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    progress(Event::Verifying);
    crate::firmware::verify_pinned(ipsw)?;

    let PilotHooks { confirm_cable, at_recovery } = hooks;
    let session = Session::new(NusbBus);
    session.find_controller().map_err(Error::PilotStopped)?;
    if !confirm_cable() {
        return Err(Error::PilotStopped(Stop::CableNotConfirmed));
    }
    let controller = session.find_controller().map_err(Error::PilotStopped)?;

    // Cleared after the USB service below has stopped.
    struct Target;
    impl Drop for Target {
        fn drop(&mut self) {
            unsafe { sys::restorekit_usb_set_target(0, 0); }
        }
    }
    let _target = Target;

    // Native Apple libirecovery handles DFU/KIS. Only final PID1905 restore
    // traffic uses the private libusb mux. Ignore shared-server inheritance;
    // never alter Apple's system listener or spawn a driver-binding watcher.
    let _usbmuxd = crate::usbmuxd::UsbmuxdGuard::start(progress)?;
    probe_usbmux_endpoint(27016)?;

    let context = PilotContext { session, at_recovery: Mutex::new(at_recovery) };
    let result = restore_attempt(
        ipsw, controller, cache_dir, Mode::Erase, verbose,
        Some(&context as *const PilotContext<'_> as usize), progress,
    );
    if let Some(stop) = context.session.stop_reason() {
        return Err(Error::PilotStopped(stop));
    }
    if result.is_ok() {
        progress(Event::Done);
    }
    result
}

/// One full pass of the restore: spawn the worker, pump progress, join.
fn restore_attempt(
    ipsw: &Path,
    ecid: u64,
    cache_dir: Option<&Path>,
    mode: Mode,
    verbose: bool,
    pilot_context: Option<usize>,
    progress: ProgressFn,
) -> Result<Obliteration> {
    #[cfg(not(target_os = "windows"))]
    let _ = pilot_context;
    // Route idevicerestore's logging through our capture sink (rather than its
    // default stdout dump) so it doesn't stomp on the progress UI and so we can
    // surface the real error text on failure. `verbose` also echoes to stderr.
    //
    // Capture at VERBOSE even when the user didn't ask for verbose output: the
    // effaceable-wipe confirmation we scan for (the `format_effaceable_storage`
    // checkpoint) is logged by idevicerestore at LL_VERBOSE, so a WARNING-level
    // threshold would drop it and every obliteration would read as unconfirmed
    // (fatal for `obliterate`). Echo to stderr stays gated on `verbose`, so
    // non-verbose runs still look quiet — they just capture more internally.
    sys::install_log_capture(verbose);
    sys::set_log_level(if verbose {
        sys::LL_DEBUG
    } else {
        sys::LL_VERBOSE
    });

    // Initialize idevicerestore's global progress mutex up front — some of its
    // progress functions lock it without a lazy-init guard, which crashes on
    // Windows (a CRITICAL_SECTION) if hit before the first `set_progress`.
    sys::init_progress();

    // idevicerestore's tagged progress bars (the "Uploading [====]" bars from
    // dfu.c/recovery.c) print straight to stdout unless we override their sink.
    // That raw output corrupts --json and interleaves with our progress UI, so
    // discard them; step-level progress still comes through the step callback.
    sys::suppress_tagged_progress();

    // Owned copies to hand to the worker thread.
    let ipsw = ipsw.to_path_buf();
    let cache_dir = cache_dir.map(Path::to_path_buf);
    let (tx, rx) = std::sync::mpsc::channel::<Event>();

    let worker = std::thread::Builder::new()
        .name("restore".into())
        .stack_size(RESTORE_STACK)
        .spawn(move || -> Result<Obliteration> {
            let ipsw_c = CString::new(ipsw.as_os_str().to_string_lossy().as_bytes())
                .map_err(|_| Error::Download("ipsw path contains a NUL byte".into()))?;
            let cache_c = cache_dir
                .map(|d| CString::new(d.as_os_str().to_string_lossy().as_bytes()))
                .transpose()
                .map_err(|_| Error::Download("cache path contains a NUL byte".into()))?;

            unsafe {
                let client = sys::idevicerestore_client_new();
                if client.is_null() {
                    return Err(Error::RestoreFailed {
                        status: -1,
                        log_tail: "idevicerestore_client_new returned null".into(),
                    });
                }
                // Ensure the client is always freed, even on early return.
                #[allow(clippy::redundant_closure_call)]
                let result = (|| {
                    sys::idevicerestore_set_ecid(client, ecid);
                    #[cfg(target_os = "windows")]
                    if let Some(context) = pilot_context {
                        sys::idevicerestore_set_dssa_hooks(
                            client,
                            Some(pilot_on_device),
                            Some(pilot_gate),
                            context as *mut c_void,
                        );
                    }
                    let flags = match mode {
                        Mode::Erase => sys::FLAG_ERASE,
                        Mode::Revive => 0,
                        Mode::Obliterate => sys::FLAG_ERASE | sys::FLAG_OBLITERATE_ONLY,
                    };
                    sys::idevicerestore_set_flags(client, flags);
                    sys::idevicerestore_set_ipsw(client, ipsw_c.as_ptr());
                    if let Some(cache) = &cache_c {
                        sys::idevicerestore_set_cache_path(client, cache.as_ptr());
                    }
                    sys::idevicerestore_set_progress_callback(
                        client,
                        Some(progress_trampoline),
                        &tx as *const std::sync::mpsc::Sender<Event> as *mut c_void,
                    );

                    // Stream each log line as an event for a live log window, and
                    // scan it for the device's effaceable-obliteration signals. The
                    // sink is cleared before the worker's own sender drops, so the
                    // caller's `rx` loop still terminates.
                    let tx_log = tx.clone();
                    let scan = Arc::new(Mutex::new(ObliterationScan::default()));
                    let scan_sink = Arc::clone(&scan);
                    // Full checkpoint messages the device reports, captured for the
                    // history audit trail (emitted by idevicerestore patch 0004):
                    // `CHECKPOINT_JSON <compact json>` and `CHECKPOINT_RAW <xml>`
                    // (the exact, lossless plist). Kept out of the evictable sys
                    // capture buffer so none are lost to log volume.
                    let ckpt_json = Arc::new(Mutex::new(Vec::<String>::new()));
                    let ckpt_raw = Arc::new(Mutex::new(Vec::<String>::new()));
                    let ckpt_json_sink = Arc::clone(&ckpt_json);
                    let ckpt_raw_sink = Arc::clone(&ckpt_raw);
                    sys::set_log_sink(Some(Box::new(move |level, line| {
                        scan_sink
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .observe(line);
                        if let Some(pos) = line.find("CHECKPOINT_JSON ") {
                            ckpt_json_sink
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push(line[pos + "CHECKPOINT_JSON ".len()..].to_string());
                        } else if let Some(pos) = line.find("CHECKPOINT_RAW ") {
                            ckpt_raw_sink
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push(line[pos + "CHECKPOINT_RAW ".len()..].to_string());
                        }
                        let _ = tx_log.send(Event::LogLine {
                            level,
                            line: line.to_string(),
                        });
                    })));
                    let rc = sys::idevicerestore_start(client);
                    sys::set_log_sink(None);
                    let obliteration = match mode {
                        Mode::Revive => Obliteration::NotApplicable,
                        Mode::Erase | Mode::Obliterate => {
                            scan.lock().unwrap_or_else(|e| e.into_inner()).result()
                        }
                    };
                    // Report the wipe verdict for BOTH outcomes: an erase can
                    // destroy the media key early and still fail later (e.g. the
                    // OS-image upload drops), and a refurb audit must capture
                    // that the key is gone regardless. Skip the noise event for a
                    // revive, which never obliterates.
                    if !matches!(obliteration, Obliteration::NotApplicable) {
                        let _ = tx.send(Event::Obliteration {
                            status: obliteration.status().to_string(),
                            detail: obliteration.evidence().unwrap_or_default().to_string(),
                        });
                    }
                    // Hand off the full checkpoint messages (device self-reported;
                    // not Apple-signed) for the history record, on success or
                    // failure alike.
                    let json =
                        std::mem::take(&mut *ckpt_json.lock().unwrap_or_else(|e| e.into_inner()));
                    let raw =
                        std::mem::take(&mut *ckpt_raw.lock().unwrap_or_else(|e| e.into_inner()));
                    if !json.is_empty() || !raw.is_empty() {
                        let _ = tx.send(Event::Checkpoints { json, raw });
                    }
                    if rc == 0 {
                        Ok(obliteration)
                    } else {
                        let tail = sys::error_tail(20);
                        let log_tail = if tail.is_empty() {
                            format!("idevicerestore_start returned {rc}")
                        } else {
                            tail
                        };
                        Err(Error::RestoreFailed {
                            status: rc,
                            log_tail,
                        })
                    }
                })();

                sys::idevicerestore_client_free(client);
                result
            }
        })
        .map_err(|e| Error::RestoreFailed {
            status: -1,
            log_tail: format!("failed to spawn restore thread: {e}"),
        })?;

    // Pump progress events on the calling thread until the worker drops its
    // sender (i.e. the restore has finished).
    for event in rx {
        progress(event);
    }

    worker.join().unwrap_or_else(|_| {
        Err(Error::RestoreFailed {
            status: -1,
            log_tail: "restore thread panicked".into(),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_names_have_fallback() {
        assert_eq!(
            step_name(sys::RESTORE_STEP_UPLOAD_FS),
            "uploading filesystem"
        );
        assert_eq!(step_name(999), "restoring");
    }

    #[test]
    fn obliteration_scan_classifies_signals() {
        // The real host-visible signal (verified on an M1 erase restore): a
        // restore checkpoint with a result code. The "started" line is not a
        // verdict; only the "completed … result=" line is.
        let mut s = ObliterationScan::default();
        s.observe("Checkpoint started   id: 0x61F (format_effaceable_storage)");
        assert_eq!(s.result(), Obliteration::Unconfirmed);
        s.observe("Checkpoint completed id: 0x61F (format_effaceable_storage) result=0");
        assert!(matches!(s.result(), Obliteration::Confirmed { .. }));

        // A non-zero checkpoint result is a failed wipe.
        let mut s = ObliterationScan::default();
        s.observe("Checkpoint completed id: 0x61F (format_effaceable_storage) result=5");
        assert!(matches!(s.result(), Obliteration::Failed { .. }));

        // Unrelated lines and the ambiguous "nothing to do" leave it unconfirmed.
        let mut s = ObliterationScan::default();
        s.observe("preparing NAND");
        s.observe("restored_update: effaceable storage is formatted, nothing to do");
        assert_eq!(s.result(), Obliteration::Unconfirmed);

        // Textual fallback still works; failure dominates a prior success.
        let mut s = ObliterationScan::default();
        s.observe("effaceable storage formatted successfully");
        assert!(matches!(s.result(), Obliteration::Confirmed { .. }));
        s.observe("failed to format effaceable storage");
        assert!(matches!(s.result(), Obliteration::Failed { .. }));
    }

    #[test]
    fn transient_failures_are_classified() {
        let transport = Error::RestoreFailed {
            status: -11,
            log_tail: "_restore_send_file_data: Failed to send data (-256)\n\
                       ipsw_extract_send: send failed"
                .into(),
        };
        assert!(is_transient_failure(&transport));

        let real = Error::RestoreFailed {
            status: -1,
            log_tail: "unable to get SHSH blobs for this device".into(),
        };
        assert!(!is_transient_failure(&real));

        assert!(!is_transient_failure(&Error::WaitTimeout));
    }
}

#[cfg(all(test, target_os = "windows"))]
mod dssa_target_tests {
    use super::*;
    #[test]
    fn native_start_refuses_without_the_target_policy() {
        let _lock = RESTORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Deliberately do NOT set an IPSW. Even if this guard regresses, native
        // start's existing missing-IPSW check prevents discovery. Assert the
        // specific rejection, so that fallback cannot falsely pass.
        unsafe extern "C" fn accept(_: c_int, _: c_uint, _: c_uint, _: u64, _: *mut c_void) -> c_int { 1 }
        unsafe extern "C" fn pass(_: u64, _: *mut c_void) -> c_int { 1 }
        type Hooks = (u64, sys::idevicerestore_dssa_on_device_t, sys::idevicerestore_dssa_gate_t);
        let cases: [Hooks; 4] = [
            (1, None, None),
            (1, Some(accept), None),
            (1, None, Some(pass)),
            (0, Some(accept), Some(pass)),
        ];
        for (controller, on_device, gate) in cases {
            sys::install_log_capture(false);
            unsafe {
                let client = sys::idevicerestore_client_new();
                assert!(!client.is_null());
                sys::idevicerestore_set_ecid(client, controller);
                sys::idevicerestore_set_dssa_hooks(client, on_device, gate, std::ptr::null_mut());
                let status = sys::idevicerestore_start(client);
                sys::idevicerestore_client_free(client);
                assert_eq!(status, -1);
            }
            assert!(sys::error_tail(5).contains("DSSA requires a controller ECID"));
        }
    }
    #[test]
    fn the_plain_entry_point_is_refused() {
        let result = restore(Path::new("not-a-firmware.ipsw"), 1, None, Mode::Erase, false, &mut |_| {});
        assert!(result.unwrap_err().to_string().contains("dssa restore"));
    }
    #[test]
    fn wrong_firmware_stops_before_any_usb_access() {
        let mut confirm = || -> bool { panic!("must not ask") };
        let hooks = PilotHooks {
            confirm_cable: &mut confirm,
            at_recovery: Box::new(|| -> GateDecision { panic!("must not ask") }),
        };
        let result = pilot_restore(Path::new("not-a-firmware.ipsw"), None, false, hooks, &mut |_| {});
        assert!(matches!(result, Err(Error::Io(_))));
    }
}
