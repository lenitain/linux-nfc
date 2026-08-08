//! Subscribe to NFC events and print them as they arrive.
//!
//! Requires a kernel with `CONFIG_NFC`. Run:
//! `cargo run --example subscribe`, then plug/unplug devices or run
//! `cargo run --example list_devices` in another terminal.

use linux_nfc::ctrl::Nfc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut nfc = Nfc::new()?;
    println!("subscribed to the \"events\" multicast group (Ctrl-C to stop)");
    loop {
        for ev in nfc.events()? {
            println!("event: {}", ev.name());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
