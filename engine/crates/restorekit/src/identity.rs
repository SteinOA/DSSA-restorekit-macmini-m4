//! Target identity rules for a Mac mini M4 restore on Windows, with no USB calls.
//!
//! The user does not know the SoC ECID before the first USB transition, so it
//! is pinned from the first device that follows the PortDFU controller. Port
//! path and order do not prove that the controller and SoC belong to the same
//! Mac; the program stops on anything unexpected, and the operator confirms the
//! target. Software tests of these rules are not hardware validation.

const M4_MINI_CPID: u16 = 0x8132;
const M4_MINI_BDID: u8 = 0x2a;
pub(crate) const PID_PORT_DFU: u16 = 0xf014;
pub(crate) const PID_DFU: u16 = 0x1227;
const PID_KIS: u16 = 0x1881;
pub(crate) const PID_RECOVERY: u16 = 0x1281;
const PID_RESTORE: u16 = 0x1905;

/// One Apple device on the bus. A composite device counts once, and PortDFU
/// callers pass the CPID/BDID decoded from its packed BDID field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observed {
    pub pid: u16,
    pub cpid: u16,
    pub bdid: u8,
    pub ecid: u64,
    /// Windows location path. `None` until pilots show it is stable across
    /// modes; a missing path is never treated as a mismatch.
    pub port: Option<String>,
}

/// Why the program must stop before writing anything further to the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    MultipleDevices,
    NotPortDfu,
    WrongModel,
    ZeroEcid,
    SocEqualsController,
    PortChanged,
    UnexpectedMode,
    WrongIdentity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetState {
    AwaitingController,
    AwaitingFirstSoc { controller: u64, port: Option<String> },
    SocPinned { soc: u64, port: Option<String> },
    Stopped(StopReason),
}

fn same_port(known: &Option<String>, seen: &Option<String>) -> bool {
    match (known, seen) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    }
}

