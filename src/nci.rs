//! NCI (NFC Controller Interface) message encode/decode — pure functions.
//!
//! Implements the 3-byte NCI packet header bit-fields exactly as the kernel
//! does (`include/net/nfc/nci.h`):
//!
//! - control header: `byte0 = (MT << 5) | (PBF << 4) | GID`,
//!   `byte1 = OID`, `byte2 = PLEN` (payload length),
//! - data header: `byte0 = (MT << 5) | (PBF << 4) | ConnID`,
//!   `byte1 = RFU`, `byte2 = PLEN`,
//! - `MT` bits 5–7, `PBF` bit 4, `GID`/`ConnID` bits 0–3,
//! - `NCI_MAX_PAYLOAD_SIZE` = 255 (PLEN is a `u8`), so payloads of 256 or
//!   more bytes are rejected explicitly.
//!
//! This module only encodes and decodes; it never orchestrates RF flows.
//! Payload bytes are preserved verbatim (no per-field interpretation), so
//! decoded messages round-trip losslessly.

use std::error::Error as StdError;
use std::fmt;

// ---------------------------------------------------------------------------
// Header constants
// ---------------------------------------------------------------------------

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

/// `NCI_CTRL_HDR_SIZE` / `NCI_DATA_HDR_SIZE` — 3 bytes.
pub const NCI_HDR_SIZE: usize = 3;
/// `NCI_MAX_PAYLOAD_SIZE` — 255 bytes.
pub const NCI_MAX_PAYLOAD_SIZE: usize = 255;
/// `NCI_MAX_PACKET_SIZE` — 3 header + 255 payload.
pub const NCI_MAX_PACKET_SIZE: usize = 258;

/// Bit mask of the GID/ConnID field (`byte0 & 0x0f`).
pub const NCI_GID_MASK: u8 = 0x0f;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors produced by NCI encode/decode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Payload exceeds `NCI_MAX_PAYLOAD_SIZE` (PLEN is a u8).
    PayloadTooLong {
        /// Payload length requested.
        len: usize,
    },
    /// A buffer is shorter than the 3-byte header plus declared payload.
    Truncated {
        /// Bytes required.
        needed: usize,
        /// Bytes available.
        have: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PayloadTooLong { len } => write!(
                f,
                "NCI: payload of {len} bytes exceeds NCI_MAX_PAYLOAD_SIZE ({NCI_MAX_PAYLOAD_SIZE})"
            ),
            Self::Truncated { needed, have } => {
                write!(f, "NCI: truncated frame: need {needed} bytes, have {have}")
            }
        }
    }
}

impl StdError for Error {}

// ---------------------------------------------------------------------------
// NCI message type / packet boundary
// ---------------------------------------------------------------------------

/// NCI message type (`MT`), bits 5–7 of `byte0`.
///
/// Unknown values (4–7) degrade to [`NciMsgType::Unknown`] and are
/// preserved so round-trips never lose data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NciMsgType {
    /// `NCI_MT_DATA_PKT` — data packet (ConnID in bits 0–3).
    Data,
    /// `NCI_MT_CMD_PKT` — command.
    Command,
    /// `NCI_MT_RSP_PKT` — response.
    Response,
    /// `NCI_MT_NTF_PKT` — notification.
    Notification,
    /// Reserved/unknown MT value, preserved raw.
    Unknown(u8),
}

impl NciMsgType {
    /// The 3-bit code of a known type.
    /// ```
    /// use linux_nfc::nci::NciMsgType;
    /// assert_eq!(NciMsgType::Command.code(), 1);
    /// assert_eq!(NciMsgType::Unknown(6).code(), 6);
    /// ```
    pub fn code(self) -> u8 {
        match self {
            Self::Data => MT_DATA,
            Self::Command => MT_CMD,
            Self::Response => MT_RSP,
            Self::Notification => MT_NTF,
            Self::Unknown(v) => v,
        }
    }

    /// Decode a 3-bit code; unknown values (4–7) map to `Unknown`.
    /// ```
    /// use linux_nfc::nci::NciMsgType;
    /// assert_eq!(NciMsgType::from_code(2), NciMsgType::Response);
    /// assert_eq!(NciMsgType::from_code(6), NciMsgType::Unknown(6));
    /// ```
    pub fn from_code(code: u8) -> Self {
        match code & 0x07 {
            MT_DATA => Self::Data,
            MT_CMD => Self::Command,
            MT_RSP => Self::Response,
            MT_NTF => Self::Notification,
            other => Self::Unknown(other),
        }
    }
}

