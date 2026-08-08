// P0 fixture — NFC multicast event message bytes.
//
// Events share the `enum nfc_commands` number space with commands; the
// event commands are 9–14, 20, 22–25 (and 29 is the vendor command, which
// also arrives as an event). Every message below is a multicast "events"
// group message: nlmsghdr(16) + genlmsghdr(4) + attributes, native byte
// order, `NLA_ALIGN` to 4.
//
// The same file is `include!`d into the unit tests of `src/ctrl.rs` and
// `src/device.rs`.

/// `NFC_EVENT_TARGETS_FOUND` = 9.
pub const NFC_EVENT_TARGETS_FOUND: u8 = 9;
/// `NFC_EVENT_DEVICE_ADDED` = 10.
pub const NFC_EVENT_DEVICE_ADDED: u8 = 10;
/// `NFC_EVENT_DEVICE_REMOVED` = 11.
pub const NFC_EVENT_DEVICE_REMOVED: u8 = 11;
/// `NFC_EVENT_TARGET_LOST` = 12.
pub const NFC_EVENT_TARGET_LOST: u8 = 12;
/// `NFC_EVENT_TM_ACTIVATED` = 13.
pub const NFC_EVENT_TM_ACTIVATED: u8 = 13;
/// `NFC_EVENT_TM_DEACTIVATED` = 14.
pub const NFC_EVENT_TM_DEACTIVATED: u8 = 14;
/// `NFC_EVENT_LLC_SDRES` = 20.
pub const NFC_EVENT_LLC_SDRES: u8 = 20;
/// `NFC_EVENT_SE_ADDED` = 22.
pub const NFC_EVENT_SE_ADDED: u8 = 22;
/// `NFC_EVENT_SE_REMOVED` = 23.
pub const NFC_EVENT_SE_REMOVED: u8 = 23;
/// `NFC_EVENT_SE_CONNECTIVITY` = 24.
pub const NFC_EVENT_SE_CONNECTIVITY: u8 = 24;
/// `NFC_EVENT_SE_TRANSACTION` = 25.
pub const NFC_EVENT_SE_TRANSACTION: u8 = 25;
/// `NFC_CMD_VENDOR` = 29 (vendor events share this command number).
pub const NFC_CMD_VENDOR: u8 = 29;

/// `NFC_ATTR_DEVICE_INDEX` = 1.
pub const NFC_ATTR_DEVICE_INDEX: u16 = 1;
/// `NFC_ATTR_DEVICE_NAME` = 2.
pub const NFC_ATTR_DEVICE_NAME: u16 = 2;
/// `NFC_ATTR_PROTOCOLS` = 3.
pub const NFC_ATTR_PROTOCOLS: u16 = 3;
/// `NFC_ATTR_TARGET_INDEX` = 4.
pub const NFC_ATTR_TARGET_INDEX: u16 = 4;
/// `NFC_ATTR_TARGET_SENS_RES` = 5.
pub const NFC_ATTR_TARGET_SENS_RES: u16 = 5;
/// `NFC_ATTR_TARGET_SEL_RES` = 6.
pub const NFC_ATTR_TARGET_SEL_RES: u16 = 6;
/// `NFC_ATTR_TARGET_NFCID1` = 7.
pub const NFC_ATTR_TARGET_NFCID1: u16 = 7;
/// `NFC_ATTR_TM_PROTOCOLS` = 14.
pub const NFC_ATTR_TM_PROTOCOLS: u16 = 14;
/// `NFC_ATTR_LLC_SDP` = 19 (nested).
pub const NFC_ATTR_LLC_SDP: u16 = 19;
/// `NFC_ATTR_SE_INDEX` = 21.
pub const NFC_ATTR_SE_INDEX: u16 = 21;
/// `NFC_ATTR_SE_TYPE` = 22.
pub const NFC_ATTR_SE_TYPE: u16 = 22;
/// `NFC_ATTR_SE_AID` = 23.
pub const NFC_ATTR_SE_AID: u16 = 23;
/// `NFC_ATTR_SE_APDU` = 25.
pub const NFC_ATTR_SE_APDU: u16 = 25;
/// `NFC_ATTR_SE_PARAMS` = 28.
pub const NFC_ATTR_SE_PARAMS: u16 = 28;
/// `NFC_ATTR_VENDOR_ID` = 29.
pub const NFC_ATTR_VENDOR_ID: u16 = 29;
/// `NFC_ATTR_VENDOR_SUBCMD` = 30.
pub const NFC_ATTR_VENDOR_SUBCMD: u16 = 30;
/// `NFC_ATTR_VENDOR_DATA` = 31.
pub const NFC_ATTR_VENDOR_DATA: u16 = 31;

