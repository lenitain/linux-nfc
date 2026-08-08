// P0 fixture — generic netlink message-layer expected bytes.
//
// Every byte below is hand-computed from the Linux UAPI layout
// (`/usr/include/linux/netlink.h`, `genetlink.h`, `nfc.h`, kernel 7.1.5):
// - `nlmsghdr` = 16 bytes (len u32 / type u16 / flags u16 / seq u32 / pid u32),
// - `genlmsghdr` = 4 bytes (cmd u8 / version u8 / reserved u16),
// - `nlattr` header = 4 bytes (`NLA_HDRLEN`, len u16 / type u16),
// - `NLA_ALIGN(n) = (n + 3) & !3`, native byte order.
//
// The same file is `include!`d into the unit tests of `src/nl.rs`, so
// integration tests and unit tests share one source of truth.

/// `NLMSG_HDRLEN` — size of `struct nlmsghdr`, 16 bytes.
pub const NLMSG_HDRLEN: usize = 16;
/// `GENL_HDRLEN` — size of `struct genlmsghdr`, 4 bytes.
pub const GENL_HDRLEN: usize = 4;
/// `NLA_HDRLEN` — size of `struct nlattr`, 4 bytes.
pub const NLA_HDRLEN: usize = 4;
/// `NLMSG_ALIGNTO` / `NLA_ALIGNTO` — 4.
pub const ALIGNTO: usize = 4;

/// `NLA_ALIGN(n)`: round up to a multiple of 4.
pub fn nla_align(len: usize) -> usize {
    (len + ALIGNTO - 1) & !(ALIGNTO - 1)
}

// ---- generic netlink controller (GENL_ID_CTRL) ----

/// `GENL_ID_CTRL` = 0x10 — generic netlink controller family id.
pub const GENL_ID_CTRL: u16 = 0x10;
/// `CTRL_CMD_GETFAMILY` = 3.
pub const CTRL_CMD_GETFAMILY: u8 = 3;
/// `CTRL_CMD_NEWFAMILY` = 1.
pub const CTRL_CMD_NEWFAMILY: u8 = 1;
/// `CTRL_ATTR_FAMILY_ID` = 1.
pub const CTRL_ATTR_FAMILY_ID: u16 = 1;
/// `CTRL_ATTR_FAMILY_NAME` = 2.
pub const CTRL_ATTR_FAMILY_NAME: u16 = 2;
/// `CTRL_ATTR_VERSION` = 3.
pub const CTRL_ATTR_VERSION: u16 = 3;
/// `CTRL_ATTR_MCAST_GROUPS` = 7.
pub const CTRL_ATTR_MCAST_GROUPS: u16 = 7;
/// `CTRL_ATTR_MCAST_GRP_NAME` = 1.
pub const CTRL_ATTR_MCAST_GRP_NAME: u16 = 1;
/// `CTRL_ATTR_MCAST_GRP_ID` = 2.
pub const CTRL_ATTR_MCAST_GRP_ID: u16 = 2;
/// `NLA_F_NESTED` — nested attribute flag.
pub const NLA_F_NESTED: u16 = 1 << 15;

// ---- netlink flags / message types ----

/// `NLM_F_REQUEST`.
pub const NLM_F_REQUEST: u16 = 0x01;
/// `NLM_F_MULTI`.
pub const NLM_F_MULTI: u16 = 0x02;
/// `NLM_F_DUMP` = `NLM_F_ROOT | NLM_F_MATCH` = 0x300.
pub const NLM_F_DUMP: u16 = 0x300;
/// `NLMSG_ERROR` = 2.
pub const NLMSG_ERROR: u16 = 0x02;
/// `NLMSG_DONE` = 3.
pub const NLMSG_DONE: u16 = 0x03;

// ---- NFC family (values used across the fixtures) ----