/// Packet boundary bit (`PBF`), bit 4 of `byte0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pbf {
    /// `NCI_PBF_LAST` — last packet of the message.
    Last,
    /// `NCI_PBF_CONT` — continuation packet.
    Continuation,
}

impl Pbf {
    /// The 1-bit code.
    /// ```
    /// use linux_nfc::nci::Pbf;
    /// assert_eq!(Pbf::Continuation.code(), 1);
    /// ```
    pub fn code(self) -> u8 {
        match self {
            Self::Last => PBF_LAST,
            Self::Continuation => PBF_CONT,
        }
    }

    /// Decode a 1-bit code.
    /// ```
    /// use linux_nfc::nci::Pbf;
    /// assert_eq!(Pbf::from_code(1), Pbf::Continuation);
    /// ```
    pub fn from_code(code: u8) -> Self {
        if code & 0x01 == PBF_CONT {
            Self::Continuation
        } else {
            Self::Last
        }
    }
}

// ---------------------------------------------------------------------------
// NCI message
// ---------------------------------------------------------------------------

/// A decoded NCI message: 3-byte header plus verbatim payload.
///
/// Field meaning depends on the message type:
/// - control messages (`Command`/`Response`/`Notification`):
///   `gid` = GID (bits 0–3), `oid` = OID (`byte1`),
/// - data messages (`Data`): `gid` = ConnID (bits 0–3), `oid` = RFU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NciMessage {
    /// Message type (MT).
    pub msg_type: NciMsgType,
    /// Packet boundary flag (PBF).
    pub pbf: Pbf,
    /// GID (control) or ConnID (data) — bits 0–3 of `byte0`.
    pub gid: u8,
    /// OID (control) or RFU (data) — `byte1`.
    pub oid: u8,
    /// Payload bytes, verbatim.
    pub payload: Vec<u8>,
}

impl NciMessage {
    /// Construct a message, validating that the payload fits in a `u8`
    /// length field (`<= NCI_MAX_PAYLOAD_SIZE`).
    ///
    /// ```
    /// use linux_nfc::nci::{NciMessage, NciMsgType, Pbf, GID_CORE};
    ///
    /// let msg = NciMessage::new(NciMsgType::Command, Pbf::Last, GID_CORE, 0x00,
    ///                           vec![0x01]).unwrap();
    /// // CORE_RESET_CMD bytes: 0x20 0x00 0x01 0x01
    /// assert_eq!(msg.encode().unwrap(), [0x20, 0x00, 0x01, 0x01]);
    /// let back = NciMessage::decode(&[0x20, 0x00, 0x01, 0x01]).unwrap();
    /// assert_eq!(back, msg);
    /// // payloads above 255 bytes are rejected
    /// assert!(NciMessage::new(NciMsgType::Command, Pbf::Last, GID_CORE, 0,
    ///                         vec![0; 256]).is_err());
    /// ```
    pub fn new(
        msg_type: NciMsgType,
        pbf: Pbf,
        gid: u8,
        oid: u8,
        payload: Vec<u8>,
    ) -> Result<Self, Error> {
        if payload.len() > NCI_MAX_PAYLOAD_SIZE {
            return Err(Error::PayloadTooLong { len: payload.len() });
        }
        Ok(Self {
            msg_type,
            pbf,
            gid: gid & NCI_GID_MASK,
            oid,
            payload,
        })
    }