/// `NFC_SDP_ATTR_URI` = 1.
pub const NFC_SDP_ATTR_URI: u16 = 1;
/// `NFC_SDP_ATTR_SAP` = 2.
pub const NFC_SDP_ATTR_SAP: u16 = 2;

/// `NFC_SE_UICC` = 0x1.
pub const NFC_SE_UICC: u32 = 0x1;
/// `NFC_SE_EMBEDDED` = 0x2.
pub const NFC_SE_EMBEDDED: u32 = 0x2;

/// All event command numbers — 9–14, 20, 22–25 (and vendor 29).
pub fn event_commands() -> Vec<u8> {
    vec![
        NFC_EVENT_TARGETS_FOUND,
        NFC_EVENT_DEVICE_ADDED,
        NFC_EVENT_DEVICE_REMOVED,
        NFC_EVENT_TARGET_LOST,
        NFC_EVENT_TM_ACTIVATED,
        NFC_EVENT_TM_DEACTIVATED,
        NFC_EVENT_LLC_SDRES,
        NFC_EVENT_SE_ADDED,
        NFC_EVENT_SE_REMOVED,
        NFC_EVENT_SE_CONNECTIVITY,
        NFC_EVENT_SE_TRANSACTION,
        NFC_CMD_VENDOR,
    ]
}

// ---------------------------------------------------------------------------
// Event fixtures (seq values 0x50–0x5f; group messages have pid = 0).
// ---------------------------------------------------------------------------

/// `DEVICE_ADDED(idx=0, "nfc0", protocols=0x20)` — 48 bytes.
pub fn event_device_added() -> Vec<u8> {
    vec![
        0x30, 0x00, 0x00, 0x00, // nlmsg_len = 48
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x50, 0x00, 0x00, 0x00, // nlmsg_seq = 80
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x0a, // genl cmd = NFC_EVENT_DEVICE_ADDED
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_DEVICE_NAME: nla_len=9, type=2, "nfc0\0", 3 pad
        0x09, 0x00, 0x02, 0x00, 0x6e, 0x66, 0x63, 0x30, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_PROTOCOLS: nla_len=8, type=3, u32=0x20
        0x08, 0x00, 0x03, 0x00, 0x20, 0x00, 0x00, 0x00,
    ]
}

/// `DEVICE_REMOVED(idx=0)` — 28 bytes.
pub fn event_device_removed() -> Vec<u8> {
    vec![
        0x1c, 0x00, 0x00, 0x00, // nlmsg_len = 28
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x51, 0x00, 0x00, 0x00, // nlmsg_seq = 81
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x0b, // genl cmd = NFC_EVENT_DEVICE_REMOVED
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]
}

/// `TARGETS_FOUND(idx=0)` — 28 bytes. The kernel notification carries only
/// the device index; the targets themselves arrive via GET_TARGET.
pub fn event_targets_found() -> Vec<u8> {
    vec![
        0x1c, 0x00, 0x00, 0x00, // nlmsg_len = 28
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x52, 0x00, 0x00, 0x00, // nlmsg_seq = 82
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x09, // genl cmd = NFC_EVENT_TARGETS_FOUND
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]
}

