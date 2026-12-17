//! Read-only view of the Apple devices on the USB bus.
//!
//! Enumeration never opens a device, so it cannot disturb the restore. On
//! Windows, nusb reads the port from `DEVPKEY_Device_LocationPaths` and takes
//! the serial from a descriptor Windows has cached, and a composite device is
//! one entry. Whether the port stays the same across USB modes is unknown until
//! a pilot records it, so [`observed`] does not pass it to the identity rules.

use nusb::MaybeFuture;

use crate::device::{parse_port_dfu_serial, parse_serial, APPLE_VID};
use crate::error::{Error, Result};
use crate::identity::{Observed, PID_PORT_DFU};

/// One Apple device as enumerated, before any interpretation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusDevice {
    pub pid: u16,
    pub serial: Option<String>,
    pub port: Option<String>,
}

pub trait BusReader {
    fn read(&self) -> Result<Vec<BusDevice>>;
}

/// The real bus.
pub struct NusbBus;

impl BusReader for NusbBus {
    fn read(&self) -> Result<Vec<BusDevice>> {
        let infos = nusb::list_devices().wait().map_err(Error::from)?;
        Ok(infos
            .filter(|info| info.vendor_id() == APPLE_VID)
            .map(|info| BusDevice {
                pid: info.product_id(),
                serial: info.serial_number().map(str::to_owned),
                port: Some(port_label(info.bus_id(), info.port_chain())),
            })
            .collect())
    }
}

fn port_label(bus: &str, chain: &[u8]) -> String {
    let chain: Vec<String> = chain.iter().map(u8::to_string).collect();
    format!("{bus}-{}", chain.join("."))
}

/// Interpret an entry for the identity rules. A device whose serial carries no
/// identity becomes all zeros, which those rules refuse.
pub fn observed(device: &BusDevice) -> Observed {
    let serial = device.serial.as_deref().unwrap_or("");
    let parsed = if device.pid == PID_PORT_DFU {
        parse_port_dfu_serial(serial)
    } else {
        parse_serial(serial)
    };
    let (cpid, bdid, ecid) = parsed.map_or((0, 0, 0), |(cpid, bdid, ecid, _, _)| (cpid, bdid, ecid));
    Observed { pid: device.pid, cpid, bdid, ecid, port: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::PID_RECOVERY;

    fn device(pid: u16, serial: Option<&str>) -> BusDevice {
        BusDevice { pid, serial: serial.map(str::to_owned), port: Some("A-1".into()) }
    }

    #[test]
    fn port_dfu_is_decoded_from_the_packed_board_field() {
        let seen = observed(&device(
            PID_PORT_DFU,
            Some("SDOM:01 CPID:0022 BDID:000000002A813200 ECID:0000000000001111 CPFM:03"),
        ));
        assert_eq!((seen.cpid, seen.bdid, seen.ecid), (0x8132, 0x2a, 0x1111));
    }

    #[test]
    fn recovery_is_decoded_from_the_plain_fields() {
        let seen = observed(&device(
            PID_RECOVERY,
            Some("SDOM:01 CPID:8132 CPRV:11 BDID:2A ECID:0000000000002222 IBFL:BC SRTG:[iBoot-1]"),
        ));
        assert_eq!((seen.cpid, seen.bdid, seen.ecid), (0x8132, 0x2a, 0x2222));
    }

    #[test]
    fn a_device_without_identity_becomes_zeros() {
        for serial in [None, Some(""), Some("not a restore serial")] {
            let seen = observed(&device(0x1881, serial));
            assert_eq!((seen.cpid, seen.bdid, seen.ecid), (0, 0, 0));
        }
    }

    #[test]
    fn the_port_does_not_reach_the_identity_rules_yet() {
        assert_eq!(observed(&device(PID_RECOVERY, None)).port, None);
    }

    #[test]
    fn port_label_names_bus_and_chain() {
        assert_eq!(port_label("B1", &[2, 4]), "B1-2.4");
    }
}