    /// Encode to the 3-byte-header + payload byte string.
    /// ```
    /// use linux_nfc::nci::{NciMessage, NciMsgType, Pbf, GID_CORE};
    /// let msg = NciMessage { msg_type: NciMsgType::Response, pbf: Pbf::Last,
    ///                        gid: GID_CORE, oid: 0, payload: vec![0, 0x10, 1] };
    /// assert_eq!(msg.encode().unwrap(), [0x40, 0x00, 0x03, 0x00, 0x10, 0x01]);
    /// ```
    ///
    /// Fails only if the payload exceeds `NCI_MAX_PAYLOAD_SIZE`.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if self.payload.len() > NCI_MAX_PAYLOAD_SIZE {
            return Err(Error::PayloadTooLong {
                len: self.payload.len(),
            });
        }
        let mt = self.msg_type.code();
        let pbf = self.pbf.code();
        let byte0 = (mt << 5) | (pbf << 4) | (self.gid & NCI_GID_MASK);
        let mut out = Vec::with_capacity(NCI_HDR_SIZE + self.payload.len());
        out.push(byte0);
        out.push(self.oid);
        out.push(self.payload.len() as u8);
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    /// Decode one NCI message from the start of `bytes`. Consumes exactly
    /// ```
    /// use linux_nfc::nci::{NciMessage, NciMsgType};
    /// let m = NciMessage::decode(&[0x40, 0x00, 0x03, 0x00, 0x10, 0x01]).unwrap();
    /// assert_eq!(m.msg_type, NciMsgType::Response);
    /// assert_eq!(m.payload, [0x00, 0x10, 0x01]);
    /// ```
    /// `3 + plen` bytes; trailing bytes are ignored (robust against
    /// padding on a stream socket).
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() < NCI_HDR_SIZE {
            return Err(Error::Truncated {
                needed: NCI_HDR_SIZE,
                have: bytes.len(),
            });
        }
        let byte0 = bytes[0];
        let mt = NciMsgType::from_code((byte0 >> 5) & 0x07);
        let pbf = Pbf::from_code((byte0 >> 4) & 0x01);
        let gid = byte0 & NCI_GID_MASK;
        let oid = bytes[1];
        let plen = bytes[2] as usize;
        let needed = NCI_HDR_SIZE + plen;
        if bytes.len() < needed {
            return Err(Error::Truncated {
                needed,
                have: bytes.len(),
            });
        }
        Ok(Self {
            msg_type: mt,
            pbf,
            gid,
            oid,
            payload: bytes[NCI_HDR_SIZE..needed].to_vec(),
        })
    }

    /// Convenience: the raw opcode `(gid << 8) | oid` for control messages.
    /// ```
    /// use linux_nfc::nci::{NciMessage, NciMsgType, Pbf, GID_RF_MGMT};
    /// let m = NciMessage { msg_type: NciMsgType::Command, pbf: Pbf::Last,
    ///                      gid: GID_RF_MGMT, oid: 0x03, payload: vec![] };
    /// assert_eq!(m.opcode(), 0x0103);
    /// ```
    pub fn opcode(&self) -> u16 {
        ((self.gid as u16) << 8) | (self.oid as u16)
    }
}

// ---------------------------------------------------------------------------
// NCI status codes (`NCI_STATUS_*`)
// ---------------------------------------------------------------------------

/// A typed NCI status byte. Unknown values are preserved raw via
/// [`NciStatus::code`].
///
/// ```
/// use linux_nfc::nci::NciStatus;
///
/// let ok = NciStatus::new(0x00);
/// assert!(ok.is_ok());
/// assert_eq!(ok.name(), Some("OK"));
/// // unknown values are preserved, never dropped
/// let unknown = NciStatus::new(0x7f);
/// assert_eq!(unknown.name(), None);
/// assert_eq!(unknown.code(), 0x7f);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NciStatus(pub u8);

