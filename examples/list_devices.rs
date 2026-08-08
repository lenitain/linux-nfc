//! Enumerate NFC devices and print them.
//!
//! Requires a kernel with `CONFIG_NFC` and at least one NFC device
//! (`/sys/class/nfc/`). Run: `cargo run --example list_devices`.

use linux_nfc::ctrl::Nfc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut nfc = Nfc::new()?;
    for dev in nfc.devices()? {
        println!(
            "device {}: name={} powered={} protocols={}",
            dev.index, dev.name, dev.powered, dev.protocols
        );
    }
    Ok(())
}
