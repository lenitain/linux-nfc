// P0 fixture — NCI message header bit-fields and payload-length boundaries.
//
// Layout (verified against `/usr/include/linux/nfc.h` and mainline
// `include/net/nfc/nci.h`):
// - Control header, 3 bytes:
//   `byte0 = (MT << 5) | (PBF << 4) | GID`, `byte1 = OID`, `byte2 = PLEN`.
// - Data header, 3 bytes:
//   `byte0 = (MT << 5) | (PBF << 4) | ConnID`, `byte1 = RFU`, `byte2 = PLEN`.
// - `NCI_MAX_PAYLOAD_SIZE` = 255, so a payload of 256 bytes must be
//   rejected (PLEN is a u8).
//
// The same file is `include!`d into the unit tests of `src/nci.rs`.

/// `NCI_MT_DATA_PKT` = 0x00.
pub const MT_DATA: u8 = 0x00;
/// `NCI_MT_CMD_PKT` = 0x01.
pub const MT_CMD: u8 = 0x01;
/// `NCI_MT_RSP_PKT` = 0x02.
pub const MT_RSP: u8 = 0x02;
/// `NCI_MT_NTF_PKT` = 0x03.
pub const MT_NTF: u8 = 0x03;

/// `NCI_PBF_LAST` = 0x00.
pub const PBF_LAST: u8 = 0x00;
/// `NCI_PBF_CONT` = 0x01.
pub const PBF_CONT: u8 = 0x01;

/// `NCI_GID_CORE` = 0x0.
pub const GID_CORE: u8 = 0x0;
/// `NCI_GID_RF_MGMT` = 0x1.
pub const GID_RF_MGMT: u8 = 0x1;
/// `NCI_GID_NFCEE_MGMT` = 0x2.
pub const GID_NFCEE_MGMT: u8 = 0x2;
/// `NCI_GID_PROPRIETARY` = 0xf.
pub const GID_PROPRIETARY: u8 = 0xf;

/// `NCI_MAX_PAYLOAD_SIZE` = 255.
pub const NCI_MAX_PAYLOAD_SIZE: usize = 255;
/// `NCI_CTRL_HDR_SIZE` = 3.
pub const NCI_HDR_SIZE: usize = 3;

/// Encode a 3-byte NCI control header (MT/PBF/GID/OID/PLEN).
pub fn ctrl_header(mt: u8, pbf: u8, gid: u8, oid: u8, plen: u8) -> [u8; 3] {
    [(mt << 5) | (pbf << 4) | gid, oid, plen]
}

/// Encode a 3-byte NCI data header (MT/PBF/ConnID/RFU/PLEN).
pub fn data_header(mt: u8, pbf: u8, conn_id: u8, rfu: u8, plen: u8) -> [u8; 3] {
    [(mt << 5) | (pbf << 4) | (conn_id & 0x0f), rfu, plen]
}

/// Full control message: header + payload.
pub fn ctrl_msg(mt: u8, pbf: u8, gid: u8, oid: u8, payload: &[u8]) -> Vec<u8> {
    let mut b = ctrl_header(mt, pbf, gid, oid, payload.len() as u8).to_vec();
    b.extend_from_slice(payload);
    b
}

/// Full data message: header + payload.
pub fn data_msg(mt: u8, pbf: u8, conn_id: u8, payload: &[u8]) -> Vec<u8> {
    let mut b = data_header(mt, pbf, conn_id, 0, payload.len() as u8).to_vec();
    b.extend_from_slice(payload);
    b
}

// ---------------------------------------------------------------------------
// Concrete kernel-verified fixtures.
//
// These byte strings are taken from the kernel's own NCI selftest
// (`tools/testing/selftests/nci/nci_dev.c`) and PLAN.md §4.2, so they are
// the exact frames a real NCI controller exchange produces.
// ---------------------------------------------------------------------------