#[allow(non_upper_case_globals)]
impl NciStatus {
    /// `NCI_STATUS_OK` = 0x00.
    pub const OK: Self = Self(0x00);
    /// `NCI_STATUS_REJECTED` = 0x01.
    pub const REJECTED: Self = Self(0x01);
    /// `NCI_STATUS_RF_FRAME_CORRUPTED` = 0x02.
    pub const RF_FRAME_CORRUPTED: Self = Self(0x02);
    /// `NCI_STATUS_FAILED` = 0x03.
    pub const FAILED: Self = Self(0x03);
    /// `NCI_STATUS_NOT_INITIALIZED` = 0x04.
    pub const NOT_INITIALIZED: Self = Self(0x04);
    /// `NCI_STATUS_SYNTAX_ERROR` = 0x05.
    pub const SYNTAX_ERROR: Self = Self(0x05);
    /// `NCI_STATUS_SEMANTIC_ERROR` = 0x06.
    pub const SEMANTIC_ERROR: Self = Self(0x06);
    /// `NCI_STATUS_UNKNOWN_GID` = 0x07.
    pub const UNKNOWN_GID: Self = Self(0x07);
    /// `NCI_STATUS_UNKNOWN_OID` = 0x08.
    pub const UNKNOWN_OID: Self = Self(0x08);
    /// `NCI_STATUS_INVALID_PARAM` = 0x09.
    pub const INVALID_PARAM: Self = Self(0x09);
    /// `NCI_STATUS_MESSAGE_SIZE_EXCEEDED` = 0x0a.
    pub const MESSAGE_SIZE_EXCEEDED: Self = Self(0x0a);
    /// `NCI_STATUS_DISCOVERY_ALREADY_STARTED` = 0xa0.
    pub const DISCOVERY_ALREADY_STARTED: Self = Self(0xa0);
    /// `NCI_STATUS_DISCOVERY_TARGET_ACTIVATION_FAILED` = 0xa1.
    pub const DISCOVERY_TARGET_ACTIVATION_FAILED: Self = Self(0xa1);
    /// `NCI_STATUS_DISCOVERY_TEAR_DOWN` = 0xa2.
    pub const DISCOVERY_TEAR_DOWN: Self = Self(0xa2);
    /// `NCI_STATUS_RF_TRANSMISSION_ERROR` = 0xb0.
    pub const RF_TRANSMISSION_ERROR: Self = Self(0xb0);
    /// `NCI_STATUS_RF_PROTOCOL_ERROR` = 0xb1.
    pub const RF_PROTOCOL_ERROR: Self = Self(0xb1);
    /// `NCI_STATUS_RF_TIMEOUT_ERROR` = 0xb2.
    pub const RF_TIMEOUT_ERROR: Self = Self(0xb2);
    /// `NCI_STATUS_NFCEE_INTERFACE_ACTIVATION_FAILED` = 0xc0.
    pub const NFCEE_INTERFACE_ACTIVATION_FAILED: Self = Self(0xc0);
    /// `NCI_STATUS_NFCEE_TRANSMISSION_ERROR` = 0xc1.
    pub const NFCEE_TRANSMISSION_ERROR: Self = Self(0xc1);
    /// `NCI_STATUS_NFCEE_PROTOCOL_ERROR` = 0xc2.
    pub const NFCEE_PROTOCOL_ERROR: Self = Self(0xc2);
    /// `NCI_STATUS_NFCEE_TIMEOUT_ERROR` = 0xc3.
    pub const NFCEE_TIMEOUT_ERROR: Self = Self(0xc3);

    /// Wrap a raw status byte.
    /// ```
    /// use linux_nfc::nci::NciStatus;
    /// let s = NciStatus::new(0xa0);
    /// assert_eq!(s.code(), 0xa0);
    /// ```
    pub fn new(code: u8) -> Self {
        Self(code)
    }

    /// The raw status byte.
    /// ```
    /// use linux_nfc::nci::NciStatus;
    /// assert_eq!(NciStatus::new(0).code(), 0);
    /// ```
    pub fn code(self) -> u8 {
        self.0
    }

    /// Whether this is `NCI_STATUS_OK`.
    /// ```
    /// use linux_nfc::nci::NciStatus;
    /// assert!(NciStatus::OK.is_ok());
    /// assert!(!NciStatus::REJECTED.is_ok());
    /// ```
    pub fn is_ok(self) -> bool {
        self.0 == 0
    }

    /// The symbolic name of a known status, or `None` for unknown values.
    /// ```
    /// use linux_nfc::nci::NciStatus;
    /// assert_eq!(NciStatus::new(0xb2).name(), Some("RF_TIMEOUT_ERROR"));
    /// assert_eq!(NciStatus::new(0x7f).name(), None);
    /// ```
    pub fn name(self) -> Option<&'static str> {
        Some(match self.0 {
            0x00 => "OK",
            0x01 => "REJECTED",
            0x02 => "RF_FRAME_CORRUPTED",
            0x03 => "FAILED",
            0x04 => "NOT_INITIALIZED",
            0x05 => "SYNTAX_ERROR",
            0x06 => "SEMANTIC_ERROR",
            0x07 => "UNKNOWN_GID",
            0x08 => "UNKNOWN_OID",
            0x09 => "INVALID_PARAM",
            0x0a => "MESSAGE_SIZE_EXCEEDED",
            0xa0 => "DISCOVERY_ALREADY_STARTED",
            0xa1 => "DISCOVERY_TARGET_ACTIVATION_FAILED",
            0xa2 => "DISCOVERY_TEAR_DOWN",
            0xb0 => "RF_TRANSMISSION_ERROR",
            0xb1 => "RF_PROTOCOL_ERROR",
            0xb2 => "RF_TIMEOUT_ERROR",
            0xc0 => "NFCEE_INTERFACE_ACTIVATION_FAILED",
            0xc1 => "NFCEE_TRANSMISSION_ERROR",
            0xc2 => "NFCEE_PROTOCOL_ERROR",
            0xc3 => "NFCEE_TIMEOUT_ERROR",
            _ => return None,
        })
    }
}

