//! Decides whether a Windows restore of a Mac mini M4 may go on, with no USB
//! calls of its own. Software tests of these rules are not hardware validation.

use std::fmt;
use std::sync::Mutex;

use crate::bus_guard::{observed, BusReader};
use crate::identity::{StopReason, TargetState, PID_RECOVERY};

/// Why a pilot run ended without restoring. The text is shown to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Target(StopReason),
    NoDevice,
    BusUnreadable,
    NotInRecovery,
    CableNotConfirmed,
    StoppedAtRecovery,
    EraseNotConfirmed,
    UsbPolicyRefused,
    DriverNotReady,
    DriverStepFailed,
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Stop::Target(StopReason::MultipleDevices) => {
                "Mer enn én Apple-enhet er koblet til. Koble fra alt annet fra Apple og start på nytt."
            }
            Stop::Target(StopReason::NotPortDfu) => {
                "Mac-en er ikke i riktig DFU-modus. Følg DFU-trinnet i bruksanvisningen og start på nytt."
            }
            Stop::Target(StopReason::WrongModel) => {
                "Enheten er ikke en Mac mini M4. Dette programmet virker bare på den modellen."
            }
            Stop::Target(StopReason::ZeroEcid) => {
                "Programmet fikk ikke lest enhetens identitet. Ingenting er slettet."
            }
            Stop::Target(StopReason::SocEqualsController) | Stop::Target(StopReason::WrongIdentity) => {
                "Enhetens identitet stemmer ikke med det programmet har sett. Ingenting er slettet."
            }
            Stop::Target(StopReason::PortChanged) => {
                "Enheten dukket opp på en annen USB-port. Ingenting er slettet."
            }
            Stop::Target(StopReason::UnexpectedMode) => {
                "Enheten gikk til en modus programmet ikke venter her. Ingenting er slettet."
            }
            Stop::NoDevice => {
                "Fant ingen Mac i DFU-modus. Sjekk kabelen og DFU-trinnet i bruksanvisningen."
            }
            Stop::BusUnreadable => "Programmet fikk ikke lest USB-enhetene. Ingenting er slettet.",
            Stop::NotInRecovery => "Mac-en er ikke i Recovery slik den skulle. Ingenting er slettet.",
            Stop::CableNotConfirmed => "Du bekreftet ikke hvilken Mac kabelen går til. Ingenting er sendt.",
            Stop::StoppedAtRecovery => "Stoppet i Recovery slik du ba om. Ingenting er slettet.",
            Stop::EraseNotConfirmed => "Du bekreftet ikke slettingen. Ingenting er slettet.",
            Stop::UsbPolicyRefused => "USB-tjenesten godtok ikke målet. Ingenting er slettet.",
            Stop::DriverNotReady => {
                "Driveren er ikke klar. Kjør `restorekit dssa driver install` først. Ingenting er sendt til Mac-en."
            }
            Stop::DriverStepFailed => {
                "Drivertrinnet ble ikke fullført. Mac-en er ikke rørt. Kjør `restorekit dssa cleanup`."
            }
        })
    }
}

/// What the user chose at the stop in Recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateDecision {
    Proceed,
    StopAtRecovery,
    NotConfirmed,
}

/// The state of one run. The first stop is final and the one reported.
pub struct Session<B> {
    bus: B,
    state: Mutex<TargetState>,
    stop: Mutex<Option<Stop>>,
}

impl<B: BusReader> Session<B> {
    pub fn new(bus: B) -> Self {
        Session { bus, state: Mutex::new(TargetState::AwaitingController), stop: Mutex::new(None) }
    }

    pub fn stop_reason(&self) -> Option<Stop> {
        *self.stop.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn stop(&self, reason: Stop) {
        self.stop.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(reason);
    }

    fn fail<T>(&self, reason: Stop) -> Result<T, Stop> {
        self.stop(reason);
        Err(self.stop_reason().unwrap_or(reason))
    }

    /// Advance the rules, and record a stop if they refuse.
    fn advance(&self, seen: &[crate::identity::Observed]) -> Result<(), Stop> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let next = state.clone().observe(seen);
        *state = next.clone();
        drop(state);
        match next {
            TargetState::Stopped(reason) => self.fail(Stop::Target(reason)),
            _ => Ok(()),
        }
    }

    fn read_bus(&self) -> Result<Vec<crate::identity::Observed>, Stop> {
        match self.bus.read() {
            Ok(devices) => Ok(devices.iter().map(observed).collect()),
            Err(_) => self.fail(Stop::BusUnreadable),
        }
    }

