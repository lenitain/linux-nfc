//! Device, target, secure-element, LLC and event types of the NFC control
//! plane.
//!
//! These are pure value types (no netlink parsing here — that lives in
//! [`crate::ctrl`]); constructors and accessors keep the kernel constants
//! (`NFC_PROTO_*`, `NFC_SE_*`) typed.

use std::fmt;

// ---------------------------------------------------------------------------
// Protocols
// ---------------------------------------------------------------------------

/// A single NFC protocol, one per bit of a protocol mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Protocol {
    /// `NFC_PROTO_JEWEL` (1).
    Jewel,
    /// `NFC_PROTO_MIFARE` (2).
    Mifare,
    /// `NFC_PROTO_FELICA` (3).
    Felica,
    /// `NFC_PROTO_ISO14443` (4).
    Iso14443,
    /// `NFC_PROTO_NFC_DEP` (5).
    NfcDep,
    /// `NFC_PROTO_ISO14443_B` (6).
    Iso14443B,
    /// `NFC_PROTO_ISO15693` (7).
    Iso15693,
}

impl Protocol {
    /// The `NFC_PROTO_*` number (1–7).
    /// ```
    /// use linux_nfc::device::Protocol;
    /// assert_eq!(Protocol::NfcDep.number(), 5);
    /// ```
    pub const fn number(self) -> u32 {
        match self {
            Self::Jewel => 1,
            Self::Mifare => 2,
            Self::Felica => 3,
            Self::Iso14443 => 4,
            Self::NfcDep => 5,
            Self::Iso14443B => 6,
            Self::Iso15693 => 7,
        }
    }

    /// The `NFC_PROTO_*_MASK` bit (`1 << number`).
    /// ```
    /// use linux_nfc::device::Protocol;
    /// assert_eq!(Protocol::NfcDep.mask(), 1 << 5);
    /// ```
    pub const fn mask(self) -> u32 {
        1 << self.number()
    }
}

impl fmt::Display for Protocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Jewel => "JEWEL",
            Self::Mifare => "MIFARE",
            Self::Felica => "FELICA",
            Self::Iso14443 => "ISO14443",
            Self::NfcDep => "NFC_DEP",
            Self::Iso14443B => "ISO14443_B",
            Self::Iso15693 => "ISO15693",
        };
        f.write_str(name)
    }
}

/// A bitmask of NFC protocols (`NFC_PROTO_*_MASK` values OR-ed together).
///
/// Typed so callers never manipulate raw `u32` masks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ProtocolSet(u32);

impl ProtocolSet {
    /// Build and inspect a protocol mask.
    ///
    /// ```
    /// use linux_nfc::device::ProtocolSet;
    ///
    /// let set = ProtocolSet::NFC_DEP | ProtocolSet::ISO14443;
    /// assert!(set.contains(ProtocolSet::NFC_DEP));
    /// assert!(!set.is_empty());
    /// let names: Vec<String> = set.iter().map(|p| p.to_string()).collect();
    /// assert_eq!(names, ["ISO14443", "NFC_DEP"]);
    /// ```
    ///
    /// `NFC_PROTO_JEWEL_MASK`.
    pub const JEWEL: Self = Self(1 << 1);
    /// `NFC_PROTO_MIFARE_MASK`.
    pub const MIFARE: Self = Self(1 << 2);
    /// `NFC_PROTO_FELICA_MASK`.
    pub const FELICA: Self = Self(1 << 3);
    /// `NFC_PROTO_ISO14443_MASK`.
    pub const ISO14443: Self = Self(1 << 4);
    /// `NFC_PROTO_NFC_DEP_MASK`.
    pub const NFC_DEP: Self = Self(1 << 5);
    /// `NFC_PROTO_ISO14443_B_MASK`.
    pub const ISO14443_B: Self = Self(1 << 6);
    /// `NFC_PROTO_ISO15693_MASK`.
    pub const ISO15693: Self = Self(1 << 7);