impl fmt::Display for NciStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(name) => write!(f, "NCI status {name} (0x{:02x})", self.0),
            None => write!(f, "NCI status 0x{:02x} (unknown)", self.0),
        }
    }
}

// ---------------------------------------------------------------------------
// Typed command/notification constructors (pure functions, no flow)
// ---------------------------------------------------------------------------

/// `CORE_RESET_CMD` (GID 0x0, OID 0x00) with the given reset type
/// (0x00 = reset and keep config, 0x01 = reset and clear config).
///
/// ```
/// use linux_nfc::nci::core_reset;
///
/// assert_eq!(core_reset(0x01).encode().unwrap(), [0x20, 0x00, 0x01, 0x01]);
/// ```
pub fn core_reset(reset_type: u8) -> NciMessage {
    NciMessage {
        msg_type: NciMsgType::Command,
        pbf: Pbf::Last,
        gid: GID_CORE,
        oid: 0x00,
        payload: vec![reset_type],
    }
}

/// `CORE_INIT_CMD` (GID 0x0, OID 0x01), no payload.
/// ```
/// use linux_nfc::nci::core_init;
/// assert_eq!(core_init().encode().unwrap(), [0x20, 0x01, 0x00]);
/// ```
pub fn core_init() -> NciMessage {
    NciMessage {
        msg_type: NciMsgType::Command,
        pbf: Pbf::Last,
        gid: GID_CORE,
        oid: 0x01,
        payload: Vec::new(),
    }
}

/// `RF_DISCOVER_CMD` (GID 0x1, OID 0x03).
///
/// Payload = `[num_configs, (rf_tech_and_mode, rf_bit_rate)…]`. Each entry
/// is a `(tech_and_mode, bit_rate)` pair, e.g.
/// `(NFC_A_PASSIVE_POLL_MODE, NCI_RF_BAUD_106)`. The mechanism layer does
/// not decide which configurations to use — the caller provides them.
///
/// ```
/// use linux_nfc::nci::{rf_discover, NFC_A_PASSIVE_POLL_MODE};
///
/// // one NFC-A passive-poll config at 106 kbps
/// let msg = rf_discover(&[(NFC_A_PASSIVE_POLL_MODE, 0x00)]);
/// assert_eq!(msg.encode().unwrap(), [0x21, 0x03, 0x03, 0x01, 0x00, 0x00]);
/// ```
pub fn rf_discover(configs: &[(u8, u8)]) -> NciMessage {
    let mut payload = Vec::with_capacity(1 + configs.len() * 2);
    payload.push(configs.len() as u8);
    for &(tech, rate) in configs {
        payload.push(tech);
        payload.push(rate);
    }
    NciMessage {
        msg_type: NciMsgType::Command,
        pbf: Pbf::Last,
        gid: GID_RF_MGMT,
        oid: 0x03,
        payload,
    }
}

/// `RF_DISCOVER_SELECT_CMD` (GID 0x1, OID 0x04).
/// ```
/// use linux_nfc::nci::{rf_discover_select, RF_PROTOCOL_ISO_DEP};
/// let m = rf_discover_select(0x01, RF_PROTOCOL_ISO_DEP, 0x02);
/// assert_eq!(m.encode().unwrap(), [0x21, 0x04, 0x03, 0x01, 0x04, 0x02]);
/// ```
///
/// Payload = `[rf_disc_id, rf_protocol, rf_interface]`.
pub fn rf_discover_select(rf_disc_id: u8, rf_protocol: u8, rf_interface: u8) -> NciMessage {
    NciMessage {
        msg_type: NciMsgType::Command,
        pbf: Pbf::Last,
        gid: GID_RF_MGMT,
        oid: 0x04,
        payload: vec![rf_disc_id, rf_protocol, rf_interface],
    }
}