    /// Find the sole PortDFU controller. Call again after the user has
    /// confirmed the cable, since the bus may have changed during the pause.
    pub fn find_controller(&self) -> Result<u64, Stop> {
        let seen = self.read_bus()?;
        if seen.is_empty() {
            return self.fail(Stop::NoDevice);
        }
        self.advance(&seen)?;
        match *self.state.lock().unwrap_or_else(|e| e.into_inner()) {
            TargetState::AwaitingFirstSoc { controller, .. } => Ok(controller),
            _ => self.fail(Stop::NoDevice),
        }
    }

    /// Judge a device reported by the restore engine. False means stop.
    pub fn on_device(&self, mode: u16, cpid: u16, bdid: u8, ecid: u64) -> bool {
        let seen = crate::identity::Observed { pid: mode, cpid, bdid, ecid, port: None };
        self.advance(std::slice::from_ref(&seen)).is_ok()
    }

    fn check_recovery(&self, ecid: u64) -> Result<u64, Stop> {
        if let Some(reason) = self.stop_reason() {
            return Err(reason);
        }
        let pinned = match *self.state.lock().unwrap_or_else(|e| e.into_inner()) {
            TargetState::SocPinned { soc, .. } => soc,
            _ => return self.fail(Stop::NotInRecovery),
        };
        if pinned != ecid {
            return self.fail(Stop::Target(StopReason::WrongIdentity));
        }
        let seen = self.read_bus()?;
        self.advance(&seen)?;
        match seen.as_slice() {
            [device] if device.pid == PID_RECOVERY => Ok(pinned),
            _ => self.fail(Stop::NotInRecovery),
        }
    }

