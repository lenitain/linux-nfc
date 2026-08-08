// P0 fixture — NFC control-plane command message bytes.
//
// Every request/reply below is hand-computed from the UAPI layout of
// `nfc.h` (kernel 7.1.5) plus the mainline `net/nfc/netlink.c` behaviour
// recorded in DESIGN.md「清单 A 核实记录」. Layout notes:
// - every message = nlmsghdr(16) + genlmsghdr(4) + attributes,
// - `NLA_ALIGN` to 4 bytes, nested attributes carry `NLA_F_NESTED`,
// - native (little-endian on this host) byte order.
//
// The same file is `#[path]`-included into the unit tests of
// `src/ctrl.rs` (and must therefore be self-contained).

// ---- NFC command numbers (`enum nfc_commands`) ----

/// `NFC_CMD_GET_DEVICE` = 1.
pub const NFC_CMD_GET_DEVICE: u8 = 1;
/// `NFC_CMD_DEV_UP` = 2.
pub const NFC_CMD_DEV_UP: u8 = 2;
/// `NFC_CMD_DEV_DOWN` = 3.
pub const NFC_CMD_DEV_DOWN: u8 = 3;
/// `NFC_CMD_START_POLL` = 6.
pub const NFC_CMD_START_POLL: u8 = 6;
/// `NFC_CMD_STOP_POLL` = 7.
pub const NFC_CMD_STOP_POLL: u8 = 7;
/// `NFC_CMD_GET_TARGET` = 8.
pub const NFC_CMD_GET_TARGET: u8 = 8;
/// `NFC_CMD_LLC_GET_PARAMS` = 15.
pub const NFC_CMD_LLC_GET_PARAMS: u8 = 15;
/// `NFC_CMD_LLC_SET_PARAMS` = 16.
pub const NFC_CMD_LLC_SET_PARAMS: u8 = 16;
/// `NFC_CMD_ENABLE_SE` = 17.
pub const NFC_CMD_ENABLE_SE: u8 = 17;
/// `NFC_CMD_DISABLE_SE` = 18.
pub const NFC_CMD_DISABLE_SE: u8 = 18;
/// `NFC_CMD_LLC_SDREQ` = 19.
pub const NFC_CMD_LLC_SDREQ: u8 = 19;
/// `NFC_CMD_GET_SE` = 26.
pub const NFC_CMD_GET_SE: u8 = 26;
/// `NFC_CMD_SE_IO` = 27.
pub const NFC_CMD_SE_IO: u8 = 27;
/// `NFC_CMD_ACTIVATE_TARGET` = 28.
pub const NFC_CMD_ACTIVATE_TARGET: u8 = 28;
/// `NFC_CMD_DEACTIVATE_TARGET` = 30.
pub const NFC_CMD_DEACTIVATE_TARGET: u8 = 30;

// ---- NFC attribute numbers (`enum nfc_attrs`) ----

