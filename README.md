# linux-nfc

Complete userspace mechanism layer for the Linux kernel NFC subsystem: generic netlink control plane (devices/targets/secure elements/events) plus AF_NFC raw-socket NCI data plane.

[![crates.io](https://img.shields.io/crates/v/linux-nfc.svg)](https://crates.io/crates/linux-nfc)
[![docs.rs](https://docs.rs/linux-nfc/badge.svg)](https://docs.rs/linux-nfc)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![CI](https://github.com/lenitain/linux-nfc/actions/workflows/ci.yml/badge.svg)](https://github.com/lenitain/linux-nfc/actions/workflows/ci.yml)

## Overview

`linux-nfc` is the missing Rust mechanism layer for the Linux kernel `CONFIG_NFC` subsystem — not libnfc (USB/PC/SC readers), but the kernel's own NFC stack: `nfc` controllers exposed through generic netlink and `AF_NFC` raw sockets.

The crate implements the correctness layer completely — netlink attribute encoding/alignment/nesting, `"events"` multicast subscription, multipart dumps, NCI header bit-fields, the raw-socket pseudo-header, typed errors — and leaves policy (event loops, threads, timeouts, RF flow orchestration) to you. The core builds with zero dependencies (`default-features = false`); the `std` feature adds the real socket layer.

## Example

```rust,no_run
use linux_nfc::{Nfc, ProtocolSet};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut nfc = Nfc::new()?;               // open + resolve family + subscribe to events
    for dev in nfc.devices()? {              // GET_DEVICE dump
        println!("{} powered={}", dev.name, dev.powered);
    }
    nfc.dev_up(0)?;                          // DEV_UP
    nfc.start_poll(0, ProtocolSet::NFC_DEP | ProtocolSet::ISO14443)?;
    for ev in nfc.events()? {                // non-blocking event read
        println!("event: {}", ev.name());
    }
    Ok(())
}
```

See the crate docs and `examples/` for the full API surface.