/// `RF_DEACTIVATE_CMD` (GID 0x1, OID 0x06) with the given deactivation type
/// ```
/// use linux_nfc::nci::rf_deactivate;
/// assert_eq!(rf_deactivate(0x00).encode().unwrap(), [0x21, 0x06, 0x01, 0x00]);
/// ```
/// (0x00 = idle, 0x01 = sleep, 0x02 = sleep wake-up, 0x03 = discovery).
pub fn rf_deactivate(deact_type: u8) -> NciMessage {
    NciMessage {
        msg_type: NciMsgType::Command,
        pbf: Pbf::Last,
        gid: GID_RF_MGMT,
        oid: 0x06,
        payload: vec![deact_type],
    }
}

// ---------------------------------------------------------------------------
// RF technology / protocol constants (from nci.h)
// ---------------------------------------------------------------------------

/// `NCI_NFC_A_PASSIVE_POLL_MODE` = 0x00.
pub const NFC_A_PASSIVE_POLL_MODE: u8 = 0x00;
/// `NCI_NFC_B_PASSIVE_POLL_MODE` = 0x01.
pub const NFC_B_PASSIVE_POLL_MODE: u8 = 0x01;
/// `NCI_NFC_F_PASSIVE_POLL_MODE` = 0x02.
pub const NFC_F_PASSIVE_POLL_MODE: u8 = 0x02;
/// `NCI_NFC_A_PASSIVE_LISTEN_MODE` = 0x80.
pub const NFC_A_PASSIVE_LISTEN_MODE: u8 = 0x80;
/// `NCI_NFC_B_PASSIVE_LISTEN_MODE` = 0x81.
pub const NFC_B_PASSIVE_LISTEN_MODE: u8 = 0x81;
/// `NCI_NFC_F_PASSIVE_LISTEN_MODE` = 0x82.
pub const NFC_F_PASSIVE_LISTEN_MODE: u8 = 0x82;

/// `NCI_RF_PROTOCOL_UNKNOWN` = 0x00.
pub const RF_PROTOCOL_UNKNOWN: u8 = 0x00;
/// `NCI_RF_PROTOCOL_T1T` = 0x01.
pub const RF_PROTOCOL_T1T: u8 = 0x01;
/// `NCI_RF_PROTOCOL_T2T` = 0x02.
pub const RF_PROTOCOL_T2T: u8 = 0x02;
/// `NCI_RF_PROTOCOL_T3T` = 0x03.
pub const RF_PROTOCOL_T3T: u8 = 0x03;
/// `NCI_RF_PROTOCOL_ISO_DEP` = 0x04.
pub const RF_PROTOCOL_ISO_DEP: u8 = 0x04;
/// `NCI_RF_PROTOCOL_NFC_DEP` = 0x05.
pub const RF_PROTOCOL_NFC_DEP: u8 = 0x05;
/// `NCI_RF_PROTOCOL_T5T` = 0x06.
pub const RF_PROTOCOL_T5T: u8 = 0x06;

/// `NCI_RF_INTERFACE_NFCEE_DIRECT` = 0x00.
pub const NCI_RF_INTERFACE_NFCEE_DIRECT: u8 = 0x00;
/// `NCI_RF_INTERFACE_FRAME` = 0x01.
pub const NCI_RF_INTERFACE_FRAME: u8 = 0x01;
/// `NCI_RF_INTERFACE_ISO_DEP` = 0x02.
pub const NCI_RF_INTERFACE_ISO_DEP: u8 = 0x02;
/// `NCI_RF_INTERFACE_NFC_DEP` = 0x03.
pub const NCI_RF_INTERFACE_NFC_DEP: u8 = 0x03;

#[cfg(test)]
mod tests {
    // P0 fixture bytes, shared verbatim with the integration tests.
    // (Fixture helpers are data; any single test uses a subset.)
    #[allow(dead_code)]
    mod fixtures {
        include!("../tests/common/fixtures/nci.rs");
    }

    use super::*;
    use fixtures as fx;