/// NFC family id used in netlink fixtures — a plausible dynamically
/// allocated genetlink family id (`GENL_ID_GENERATE_MIN` = 0x20 … MAX).
pub const NFC_FAMILY_ID: u16 = 0x24;
/// `NFC_CMD_GET_DEVICE` = 1.
pub const NFC_CMD_GET_DEVICE: u8 = 1;
/// `NFC_CMD_DEV_UP` = 2.
pub const NFC_CMD_DEV_UP: u8 = 2;
/// `NFC_ATTR_DEVICE_INDEX` = 1.
pub const NFC_ATTR_DEVICE_INDEX: u16 = 1;
/// `NFC_ATTR_DEVICE_NAME` = 2.
pub const NFC_ATTR_DEVICE_NAME: u16 = 2;
/// `NFC_ATTR_PROTOCOLS` = 3.
pub const NFC_ATTR_PROTOCOLS: u16 = 3;
/// `NFC_ATTR_DEVICE_POWERED` = 12.
pub const NFC_ATTR_DEVICE_POWERED: u16 = 12;

/// `NFC_GENL_MCAST_EVENT_NAME` — the "events" multicast group id reported
/// by the family-resolution reply below (`CTRL_ATTR_MCAST_GRP_ID`).
pub const EVENTS_GROUP_ID: u32 = 2;
/// A second (fake) group id present in the reply fixture.
pub const FAKE_GROUP_ID: u32 = 3;

// ---------------------------------------------------------------------------
// Fixture 1: GETFAMILY("nfc") request, seq = 42.
//
//   28 bytes = nlmsghdr(16) + genlmsghdr(4) + attr(8).
//   attr: CTRL_ATTR_FAMILY_NAME (2), payload "nfc\0" (4 bytes). The NUL is
//   required: the genl controller types this attr NLA_NUL_STRING
//   (genetlink.c `ctrl_policy_family`) and rejects a bare "nfc" with -EINVAL.
// ---------------------------------------------------------------------------

/// `GETFAMILY("nfc")` request bytes (seq = 42). See module docs for layout.
pub fn getfamily_request() -> Vec<u8> {
    vec![
        0x1c, 0x00, 0x00, 0x00, // nlmsg_len = 28
        0x10, 0x00, // nlmsg_type = GENL_ID_CTRL
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x2a, 0x00, 0x00, 0x00, // nlmsg_seq = 42
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x03, // genl cmd = CTRL_CMD_GETFAMILY
        0x01, // genl version
        0x00, 0x00, // genl reserved
        0x08, 0x00, // nla_len = 8 (4 hdr + 4 payload)
        0x02, 0x00, // nla_type = CTRL_ATTR_FAMILY_NAME
        0x6e, 0x66, 0x63, 0x00, // "nfc\0" (NLA_NUL_STRING)
    ]
}

/// Expected length of [`getfamily_request`] — 28 bytes.
pub const GETFAMILY_REQUEST_LEN: usize = 28;

// ---------------------------------------------------------------------------
// Fixture 2: DEV_UP(dev=0) request, family = 0x24, seq = 43.
//
//   28 bytes = nlmsghdr(16) + genlmsghdr(4) + attr(8).
//   attr: NFC_ATTR_DEVICE_INDEX (1), payload u32 = 0.
// ---------------------------------------------------------------------------

/// `DEV_UP(dev=0)` request bytes (family 0x24, seq = 43, flags
/// `NLM_F_REQUEST | NLM_F_ACK`).
pub fn dev_up_request() -> Vec<u8> {
    vec![
        0x1c, 0x00, 0x00, 0x00, // nlmsg_len = 28
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x05, 0x00, // nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK
        0x2b, 0x00, 0x00, 0x00, // nlmsg_seq = 43
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x02, // genl cmd = NFC_CMD_DEV_UP
        0x01, // genl version
        0x00, 0x00, // genl reserved
        0x08, 0x00, // nla_len = 8
        0x01, 0x00, // nla_type = NFC_ATTR_DEVICE_INDEX
        0x00, 0x00, 0x00, 0x00, // dev index = 0 (u32 LE)
    ]
}

/// Expected length of [`dev_up_request`] — 28 bytes.
pub const DEV_UP_REQUEST_LEN: usize = 28;

