//! The guided Windows restore. Fixed Norwegian text; no ECID is ever shown.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use restorekit::pilot::{GateDecision, Stop};
use restorekit::restore::{self, Obliteration, PilotHooks};
use restorekit::{Error, Event, Result};

/// Only an exact answer counts. Closed or failed input is no answer.
fn answer_is(input: &mut dyn BufRead, expected: &str) -> bool {
    let mut line = String::new();
    matches!(input.read_line(&mut line), Ok(n) if n > 0) && line.trim() == expected
}

fn ask(question: &str, expected: &str) -> bool {
    println!("\n{question}");
    print!("Skriv {expected} for å gå videre, alt annet stopper: ");
    let _ = std::io::stdout().flush();
    answer_is(&mut std::io::stdin().lock(), expected)
}

const CABLE_QUESTION: &str = "Programmet ser én Mac mini M4 i DFU-modus, men kan ikke se hvilken Mac det er.\n\
    Kontroller at kabelen går til Mac-en som skal gjenopprettes.";

const ERASE_QUESTION: &str = "Mac-en er i Recovery, og ingenting er slettet ennå.\n\
    Går du videre, slettes ALT på denne Mac-en. Programmet kan ikke se om disken er tom,\n\
    og det kan ikke bevise hvilken Mac kabelen går til. Du må selv være sikker.";

/// The driver helper's exit code for "nothing installed".
const NOTHING_INSTALLED: i32 = 3;

/// Lives beside this program. Nothing else is ever started as administrator.
fn helper_path() -> Result<PathBuf> {
    let helper = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("dssa-driver-helper.exe")))
        .filter(|path| path.is_file());
    helper.ok_or_else(|| {
        println!("Fant ikke dssa-driver-helper.exe ved siden av dette programmet.");
        Error::PilotStopped(Stop::DriverStepFailed)
    })
}

/// Windows asks for approval. Declining means nothing was changed.
fn run_as_administrator(action: &str) -> Result<u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |text: &std::ffi::OsStr| -> Vec<u16> { text.encode_wide().chain(std::iter::once(0)).collect() };
    let helper = helper_path()?;
    let verb = wide("runas".as_ref());
    let file = wide(helper.as_os_str());
    let parameters = wide(action.as_ref());
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = parameters.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            println!("Windows fikk ikke godkjenning til å starte driverhjelperen. Ingenting er endret.");
            return Err(Error::PilotStopped(Stop::DriverStepFailed));
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1;
        let read = GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Ok(if read == 0 { 1 } else { code })
    }
}

/// Reads what Windows actually holds, without administrator rights.
fn driver_status() -> Result<i32> {
    let output = Command::new(helper_path()?).arg("verify").output().map_err(|_| {
        println!("Fikk ikke startet driverhjelperen.");
        Error::PilotStopped(Stop::DriverStepFailed)
    })?;
    print!("{}", String::from_utf8_lossy(&output.stdout));
    Ok(output.status.code().unwrap_or(1))
}

pub fn driver_install() -> Result<()> {
    println!("Windows spør nå om godkjenning. Programmet legger til én driver og ett midlertidig sertifikat.");
    let code = run_as_administrator("install")?;
    if driver_status()? == 0 && code == 0 {
        println!("Neste trinn er DFU-modus. Følg bruksanvisningen.");
        Ok(())
    } else {
        Err(Error::PilotStopped(Stop::DriverStepFailed))
    }
}

pub fn driver_verify() -> Result<()> {
    match driver_status()? {
        0 | NOTHING_INSTALLED => Ok(()),
        _ => Err(Error::PilotStopped(Stop::DriverStepFailed)),
    }
}

pub fn cleanup() -> Result<()> {
    println!("Windows spør nå om godkjenning. Programmet fjerner bare sin egen driver og sitt eget sertifikat.");
    let code = run_as_administrator("remove")?;
    if driver_status()? == NOTHING_INSTALLED && code == 0 {
        Ok(())
    } else {
        Err(Error::PilotStopped(Stop::DriverStepFailed))
    }
}

/// Cleanup refuses while this exists, and Windows drops it when the program ends
/// however it ends. The driver helper has the same name.
fn mark_restore_running() -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name: Vec<u16> = std::ffi::OsStr::new("Global\\DSSA-Mac-mini-M4-Restore-Running")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() {
        return Err(Error::PilotStopped(Stop::DriverStepFailed));
    }
    Ok(())
}

/// Show each step once, and whole percent changes within it.
fn show_progress(event: Event, last: &mut Option<(String, u32)>) {
    match event {
        Event::Verifying => println!("Kontrollerer macOS-filen. Det kan ta noen minutter."),
        Event::RestoreStep { name, progress, .. } => {
            let percent = (progress * 100.0) as u32;
            let current = Some((name.clone(), percent));
            if current != *last {
                println!("{name}: {percent} %");
                *last = current;
            }
        }
        _ => {}
    }
}

pub fn restore(ipsw: &Path, cache_dir: Option<&Path>, verbose: bool, stop_at_recovery: bool) -> Result<()> {
    mark_restore_running()?;
    // Without the driver the run would stall after erasing, in restore mode.
    if driver_status()? != 0 {
        return Err(Error::PilotStopped(Stop::DriverNotReady));
    }

    let mut last = None;
    let mut confirm_cable = || ask(CABLE_QUESTION, "JA");
    let hooks = PilotHooks {
        confirm_cable: &mut confirm_cable,
        at_recovery: Box::new(move || {
            if stop_at_recovery {
                GateDecision::StopAtRecovery
            } else if ask(ERASE_QUESTION, "SLETT") {
                GateDecision::Proceed
            } else {
                GateDecision::NotConfirmed
            }
        }),
    };
    let result = restore::pilot_restore(ipsw, cache_dir, verbose, hooks, &mut |event| {
        show_progress(event, &mut last)
    });
    match result {
        Ok(wipe) => {
            println!("\nRestoren er ferdig. Følg bruksanvisningen videre.");
            println!("Når Mac-en har startet og USB er frakoblet: kjør `restorekit dssa cleanup`.");
            if matches!(wipe, Obliteration::Failed { .. }) {
                println!("Merk: Mac-en meldte at slettingen av krypteringsnøkkelen feilet.");
            }
            Ok(())
        }
        Err(Error::PilotStopped(Stop::StoppedAtRecovery)) => {
            println!("\n{}", Stop::StoppedAtRecovery);
            Ok(())
        }
        Err(error @ Error::RestoreFailed { .. }) => {
            println!("\nRestoren feilet, og programmet prøver ikke på nytt. Se bruksanvisningen.");
            println!("Kjør `restorekit dssa cleanup` før du kobler PC-en fra denne saken.");
            Err(error)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_word_counts() {
        assert!(answer_is(&mut "SLETT\r\n".as_bytes(), "SLETT"));
        for input in ["", "\n", "slett\n", "SLETT NÅ\n", "JA\n", "y\n"] {
            assert!(!answer_is(&mut input.as_bytes(), "SLETT"));
        }
    }

    #[test]
    fn the_questions_say_what_the_program_cannot_know() {
        assert!(CABLE_QUESTION.contains("kan ikke se hvilken Mac"));
        assert!(ERASE_QUESTION.contains("kan ikke se om disken er tom"));
    }
}