    /// The empty protocol set.
    /// ```
    /// use linux_nfc::device::ProtocolSet;
    /// assert!(ProtocolSet::empty().is_empty());
    /// ```
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Every protocol this crate models (all known mask bits).
    /// ```
    /// use linux_nfc::device::ProtocolSet;
    /// assert!(ProtocolSet::all().contains(ProtocolSet::NFC_DEP));
    /// ```
    pub const fn all() -> Self {
        Self::JEWEL
            .union(Self::MIFARE)
            .union(Self::FELICA)
            .union(Self::ISO14443)
            .union(Self::NFC_DEP)
            .union(Self::ISO14443_B)
            .union(Self::ISO15693)
    }

    /// Build from a raw mask, ignoring unknown bits.
    /// ```
    /// use linux_nfc::device::ProtocolSet;
    /// let s = ProtocolSet::from_bits_truncate(0x20 | 0x1000);
    /// assert_eq!(s.bits(), 0x1020);
    /// ```
    pub const fn from_bits_truncate(bits: u32) -> Self {
        Self(bits)
    }

    /// The raw mask bits.
    /// ```
    /// use linux_nfc::device::ProtocolSet;
    /// assert_eq!(ProtocolSet::NFC_DEP.bits(), 1 << 5);
    /// ```
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Whether the set is empty.
    /// ```
    /// use linux_nfc::device::ProtocolSet;
    /// assert!(ProtocolSet::empty().is_empty());
    /// assert!(!ProtocolSet::MIFARE.is_empty());
    /// ```
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether `other` is fully contained in `self`.
    /// ```
    /// use linux_nfc::device::ProtocolSet;
    /// let s = ProtocolSet::NFC_DEP | ProtocolSet::MIFARE;
    /// assert!(s.contains(ProtocolSet::NFC_DEP));
    /// ```
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Union of two sets.
    /// ```
    /// use linux_nfc::device::ProtocolSet;
    /// let s = ProtocolSet::NFC_DEP.union(ProtocolSet::MIFARE);
    /// assert_eq!(s.bits(), 0x20 | 0x04);
    /// ```
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Intersection of two sets.
    /// ```
    /// use linux_nfc::device::ProtocolSet;
    /// let a = ProtocolSet::NFC_DEP | ProtocolSet::MIFARE;
    /// let b = ProtocolSet::NFC_DEP | ProtocolSet::FELICA;
    /// assert_eq!(a.intersection(b), ProtocolSet::NFC_DEP);
    /// ```
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// Iterate the contained protocols in `NFC_PROTO_*` order.
    /// ```
    /// use linux_nfc::device::{Protocol, ProtocolSet};
    /// let set = ProtocolSet::MIFARE | ProtocolSet::NFC_DEP;
    /// let got: Vec<Protocol> = set.iter().collect();
    /// assert_eq!(got, vec![Protocol::Mifare, Protocol::NfcDep]);
    /// ```
    pub fn iter(self) -> impl Iterator<Item = Protocol> {
        [
            Protocol::Jewel,
            Protocol::Mifare,
            Protocol::Felica,
            Protocol::Iso14443,
            Protocol::NfcDep,
            Protocol::Iso14443B,
            Protocol::Iso15693,
        ]
        .into_iter()
        .filter(move |p| self.0 & p.mask() != 0)
    }
}

impl std::ops::BitOr for ProtocolSet {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl std::ops::BitAnd for ProtocolSet {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        self.intersection(rhs)
    }
}

impl From<u32> for ProtocolSet {
    fn from(bits: u32) -> Self {
        Self(bits)
    }
}

impl From<ProtocolSet> for u32 {
    fn from(set: ProtocolSet) -> Self {
        set.0
    }
}

impl fmt::Display for ProtocolSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<String> = self.iter().map(|p| p.to_string()).collect();
        if names.is_empty() {
            f.write_str("(none)")
        } else {
            f.write_str(&names.join("|"))
        }
    }
}