/// `NFC_ATTR_DEVICE_INDEX` = 1.
pub const NFC_ATTR_DEVICE_INDEX: u16 = 1;
/// `NFC_ATTR_DEVICE_NAME` = 2.
pub const NFC_ATTR_DEVICE_NAME: u16 = 2;
/// `NFC_ATTR_PROTOCOLS` = 3 (legacy initiator mask).
pub const NFC_ATTR_PROTOCOLS: u16 = 3;
/// `NFC_ATTR_TARGET_INDEX` = 4.
pub const NFC_ATTR_TARGET_INDEX: u16 = 4;
/// `NFC_ATTR_TARGET_SENS_RES` = 5.
pub const NFC_ATTR_TARGET_SENS_RES: u16 = 5;
/// `NFC_ATTR_TARGET_SEL_RES` = 6.
pub const NFC_ATTR_TARGET_SEL_RES: u16 = 6;
/// `NFC_ATTR_TARGET_NFCID1` = 7.
pub const NFC_ATTR_TARGET_NFCID1: u16 = 7;
/// `NFC_ATTR_TARGET_SENSB_RES` = 8.
pub const NFC_ATTR_TARGET_SENSB_RES: u16 = 8;
/// `NFC_ATTR_TARGET_SENSF_RES` = 9.
pub const NFC_ATTR_TARGET_SENSF_RES: u16 = 9;
/// `NFC_ATTR_COMM_MODE` = 10.
pub const NFC_ATTR_COMM_MODE: u16 = 10;
/// `NFC_ATTR_DEVICE_POWERED` = 12.
pub const NFC_ATTR_DEVICE_POWERED: u16 = 12;
/// `NFC_ATTR_IM_PROTOCOLS` = 13 (initiator mask, 4.9+).
pub const NFC_ATTR_IM_PROTOCOLS: u16 = 13;
/// `NFC_ATTR_TM_PROTOCOLS` = 14 (target mask, 4.9+).
pub const NFC_ATTR_TM_PROTOCOLS: u16 = 14;
/// `NFC_ATTR_LLC_PARAM_LTO` = 15.
pub const NFC_ATTR_LLC_PARAM_LTO: u16 = 15;
/// `NFC_ATTR_LLC_PARAM_RW` = 16.
pub const NFC_ATTR_LLC_PARAM_RW: u16 = 16;
/// `NFC_ATTR_LLC_PARAM_MIUX` = 17.
pub const NFC_ATTR_LLC_PARAM_MIUX: u16 = 17;
/// `NFC_ATTR_SE` = 18.
pub const NFC_ATTR_SE: u16 = 18;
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
/// `NFC_ATTR_TARGET_ISO15693_DSFID` = 26.
pub const NFC_ATTR_TARGET_ISO15693_DSFID: u16 = 26;
/// `NFC_ATTR_TARGET_ISO15693_UID` = 27.
pub const NFC_ATTR_TARGET_ISO15693_UID: u16 = 27;
/// `NFC_ATTR_SE_PARAMS` = 28.
pub const NFC_ATTR_SE_PARAMS: u16 = 28;
/// `NFC_ATTR_VENDOR_ID` = 29.
pub const NFC_ATTR_VENDOR_ID: u16 = 29;
/// `NFC_ATTR_VENDOR_SUBCMD` = 30.
pub const NFC_ATTR_VENDOR_SUBCMD: u16 = 30;
/// `NFC_ATTR_VENDOR_DATA` = 31.
pub const NFC_ATTR_VENDOR_DATA: u16 = 31;
/// `NFC_ATTR_TARGET_ATS` = 32.
pub const NFC_ATTR_TARGET_ATS: u16 = 32;

/// `NFC_SDP_ATTR_URI` = 1 (nested in `NFC_ATTR_LLC_SDP`).
pub const NFC_SDP_ATTR_URI: u16 = 1;
/// `NFC_SDP_ATTR_SAP` = 2 (nested in `NFC_ATTR_LLC_SDP`).
pub const NFC_SDP_ATTR_SAP: u16 = 2;

/// `NFC_COMM_ACTIVE` = 0.
pub const NFC_COMM_ACTIVE: u8 = 0;
/// `NFC_COMM_PASSIVE` = 1.
pub const NFC_COMM_PASSIVE: u8 = 1;

/// `NFC_PROTO_NFC_DEP_MASK` = 1 << 5 = 0x20.
pub const NFC_PROTO_NFC_DEP_MASK: u32 = 1 << 5;
/// `NFC_PROTO_ISO14443_MASK` = 1 << 4 = 0x10.
pub const NFC_PROTO_ISO14443_MASK: u32 = 1 << 4;

// ---------------------------------------------------------------------------
// START_POLL — three API shapes (清单 A item 1).
//
// `start_poll`            -> NFC_ATTR_PROTOCOLS  (legacy, initiator)
// `start_poll_target`     -> NFC_ATTR_TM_PROTOCOLS
// `start_poll_both`       -> NFC_ATTR_IM_PROTOCOLS + NFC_ATTR_TM_PROTOCOLS
// ---------------------------------------------------------------------------