    /// The stop before erasing. `decide` runs only if the target checks out,
    /// and the target is checked again afterwards. Returns the identity to
    /// authorize for the erase.
    pub fn gate(&self, ecid: u64, decide: &mut dyn FnMut() -> GateDecision) -> Result<u64, Stop> {
        self.check_recovery(ecid)?;
        match decide() {
            GateDecision::Proceed => self.check_recovery(ecid),
            GateDecision::StopAtRecovery => self.fail(Stop::StoppedAtRecovery),
            GateDecision::NotConfirmed => self.fail(Stop::EraseNotConfirmed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus_guard::BusDevice;
    use crate::error::{Error, Result};
    use crate::identity::{PID_DFU, PID_PORT_DFU};
    use std::collections::VecDeque;

    const CONTROLLER: u64 = 0x1111;
    const SOC: u64 = 0x2222;
    const CPID: u16 = 0x8132;
    const BDID: u8 = 0x2a;

    /// Each read returns the next snapshot; running out is a read failure.
    struct FakeBus(Mutex<VecDeque<Vec<BusDevice>>>);

    impl BusReader for FakeBus {
        fn read(&self) -> Result<Vec<BusDevice>> {
            self.0.lock().unwrap().pop_front().ok_or_else(|| Error::Usb("no snapshot".into()))
        }
    }

    fn session(snapshots: Vec<Vec<BusDevice>>) -> Session<FakeBus> {
        Session::new(FakeBus(Mutex::new(snapshots.into())))
    }

    fn controller() -> BusDevice {
        BusDevice {
            pid: PID_PORT_DFU,
            serial: Some(format!("CPID:0022 BDID:000000002A813200 ECID:{CONTROLLER:016X}")),
            port: None,
        }
    }

    fn recovery(ecid: u64) -> BusDevice {
        BusDevice {
            pid: PID_RECOVERY,
            serial: Some(format!("CPID:8132 BDID:2A ECID:{ecid:016X}")),
            port: None,
        }
    }

    fn iphone() -> BusDevice {
        BusDevice { pid: 0x12a8, serial: Some("00008110-0000000000004444".into()), port: None }
    }

    /// A session that has found the controller and pinned the SoC.
    fn pinned(snapshots: Vec<Vec<BusDevice>>) -> Session<FakeBus> {
        let mut all = vec![vec![controller()]];
        all.extend(snapshots);
        let s = session(all);
        s.find_controller().unwrap();
        assert!(s.on_device(PID_DFU, CPID, BDID, SOC));
        s
    }

    #[test]
    fn a_clean_run_reaches_the_erase_with_the_pinned_identity() {
        let s = pinned(vec![vec![recovery(SOC)], vec![recovery(SOC)]]);
        let mut asked = 0;
        let result = s.gate(SOC, &mut || {
            asked += 1;
            GateDecision::Proceed
        });
        assert_eq!(result, Ok(SOC));
        assert_eq!(asked, 1);
        assert_eq!(s.stop_reason(), None);
    }

    #[test]
    fn the_controller_is_found_again_after_the_cable_pause() {
        let s = session(vec![vec![controller()], vec![controller()]]);
        assert_eq!(s.find_controller(), Ok(CONTROLLER));
        assert_eq!(s.find_controller(), Ok(CONTROLLER));
    }

    #[test]
    fn finding_the_controller_stops_on_anything_else() {
        let cases = [
            (vec![], Stop::NoDevice),
            (vec![controller(), iphone()], Stop::Target(StopReason::MultipleDevices)),
            (vec![recovery(SOC)], Stop::Target(StopReason::NotPortDfu)),
        ];
        for (bus, expected) in cases {
            let s = session(vec![bus]);
            assert_eq!(s.find_controller(), Err(expected));
            assert_eq!(s.stop_reason(), Some(expected));
        }
    }

    #[test]
    fn the_engine_cannot_pin_a_wrong_device() {
        let s = session(vec![vec![controller()]]);
        s.find_controller().unwrap();
        assert!(!s.on_device(PID_DFU, CPID, BDID, CONTROLLER));
        assert_eq!(s.stop_reason(), Some(Stop::Target(StopReason::SocEqualsController)));

        let s = session(vec![vec![controller()]]);
        s.find_controller().unwrap();
        assert!(!s.on_device(PID_DFU, 0x6020, BDID, SOC));
        assert_eq!(s.stop_reason(), Some(Stop::Target(StopReason::WrongModel)));

        let s = pinned(vec![]);
        assert!(!s.on_device(PID_RECOVERY, CPID, BDID, 0x3333));
        assert_eq!(s.stop_reason(), Some(Stop::Target(StopReason::WrongIdentity)));
    }

    #[test]
    fn the_user_is_not_asked_when_the_target_does_not_check_out() {
        type Case = (Session<FakeBus>, u64, Stop);
        let cases: Vec<Case> = vec![
            (pinned(vec![vec![recovery(SOC), iphone()]]), SOC, Stop::Target(StopReason::MultipleDevices)),
            (pinned(vec![vec![recovery(0x3333)]]), SOC, Stop::Target(StopReason::WrongIdentity)),
            (pinned(vec![vec![]]), SOC, Stop::NotInRecovery),
            (pinned(vec![]), SOC, Stop::BusUnreadable),
            (pinned(vec![vec![recovery(SOC)]]), 0x3333, Stop::Target(StopReason::WrongIdentity)),
        ];
        for (s, ecid, expected) in cases {
            let result = s.gate(ecid, &mut || panic!("must not ask"));
            assert_eq!(result, Err(expected));
        }
    }

    #[test]
    fn no_gate_before_the_soc_is_pinned_or_after_a_stop() {
        let s = session(vec![vec![controller()]]);
        s.find_controller().unwrap();
        assert_eq!(s.gate(SOC, &mut || panic!("must not ask")), Err(Stop::NotInRecovery));

        let s = pinned(vec![vec![recovery(SOC)]]);
        assert!(!s.on_device(PID_RECOVERY, CPID, BDID, 0x3333));
        let result = s.gate(SOC, &mut || panic!("must not ask"));
        assert_eq!(result, Err(Stop::Target(StopReason::WrongIdentity)));
    }

    #[test]
    fn the_user_can_stop_at_recovery_or_decline() {
        let cases = [
            (GateDecision::StopAtRecovery, Stop::StoppedAtRecovery),
            (GateDecision::NotConfirmed, Stop::EraseNotConfirmed),
        ];
        for (decision, expected) in cases {
            let s = pinned(vec![vec![recovery(SOC)]]);
            assert_eq!(s.gate(SOC, &mut || decision), Err(expected));
            assert_eq!(s.stop_reason(), Some(expected));
        }
    }

    #[test]
    fn a_change_during_the_pause_stops_the_erase() {
        let cases = [
            (vec![recovery(0x3333)], Stop::Target(StopReason::WrongIdentity)),
            (vec![recovery(SOC), iphone()], Stop::Target(StopReason::MultipleDevices)),
            (vec![], Stop::NotInRecovery),
        ];
        for (after, expected) in cases {
            let s = pinned(vec![vec![recovery(SOC)], after]);
            assert_eq!(s.gate(SOC, &mut || GateDecision::Proceed), Err(expected));
        }
    }

    #[test]
    fn the_first_stop_is_the_one_reported() {
        let s = session(vec![]);
        s.stop(Stop::NoDevice);
        s.stop(Stop::EraseNotConfirmed);
        assert_eq!(s.stop_reason(), Some(Stop::NoDevice));
    }
}