/// `CORE_RESET_CMD` — `{0x20, 0x00, 0x01, 0x01}` (selftest `nci_reset_cmd`).
pub fn core_reset_cmd() -> Vec<u8> {
    vec![0x20, 0x00, 0x01, 0x01]
}

/// `CORE_INIT_CMD` — `{0x20, 0x01, 0x00}` (selftest `nci_init_cmd`).
pub fn core_init_cmd() -> Vec<u8> {
    vec![0x20, 0x01, 0x00]
}

/// `CORE_RESET_RSP` — `{0x40, 0x00, 0x03, 0x00, 0x10, 0x01}`
/// (status=0, NCI 1.0, config 1; selftest `nci_reset_rsp`).
pub fn core_reset_rsp() -> Vec<u8> {
    vec![0x40, 0x00, 0x03, 0x00, 0x10, 0x01]
}

/// `RF_DISCOVER_CMD` — one NFC-A passive-poll config at 106 kbps:
/// `{0x21, 0x03, 0x03, 0x01, 0x00, 0x00}`.
pub fn rf_discover_cmd() -> Vec<u8> {
    vec![0x21, 0x03, 0x03, 0x01, 0x00, 0x00]
}

/// `RF_DISCOVER_RSP` — `{0x41, 0x03, 0x01, 0x00}` (status=0; selftest shape).
pub fn rf_discover_rsp() -> Vec<u8> {
    vec![0x41, 0x03, 0x01, 0x00]
}

/// `RF_DEACTIVATE_CMD` — `{0x21, 0x06, 0x01, 0x00}` (deact type idle).
pub fn rf_deactivate_cmd() -> Vec<u8> {
    vec![0x21, 0x06, 0x01, 0x00]
}

// ---------------------------------------------------------------------------
// Header bit-field variant fixtures.
// ---------------------------------------------------------------------------

/// Control-header variants: `(mt, pbf, gid, oid)` for every combination of
/// MT × PBF × GID(0/1/2/f) × OID boundary (0x00 / 0xff).
pub fn ctrl_variants() -> Vec<(u8, u8, u8, u8)> {
    let mut v = Vec::new();
    for &mt in &[MT_CMD, MT_RSP, MT_NTF] {
        for &pbf in &[PBF_LAST, PBF_CONT] {
            for &gid in &[GID_CORE, GID_RF_MGMT, GID_NFCEE_MGMT, GID_PROPRIETARY] {
                for &oid in &[0x00, 0xff] {
                    v.push((mt, pbf, gid, oid));
                }
            }
        }
    }
    v
}

/// Data-header variants: `(mt, pbf, conn_id)` for MT=DATA × PBF ×
/// ConnID boundaries (0x0 / 0xf).
pub fn data_variants() -> Vec<(u8, u8, u8)> {
    let mut v = Vec::new();
    for &pbf in &[PBF_LAST, PBF_CONT] {
        for &conn_id in &[0x0, 0xf] {
            v.push((MT_DATA, pbf, conn_id));
        }
    }
    v
}

/// Payload-length boundary cases: `(payload_len, accepted)`.
///
/// 0, 1 and 255 are valid; 256 exceeds `NCI_MAX_PAYLOAD_SIZE` (PLEN is a
/// u8) and must be rejected.
pub fn payload_length_cases() -> Vec<(usize, bool)> {
    vec![(0, true), (1, true), (255, true), (256, false)]
}

// ---------------------------------------------------------------------------
// NCI status codes.
// ---------------------------------------------------------------------------