// ---------------------------------------------------------------------------
// Fixture 3: GETFAMILY reply (NEWFAMILY), seq = 42.
//
//   96 bytes = nlmsghdr(16) + genlmsghdr(4) + 4 attrs.
//   attrs:
//     CTRL_ATTR_FAMILY_ID       (1): u16 = 0x24            -> 6 bytes + 2 pad =  8
//     CTRL_ATTR_FAMILY_NAME     (2): "nfc\0" (4 bytes)     -> 8
//     CTRL_ATTR_VERSION         (3): u32 = 1               -> 8
//     CTRL_ATTR_MCAST_GROUPS    (7): nested containers     -> 52
//       container [1]: GRP_ID u32=2, GRP_NAME "events\0"
//       container [2]: GRP_ID u32=3, GRP_NAME "fakegrp\0"
// ---------------------------------------------------------------------------

/// `GETFAMILY("nfc")` reply bytes (seq = 42), family id 0x24, mcast groups
/// "events" (id 2) and a fake group "fakegrp" (id 3).
///
/// The `CTRL_ATTR_MCAST_GROUPS` layout mirrors the real kernel (captured
/// 2026-08-08, kernel 7.1): each group is an indexed nested container attr
/// (type 1, 2, …) holding `GRP_ID` then `GRP_NAME`, and the nest flag is
/// NOT set on the wire (the controller uses `nla_nest_start_noflag`).
pub fn getfamily_reply() -> Vec<u8> {
    vec![
        0x60, 0x00, 0x00, 0x00, // nlmsg_len = 96
        0x10, 0x00, // nlmsg_type = GENL_ID_CTRL
        0x00, 0x00, // nlmsg_flags = 0
        0x2a, 0x00, 0x00, 0x00, // nlmsg_seq = 42
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x01, // genl cmd = CTRL_CMD_NEWFAMILY
        0x02, // genl version = 2 (controller family)
        0x00, 0x00, // genl reserved
        // CTRL_ATTR_FAMILY_ID: nla_len=6, type=1, u16=0x24, 2 pad
        0x06, 0x00, 0x01, 0x00, 0x24, 0x00, 0x00, 0x00,
        // CTRL_ATTR_FAMILY_NAME: nla_len=8, type=2, "nfc\0"
        0x08, 0x00, 0x02, 0x00, 0x6e, 0x66, 0x63, 0x00,
        // CTRL_ATTR_VERSION: nla_len=8, type=3, u32=1
        0x08, 0x00, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00,
        // CTRL_ATTR_MCAST_GROUPS: nla_len=52, type=7 (nested, no flag)
        0x34, 0x00, 0x07, 0x00, //   container [1]: nla_len=24, type=1
        0x18, 0x00, 0x01, 0x00, //     GRP_ID: nla_len=8, type=2, u32=2
        0x08, 0x00, 0x02, 0x00, 0x02, 0x00, 0x00, 0x00,
        //     GRP_NAME: nla_len=11, type=1, "events\0", 1 pad
        0x0b, 0x00, 0x01, 0x00, 0x65, 0x76, 0x65, 0x6e, 0x74, 0x73, 0x00, 0x00,
        //   container [2]: nla_len=24, type=2
        0x18, 0x00, 0x02, 0x00, //     GRP_ID: nla_len=8, type=2, u32=3
        0x08, 0x00, 0x02, 0x00, 0x03, 0x00, 0x00, 0x00,
        //     GRP_NAME: nla_len=12, type=1, "fakegrp\0"
        0x0c, 0x00, 0x01, 0x00, 0x66, 0x61, 0x6b, 0x65, 0x67, 0x72, 0x70, 0x00,
    ]
}

/// Expected length of [`getfamily_reply`] — 96 bytes.
pub const GETFAMILY_REPLY_LEN: usize = 96;