/// `TARGET_LOST(idx=0, target=1)` — 36 bytes.
pub fn event_target_lost() -> Vec<u8> {
    vec![
        0x24, 0x00, 0x00, 0x00, // nlmsg_len = 36
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x53, 0x00, 0x00, 0x00, // nlmsg_seq = 83
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x0c, // genl cmd = NFC_EVENT_TARGET_LOST
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_TARGET_INDEX: nla_len=8, type=4, u32=1
        0x08, 0x00, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00,
    ]
}

/// `TM_ACTIVATED(idx=0, tm_protocols=0x20)` — 36 bytes.
pub fn event_tm_activated() -> Vec<u8> {
    vec![
        0x24, 0x00, 0x00, 0x00, // nlmsg_len = 36
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x54, 0x00, 0x00, 0x00, // nlmsg_seq = 84
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x0d, // genl cmd = NFC_EVENT_TM_ACTIVATED
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_TM_PROTOCOLS: nla_len=8, type=14, u32=0x20
        0x08, 0x00, 0x0e, 0x00, 0x20, 0x00, 0x00, 0x00,
    ]
}

/// `TM_DEACTIVATED(idx=0)` — 28 bytes.
pub fn event_tm_deactivated() -> Vec<u8> {
    vec![
        0x1c, 0x00, 0x00, 0x00, // nlmsg_len = 28
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x55, 0x00, 0x00, 0x00, // nlmsg_seq = 85
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x0e, // genl cmd = NFC_EVENT_TM_DEACTIVATED
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]
}

/// `LLC_SDRES(idx=0, uri="sn:", sap=0x10)` — 48 bytes, same nested shape as
/// the SDREQ request.
pub fn event_llc_sdres() -> Vec<u8> {
    vec![
        0x30, 0x00, 0x00, 0x00, // nlmsg_len = 48
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x56, 0x00, 0x00, 0x00, // nlmsg_seq = 86
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x14, // genl cmd = NFC_EVENT_LLC_SDRES
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_LLC_SDP: nla_len=20, type=19|NLA_F_NESTED
        0x14, 0x00, 0x13, 0x80, //   NFC_SDP_ATTR_URI: nla_len=7, type=1, "sn:", 1 pad
        0x07, 0x00, 0x01, 0x00, 0x73, 0x6e, 0x3a, 0x00,
        //   NFC_SDP_ATTR_SAP: nla_len=5, type=2, u8=0x10, 3 pad
        0x05, 0x00, 0x02, 0x00, 0x10, 0x00, 0x00, 0x00,
    ]
}

/// `SE_ADDED(idx=0, se_idx=1, type=UICC)` — 44 bytes.
pub fn event_se_added() -> Vec<u8> {
    vec![
        0x2c, 0x00, 0x00, 0x00, // nlmsg_len = 44
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x57, 0x00, 0x00, 0x00, // nlmsg_seq = 87
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x16, // genl cmd = NFC_EVENT_SE_ADDED
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_INDEX: nla_len=8, type=21, u32=1
        0x08, 0x00, 0x15, 0x00, 0x01, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_TYPE: nla_len=8, type=22, u32=UICC
        0x08, 0x00, 0x16, 0x00, 0x01, 0x00, 0x00, 0x00,
    ]
}

/// `SE_REMOVED(idx=0, se_idx=1)` — 36 bytes.
pub fn event_se_removed() -> Vec<u8> {
    vec![
        0x24, 0x00, 0x00, 0x00, // nlmsg_len = 36
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x58, 0x00, 0x00, 0x00, // nlmsg_seq = 88
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x17, // genl cmd = NFC_EVENT_SE_REMOVED
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_INDEX: nla_len=8, type=21, u32=1
        0x08, 0x00, 0x15, 0x00, 0x01, 0x00, 0x00, 0x00,
    ]
}

/// `SE_CONNECTIVITY(idx=0, se_idx=1)` — 36 bytes.
pub fn event_se_connectivity() -> Vec<u8> {
    vec![
        0x24, 0x00, 0x00, 0x00, // nlmsg_len = 36
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x59, 0x00, 0x00, 0x00, // nlmsg_seq = 89
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x18, // genl cmd = NFC_EVENT_SE_CONNECTIVITY
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_INDEX: nla_len=8, type=21, u32=1
        0x08, 0x00, 0x15, 0x00, 0x01, 0x00, 0x00, 0x00,
    ]
}