    #[test]
    fn kernel_verified_frames_decode() {
        // CORE_RESET_CMD {0x20,0x00,0x01,0x01}
        let m = NciMessage::decode(&fx::core_reset_cmd()).unwrap();
        assert_eq!(m.msg_type, NciMsgType::Command);
        assert_eq!(m.pbf, Pbf::Last);
        assert_eq!(m.gid, GID_CORE);
        assert_eq!(m.oid, 0x00);
        assert_eq!(m.payload, vec![0x01]);
        // CORE_INIT_CMD {0x20,0x01,0x00}
        let m = NciMessage::decode(&fx::core_init_cmd()).unwrap();
        assert_eq!(m.msg_type, NciMsgType::Command);
        assert_eq!(m.gid, GID_CORE);
        assert_eq!(m.oid, 0x01);
        assert!(m.payload.is_empty());
        // CORE_RESET_RSP {0x40,0x00,0x03,0x00,0x10,0x01}
        let m = NciMessage::decode(&fx::core_reset_rsp()).unwrap();
        assert_eq!(m.msg_type, NciMsgType::Response);
        assert_eq!(m.gid, GID_CORE);
        assert_eq!(m.oid, 0x00);
        assert_eq!(m.payload, vec![0x00, 0x10, 0x01]);
        // RF_DISCOVER_CMD {0x21,0x03,0x03,0x01,0x00,0x00}
        let m = NciMessage::decode(&fx::rf_discover_cmd()).unwrap();
        assert_eq!(m.msg_type, NciMsgType::Command);
        assert_eq!(m.gid, GID_RF_MGMT);
        assert_eq!(m.oid, 0x03);
        assert_eq!(m.payload, vec![0x01, 0x00, 0x00]);
    }

    #[test]
    fn roundtrip_all_header_variants() {
        for (mt, pbf, gid, oid) in fx::ctrl_variants() {
            let msg = NciMessage {
                msg_type: NciMsgType::from_code(mt),
                pbf: Pbf::from_code(pbf),
                gid,
                oid,
                payload: vec![0xaa, 0xbb, 0xcc],
            };
            let bytes = msg.encode().unwrap();
            let back = NciMessage::decode(&bytes).unwrap();
            assert_eq!(back, msg, "ctrl variant {mt} {pbf} {gid} {oid}");
            assert_eq!(NciMessage::decode(&bytes).unwrap().encode().unwrap(), bytes);
        }
        for (mt, pbf, conn_id) in fx::data_variants() {
            let msg = NciMessage {
                msg_type: NciMsgType::from_code(mt),
                pbf: Pbf::from_code(pbf),
                gid: conn_id,
                oid: 0x00,
                payload: vec![0xde, 0xad],
            };
            let bytes = msg.encode().unwrap();
            let back = NciMessage::decode(&bytes).unwrap();
            assert_eq!(back, msg, "data variant {mt} {pbf} {conn_id}");
        }
    }

    #[test]
    fn roundtrip_payload_length_boundaries() {
        for (len, accepted) in fx::payload_length_cases() {
            let payload = vec![0x5a; len];
            let msg = NciMessage {
                msg_type: NciMsgType::Command,
                pbf: Pbf::Last,
                gid: GID_CORE,
                oid: 0x00,
                payload: payload.clone(),
            };
            match msg.encode() {
                Ok(bytes) => {
                    assert!(accepted, "len {len} must be rejected");
                    assert_eq!(bytes.len(), NCI_HDR_SIZE + len);
                    let back = NciMessage::decode(&bytes).unwrap();
                    assert_eq!(back, msg);
                }
                Err(Error::PayloadTooLong { .. }) => {
                    assert!(!accepted, "len {len} must be accepted");
                }
                Err(other) => panic!("unexpected error {other:?}"),
            }
        }
    }

    #[test]
    fn payload_256_rejected_by_new_and_encode() {
        let payload = vec![0u8; 256];
        assert!(
            NciMessage::new(NciMsgType::Command, Pbf::Last, GID_CORE, 0, payload.clone()).is_err()
        );
        let msg = NciMessage {
            msg_type: NciMsgType::Command,
            pbf: Pbf::Last,
            gid: GID_CORE,
            oid: 0,
            payload,
        };
        assert!(matches!(
            msg.encode(),
            Err(Error::PayloadTooLong { len: 256 })
        ));
    }