/// `start_poll(dev=0, protocols=0x20)` request (seq = 46) — 36 bytes.
pub fn start_poll_request() -> Vec<u8> {
    vec![
        0x24, 0x00, 0x00, 0x00, // nlmsg_len = 36
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x2e, 0x00, 0x00, 0x00, // nlmsg_seq = 46
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x06, // genl cmd = NFC_CMD_START_POLL
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_PROTOCOLS: nla_len=8, type=3, u32=0x20
        0x08, 0x00, 0x03, 0x00, 0x20, 0x00, 0x00, 0x00,
    ]
}

/// `start_poll_target(dev=0, tm=0x20)` request (seq = 47) — 36 bytes.
pub fn start_poll_target_request() -> Vec<u8> {
    vec![
        0x24, 0x00, 0x00, 0x00, // nlmsg_len = 36
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x2f, 0x00, 0x00, 0x00, // nlmsg_seq = 47
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x06, // genl cmd = NFC_CMD_START_POLL
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_TM_PROTOCOLS: nla_len=8, type=14, u32=0x20
        0x08, 0x00, 0x0e, 0x00, 0x20, 0x00, 0x00, 0x00,
    ]
}

/// `start_poll_both(dev=0, im=0x20, tm=0x10)` request (seq = 48) — 44 bytes.
pub fn start_poll_both_request() -> Vec<u8> {
    vec![
        0x2c, 0x00, 0x00, 0x00, // nlmsg_len = 44
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x30, 0x00, 0x00, 0x00, // nlmsg_seq = 48
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x06, // genl cmd = NFC_CMD_START_POLL
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_IM_PROTOCOLS: nla_len=8, type=13, u32=0x20
        0x08, 0x00, 0x0d, 0x00, 0x20, 0x00, 0x00, 0x00,
        // NFC_ATTR_TM_PROTOCOLS: nla_len=8, type=14, u32=0x10
        0x08, 0x00, 0x0e, 0x00, 0x10, 0x00, 0x00, 0x00,
    ]
}

// ---------------------------------------------------------------------------
// SE_IO — asynchronous request + reply (清单 A item 2).
//
// request: DEVICE_INDEX + SE_INDEX + SE_APDU(user APDU)
// reply:   same cmd NFC_CMD_SE_IO, DEVICE_INDEX + SE_INDEX + SE_APDU(resp)
// ---------------------------------------------------------------------------

/// `se_io(dev=0, se_idx=1, apdu=[0x00,0xa4,0x04])` request (seq = 49) — 44 bytes.
pub fn se_io_request() -> Vec<u8> {
    vec![
        0x2c, 0x00, 0x00, 0x00, // nlmsg_len = 44
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x31, 0x00, 0x00, 0x00, // nlmsg_seq = 49
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x1b, // genl cmd = NFC_CMD_SE_IO
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_INDEX: nla_len=8, type=21, u32=1
        0x08, 0x00, 0x15, 0x00, 0x01, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_APDU: nla_len=7, type=25, apdu 3 bytes, 1 pad
        0x07, 0x00, 0x19, 0x00, 0x00, 0xa4, 0x04, 0x00,
    ]
}

/// `se_io` reply (seq = 50): response APDU `[0x90, 0x00]` — 44 bytes.
pub fn se_io_reply() -> Vec<u8> {
    vec![
        0x2c, 0x00, 0x00, 0x00, // nlmsg_len = 44
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x32, 0x00, 0x00, 0x00, // nlmsg_seq = 50
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x1b, // genl cmd = NFC_CMD_SE_IO
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_INDEX: nla_len=8, type=21, u32=1
        0x08, 0x00, 0x15, 0x00, 0x01, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_APDU: nla_len=6, type=25, apdu 2 bytes, 2 pad
        0x06, 0x00, 0x19, 0x00, 0x90, 0x00, 0x00, 0x00,
    ]
}

// ---------------------------------------------------------------------------
// LLC — GET/SET_PARAMS and SDREQ (清单 A item 3).
// ---------------------------------------------------------------------------

/// `llc_get_params(dev=0)` request (seq = 52) — 28 bytes.
pub fn llc_get_params_request() -> Vec<u8> {
    vec![
        0x1c, 0x00, 0x00, 0x00, // nlmsg_len = 28
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x34, 0x00, 0x00, 0x00, // nlmsg_seq = 52
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x0f, // genl cmd = NFC_CMD_LLC_GET_PARAMS
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]
}