/// All named NCI status values with their symbolic names
/// (from `include/net/nfc/nci.h`).
pub fn status_codes() -> Vec<(u8, &'static str)> {
    vec![
        (0x00, "OK"),
        (0x01, "REJECTED"),
        (0x02, "RF_FRAME_CORRUPTED"),
        (0x03, "FAILED"),
        (0x04, "NOT_INITIALIZED"),
        (0x05, "SYNTAX_ERROR"),
        (0x06, "SEMANTIC_ERROR"),
        (0x07, "UNKNOWN_GID"),
        (0x08, "UNKNOWN_OID"),
        (0x09, "INVALID_PARAM"),
        (0x0a, "MESSAGE_SIZE_EXCEEDED"),
        (0xa0, "DISCOVERY_ALREADY_STARTED"),
        (0xa1, "DISCOVERY_TARGET_ACTIVATION_FAILED"),
        (0xa2, "DISCOVERY_TEAR_DOWN"),
        (0xb0, "RF_TRANSMISSION_ERROR"),
        (0xb1, "RF_PROTOCOL_ERROR"),
        (0xb2, "RF_TIMEOUT_ERROR"),
        (0xc0, "NFCEE_INTERFACE_ACTIVATION_FAILED"),
        (0xc1, "NFCEE_TRANSMISSION_ERROR"),
        (0xc2, "NFCEE_PROTOCOL_ERROR"),
        (0xc3, "NFCEE_TIMEOUT_ERROR"),
    ]
}

/// An unknown status value that must be preserved raw.
pub const UNKNOWN_STATUS: u8 = 0x7f;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_frames_match_selftest_bytes() {
        assert_eq!(core_reset_cmd(), vec![0x20, 0x00, 0x01, 0x01]);
        assert_eq!(core_init_cmd(), vec![0x20, 0x01, 0x00]);
        assert_eq!(core_reset_rsp(), vec![0x40, 0x00, 0x03, 0x00, 0x10, 0x01]);
        assert_eq!(rf_discover_cmd(), vec![0x21, 0x03, 0x03, 0x01, 0x00, 0x00]);
    }

    #[test]
    fn ctrl_header_bit_positions() {
        // MT=CMD(1)<<5 | PBF=LAST(0)<<4 | GID=CORE(0) = 0x20
        assert_eq!(
            ctrl_header(MT_CMD, PBF_LAST, GID_CORE, 0x00, 0x00),
            [0x20, 0x00, 0x00]
        );
        // MT=CMD<<5 | PBF=CONT(1)<<4 | GID=RF_MGMT(1) = 0x31
        assert_eq!(
            ctrl_header(MT_CMD, PBF_CONT, GID_RF_MGMT, 0xff, 0xff),
            [0x31, 0xff, 0xff]
        );
        // MT=NTF(3)<<5 | PBF=LAST<<4 | GID=PROP(0xf) = 0x6f
        assert_eq!(
            ctrl_header(MT_NTF, PBF_LAST, GID_PROPRIETARY, 0x00, 0x01),
            [0x6f, 0x00, 0x01]
        );
        // MT=RSP(2)<<5 | PBF=LAST<<4 | GID=NFCEE(2) = 0x42
        assert_eq!(
            ctrl_header(MT_RSP, PBF_LAST, GID_NFCEE_MGMT, 0x00, 0x00),
            [0x42, 0x00, 0x00]
        );
    }

    #[test]
    fn data_header_bit_positions() {
        // MT=DATA(0)<<5 | PBF=LAST<<4 | ConnID=1 = 0x01
        assert_eq!(
            data_header(MT_DATA, PBF_LAST, 0x01, 0x00, 0x02),
            [0x01, 0x00, 0x02]
        );
        // MT=DATA<<5 | PBF=CONT(1)<<4 | ConnID=0xf = 0x1f
        assert_eq!(
            data_header(MT_DATA, PBF_CONT, 0x0f, 0x00, 0x00),
            [0x1f, 0x00, 0x00]
        );
        // ConnID is masked to 4 bits (0x1f -> 0x0f)
        assert_eq!(
            data_header(MT_DATA, PBF_LAST, 0x1f, 0x00, 0x00),
            [0x0f, 0x00, 0x00]
        );
    }

    #[test]
    fn variant_counts() {
        assert_eq!(ctrl_variants().len(), 3 * 2 * 4 * 2);
        assert_eq!(data_variants().len(), 2 * 2);
        assert_eq!(payload_length_cases().len(), 4);
        assert_eq!(status_codes().len(), 21);
    }
}