/// `SE_TRANSACTION(idx=0, se_idx=1, aid=[0xa0,0,0,0,0x03], params=[1,2])`
/// — 56 bytes.
pub fn event_se_transaction() -> Vec<u8> {
    vec![
        0x38, 0x00, 0x00, 0x00, // nlmsg_len = 56
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x5a, 0x00, 0x00, 0x00, // nlmsg_seq = 90
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x19, // genl cmd = NFC_EVENT_SE_TRANSACTION
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_INDEX: nla_len=8, type=21, u32=1
        0x08, 0x00, 0x15, 0x00, 0x01, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_AID: nla_len=9, type=23, [0xa0,0,0,0,0x03], 3 pad
        0x09, 0x00, 0x17, 0x00, 0xa0, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_PARAMS: nla_len=6, type=28, [0x01,0x02], 2 pad
        0x06, 0x00, 0x1c, 0x00, 0x01, 0x02, 0x00, 0x00,
    ]
}

/// `VENDOR(idx=0, vendor_id=0x4fcc, subcmd=1, data=[0xde,0xad])` — 52 bytes.
pub fn event_vendor() -> Vec<u8> {
    vec![
        0x34, 0x00, 0x00, 0x00, // nlmsg_len = 52
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x5b, 0x00, 0x00, 0x00, // nlmsg_seq = 91
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x1d, // genl cmd = NFC_CMD_VENDOR
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_VENDOR_ID: nla_len=8, type=29, u32=0x4fcc
        0x08, 0x00, 0x1d, 0x00, 0xcc, 0x4f, 0x00, 0x00,
        // NFC_ATTR_VENDOR_SUBCMD: nla_len=8, type=30, u32=1
        0x08, 0x00, 0x1e, 0x00, 0x01, 0x00, 0x00, 0x00,
        // NFC_ATTR_VENDOR_DATA: nla_len=6, type=31, [0xde,0xad], 2 pad
        0x06, 0x00, 0x1f, 0x00, 0xde, 0xad, 0x00, 0x00,
    ]
}

/// An unknown event command (99) — must degrade to `NfcEvent::Unknown` with
/// the raw payload preserved, never fail the whole batch. — 28 bytes.
pub fn event_unknown() -> Vec<u8> {
    vec![
        0x1c, 0x00, 0x00, 0x00, // nlmsg_len = 28
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x5c, 0x00, 0x00, 0x00, // nlmsg_seq = 92
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x63, // genl cmd = 99 (unknown)
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_command_numbers() {
        assert_eq!(
            event_commands(),
            vec![9, 10, 11, 12, 13, 14, 20, 22, 23, 24, 25, 29]
        );
    }

    #[test]
    fn fixture_lengths() {
        assert_eq!(event_device_added().len(), 48);
        assert_eq!(event_device_removed().len(), 28);
        assert_eq!(event_targets_found().len(), 28);
        assert_eq!(event_target_lost().len(), 36);
        assert_eq!(event_tm_activated().len(), 36);
        assert_eq!(event_tm_deactivated().len(), 28);
        assert_eq!(event_llc_sdres().len(), 48);
        assert_eq!(event_se_added().len(), 44);
        assert_eq!(event_se_removed().len(), 36);
        assert_eq!(event_se_connectivity().len(), 36);
        assert_eq!(event_se_transaction().len(), 56);
        assert_eq!(event_vendor().len(), 52);
        assert_eq!(event_unknown().len(), 28);
    }

    #[test]
    fn sdres_has_nested_flag() {
        let ev = event_llc_sdres();
        assert!(ev.windows(4).any(|w| w == [0x14, 0x00, 0x13, 0x80]));
    }

    #[test]
    fn se_constants() {
        assert_eq!(NFC_SE_UICC, 0x1);
        assert_eq!(NFC_SE_EMBEDDED, 0x2);
    }
}