// ---------------------------------------------------------------------------
// Devices
// ---------------------------------------------------------------------------

/// An NFC device as reported by `GET_DEVICE` / `DEVICE_ADDED`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfcDevice {
    /// Device index (`NFC_ATTR_DEVICE_INDEX`), e.g. `nfc0` → 0.
    pub index: u32,
    /// Device name (`NFC_ATTR_DEVICE_NAME`), e.g. `"nfc0"`.
    pub name: String,
    /// Supported protocol mask (`NFC_ATTR_PROTOCOLS`).
    pub protocols: ProtocolSet,
    /// Whether the device is powered up (`NFC_ATTR_DEVICE_POWERED`).
    pub powered: bool,
}

// ---------------------------------------------------------------------------
// Targets
// ---------------------------------------------------------------------------

/// A discovered NFC target (`GET_TARGET` / `TARGETS_FOUND`).
///
/// Which optional fields are present depends on the target's technology, so
/// every optional field is `Option`: missing fields are `None` (never a
/// whole-parse failure), and unknown attributes are preserved in [`raw`].
///
/// [`raw`]: Self::raw
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfcTarget {
    /// Target index (`NFC_ATTR_TARGET_INDEX`).
    pub index: u32,
    /// Supported protocol mask (`NFC_ATTR_PROTOCOLS`).
    pub protocols: ProtocolSet,
    /// NFC-A `SENS_RES` (2 bytes).
    pub sens_res: Option<[u8; 2]>,
    /// NFC-A `SEL_RES` (1 byte).
    pub sel_res: Option<u8>,
    /// NFC-A `NFCID1` (up to 10 bytes).
    pub nfcid1: Option<Vec<u8>>,
    /// NFC-B `SENSB_RES` (up to 12 bytes).
    pub sensb_res: Option<Vec<u8>>,
    /// NFC-F `SENSF_RES` (up to 18 bytes).
    pub sensf_res: Option<Vec<u8>>,
    /// ISO15693 `DSFID` (1 byte).
    pub iso15693_dsfid: Option<u8>,
    /// ISO15693 UID (up to 8 bytes).
    pub iso15693_uid: Option<Vec<u8>>,
    /// ISO14443-A `ATS` (up to 20 bytes).
    pub ats: Option<Vec<u8>>,
    /// Any attribute this crate does not model, preserved verbatim.
    pub raw: Vec<RawAttr>,
}

/// An attribute this crate does not model, preserved verbatim so no data is
/// lost on parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawAttr {
    /// `nla_type` including flags.
    pub nla_type: u16,
    /// Raw payload (padding stripped).
    pub payload: Vec<u8>,
}

// ---------------------------------------------------------------------------
// Secure elements
// ---------------------------------------------------------------------------

/// Secure-element type (`NFC_SE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeType {
    /// `NFC_SE_UICC` (0x1).
    Uicc,
    /// `NFC_SE_EMBEDDED` (0x2).
    Embedded,
    /// Unknown value, preserved raw.
    Unknown(u32),
}

impl SeType {
    /// The raw `NFC_SE_*` value.
    /// ```
    /// use linux_nfc::device::SeType;
    /// assert_eq!(SeType::Uicc.code(), 0x1);
    /// ```
    pub const fn code(self) -> u32 {
        match self {
            Self::Uicc => 0x1,
            Self::Embedded => 0x2,
            Self::Unknown(v) => v,
        }
    }

    /// Decode a raw `NFC_SE_*` value; unknown values map to `Unknown`.
    /// ```
    /// use linux_nfc::device::SeType;
    /// assert_eq!(SeType::from_code(0x2), SeType::Embedded);
    /// ```
    pub const fn from_code(code: u32) -> Self {
        match code {
            0x1 => Self::Uicc,
            0x2 => Self::Embedded,
            other => Self::Unknown(other),
        }
    }
}

impl fmt::Display for SeType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Uicc => f.write_str("UICC"),
            Self::Embedded => f.write_str("EMBEDDED"),
            Self::Unknown(v) => write!(f, "unknown ({v:#x})"),
        }
    }
}