    #[test]
    fn status_codes_all_named() {
        for (code, name) in fx::status_codes() {
            let s = NciStatus::new(code);
            assert_eq!(s.code(), code);
            assert_eq!(s.name(), Some(name), "code {code:#x}");
            assert_eq!(s.to_string(), format!("NCI status {name} (0x{code:02x})"));
        }
        // unknown preserved raw
        let s = NciStatus::new(fx::UNKNOWN_STATUS);
        assert_eq!(s.code(), fx::UNKNOWN_STATUS);
        assert_eq!(s.name(), None);
        assert_eq!(
            s.to_string(),
            format!("NCI status 0x{:02x} (unknown)", fx::UNKNOWN_STATUS)
        );
        // OK checks
        assert!(NciStatus::OK.is_ok());
        assert!(!NciStatus::REJECTED.is_ok());
    }

    #[test]
    fn typed_constructors_encode_to_expected_bytes() {
        assert_eq!(core_reset(0x01).encode().unwrap(), fx::core_reset_cmd());
        assert_eq!(core_init().encode().unwrap(), fx::core_init_cmd());
        assert_eq!(
            rf_discover(&[(NFC_A_PASSIVE_POLL_MODE, 0x00)])
                .encode()
                .unwrap(),
            fx::rf_discover_cmd()
        );
        assert_eq!(
            rf_discover(&[(0x00, 0x00), (0x00, 0x02), (0x01, 0x00)])
                .encode()
                .unwrap(),
            vec![0x21, 0x03, 0x07, 0x03, 0x00, 0x00, 0x00, 0x02, 0x01, 0x00]
        );
        assert_eq!(
            rf_deactivate(0x00).encode().unwrap(),
            fx::rf_deactivate_cmd()
        );
        assert_eq!(
            rf_discover_select(0x01, RF_PROTOCOL_ISO_DEP, 0x02)
                .encode()
                .unwrap(),
            vec![0x21, 0x04, 0x03, 0x01, 0x04, 0x02]
        );
    }

    #[test]
    fn unknown_mt_degrades_and_roundtrips() {
        // MT = 6 (reserved, 6<<5=0xc0), PBF=1 (0x10), GID=0xf
        let bytes = [0xc0 | 0x10 | 0x0f, 0x00, 0x00];
        let m = NciMessage::decode(&bytes).unwrap();
        assert_eq!(m.msg_type, NciMsgType::Unknown(6));
        assert_eq!(m.pbf, Pbf::Continuation);
        assert_eq!(m.gid, 0x0f);
        assert_eq!(m.encode().unwrap(), bytes);
    }

    #[test]
    fn truncated_frames_error() {
        // fewer than 3 header bytes
        assert!(NciMessage::decode(&[0x20, 0x00]).is_err());
        // header declares 5 payload bytes but only 2 present
        assert!(NciMessage::decode(&[0x20, 0x00, 0x05, 0x01, 0x02]).is_err());
        // exactly enough is fine
        assert!(NciMessage::decode(&[0x20, 0x00, 0x02, 0x01, 0x02]).is_ok());
        // trailing bytes ignored (stream robustness)
        let m = NciMessage::decode(&[0x20, 0x00, 0x01, 0x7f, 0x99, 0x99]).unwrap();
        assert_eq!(m.payload, vec![0x7f]);
    }

    #[test]
    fn opcode_helper() {
        let m = NciMessage {
            msg_type: NciMsgType::Command,
            pbf: Pbf::Last,
            gid: GID_RF_MGMT,
            oid: 0x03,
            payload: Vec::new(),
        };
        assert_eq!(m.opcode(), (GID_RF_MGMT as u16) << 8 | 0x03);
    }

    #[test]
    fn gid_mask_prevents_overlap() {
        // gid must be masked to 4 bits so it never overlaps PBF (bit 4)
        let msg = NciMessage {
            msg_type: NciMsgType::Command,
            pbf: Pbf::Last,
            gid: 0x1f,
            oid: 0,
            payload: Vec::new(),
        };
        let bytes = msg.encode().unwrap();
        assert_eq!(bytes[0], 0x20 | 0x0f); // MT=CMD(1)<<5 | PBF=0 | GID=0xf
    }
}
