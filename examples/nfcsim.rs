//! Smoke test against the kernel's nfcsim device pair (`modprobe nfcsim`).
//!
//! nfcsim registers a pair of virtual NFC devices (nfc0, nfc1) that talk
//! to each other over an in-memory link. This example drives the real
//! control plane: nfc1 listens in target mode, nfc0 polls as initiator, and
//! the kernel emits `TARGETS_FOUND` / `TM_ACTIVATED` events. Run with root
//! after `modprobe nfc_digital && modprobe nfcsim`.

use linux_nfc::ctrl::Nfc;
use linux_nfc::device::ProtocolSet;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut nfc = Nfc::new()?;
    let devs = nfc.devices()?;
    let (init, tgt) = (devs[0].index, devs[1].index);

    nfc.start_poll_target(tgt, ProtocolSet::NFC_DEP)?;
    nfc.start_poll(init, ProtocolSet::NFC_DEP)?;

    for _ in 0..20 {
        for ev in nfc.events()? {
            println!("event: {}", ev.name());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Ok(())
}