/// A discovered secure element (`GET_SE` / `SE_ADDED`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecureElement {
    /// Secure-element index (`NFC_ATTR_SE`).
    pub index: u32,
    /// Element type (`NFC_ATTR_SE_TYPE`).
    pub se_type: SeType,
}

// ---------------------------------------------------------------------------
// LLC
// ---------------------------------------------------------------------------

/// LLC/LLCP parameters (`LLC_GET_PARAMS` / `LLC_SET_PARAMS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LlcParams {
    /// Link timeout (`NFC_ATTR_LLC_PARAM_LTO`); must be set before link-up
    /// (after link-up the kernel rejects it with `EINPROGRESS`).
    pub lto: u8,
    /// Receive window size (`NFC_ATTR_LLC_PARAM_RW`).
    pub rw: u8,
    /// MIU extension (`NFC_ATTR_LLC_PARAM_MIUX`).
    pub miux: u16,
}

/// One service name/SAP pair inside an `LLC_SDREQ`/`LLC_SDRES` exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlcSdpService {
    /// Service name URI (`NFC_SDP_ATTR_URI`).
    pub uri: String,
    /// Source SAP (`NFC_SDP_ATTR_SAP`).
    pub sap: u8,
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

/// A decoded NFC multicast event.
///
/// Unknown event commands degrade to [`NfcEvent::Unknown`] with the raw
/// payload preserved — they never fail a batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NfcEvent {
    /// `NFC_EVENT_DEVICE_ADDED` — a device appeared.
    DeviceAdded(NfcDevice),
    /// `NFC_EVENT_DEVICE_REMOVED` — device index of the removed device.
    DeviceRemoved(u32),
    /// `NFC_EVENT_TARGETS_FOUND` — device index and discovered targets.
    TargetsFound(u32, Vec<NfcTarget>),
    /// `NFC_EVENT_TARGET_LOST` — device index and target index.
    TargetLost(u32, u32),
    /// `NFC_EVENT_TM_ACTIVATED` — device index and target-mode protocol mask.
    TmActivated(u32, ProtocolSet),
    /// `NFC_EVENT_TM_DEACTIVATED` — device index.
    TmDeactivated(u32),
    /// `NFC_EVENT_SE_ADDED` — device index and the added secure element.
    SeAdded(u32, SecureElement),
    /// `NFC_EVENT_SE_REMOVED` — device index and SE index.
    SeRemoved(u32, u32),
    /// `NFC_EVENT_SE_CONNECTIVITY` — device index and SE index.
    SeConnectivity(u32, u32),
    /// `NFC_EVENT_SE_TRANSACTION` — device index, SE index, AID and params.
    SeTransaction {
        /// Device index.
        dev: u32,
        /// Secure-element index.
        se_index: u32,
        /// Application identifier (`NFC_ATTR_SE_AID`).
        aid: Vec<u8>,
        /// Transaction parameters (`NFC_ATTR_SE_PARAMS`).
        params: Vec<u8>,
    },
    /// `NFC_EVENT_LLC_SDRES` — SDP query result services.
    LlcSdres {
        /// Device index.
        dev: u32,
        /// Service name/SAP pairs.
        services: Vec<LlcSdpService>,
    },
    /// `NFC_CMD_VENDOR` — vendor-specific event.
    Vendor {
        /// Device index.
        dev: u32,
        /// `NFC_ATTR_VENDOR_ID`.
        vendor_id: u32,
        /// `NFC_ATTR_VENDOR_SUBCMD`.
        subcmd: u32,
        /// `NFC_ATTR_VENDOR_DATA`.
        data: Vec<u8>,
    },
    /// An unrecognized event command, preserved raw.
    Unknown {
        /// The genl command number.
        cmd: u8,
        /// Raw payload after the genl header (attributes, padded).
        payload: Vec<u8>,
    },
}