/// `llc_get_params` reply (seq = 53): LTO=0x64, RW=0x01, MIUX=0x003f — 52 bytes.
pub fn llc_get_params_reply() -> Vec<u8> {
    vec![
        0x34, 0x00, 0x00, 0x00, // nlmsg_len = 52
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x00, 0x00, // nlmsg_flags = 0
        0x35, 0x00, 0x00, 0x00, // nlmsg_seq = 53
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x0f, // genl cmd = NFC_CMD_LLC_GET_PARAMS
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_LLC_PARAM_LTO: nla_len=5, type=15, u8=0x64, 3 pad
        0x05, 0x00, 0x0f, 0x00, 0x64, 0x00, 0x00, 0x00,
        // NFC_ATTR_LLC_PARAM_RW: nla_len=5, type=16, u8=0x01, 3 pad
        0x05, 0x00, 0x10, 0x00, 0x01, 0x00, 0x00, 0x00,
        // NFC_ATTR_LLC_PARAM_MIUX: nla_len=6, type=17, u16=0x003f, 2 pad
        0x06, 0x00, 0x11, 0x00, 0x3f, 0x00, 0x00, 0x00,
    ]
}

/// `llc_set_params(dev=0, LTO=0x64, RW=0x01, MIUX=0x003f)` request
/// (seq = 54) — 52 bytes.
pub fn llc_set_params_request() -> Vec<u8> {
    vec![
        0x34, 0x00, 0x00, 0x00, // nlmsg_len = 52
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x36, 0x00, 0x00, 0x00, // nlmsg_seq = 54
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x10, // genl cmd = NFC_CMD_LLC_SET_PARAMS
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_LLC_PARAM_LTO: nla_len=5, type=15, u8=0x64, 3 pad
        0x05, 0x00, 0x0f, 0x00, 0x64, 0x00, 0x00, 0x00,
        // NFC_ATTR_LLC_PARAM_RW: nla_len=5, type=16, u8=0x01, 3 pad
        0x05, 0x00, 0x10, 0x00, 0x01, 0x00, 0x00, 0x00,
        // NFC_ATTR_LLC_PARAM_MIUX: nla_len=6, type=17, u16=0x003f, 2 pad
        0x06, 0x00, 0x11, 0x00, 0x3f, 0x00, 0x00, 0x00,
    ]
}