impl TargetState {
    /// Next state after a bus snapshot. An empty bus keeps the state, because
    /// the device disconnects between modes. A stop is final.
    pub fn observe(self, bus: &[Observed]) -> TargetState {
        if matches!(self, TargetState::Stopped(_)) || bus.is_empty() {
            return self;
        }
        let [device] = bus else {
            return TargetState::Stopped(StopReason::MultipleDevices);
        };
        if device.ecid == 0 {
            return TargetState::Stopped(StopReason::ZeroEcid);
        }
        if device.cpid != M4_MINI_CPID || device.bdid != M4_MINI_BDID {
            return TargetState::Stopped(StopReason::WrongModel);
        }
        match self {
            TargetState::AwaitingController => {
                if device.pid != PID_PORT_DFU {
                    return TargetState::Stopped(StopReason::NotPortDfu);
                }
                TargetState::AwaitingFirstSoc {
                    controller: device.ecid,
                    port: device.port.clone(),
                }
            }
            TargetState::AwaitingFirstSoc { controller, port } => {
                if !same_port(&port, &device.port) {
                    return TargetState::Stopped(StopReason::PortChanged);
                }
                match device.pid {
                    PID_PORT_DFU if device.ecid == controller => {
                        TargetState::AwaitingFirstSoc { controller, port }
                    }
                    PID_PORT_DFU => TargetState::Stopped(StopReason::WrongIdentity),
                    PID_DFU | PID_KIS if device.ecid == controller => {
                        TargetState::Stopped(StopReason::SocEqualsController)
                    }
                    PID_DFU | PID_KIS => TargetState::SocPinned {
                        soc: device.ecid,
                        port: port.or_else(|| device.port.clone()),
                    },
                    _ => TargetState::Stopped(StopReason::UnexpectedMode),
                }
            }
            TargetState::SocPinned { soc, port } => {
                if !same_port(&port, &device.port) {
                    return TargetState::Stopped(StopReason::PortChanged);
                }
                if !matches!(device.pid, PID_DFU | PID_KIS | PID_RECOVERY | PID_RESTORE) {
                    return TargetState::Stopped(StopReason::UnexpectedMode);
                }
                if device.ecid != soc {
                    return TargetState::Stopped(StopReason::WrongIdentity);
                }
                TargetState::SocPinned { soc, port }
            }
            TargetState::Stopped(_) => unreachable!("handled above"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTROLLER: u64 = 0x1111;
    const SOC: u64 = 0x2222;

    fn device(pid: u16, ecid: u64, port: Option<&str>) -> Observed {
        Observed {
            pid,
            cpid: M4_MINI_CPID,
            bdid: M4_MINI_BDID,
            ecid,
            port: port.map(str::to_owned),
        }
    }

    fn at_first_soc() -> TargetState {
        TargetState::AwaitingController.observe(&[device(PID_PORT_DFU, CONTROLLER, Some("A"))])
    }

    fn pinned() -> TargetState {
        at_first_soc().observe(&[device(PID_KIS, SOC, Some("A"))])
    }

    #[test]
    fn follows_the_mode_order_seen_on_one_real_run() {
        let mut state = at_first_soc();
        assert!(matches!(state, TargetState::AwaitingFirstSoc { .. }));
        state = state.observe(&[]);
        for pid in [PID_KIS, PID_DFU, PID_RECOVERY, PID_RESTORE] {
            state = state.observe(&[device(pid, SOC, Some("A"))]);
            assert_eq!(state, TargetState::SocPinned { soc: SOC, port: Some("A".into()) });
            state = state.observe(&[]);
        }
    }

    #[test]
    fn controller_may_stay_visible_until_it_disconnects() {
        let state = at_first_soc().observe(&[device(PID_PORT_DFU, CONTROLLER, Some("A"))]);
        assert!(matches!(state, TargetState::AwaitingFirstSoc { .. }));
    }

    #[test]
    fn start_must_be_a_single_port_dfu_m4_mini() {
        let start = TargetState::AwaitingController;
        let two = [device(PID_PORT_DFU, CONTROLLER, None), device(PID_PORT_DFU, SOC, None)];
        assert_eq!(start.clone().observe(&two), TargetState::Stopped(StopReason::MultipleDevices));
        for pid in [PID_DFU, PID_KIS, PID_RECOVERY, PID_RESTORE] {
            assert_eq!(
                start.clone().observe(&[device(pid, CONTROLLER, None)]),
                TargetState::Stopped(StopReason::NotPortDfu)
            );
        }
        let mut other_chip = device(PID_PORT_DFU, CONTROLLER, None);
        other_chip.cpid = 0x6020;
        assert_eq!(start.clone().observe(&[other_chip]), TargetState::Stopped(StopReason::WrongModel));
        let mut other_board = device(PID_PORT_DFU, CONTROLLER, None);
        other_board.bdid = 0x0a;
        assert_eq!(start.clone().observe(&[other_board]), TargetState::Stopped(StopReason::WrongModel));
        assert_eq!(
            start.observe(&[device(PID_PORT_DFU, 0, None)]),
            TargetState::Stopped(StopReason::ZeroEcid)
        );
    }

    #[test]
    fn first_soc_is_rejected_when_anything_is_off() {
        assert_eq!(
            at_first_soc().observe(&[device(PID_KIS, CONTROLLER, Some("A"))]),
            TargetState::Stopped(StopReason::SocEqualsController)
        );
        assert_eq!(
            at_first_soc().observe(&[device(PID_KIS, SOC, Some("B"))]),
            TargetState::Stopped(StopReason::PortChanged)
        );
        assert_eq!(
            at_first_soc().observe(&[device(PID_PORT_DFU, SOC, Some("A"))]),
            TargetState::Stopped(StopReason::WrongIdentity)
        );
        assert_eq!(
            at_first_soc().observe(&[device(PID_RECOVERY, SOC, Some("A"))]),
            TargetState::Stopped(StopReason::UnexpectedMode)
        );
        assert_eq!(
            at_first_soc().observe(&[device(PID_KIS, 0, Some("A"))]),
            TargetState::Stopped(StopReason::ZeroEcid)
        );
    }

    #[test]
    fn pinned_soc_cannot_be_replaced() {
        assert_eq!(
            pinned().observe(&[device(PID_RECOVERY, 0x3333, Some("A"))]),
            TargetState::Stopped(StopReason::WrongIdentity)
        );
        assert_eq!(
            pinned().observe(&[device(PID_RESTORE, SOC, Some("B"))]),
            TargetState::Stopped(StopReason::PortChanged)
        );
        assert_eq!(
            pinned().observe(&[device(PID_PORT_DFU, SOC, Some("A"))]),
            TargetState::Stopped(StopReason::UnexpectedMode)
        );
        assert_eq!(
            pinned().observe(&[device(PID_RESTORE, SOC, Some("A")), device(0x12a8, 0x4444, None)]),
            TargetState::Stopped(StopReason::MultipleDevices)
        );
    }

    #[test]
    fn missing_port_is_not_a_mismatch_and_is_filled_in_once_known() {
        let state = TargetState::AwaitingController
            .observe(&[device(PID_PORT_DFU, CONTROLLER, None)])
            .observe(&[device(PID_KIS, SOC, Some("A"))]);
        assert_eq!(state, TargetState::SocPinned { soc: SOC, port: Some("A".into()) });
        assert_eq!(
            state.observe(&[device(PID_RESTORE, SOC, Some("B"))]),
            TargetState::Stopped(StopReason::PortChanged)
        );
    }

    #[test]
    fn a_stop_is_final() {
        let stopped = TargetState::Stopped(StopReason::WrongModel);
        assert_eq!(stopped.clone().observe(&[]), stopped);
        assert_eq!(stopped.clone().observe(&[device(PID_PORT_DFU, CONTROLLER, None)]), stopped);
    }
}