// ---------------------------------------------------------------------------
// Fixture 4: GET_DEVICE dump reply, seq = 44.
//
//   entry 0: device 0 "nfc0", protocols 0xE0, powered = 1  (56 bytes)
//   entry 1: device 1 "nfc1", protocols 0xE0, powered = 0  (56 bytes)
//   NLMSG_DONE                                              (16 bytes)
//
//   Each entry = nlmsghdr(16) + genlmsghdr(4) + 4 attrs:
//     DEVICE_INDEX   (1):  u32            -> 8
//     DEVICE_NAME    (2):  "nfcX\0" (5B)  -> 9 + 3 pad = 12
//     PROTOCOLS      (3):  u32 = 0xE0     -> 8
//     DEVICE_POWERED (12): u8             -> 5 + 3 pad = 8
//   (8 + 12 + 8 + 8 = 36 attr bytes; 16 + 4 + 36 = 56)
//
//   0xE0 = NFC_DEP(1<<5) | ISO14443_B(1<<6) | ISO15693(1<<7).
// ---------------------------------------------------------------------------

/// First entry of the GET_DEVICE dump — device 0 "nfc0", powered.
pub fn dump_device_0() -> Vec<u8> {
    vec![
        0x38, 0x00, 0x00, 0x00, // nlmsg_len = 56
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x02, 0x00, // nlmsg_flags = NLM_F_MULTI
        0x2c, 0x00, 0x00, 0x00, // nlmsg_seq = 44
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x01, // genl cmd = NFC_CMD_GET_DEVICE
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=0
        0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_DEVICE_NAME: nla_len=9, type=2, "nfc0\0", 3 pad
        0x09, 0x00, 0x02, 0x00, 0x6e, 0x66, 0x63, 0x30, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_PROTOCOLS: nla_len=8, type=3, u32=0xE0
        0x08, 0x00, 0x03, 0x00, 0xe0, 0x00, 0x00, 0x00,
        // NFC_ATTR_DEVICE_POWERED: nla_len=5, type=12, u8=1, 3 pad
        0x05, 0x00, 0x0c, 0x00, 0x01, 0x00, 0x00, 0x00,
    ]
}

/// Second entry of the GET_DEVICE dump — device 1 "nfc1", not powered.
pub fn dump_device_1() -> Vec<u8> {
    vec![
        0x38, 0x00, 0x00, 0x00, // nlmsg_len = 56
        0x24, 0x00, // nlmsg_type = NFC_FAMILY_ID
        0x02, 0x00, // nlmsg_flags = NLM_F_MULTI
        0x2c, 0x00, 0x00, 0x00, // nlmsg_seq = 44
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        0x01, // genl cmd = NFC_CMD_GET_DEVICE
        0x01, // genl version
        0x00, 0x00, // genl reserved
        // NFC_ATTR_DEVICE_INDEX: nla_len=8, type=1, u32=1
        0x08, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00,
        // NFC_ATTR_DEVICE_NAME: nla_len=9, type=2, "nfc1\0", 3 pad
        0x09, 0x00, 0x02, 0x00, 0x6e, 0x66, 0x63, 0x31, 0x00, 0x00, 0x00, 0x00,
        // NFC_ATTR_PROTOCOLS: nla_len=8, type=3, u32=0xE0
        0x08, 0x00, 0x03, 0x00, 0xe0, 0x00, 0x00, 0x00,
        // NFC_ATTR_DEVICE_POWERED: nla_len=5, type=12, u8=0, 3 pad
        0x05, 0x00, 0x0c, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]
}

/// `NLMSG_DONE` terminator of the dump, seq = 44 (16 bytes, no payload).
pub fn dump_done() -> Vec<u8> {
    vec![
        0x10, 0x00, 0x00, 0x00, // nlmsg_len = 16
        0x03, 0x00, // nlmsg_type = NLMSG_DONE
        0x00, 0x00, // nlmsg_flags = 0
        0x2c, 0x00, 0x00, 0x00, // nlmsg_seq = 44
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
    ]
}

/// Expected length of each dump entry — 56 bytes.
pub const DUMP_ENTRY_LEN: usize = 56;
/// Expected length of `NLMSG_DONE` — 16 bytes.
pub const DUMP_DONE_LEN: usize = 16;