/// `llc_sdreq(dev=0, uri="sn:", sap=0x10)` request (seq = 51) — 48 bytes.
///
/// `NFC_ATTR_LLC_SDP` is nested; children are `NFC_SDP_ATTR_URI` (string)
/// and `NFC_SDP_ATTR_SAP` (u8).
pub fn llc_sdreq_request() -> Vec<u8> {
    vec![
        0x30, 0x00, 0x00, 0x00, // nlmsg_len = 48
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x33, 0x00, 0x00, 0x00, // nlmsg_seq = 51
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x13, // genl cmd = NFC_CMD_LLC_SDREQ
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

// ---------------------------------------------------------------------------
// SE enable/disable, activate/deactivate target, GET_TARGET/GET_SE dumps.
// ---------------------------------------------------------------------------

/// `enable_se(dev=0, se_idx=1)` request (seq = 55) — 36 bytes.
pub fn enable_se_request() -> Vec<u8> {
    vec![
        0x24, 0x00, 0x00, 0x00, // nlmsg_len = 36
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x37, 0x00, 0x00, 0x00, // nlmsg_seq = 55
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x11, // genl cmd = NFC_CMD_ENABLE_SE
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_INDEX: nla_len=8, type=21, u32=1
        0x08, 0x00, 0x15, 0x00, 0x01, 0x00, 0x00, 0x00,
    ]
}

/// `disable_se(dev=0, se_idx=1)` request (seq = 56) — 36 bytes.
pub fn disable_se_request() -> Vec<u8> {
    vec![
        0x24, 0x00, 0x00, 0x00, // nlmsg_len = 36
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x38, 0x00, 0x00, 0x00, // nlmsg_seq = 56
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x12, // genl cmd = NFC_CMD_DISABLE_SE
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_INDEX: nla_len=8, type=21, u32=1
        0x08, 0x00, 0x15, 0x00, 0x01, 0x00, 0x00, 0x00,
    ]
}

/// `activate_target(dev=0, target=2, protocol=4, comm=PASSIVE)` request
/// (seq = 57) — 52 bytes.
pub fn activate_target_request() -> Vec<u8> {
    vec![
        0x34, 0x00, 0x00, 0x00, // nlmsg_len = 52
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x39, 0x00, 0x00, 0x00, // nlmsg_seq = 57
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x1c, // genl cmd = NFC_CMD_ACTIVATE_TARGET
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_TARGET_INDEX: nla_len=8, type=4, u32=2
        0x08, 0x00, 0x04, 0x00, 0x02, 0x00, 0x00, 0x00,
        // NFC_ATTR_PROTOCOLS: nla_len=8, type=3, u32=4
        0x08, 0x00, 0x03, 0x00, 0x04, 0x00, 0x00, 0x00,
        // NFC_ATTR_COMM_MODE: nla_len=5, type=10, u8=1, 3 pad
        0x05, 0x00, 0x0a, 0x00, 0x01, 0x00, 0x00, 0x00,
    ]
}

/// `deactivate_target(dev=0, target=2)` request (seq = 58) — 36 bytes.
pub fn deactivate_target_request() -> Vec<u8> {
    vec![
        0x24, 0x00, 0x00, 0x00, // nlmsg_len = 36
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x3a, 0x00, 0x00, 0x00, // nlmsg_seq = 58
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x1e, // genl cmd = NFC_CMD_DEACTIVATE_TARGET
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_TARGET_INDEX: nla_len=8, type=4, u32=2
        0x08, 0x00, 0x04, 0x00, 0x02, 0x00, 0x00, 0x00,
    ]
}

/// `GET_TARGET(dev=0)` dump request (seq = 59) — 28 bytes, flags
/// `NLM_F_REQUEST|NLM_F_DUMP`.
pub fn get_target_dump_request() -> Vec<u8> {
    vec![
        0x1c, 0x00, 0x00, 0x00, // nlmsg_len = 28
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x01, 0x03, // nlmsg_flags = NLM_F_REQUEST | NLM_F_DUMP
        0x3b, 0x00, 0x00, 0x00, // nlmsg_seq = 59
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x08, // genl cmd = NFC_CMD_GET_TARGET
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]
}

/// `GET_DEVICE` dump request (seq = 60) — 20 bytes, no attributes,
/// flags `NLM_F_REQUEST|NLM_F_DUMP`.
pub fn get_device_dump_request() -> Vec<u8> {
    vec![
        0x14, 0x00, 0x00, 0x00, // nlmsg_len = 20
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x01, 0x03, // nlmsg_flags = NLM_F_REQUEST | NLM_F_DUMP
        0x3c, 0x00, 0x00, 0x00, // nlmsg_seq = 60
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x01, // genl cmd = NFC_CMD_GET_DEVICE
        0x01, // genl version
        0x00, 0x00, // genl reserved
    ]
}

/// `GET_SE(dev=0)` dump request (seq = 61) — 28 bytes.
pub fn get_se_dump_request() -> Vec<u8> {
    vec![
        0x1c, 0x00, 0x00, 0x00, // nlmsg_len = 28
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x01, 0x03, // nlmsg_flags = NLM_F_REQUEST | NLM_F_DUMP
        0x3d, 0x00, 0x00, 0x00, // nlmsg_seq = 61
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x1a, // genl cmd = NFC_CMD_GET_SE
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]
}

/// `GET_SE` dump entry (seq = 61): device 0, SE index 1, type UICC — 44 bytes.
pub fn get_se_dump_entry() -> Vec<u8> {
    vec![
        0x2c, 0x00, 0x00, 0x00, // nlmsg_len = 44
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x02, 0x00, // nlmsg_flags = NLM_F_MULTI
        0x3d, 0x00, 0x00, 0x00, // nlmsg_seq = 61
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x1a, // genl cmd = NFC_CMD_GET_SE
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE: nla_len=8, type=18, u32=1
        0x08, 0x00, 0x12, 0x00, 0x01, 0x00, 0x00, 0x00,
        // NFC_ATTR_SE_TYPE: nla_len=8, type=22, u32=1 (UICC)
        0x08, 0x00, 0x16, 0x00, 0x01, 0x00, 0x00, 0x00,
    ]
}

// ---------------------------------------------------------------------------
// GET_TARGET dump reply entries — target optional-attribute tolerance.
// ---------------------------------------------------------------------------

/// Full `GET_TARGET` dump entry (seq = 62): device 0, target 1 with every
/// optional ISO14443-A field — 68 bytes.
pub fn get_target_dump_entry_full() -> Vec<u8> {
    vec![
        0x4c, 0x00, 0x00, 0x00, // nlmsg_len = 76
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x02, 0x00, // nlmsg_flags = NLM_F_MULTI
        0x3e, 0x00, 0x00, 0x00, // nlmsg_seq = 62
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x08, // genl cmd = NFC_CMD_GET_TARGET
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_TARGET_INDEX: nla_len=8, type=4, u32=1
        0x08, 0x00, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00,
        // NFC_ATTR_PROTOCOLS: nla_len=8, type=3, u32=0x20
        0x08, 0x00, 0x03, 0x00, 0x20, 0x00, 0x00, 0x00,
        // NFC_ATTR_TARGET_SENS_RES: nla_len=6, type=5, [0x04,0x00], 2 pad
        0x06, 0x00, 0x05, 0x00, 0x04, 0x00, 0x00, 0x00,
        // NFC_ATTR_TARGET_SEL_RES: nla_len=5, type=6, u8=0x20, 3 pad
        0x05, 0x00, 0x06, 0x00, 0x20, 0x00, 0x00, 0x00,
        // NFC_ATTR_TARGET_NFCID1: nla_len=8, type=7, [0x04,0x7d,0x14,0x3a]
        0x08, 0x00, 0x07, 0x00, 0x04, 0x7d, 0x14, 0x3a,
        // NFC_ATTR_TARGET_ATS: nla_len=8, type=32, [0x78,0x00,0x91,0x02]
        0x08, 0x00, 0x20, 0x00, 0x78, 0x00, 0x91, 0x02,
    ]
}

/// Minimal `GET_TARGET` dump entry (seq = 63): only DEVICE_INDEX +
/// TARGET_INDEX + NFCID1 (missing SENS_RES/SEL_RES/ATS must parse to
/// `None`, not fail) — 44 bytes.
pub fn get_target_dump_entry_minimal() -> Vec<u8> {
    vec![
        0x34, 0x00, 0x00, 0x00, // nlmsg_len = 52
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x02, 0x00, // nlmsg_flags = NLM_F_MULTI
        0x3f, 0x00, 0x00, 0x00, // nlmsg_seq = 63
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x08, // genl cmd = NFC_CMD_GET_TARGET
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_TARGET_INDEX: nla_len=8, type=4, u32=1
        0x08, 0x00, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00,
        // NFC_ATTR_PROTOCOLS: nla_len=8, type=3, u32=0x20
        0x08, 0x00, 0x03, 0x00, 0x20, 0x00, 0x00, 0x00,
        // NFC_ATTR_TARGET_NFCID1: nla_len=8, type=7, [0x04,0x7d,0x14,0x3a]
        0x08, 0x00, 0x07, 0x00, 0x04, 0x7d, 0x14, 0x3a,
    ]
}

/// `STOP_POLL(dev=0)` request (seq = 64) — 28 bytes.
pub fn stop_poll_request() -> Vec<u8> {
    vec![
        0x1c, 0x00, 0x00, 0x00, // nlmsg_len = 28
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x40, 0x00, 0x00, 0x00, // nlmsg_seq = 64
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x07, // genl cmd = NFC_CMD_STOP_POLL
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]
}

/// `DEV_DOWN(dev=0)` request (seq = 65) — 28 bytes.
pub fn dev_down_request() -> Vec<u8> {
    vec![
        0x1c, 0x00, 0x00, 0x00, // nlmsg_len = 28
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x41, 0x00, 0x00, 0x00, // nlmsg_seq = 65
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x03, // genl cmd = NFC_CMD_DEV_DOWN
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
    fn fixture_lengths() {
        assert_eq!(start_poll_request().len(), 36);
        assert_eq!(start_poll_target_request().len(), 36);
        assert_eq!(start_poll_both_request().len(), 44);
        assert_eq!(se_io_request().len(), 44);
        assert_eq!(se_io_reply().len(), 44);
        assert_eq!(llc_get_params_request().len(), 28);
        assert_eq!(llc_get_params_reply().len(), 52);
        assert_eq!(llc_set_params_request().len(), 52);
        assert_eq!(llc_sdreq_request().len(), 48);
        assert_eq!(enable_se_request().len(), 36);
        assert_eq!(disable_se_request().len(), 36);
        assert_eq!(activate_target_request().len(), 52);
        assert_eq!(deactivate_target_request().len(), 36);
        assert_eq!(get_target_dump_request().len(), 28);
        assert_eq!(get_device_dump_request().len(), 20);
        assert_eq!(get_se_dump_request().len(), 28);
        assert_eq!(get_se_dump_entry().len(), 44);
        assert_eq!(get_target_dump_entry_full().len(), 76);
        assert_eq!(get_target_dump_entry_minimal().len(), 52);
        assert_eq!(stop_poll_request().len(), 28);
        assert_eq!(dev_down_request().len(), 28);
    }

    #[test]
    fn constants_line_up_with_uapi() {
        assert_eq!(NFC_CMD_GET_DEVICE, 1);
        assert_eq!(NFC_CMD_START_POLL, 6);
        assert_eq!(NFC_CMD_LLC_GET_PARAMS, 15);
        assert_eq!(NFC_CMD_SE_IO, 27);
        assert_eq!(NFC_CMD_ACTIVATE_TARGET, 28);
        assert_eq!(NFC_CMD_DEACTIVATE_TARGET, 30);
        assert_eq!(NFC_ATTR_TM_PROTOCOLS, 14);
        assert_eq!(NFC_ATTR_LLC_SDP, 19);
        assert_eq!(NFC_ATTR_TARGET_ATS, 32);
        assert_eq!(NFC_SDP_ATTR_URI, 1);
        assert_eq!(NFC_SDP_ATTR_SAP, 2);
        assert_eq!(NFC_PROTO_NFC_DEP_MASK, 0x20);
    }

    #[test]
    fn sdreq_nested_flag_is_present() {
        let req = llc_sdreq_request();
        // NLA_F_NESTED bit (0x8000) must be set on the LLC_SDP attr type
        assert!(req.windows(4).any(|w| w == [0x14, 0x00, 0x13, 0x80]));
        // nested URI "sn:" and SAP 0x10 present
        assert!(req.windows(4).any(|w| w == [b's', b'n', b':', 0x00]));
        assert!(req.windows(4).any(|w| w == [0x10, 0x00, 0x00, 0x00]));
    }

    #[test]
    fn start_poll_shapes_use_correct_attrs() {
        // start_poll -> NFC_ATTR_PROTOCOLS (3)
        let req = start_poll_request();
        assert!(req.windows(4).any(|w| w == [0x08, 0x00, 0x03, 0x00]));
        // start_poll_target -> NFC_ATTR_TM_PROTOCOLS (14)
        let req = start_poll_target_request();
        assert!(req.windows(4).any(|w| w == [0x08, 0x00, 0x0e, 0x00]));
        // start_poll_both -> IM_PROTOCOLS (13) + TM_PROTOCOLS (14)
        let req = start_poll_both_request();
        assert!(req.windows(4).any(|w| w == [0x08, 0x00, 0x0d, 0x00]));
        assert!(req.windows(4).any(|w| w == [0x08, 0x00, 0x0e, 0x00]));
    }
}