/// Short symbolic name of the event, for diagnostics.
impl NfcEvent {
    /// The event kind as a string (e.g. `"TARGETS_FOUND"`), `"UNKNOWN"`
    /// for degraded events.
    ///
    /// ```
    /// use linux_nfc::device::NfcEvent;
    ///
    /// let ev = NfcEvent::TargetLost(0, 1);
    /// assert_eq!(ev.name(), "TARGET_LOST");
    /// ```
    pub fn name(&self) -> &'static str {
        match self {
            Self::DeviceAdded(_) => "DEVICE_ADDED",
            Self::DeviceRemoved(_) => "DEVICE_REMOVED",
            Self::TargetsFound(_, _) => "TARGETS_FOUND",
            Self::TargetLost(_, _) => "TARGET_LOST",
            Self::TmActivated(_, _) => "TM_ACTIVATED",
            Self::TmDeactivated(_) => "TM_DEACTIVATED",
            Self::SeAdded(_, _) => "SE_ADDED",
            Self::SeRemoved(_, _) => "SE_REMOVED",
            Self::SeConnectivity(_, _) => "SE_CONNECTIVITY",
            Self::SeTransaction { .. } => "SE_TRANSACTION",
            Self::LlcSdres { .. } => "LLC_SDRES",
            Self::Vendor { .. } => "VENDOR",
            Self::Unknown { .. } => "UNKNOWN",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_numbers_and_masks() {
        assert_eq!(Protocol::Jewel.number(), 1);
        assert_eq!(Protocol::NfcDep.number(), 5);
        assert_eq!(Protocol::Iso15693.number(), 7);
        assert_eq!(Protocol::NfcDep.mask(), 1 << 5);
        assert_eq!(ProtocolSet::NFC_DEP.bits(), 1 << 5);
    }

    #[test]
    fn protocol_set_operations() {
        let set = ProtocolSet::NFC_DEP.union(ProtocolSet::ISO14443);
        assert!(set.contains(ProtocolSet::NFC_DEP));
        assert!(set.contains(ProtocolSet::ISO14443));
        assert!(!set.contains(ProtocolSet::MIFARE));
        assert!(!set.is_empty());
        assert_eq!(set.intersection(ProtocolSet::NFC_DEP), ProtocolSet::NFC_DEP);
        let got: Vec<Protocol> = set.iter().collect();
        assert_eq!(got, vec![Protocol::Iso14443, Protocol::NfcDep]);
        assert_eq!(set.bits(), 0x10 | 0x20);
        assert!(ProtocolSet::empty().is_empty());
        assert_eq!(ProtocolSet::from_bits_truncate(0x3f0).bits(), 0x3f0);
    }

    #[test]
    fn protocol_set_display() {
        assert_eq!(ProtocolSet::empty().to_string(), "(none)");
        assert_eq!(
            (ProtocolSet::MIFARE | ProtocolSet::NFC_DEP).to_string(),
            "MIFARE|NFC_DEP"
        );
    }

    #[test]
    fn se_type_mapping() {
        assert_eq!(SeType::from_code(0x1), SeType::Uicc);
        assert_eq!(SeType::from_code(0x2), SeType::Embedded);
        assert_eq!(SeType::from_code(0x9), SeType::Unknown(0x9));
        assert_eq!(SeType::Uicc.code(), 0x1);
        assert_eq!(SeType::Unknown(0x9).code(), 0x9);
        assert_eq!(SeType::Uicc.to_string(), "UICC");
        assert_eq!(SeType::Embedded.to_string(), "EMBEDDED");
    }

    #[test]
    fn event_names() {
        assert_eq!(NfcEvent::DeviceRemoved(0).name(), "DEVICE_REMOVED");
        assert_eq!(NfcEvent::TargetsFound(0, vec![]).name(), "TARGETS_FOUND");
        assert_eq!(
            NfcEvent::Unknown {
                cmd: 99,
                payload: vec![]
            }
            .name(),
            "UNKNOWN"
        );
    }
}