/// The full GET_DEVICE dump reply: two entries + `NLMSG_DONE`.
pub fn get_device_dump() -> Vec<u8> {
    let mut b = dump_device_0();
    b.extend_from_slice(&dump_device_1());
    b.extend_from_slice(&dump_done());
    b
}

/// Expected length of the full dump — 128 bytes.
pub const GET_DEVICE_DUMP_LEN: usize = 128;

// ---------------------------------------------------------------------------
// Fixture 5: NLMSG_ERROR reply, seq = 45.
//
//   36 bytes = nlmsghdr(16) + struct nlmsgerr(20):
//     struct nlmsgerr { struct nlmsghdr msg; int error; }
//   error = -errno (negative), so -EPERM = -1 = 0xffffffff.
// ---------------------------------------------------------------------------

/// `NLMSG_ERROR` reply for `-EPERM` (seq = 45); the embedded `msg` is the
/// request header that failed (a DEV_UP request, seq = 45).
pub fn error_reply_eperm() -> Vec<u8> {
    vec![
        0x24, 0x00, 0x00, 0x00, // nlmsg_len = 36
        0x02, 0x00, // nlmsg_type = NLMSG_ERROR
        0x00, 0x00, // nlmsg_flags = 0
        0x2d, 0x00, 0x00, 0x00, // nlmsg_seq = 45
        0x00, 0x00, 0x00, 0x00, // nlmsg_pid = 0
        // embedded original request nlmsghdr (DEV_UP, seq = 45)
        0x1c, 0x00, 0x00, 0x00, 0x24, 0x00, 0x01, 0x00, 0x2d, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, // error = -EPERM = -1
        0xff, 0xff, 0xff, 0xff,
    ]
}

/// Expected length of [`error_reply_eperm`] — 36 bytes.
pub const ERROR_REPLY_LEN: usize = 36;

/// Error-reply payloads for the errno values the control plane must
/// surface: (errno, little-endian `int error` field, symbolic name).
pub const ERRNO_CASES: &[(i32, [u8; 4], &str)] = &[
    (-1, [0xff, 0xff, 0xff, 0xff], "EPERM"),
    (-22, [0xea, 0xff, 0xff, 0xff], "EINVAL"),
    (-19, [0xed, 0xff, 0xff, 0xff], "ENODEV"),
    (-115, [0x8d, 0xff, 0xff, 0xff], "EINPROGRESS"),
    (-16, [0xf0, 0xff, 0xff, 0xff], "EBUSY"),
    (-100, [0x9c, 0xff, 0xff, 0xff], "ENETDOWN"),
    (-95, [0xa1, 0xff, 0xff, 0xff], "EOPNOTSUPP"),
    (-2, [0xfe, 0xff, 0xff, 0xff], "ENOENT"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_lengths_are_self_consistent() {
        assert_eq!(getfamily_request().len(), GETFAMILY_REQUEST_LEN);
        assert_eq!(dev_up_request().len(), DEV_UP_REQUEST_LEN);
        assert_eq!(getfamily_reply().len(), GETFAMILY_REPLY_LEN);
        assert_eq!(dump_device_0().len(), DUMP_ENTRY_LEN);
        assert_eq!(dump_device_1().len(), DUMP_ENTRY_LEN);
        assert_eq!(dump_done().len(), DUMP_DONE_LEN);
        assert_eq!(get_device_dump().len(), GET_DEVICE_DUMP_LEN);
        assert_eq!(error_reply_eperm().len(), ERROR_REPLY_LEN);
    }

    #[test]
    fn errno_bytes_match_negative_values() {
        for &(errno, bytes, _) in ERRNO_CASES {
            let v = i32::from_ne_bytes(bytes);
            assert_eq!(v, errno, "errno {errno} byte encoding");
        }
    }

    #[test]
    fn nla_align_rounds_to_4() {
        assert_eq!(nla_align(0), 0);
        assert_eq!(nla_align(1), 4);
        assert_eq!(nla_align(3), 4);
        assert_eq!(nla_align(4), 4);
        assert_eq!(nla_align(5), 8);
        assert_eq!(nla_align(7), 8);
        assert_eq!(nla_align(8), 8);
    }
}
