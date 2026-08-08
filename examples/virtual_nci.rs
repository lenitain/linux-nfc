//! Smoke test against the kernel's virtual NCI device (`/dev/virtual_nci`).
//!
//! This is a compile-check example for the "no real hardware" verification
//! path (`PLAN.md` §4.2/§4.3): open `/dev/virtual_nci` (as root), then use
//! the real netlink control plane to see and drive the virtual NCI
//! controller. Run with root after `modprobe virtual_ncidev`.

use linux_nfc::ctrl::Nfc;
use linux_nfc::device::ProtocolSet;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Keep /dev/virtual_nci open for the whole session: open registers the
    // device, close unregisters it.
    let _virt = std::fs::File::open("/dev/virtual_nci")?;

    let mut nfc = Nfc::new()?;
    for dev in nfc.devices()? {
        println!("found {}", dev.name);
        nfc.dev_up(dev.index)?;
        nfc.start_poll(dev.index, ProtocolSet::all())?;
        println!("polling on {}", dev.name);
    }
    Ok(())
}
