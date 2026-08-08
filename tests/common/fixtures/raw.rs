// P0 fixture — AF_NFC raw-socket 2-byte pseudo-header.
//
// Layout (verified against `/usr/include/linux/nfc.h`, `NFC_RAW_HEADER_SIZE`
// = 2 and mainline `net/nfc/rawsock.c` `nfc_send_to_raw_sock`):
// - `data[0]` = device index (0xff when there is no device),
// - `data[1] = (direction & 0x01) | (payload_type << 1)`;
//   direction in bit 0, payload type in bits 1–3, bits 4–7 reserved.
//
// The same file is `include!`d into the unit tests of `src/rawsock.rs`.

/// `NFC_RAW_HEADER_SIZE` = 2.
pub const RAW_HEADER_SIZE: usize = 2;

/// `NFC_DIRECTION_RX` = 0x00.
pub const DIRECTION_RX: u8 = 0x00;
/// `NFC_DIRECTION_TX` = 0x01.
pub const DIRECTION_TX: u8 = 0x01;

/// `RAW_PAYLOAD_LLCP` = 0.
pub const PAYLOAD_LLCP: u8 = 0;
/// `RAW_PAYLOAD_NCI` = 1.
pub const PAYLOAD_NCI: u8 = 1;
/// `RAW_PAYLOAD_HCI` = 2.
pub const PAYLOAD_HCI: u8 = 2;
/// `RAW_PAYLOAD_DIGITAL` = 3.
pub const PAYLOAD_DIGITAL: u8 = 3;
/// `RAW_PAYLOAD_PROPRIETARY` = 4.
pub const PAYLOAD_PROPRIETARY: u8 = 4;

/// Device index 0xff means "no device".
pub const DEVICE_INDEX_NONE: u8 = 0xff;

/// Encode the second pseudo-header byte.
pub fn flags_byte(direction: u8, payload_type: u8, reserved: u8) -> u8 {
    (direction & 0x01) | ((payload_type & 0x07) << 1) | (reserved & 0xf0)
}

/// Encode a full pseudo-header (2 bytes).
pub fn pseudo_header(device_index: u8, direction: u8, payload_type: u8, reserved: u8) -> [u8; 2] {
    [device_index, flags_byte(direction, payload_type, reserved)]
}

// ---------------------------------------------------------------------------
// Representative combinations.
// ---------------------------------------------------------------------------

/// RX NCI frame from device 0x42 — `[0x42, 0x02]`.
pub fn rx_nci_from_0x42() -> [u8; 2] {
    pseudo_header(0x42, DIRECTION_RX, PAYLOAD_NCI, 0x00)
}

/// RX NCI frame from device 0x00 — `[0x00, 0x02]`.
pub fn rx_nci_from_0x00() -> [u8; 2] {
    pseudo_header(0x00, DIRECTION_RX, PAYLOAD_NCI, 0x00)
}

/// RX NCI frame with no device (0xff) — `[0xff, 0x02]`.
pub fn rx_nci_no_device() -> [u8; 2] {
    pseudo_header(DEVICE_INDEX_NONE, DIRECTION_RX, PAYLOAD_NCI, 0x00)
}

/// TX LLCP frame from device 0x00 — `[0x00, 0x01]` (direction TX, LLCP).
pub fn tx_llcp_from_0x00() -> [u8; 2] {
    pseudo_header(0x00, DIRECTION_TX, PAYLOAD_LLCP, 0x00)
}

/// RX frame with reserved bits 4–7 set — `[0x00, 0x88]`
/// (direction RX, payload_type PROPRIETARY, reserved 0x80).
pub fn rx_proprietary_reserved_bits() -> [u8; 2] {
    pseudo_header(0x00, DIRECTION_RX, PAYLOAD_PROPRIETARY, 0x80)
}

/// All `(direction, payload_type)` combinations, with reserved bits left
/// zero: 2 directions × 5 payload types.
pub fn direction_payload_cases() -> Vec<(u8, u8)> {
    let mut v = Vec::new();
    for &d in &[DIRECTION_RX, DIRECTION_TX] {
        for &p in &[
            PAYLOAD_LLCP,
            PAYLOAD_NCI,
            PAYLOAD_HCI,
            PAYLOAD_DIGITAL,
            PAYLOAD_PROPRIETARY,
        ] {
            v.push((d, p));
        }
    }
    v
}

/// Device-index cases: 0x00, 0x42, 0xff (none).
pub fn device_index_cases() -> Vec<u8> {
    vec![0x00, 0x42, DEVICE_INDEX_NONE]
}

/// Reserved-bit patterns (high nibble) that must be ignored or preserved.
pub fn reserved_bit_cases() -> Vec<u8> {
    vec![0x00, 0x10, 0x40, 0x80, 0xf0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_byte_bit_positions() {
        // direction in bit 0
        assert_eq!(flags_byte(DIRECTION_RX, PAYLOAD_LLCP, 0x00), 0x00);
        assert_eq!(flags_byte(DIRECTION_TX, PAYLOAD_LLCP, 0x00), 0x01);
        // payload type in bits 1-3
        assert_eq!(flags_byte(DIRECTION_RX, PAYLOAD_NCI, 0x00), 0x02);
        assert_eq!(flags_byte(DIRECTION_RX, PAYLOAD_HCI, 0x00), 0x04);
        assert_eq!(flags_byte(DIRECTION_RX, PAYLOAD_DIGITAL, 0x00), 0x06);
        assert_eq!(flags_byte(DIRECTION_RX, PAYLOAD_PROPRIETARY, 0x00), 0x08);
        // reserved bits 4-7 preserved
        assert_eq!(flags_byte(DIRECTION_RX, PAYLOAD_NCI, 0xf0), 0xf2);
    }

    #[test]
    fn representative_combinations() {
        assert_eq!(rx_nci_from_0x42(), [0x42, 0x02]);
        assert_eq!(rx_nci_from_0x00(), [0x00, 0x02]);
        assert_eq!(rx_nci_no_device(), [0xff, 0x02]);
        assert_eq!(tx_llcp_from_0x00(), [0x00, 0x01]);
        assert_eq!(rx_proprietary_reserved_bits(), [0x00, 0x88]);
    }

    #[test]
    fn exhaustive_case_counts() {
        assert_eq!(direction_payload_cases().len(), 2 * 5);
        assert_eq!(device_index_cases().len(), 3);
        assert_eq!(reserved_bit_cases().len(), 5);
    }
}
