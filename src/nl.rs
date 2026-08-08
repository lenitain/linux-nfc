//! Generic netlink message layer — pure functions, no syscalls.
//!
//! Implements the byte layout of `struct nlmsghdr` (16 bytes),
//! `struct genlmsghdr` (4 bytes) and `struct nlattr` (4-byte header, payload
//! padded to a 4-byte boundary), plus request builders and reply parsers
//! (multipart dump iteration, `NLMSG_ERROR` → errno). Everything here is
//! system-independent and covered by expected-byte unit tests.
//!
//! All multi-byte fields are encoded in native byte order, matching the
//! Linux C struct layout on this host.

use std::error::Error as StdError;
use std::fmt;

// ---------------------------------------------------------------------------
// Constants (from /usr/include/linux/netlink.h and genetlink.h)
// ---------------------------------------------------------------------------

/// `AF_NETLINK` protocol number for generic netlink (`NETLINK_GENERIC` = 16).
pub const NETLINK_GENERIC: i32 = 16;
/// `NLMSG_NOOP`.
pub const NLMSG_NOOP: u16 = 0x1;
/// `NLMSG_ERROR`.
pub const NLMSG_ERROR: u16 = 0x2;
/// `NLMSG_DONE` — end of a multipart dump.
pub const NLMSG_DONE: u16 = 0x3;
/// `NLMSG_OVERRUN`.
pub const NLMSG_OVERRUN: u16 = 0x4;

/// `NLM_F_REQUEST`.
pub const NLM_F_REQUEST: u16 = 0x01;
/// `NLM_F_MULTI`.
pub const NLM_F_MULTI: u16 = 0x02;
/// `NLM_F_ACK`.
pub const NLM_F_ACK: u16 = 0x04;
/// `NLM_F_DUMP` = `NLM_F_ROOT | NLM_F_MATCH` = 0x300.
pub const NLM_F_DUMP: u16 = 0x300;

/// `NLA_F_NESTED` — attribute contains nested attributes.
pub const NLA_F_NESTED: u16 = 1 << 15;
/// `NLA_F_NET_BYTEORDER` — payload is in network byte order.
pub const NLA_F_NET_BYTEORDER: u16 = 1 << 14;
/// Mask of the pure type bits in `nla_type`.
pub const NLA_TYPE_MASK: u16 = !(NLA_F_NESTED | NLA_F_NET_BYTEORDER);

/// `NLMSG_HDRLEN` — size of `struct nlmsghdr`, 16 bytes.
pub const NLMSG_HDRLEN: usize = 16;
/// `GENL_HDRLEN` — size of `struct genlmsghdr`, 4 bytes.
pub const GENL_HDRLEN: usize = 4;
/// `NLA_HDRLEN` — size of `struct nlattr` header, 4 bytes.
pub const NLA_HDRLEN: usize = 4;
/// `NLMSG_ALIGNTO` / `NLA_ALIGNTO` — 4.
pub const ALIGNTO: usize = 4;

/// `GENL_ID_CTRL` — generic netlink controller family id.
pub const GENL_ID_CTRL: u16 = 0x10;

// ---------------------------------------------------------------------------
// Alignment helpers
// ---------------------------------------------------------------------------

/// Round `len` up to a multiple of `align`.
/// ```
/// use linux_nfc::nl::align_to;
/// assert_eq!(align_to(5, 4), 8);
/// assert_eq!(align_to(4, 4), 4);
/// assert_eq!(align_to(0, 4), 0);
/// ```
pub fn align_to(len: usize, align: usize) -> usize {
    (len + align - 1) & !(align - 1)
}

/// `NLA_ALIGN(len)` — attribute payload alignment to 4 bytes.
/// ```
/// use linux_nfc::nl::nla_align;
/// assert_eq!(nla_align(3), 4);
/// assert_eq!(nla_align(5), 8);
/// ```
pub fn nla_align(len: usize) -> usize {
    align_to(len, ALIGNTO)
}

/// `NLMSG_ALIGN(len)` — message alignment to 4 bytes.
/// ```
/// use linux_nfc::nl::nlmsg_align;
/// assert_eq!(nlmsg_align(17), 20);
/// assert_eq!(nlmsg_align(20), 20);
/// ```
pub fn nlmsg_align(len: usize) -> usize {
    align_to(len, ALIGNTO)
}

// ---------------------------------------------------------------------------
// Errors (pure parse/encode errors; syscall errno mapping lives in
// [`crate::error`]).
// ---------------------------------------------------------------------------

/// Errors produced by the pure netlink message layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A buffer was shorter than a required structure.
    Truncated {
        /// Bytes required.
        needed: usize,
        /// Bytes available.
        have: usize,
    },
    /// `nlmsg_len` is smaller than the header (16) or than the buffer.
    BadMessageLength {
        /// Declared `nlmsg_len`.
        len: u32,
        /// Buffer length at the message start.
        available: usize,
    },
    /// A `nlattr` header declares a length smaller than the header (4).
    BadAttributeLength {
        /// Declared `nla_len`.
        len: u16,
    },
    /// A nested attribute was requested on a non-nested one.
    NotNested,
    /// `errno()` was called on a message that is not `NLMSG_ERROR`.
    NotAnError,
    /// Attribute payload is not valid UTF-8 for a string accessor.
    NotUtf8,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { needed, have } => {
                write!(f, "netlink: truncated: need {needed} bytes, have {have}")
            }
            Self::BadMessageLength { len, available } => {
                write!(
                    f,
                    "netlink: bad nlmsg_len {len} with {available} bytes available"
                )
            }
            Self::BadAttributeLength { len } => {
                write!(f, "netlink: bad nla_len {len} (smaller than header)")
            }
            Self::NotNested => write!(f, "netlink: expected nested attribute"),
            Self::NotAnError => write!(f, "netlink: message is not NLMSG_ERROR"),
            Self::NotUtf8 => write!(f, "netlink: attribute payload is not UTF-8"),
        }
    }
}

impl StdError for Error {}

// ---------------------------------------------------------------------------
// nlmsghdr / genlmsghdr
// ---------------------------------------------------------------------------

/// Decoded `struct nlmsghdr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NlMsgHeader {
    /// `nlmsg_len` — total message length including this header.
    pub nlmsg_len: u32,
    /// `nlmsg_type` — family id, or a reserved `NLMSG_*` value.
    pub nlmsg_type: u16,
    /// `nlmsg_flags` — `NLM_F_*`.
    pub nlmsg_flags: u16,
    /// `nlmsg_seq` — request sequence number.
    pub nlmsg_seq: u32,
    /// `nlmsg_pid` — sender port id (0 for kernel).
    pub nlmsg_pid: u32,
}

impl NlMsgHeader {
    /// Encode to the 16-byte native-order layout.
    /// ```
    /// use linux_nfc::nl::NlAttr;
    /// let a = NlAttr::new(1, &0u32.to_ne_bytes());
    /// assert_eq!(a.encode(), [0x08, 0x00, 0x01, 0x00, 0, 0, 0, 0]);
    /// ```
    ///
    /// ```
    /// use linux_nfc::nl::NlMsgHeader;
    ///
    /// let h = NlMsgHeader {
    ///     nlmsg_len: 20, nlmsg_type: 0x10, nlmsg_flags: 0x05,
    ///     nlmsg_seq: 7, nlmsg_pid: 0,
    /// };
    /// let bytes = h.encode();
    /// assert_eq!(&bytes[4..6], &[0x10, 0x00]); // nlmsg_type
    /// assert_eq!(&bytes[8..12], &[7, 0, 0, 0]); // nlmsg_seq
    /// ```
    pub fn encode(&self) -> [u8; NLMSG_HDRLEN] {
        let mut b = [0u8; NLMSG_HDRLEN];
        b[0..4].copy_from_slice(&self.nlmsg_len.to_ne_bytes());
        b[4..6].copy_from_slice(&self.nlmsg_type.to_ne_bytes());
        b[6..8].copy_from_slice(&self.nlmsg_flags.to_ne_bytes());
        b[8..12].copy_from_slice(&self.nlmsg_seq.to_ne_bytes());
        b[12..16].copy_from_slice(&self.nlmsg_pid.to_ne_bytes());
        b
    }

    /// Decode from 16 bytes (or more; extra bytes are ignored).
    /// ```
    /// use linux_nfc::nl::NlMsgHeader;
    /// let h = NlMsgHeader::decode(&[
    ///     20, 0, 0, 0, // nlmsg_len
    ///     0x10, 0,     // type
    ///     0x05, 0,     // flags
    ///     7, 0, 0, 0,  // seq
    ///     0, 0, 0, 0,  // pid
    /// ]).unwrap();
    /// assert_eq!(h.nlmsg_len, 20);
    /// assert_eq!(h.nlmsg_seq, 7);
    /// ```
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() < NLMSG_HDRLEN {
            return Err(Error::Truncated {
                needed: NLMSG_HDRLEN,
                have: bytes.len(),
            });
        }
        let read_u32 = |o: usize| u32::from_ne_bytes(bytes[o..o + 4].try_into().unwrap());
        let read_u16 = |o: usize| u16::from_ne_bytes(bytes[o..o + 2].try_into().unwrap());
        Ok(Self {
            nlmsg_len: read_u32(0),
            nlmsg_type: read_u16(4),
            nlmsg_flags: read_u16(6),
            nlmsg_seq: read_u32(8),
            nlmsg_pid: read_u32(12),
        })
    }
}

/// Decoded `struct genlmsghdr`, which sits at the start of a generic
/// netlink message payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenlMsgHeader {
    /// `cmd` — family command (or event) number.
    pub cmd: u8,
    /// `version` — family version.
    pub version: u8,
    /// `reserved` — must be zero.
    pub reserved: u16,
}

impl GenlMsgHeader {
    /// Encode to the 4-byte layout.
    /// ```
    /// use linux_nfc::nl::NlAttr;
    /// let a = NlAttr::new(1, &0u32.to_ne_bytes());
    /// assert_eq!(a.encode(), [0x08, 0x00, 0x01, 0x00, 0, 0, 0, 0]);
    /// ```
    ///
    /// ```
    /// use linux_nfc::nl::GenlMsgHeader;
    ///
    /// let g = GenlMsgHeader { cmd: 3, version: 1, reserved: 0 };
    /// assert_eq!(g.encode(), [3, 1, 0, 0]);
    /// assert_eq!(GenlMsgHeader::decode(&[3, 1, 0, 0]).unwrap(), g);
    /// ```
    pub fn encode(&self) -> [u8; GENL_HDRLEN] {
        let mut b = [0u8; GENL_HDRLEN];
        b[0] = self.cmd;
        b[1] = self.version;
        b[2..4].copy_from_slice(&self.reserved.to_ne_bytes());
        b
    }

    /// Decode from 4 bytes (or more).
    /// ```
    /// use linux_nfc::nl::GenlMsgHeader;
    /// let g = GenlMsgHeader::decode(&[3, 1, 0, 0]).unwrap();
    /// assert_eq!(g.cmd, 3);
    /// assert_eq!(g.version, 1);
    /// ```
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() < GENL_HDRLEN {
            return Err(Error::Truncated {
                needed: GENL_HDRLEN,
                have: bytes.len(),
            });
        }
        Ok(Self {
            cmd: bytes[0],
            version: bytes[1],
            reserved: u16::from_ne_bytes([bytes[2], bytes[3]]),
        })
    }
}

// ---------------------------------------------------------------------------
// nlattr
// ---------------------------------------------------------------------------

/// A decoded `struct nlattr` (header + raw payload).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NlAttr {
    /// `nla_len` — total attribute length including header.
    pub nla_len: u16,
    /// `nla_type` — type bits plus `NLA_F_*` flags.
    pub nla_type: u16,
    /// Raw payload (not including padding).
    pub payload: Vec<u8>,
}

impl NlAttr {
    /// Build an attribute of a given type with a raw payload. The encoded
    /// form is padded to a 4-byte boundary with zero bytes.
    ///
    /// ```
    /// use linux_nfc::nl::{NlAttr, CTRL_ATTR_FAMILY_NAME};
    ///
    /// let a = NlAttr::new(CTRL_ATTR_FAMILY_NAME, b"nfc");
    /// // 4-byte header + 3 payload bytes + 1 pad byte
    /// assert_eq!(a.encode(), [0x07, 0x00, 0x02, 0x00, b'n', b'f', b'c', 0x00]);
    /// let (back, consumed) = NlAttr::decode(&a.encode()).unwrap();
    /// assert_eq!(consumed, 8);
    /// assert_eq!(back.as_string().unwrap(), "nfc");
    /// ```
    pub fn new(nla_type: u16, payload: &[u8]) -> Self {
        Self {
            nla_len: (NLA_HDRLEN + payload.len()) as u16,
            nla_type,
            payload: payload.to_vec(),
        }
    }

    /// Build a nested attribute (sets `NLA_F_NESTED`).
    /// ```
    /// use linux_nfc::nl::{NlAttr, CTRL_ATTR_MCAST_GROUPS};
    /// let a = NlAttr::nested(CTRL_ATTR_MCAST_GROUPS, &[1, 2, 3, 4]);
    /// assert!(a.is_nested());
    /// assert_eq!(a.attr_type(), CTRL_ATTR_MCAST_GROUPS);
    /// ```
    pub fn nested(nla_type: u16, payload: &[u8]) -> Self {
        let mut t = NlAttr::new(nla_type | NLA_F_NESTED, payload);
        t.payload = payload.to_vec();
        t
    }

    /// The pure type bits (flags removed).
    /// ```
    /// use linux_nfc::nl::{NlAttr, NLA_F_NESTED};
    /// let a = NlAttr::new(2 | NLA_F_NESTED, &[]);
    /// assert_eq!(a.attr_type(), 2);
    /// ```
    pub fn attr_type(&self) -> u16 {
        self.nla_type & NLA_TYPE_MASK
    }

    /// Whether `NLA_F_NESTED` is set.
    /// ```
    /// use linux_nfc::nl::{NlAttr, NLA_F_NESTED};
    /// assert!(NlAttr::new(2 | NLA_F_NESTED, &[]).is_nested());
    /// assert!(!NlAttr::new(2, &[]).is_nested());
    /// ```
    pub fn is_nested(&self) -> bool {
        self.nla_type & NLA_F_NESTED != 0
    }

    /// Encode to bytes, payload padded to 4 bytes with zeros.
    /// ```
    /// use linux_nfc::nl::NlAttr;
    /// let a = NlAttr::new(1, &0u32.to_ne_bytes());
    /// assert_eq!(a.encode(), [0x08, 0x00, 0x01, 0x00, 0, 0, 0, 0]);
    /// ```
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(nla_align(self.nla_len as usize));
        out.extend_from_slice(&self.nla_len.to_ne_bytes());
        out.extend_from_slice(&self.nla_type.to_ne_bytes());
        out.extend_from_slice(&self.payload);
        out.resize(nla_align(self.nla_len as usize), 0);
        out
    }

    /// Decode one attribute from the start of `bytes`. Returns the
    /// ```
    /// use linux_nfc::nl::NlAttr;
    /// let (a, consumed) = NlAttr::decode(&[0x08, 0x00, 0x01, 0x00, 0, 0, 0, 0]).unwrap();
    /// assert_eq!(a.attr_type(), 1);
    /// assert_eq!(consumed, 8);
    /// assert_eq!(a.as_u32().unwrap(), 0);
    /// ```
    /// attribute and the number of bytes consumed (aligned to 4).
    pub fn decode(bytes: &[u8]) -> Result<(Self, usize), Error> {
        if bytes.len() < NLA_HDRLEN {
            return Err(Error::Truncated {
                needed: NLA_HDRLEN,
                have: bytes.len(),
            });
        }
        let nla_len = u16::from_ne_bytes([bytes[0], bytes[1]]);
        let nla_type = u16::from_ne_bytes([bytes[2], bytes[3]]);
        let len = nla_len as usize;
        if len < NLA_HDRLEN {
            return Err(Error::BadAttributeLength { len: nla_len });
        }
        if bytes.len() < len {
            return Err(Error::Truncated {
                needed: len,
                have: bytes.len(),
            });
        }
        let payload = bytes[NLA_HDRLEN..len].to_vec();
        Ok((
            Self {
                nla_len,
                nla_type,
                payload,
            },
            nla_align(len),
        ))
    }

    /// Decode nested attributes from this attribute's payload.
    /// ```
    /// use linux_nfc::nl::NlAttr;
    /// let mut inner = Vec::new();
    /// inner.extend_from_slice(&NlAttr::new(1, &[0xaa]).encode());
    /// let outer = NlAttr::nested(7, &inner);
    /// let kids = outer.parse_nested().unwrap();
    /// assert_eq!(kids.len(), 1);
    /// assert_eq!(kids[0].as_u8().unwrap(), 0xaa);
    /// ```
    pub fn parse_nested(&self) -> Result<Vec<NlAttr>, Error> {
        parse_attrs(&self.payload)
    }

    /// Payload as bytes.
    /// ```
    /// use linux_nfc::nl::NlAttr;
    /// let a = NlAttr::new(1, &[0xaa, 0xbb]);
    /// assert_eq!(a.as_bytes(), &[0xaa, 0xbb]);
    /// ```
    pub fn as_bytes(&self) -> &[u8] {
        &self.payload
    }

    /// Payload as `u8` (exactly 1 byte).
    /// ```
    /// use linux_nfc::nl::NlAttr;
    /// assert_eq!(NlAttr::new(1, &[0x2a]).as_u8().unwrap(), 0x2a);
    /// assert!(NlAttr::new(1, &[0x2a, 0x3b]).as_u8().is_err());
    /// ```
    pub fn as_u8(&self) -> Result<u8, Error> {
        if self.payload.len() != 1 {
            return Err(Error::Truncated {
                needed: 1,
                have: self.payload.len(),
            });
        }
        Ok(self.payload[0])
    }

    /// Payload as native-order `u16` (exactly 2 bytes).
    /// ```
    /// use linux_nfc::nl::NlAttr;
    /// let a = NlAttr::new(1, &0x1234u16.to_ne_bytes());
    /// assert_eq!(a.as_u16().unwrap(), 0x1234);
    /// ```
    pub fn as_u16(&self) -> Result<u16, Error> {
        if self.payload.len() != 2 {
            return Err(Error::Truncated {
                needed: 2,
                have: self.payload.len(),
            });
        }
        Ok(u16::from_ne_bytes([self.payload[0], self.payload[1]]))
    }

    /// Payload as native-order `u32` (exactly 4 bytes).
    /// ```
    /// use linux_nfc::nl::NlAttr;
    /// let a = NlAttr::new(1, &42u32.to_ne_bytes());
    /// assert_eq!(a.as_u32().unwrap(), 42);
    /// ```
    pub fn as_u32(&self) -> Result<u32, Error> {
        if self.payload.len() != 4 {
            return Err(Error::Truncated {
                needed: 4,
                have: self.payload.len(),
            });
        }
        Ok(u32::from_ne_bytes(self.payload[..4].try_into().unwrap()))
    }

    /// Payload as a string, trailing NUL trimmed.
    /// ```
    /// use linux_nfc::nl::NlAttr;
    /// let a = NlAttr::new(2, b"nfc\0");
    /// assert_eq!(a.as_string().unwrap(), "nfc");
    /// ```
    pub fn as_string(&self) -> Result<String, Error> {
        let s = &self.payload;
        let s = s.strip_suffix(&[0]).unwrap_or(s);
        let s = s.strip_suffix(b"\0").unwrap_or(s);
        String::from_utf8(s.to_vec()).map_err(|_| Error::NotUtf8)
    }
}

/// Parse a sequence of attributes from the start of `bytes`.
/// ```
/// use linux_nfc::nl::{parse_attrs, NlAttr};
/// let mut buf = NlAttr::new(1, &[0xaa]).encode();
/// buf.extend_from_slice(&NlAttr::new(2, b"x\0").encode());
/// let attrs = parse_attrs(&buf).unwrap();
/// assert_eq!(attrs.len(), 2);
/// ```
pub fn parse_attrs(bytes: &[u8]) -> Result<Vec<NlAttr>, Error> {
    let mut attrs = Vec::new();
    let mut off = 0usize;
    while off < bytes.len() {
        let (attr, consumed) = NlAttr::decode(&bytes[off..])?;
        off += consumed;
        attrs.push(attr);
    }
    Ok(attrs)
}

// ---------------------------------------------------------------------------
// Full messages
// ---------------------------------------------------------------------------

/// A decoded netlink message: header plus raw payload (which for generic
/// netlink starts with a `genlmsghdr`, followed by attributes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NlMsg {
    /// Message header.
    pub header: NlMsgHeader,
    /// Payload bytes (`nlmsg_len - NLMSG_HDRLEN`), including any padding.
    pub payload: Vec<u8>,
}

impl NlMsg {
    /// Encode to bytes (payload is padded to a 4-byte boundary).
    ///
    /// ```
    /// use linux_nfc::nl::NlMsg;
    ///
    /// let bytes = [0x14u8, 0, 0, 0, 0x10, 0, 0x05, 0, 9, 0, 0, 0,
    ///              0, 0, 0, 0, 0xaa, 0xbb, 0xcc, 0xdd];
    /// let (msg, consumed) = NlMsg::decode(&bytes).unwrap();
    /// assert_eq!(consumed, 20);
    /// assert_eq!(msg.header.nlmsg_seq, 9);
    /// assert_eq!(msg.encode(), bytes);
    /// ```
    pub fn encode(&self) -> Vec<u8> {
        let mut out = self.header.encode().to_vec();
        out.extend_from_slice(&self.payload);
        out.resize(nlmsg_align(out.len()), 0);
        out
    }

    /// Decode one message from the start of `bytes`. Returns the message
    /// ```
    /// use linux_nfc::nl::NlMsg;
    /// let bytes = [0x14u8, 0, 0, 0, 0x10, 0, 5, 0, 1, 0, 0, 0, 0, 0, 0, 0,
    ///              0xaa, 0xbb, 0xcc, 0xdd];
    /// let (msg, _) = NlMsg::decode(&bytes).unwrap();
    /// assert_eq!(msg.header.nlmsg_seq, 1);
    /// ```
    /// and the number of bytes consumed (aligned to 4).
    pub fn decode(bytes: &[u8]) -> Result<(Self, usize), Error> {
        let header = NlMsgHeader::decode(bytes)?;
        let len = header.nlmsg_len as usize;
        if len < NLMSG_HDRLEN {
            return Err(Error::BadMessageLength {
                len: header.nlmsg_len,
                available: bytes.len(),
            });
        }
        if bytes.len() < len {
            return Err(Error::Truncated {
                needed: len,
                have: bytes.len(),
            });
        }
        let payload = bytes[NLMSG_HDRLEN..len].to_vec();
        Ok((Self { header, payload }, nlmsg_align(len)))
    }

    /// The `genlmsghdr` at the start of the payload.
    /// ```
    /// use linux_nfc::nl::{NlMsg, GenlMsgHeader};
    /// let mut bytes = vec![20u8, 0, 0, 0, 0x10, 0, 5, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    /// bytes.extend_from_slice(&GenlMsgHeader { cmd: 3, version: 1, reserved: 0 }.encode());
    /// let (msg, _) = NlMsg::decode(&bytes).unwrap();
    /// assert_eq!(msg.genl().unwrap().cmd, 3);
    /// ```
    pub fn genl(&self) -> Result<GenlMsgHeader, Error> {
        GenlMsgHeader::decode(&self.payload)
    }

    /// Parse the attributes that follow the `genlmsghdr`.
    /// ```
    /// use linux_nfc::nl::{NlMsg, GenlMsgHeader, NlAttr};
    /// let mut payload = GenlMsgHeader { cmd: 2, version: 1, reserved: 0 }.encode().to_vec();
    /// payload.extend_from_slice(&NlAttr::new(1, &[0xaa]).encode());
    /// let mut bytes = vec![0u8; 16];
    /// bytes.extend_from_slice(&payload);
    /// let len = 16 + payload.len();
    /// bytes[0..4].copy_from_slice(&(len as u32).to_ne_bytes());
    /// let (msg, _) = NlMsg::decode(&bytes).unwrap();
    /// assert_eq!(msg.parse_attrs().unwrap().len(), 1);
    /// ```
    pub fn parse_attrs(&self) -> Result<Vec<NlAttr>, Error> {
        if self.payload.len() < GENL_HDRLEN {
            return Err(Error::Truncated {
                needed: GENL_HDRLEN,
                have: self.payload.len(),
            });
        }
        parse_attrs(&self.payload[GENL_HDRLEN..])
    }

    /// Whether this is an `NLMSG_DONE` terminator of a multipart dump.
    /// ```
    /// use linux_nfc::nl::{NlMsg, NLMSG_DONE};
    /// let bytes = [16u8, 0, 0, 0, NLMSG_DONE as u8, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    /// let (msg, _) = NlMsg::decode(&bytes).unwrap();
    /// assert!(msg.is_done());
    /// ```
    pub fn is_done(&self) -> bool {
        self.header.nlmsg_type == NLMSG_DONE
    }

    /// Whether this is an `NLMSG_ERROR` message.
    /// ```
    /// use linux_nfc::nl::{NlMsg, NLMSG_ERROR};
    /// let bytes = [16u8, 0, 0, 0, NLMSG_ERROR as u8, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    /// let (msg, _) = NlMsg::decode(&bytes).unwrap();
    /// assert!(msg.is_error());
    /// ```
    pub fn is_error(&self) -> bool {
        self.header.nlmsg_type == NLMSG_ERROR
    }

    /// For an `NLMSG_ERROR` message, the error code (negative errno).
    /// ```
    /// use linux_nfc::nl::{NlMsg, NLMSG_ERROR};
    /// // 16-byte header + struct nlmsgerr (16-byte original + 4-byte error)
    /// let mut bytes = vec![36u8, 0, 0, 0, NLMSG_ERROR as u8, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    /// bytes.extend_from_slice(&[0u8; 16]);
    /// bytes.extend_from_slice(&(-22i32).to_ne_bytes()); // -EINVAL
    /// let (msg, _) = NlMsg::decode(&bytes).unwrap();
    /// assert_eq!(msg.errno().unwrap(), -22);
    /// ```
    /// Zero means success (an ACK).
    pub fn errno(&self) -> Result<i32, Error> {
        if !self.is_error() {
            return Err(Error::NotAnError);
        }
        // struct nlmsgerr { struct nlmsghdr msg; int error; } — the error
        // field is at offset 16; newer kernels may append extack after it.
        if self.payload.len() < NLMSG_HDRLEN + 4 {
            return Err(Error::Truncated {
                needed: NLMSG_HDRLEN + 4,
                have: self.payload.len(),
            });
        }
        Ok(i32::from_ne_bytes(
            self.payload[NLMSG_HDRLEN..NLMSG_HDRLEN + 4]
                .try_into()
                .unwrap(),
        ))
    }
}

/// Parse every message in a receive buffer, honouring `NLMSG_ALIGN`.
///
/// ```
/// use linux_nfc::nl::{parse_messages, NLMSG_DONE};
///
/// // two aligned 16-byte messages
/// let a = [0x10u8, 0, 0, 0, 0x10, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
/// let b = [0x10u8, 0, 0, 0, 0x03, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
/// let mut buf = a.to_vec();
/// buf.extend_from_slice(&b);
/// let msgs = parse_messages(&buf).unwrap();
/// assert_eq!(msgs.len(), 2);
/// assert!(msgs[1].is_done());
/// assert!(msgs[1].header.nlmsg_type == NLMSG_DONE);
/// ```
pub fn parse_messages(bytes: &[u8]) -> Result<Vec<NlMsg>, Error> {
    let mut msgs = Vec::new();
    let mut off = 0usize;
    while off < bytes.len() {
        let (msg, consumed) = NlMsg::decode(&bytes[off..])?;
        off += consumed;
        msgs.push(msg);
    }
    Ok(msgs)
}

// ---------------------------------------------------------------------------
// Request builder
// ---------------------------------------------------------------------------

/// Builds generic netlink request messages for a resolved family.
///
/// Pure construction: the output is a `Vec<u8>` ready to be handed to a
/// transport.
#[derive(Debug, Clone)]
pub struct NlBuilder {
    /// Family id to address.
    pub family_id: u16,
    /// Current sequence number (each built message uses `self.seq`).
    pub seq: u32,
    /// Source port id (0 = kernel-attached).
    pub pid: u32,
}

impl NlBuilder {
    /// Create a builder for a family with a starting sequence number.
    /// ```
    /// use linux_nfc::nl::NlBuilder;
    /// let b = NlBuilder::new(0x24, 100);
    /// assert_eq!(b.family_id, 0x24);
    /// assert_eq!(b.seq, 100);
    /// ```
    pub fn new(family_id: u16, seq: u32) -> Self {
        Self {
            family_id,
            seq,
            pid: 0,
        }
    }

    /// Build a single request (flags = `NLM_F_REQUEST | NLM_F_ACK`).
    ///
    /// `NLM_F_ACK` is always set so the kernel answers with at least an
    /// ACK (`NLMSG_ERROR` errno 0) when a command handler returns without a
    /// data reply; otherwise a synchronous caller could never observe
    /// success.
    ///
    /// ```
    /// use linux_nfc::nl::{NlAttr, NlBuilder, CTRL_CMD_GETFAMILY,
    ///                     CTRL_ATTR_FAMILY_NAME};
    ///
    /// let builder = NlBuilder::new(0x10, 42);
    /// let msg = builder.request(CTRL_CMD_GETFAMILY,
    ///     &[NlAttr::new(CTRL_ATTR_FAMILY_NAME, b"nfc\0")]);
    /// assert_eq!(msg[4..6], [0x10, 0x00]); // nlmsg_type = GENL_ID_CTRL
    /// assert_eq!(msg[8..12], [42, 0, 0, 0]); // seq
    /// ```
    pub fn request(&self, cmd: u8, attrs: &[NlAttr]) -> Vec<u8> {
        self.build(cmd, NLM_F_REQUEST | NLM_F_ACK, attrs)
    }

    /// Build a dump request (flags = `NLM_F_REQUEST | NLM_F_DUMP`).
    ///
    /// ```
    /// use linux_nfc::nl::{NlBuilder, NLM_F_DUMP, NLM_F_REQUEST};
    ///
    /// let msg = NlBuilder::new(0x24, 1).dump(1, &[]);
    /// assert_eq!(msg[4..6], [0x24, 0x00]);
    /// assert_eq!(msg[6..8], (NLM_F_REQUEST | NLM_F_DUMP).to_ne_bytes());
    /// ```
    pub fn dump(&self, cmd: u8, attrs: &[NlAttr]) -> Vec<u8> {
        self.build(cmd, NLM_F_REQUEST | NLM_F_DUMP, attrs)
    }

    fn build(&self, cmd: u8, flags: u16, attrs: &[NlAttr]) -> Vec<u8> {
        let genl = GenlMsgHeader {
            cmd,
            version: 1,
            reserved: 0,
        };
        let mut payload = genl.encode().to_vec();
        for attr in attrs {
            payload.extend_from_slice(&attr.encode());
        }
        let len = NLMSG_HDRLEN + payload.len();
        let header = NlMsgHeader {
            nlmsg_len: len as u32,
            nlmsg_type: self.family_id,
            nlmsg_flags: flags,
            nlmsg_seq: self.seq,
            nlmsg_pid: self.pid,
        };
        let mut out = header.encode().to_vec();
        out.extend_from_slice(&payload);
        out
    }
}

// ---------------------------------------------------------------------------
// Generic netlink controller (family resolution) constants
// ---------------------------------------------------------------------------

/// `CTRL_CMD_GETFAMILY` = 3.
pub const CTRL_CMD_GETFAMILY: u8 = 3;
/// `CTRL_CMD_NEWFAMILY` = 1 (the family-resolution reply command).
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

#[cfg(test)]
mod tests {
    // P0 fixture bytes, shared verbatim with the integration tests.
    // (Fixture helpers are data; any single test uses a subset.)
    #[allow(dead_code)]
    mod fixtures {
        include!("../tests/common/fixtures/nl.rs");
    }

    use super::*;
    use fixtures as fx;

    fn u32_ne(b: &[u8], o: usize) -> u32 {
        u32::from_ne_bytes(b[o..o + 4].try_into().unwrap())
    }
    fn u16_ne(b: &[u8], o: usize) -> u16 {
        u16::from_ne_bytes(b[o..o + 2].try_into().unwrap())
    }

    #[test]
    fn getfamily_request_matches_fixture_bytes() {
        // GETFAMILY("nfc"), seq 42, to GENL_ID_CTRL; the family name attr
        // must be NUL-terminated (the genl controller requires
        // NLA_NUL_STRING).
        let builder = NlBuilder::new(GENL_ID_CTRL, 42);
        let msg = builder.request(
            CTRL_CMD_GETFAMILY,
            &[NlAttr::new(CTRL_ATTR_FAMILY_NAME, b"nfc\0")],
        );
        assert_eq!(msg, fx::getfamily_request());
    }

    #[test]
    fn dev_up_request_matches_fixture_bytes() {
        // DEV_UP(dev=0) to family 0x24, seq 43
        let builder = NlBuilder::new(fx::NFC_FAMILY_ID, 43);
        let msg = builder.request(
            fx::NFC_CMD_DEV_UP,
            &[NlAttr::new(fx::NFC_ATTR_DEVICE_INDEX, &0u32.to_ne_bytes())],
        );
        assert_eq!(msg, fx::dev_up_request());
    }

    #[test]
    fn getfamily_reply_parses_family_and_groups() {
        let msgs = parse_messages(&fx::getfamily_reply()).unwrap();
        assert_eq!(msgs.len(), 1);
        let msg = &msgs[0];

        assert_eq!(msg.header.nlmsg_len as usize, fx::GETFAMILY_REPLY_LEN);
        assert_eq!(msg.header.nlmsg_type, GENL_ID_CTRL);
        assert_eq!(msg.header.nlmsg_seq, 42);
        assert_eq!(msg.header.nlmsg_pid, 0);

        let genl = msg.genl().unwrap();
        assert_eq!(genl.cmd, CTRL_CMD_NEWFAMILY);
        assert_eq!(genl.version, 2);

        let attrs = msg.parse_attrs().unwrap();
        let get = |t: u16| attrs.iter().find(|a| a.attr_type() == t);

        let id = get(CTRL_ATTR_FAMILY_ID).unwrap();
        assert_eq!(id.as_u16().unwrap(), fx::NFC_FAMILY_ID);

        let name = get(CTRL_ATTR_FAMILY_NAME).unwrap();
        assert_eq!(name.as_string().unwrap(), "nfc");

        let version = get(CTRL_ATTR_VERSION).unwrap();
        assert_eq!(version.as_u32().unwrap(), 1);

        let groups = get(CTRL_ATTR_MCAST_GROUPS).unwrap();
        // The kernel nests each group in an indexed container attr and does
        // NOT set NLA_F_NESTED on the wire (nla_nest_start_noflag).
        assert!(!groups.is_nested());
        let pairs: Vec<(String, u32)> = groups
            .parse_nested()
            .unwrap()
            .iter()
            .map(|c| {
                let (mut name, mut id) = (None, None);
                for a in c.parse_nested().unwrap() {
                    match a.attr_type() {
                        CTRL_ATTR_MCAST_GRP_NAME => name = Some(a.as_string().unwrap()),
                        CTRL_ATTR_MCAST_GRP_ID => id = Some(a.as_u32().unwrap()),
                        _ => {}
                    }
                }
                (name.unwrap(), id.unwrap())
            })
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("events".to_string(), fx::EVENTS_GROUP_ID),
                ("fakegrp".to_string(), fx::FAKE_GROUP_ID),
            ]
        );
        // the subscription joins the reported group id
        assert_eq!(fx::EVENTS_GROUP_ID, 2);
    }

    #[test]
    fn dump_parses_multipart_and_done() {
        let msgs = parse_messages(&fx::get_device_dump()).unwrap();
        assert_eq!(msgs.len(), 3);

        assert!(msgs[0].header.nlmsg_flags & NLM_F_MULTI != 0);
        assert_eq!(msgs[0].header.nlmsg_seq, 44);
        assert_eq!(msgs[0].genl().unwrap().cmd, fx::NFC_CMD_GET_DEVICE);

        assert!(msgs[1].header.nlmsg_flags & NLM_F_MULTI != 0);

        assert!(msgs[2].is_done());
        assert_eq!(msgs[2].header.nlmsg_seq, 44);
        assert_eq!(msgs[2].header.nlmsg_len as usize, fx::DUMP_DONE_LEN);
    }

    #[test]
    fn dump_entry_attrs_parse() {
        let msgs = parse_messages(&fx::get_device_dump()).unwrap();
        let attrs = msgs[0].parse_attrs().unwrap();
        let get = |t: u16| attrs.iter().find(|a| a.attr_type() == t);

        assert_eq!(get(fx::NFC_ATTR_DEVICE_INDEX).unwrap().as_u32().unwrap(), 0);
        assert_eq!(
            get(fx::NFC_ATTR_DEVICE_NAME).unwrap().as_string().unwrap(),
            "nfc0"
        );
        assert_eq!(get(fx::NFC_ATTR_PROTOCOLS).unwrap().as_u32().unwrap(), 0xe0);
        assert_eq!(
            get(fx::NFC_ATTR_DEVICE_POWERED).unwrap().as_u8().unwrap(),
            1
        );
    }

    #[test]
    fn error_reply_maps_errno() {
        for &(errno, _bytes, _name) in fx::ERRNO_CASES {
            let mut buf = fx::error_reply_eperm();
            // overwrite the error field (offset 32 within the 36-byte msg)
            buf[32..36].copy_from_slice(&errno.to_ne_bytes());
            let msgs = parse_messages(&buf).unwrap();
            assert_eq!(msgs.len(), 1);
            assert!(msgs[0].is_error());
            assert_eq!(msgs[0].errno().unwrap(), errno);
        }
        // success ACK (errno = 0)
        let mut buf = fx::error_reply_eperm();
        buf[32..36].copy_from_slice(&0i32.to_ne_bytes());
        let msgs = parse_messages(&buf).unwrap();
        assert_eq!(msgs[0].errno().unwrap(), 0);
    }

    #[test]
    fn error_reply_embed_request_header() {
        let msgs = parse_messages(&fx::error_reply_eperm()).unwrap();
        // embedded request header at payload[0..16]
        let inner = NlMsgHeader::decode(&msgs[0].payload[0..16]).unwrap();
        assert_eq!(inner.nlmsg_seq, 45);
        assert_eq!(inner.nlmsg_type, fx::NFC_FAMILY_ID);
        assert!(inner.nlmsg_flags & NLM_F_REQUEST != 0);
    }

    #[test]
    fn attr_encode_pads_with_zeros() {
        // "nfc" (3 bytes) -> nla_len 7, padded to 8 with one zero byte
        let a = NlAttr::new(CTRL_ATTR_FAMILY_NAME, b"nfc");
        assert_eq!(
            a.encode(),
            vec![0x07, 0x00, 0x02, 0x00, 0x6e, 0x66, 0x63, 0x00]
        );
        // u32 -> exact 8
        let a = NlAttr::new(fx::NFC_ATTR_DEVICE_INDEX, &0u32.to_ne_bytes());
        assert_eq!(
            a.encode(),
            vec![0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn nested_attr_roundtrip() {
        let inner = [
            NlAttr::new(CTRL_ATTR_MCAST_GRP_NAME, b"events\0"),
            NlAttr::new(CTRL_ATTR_MCAST_GRP_ID, &2u32.to_ne_bytes()),
        ];
        let mut nested_payload = Vec::new();
        for a in &inner {
            nested_payload.extend_from_slice(&a.encode());
        }
        let outer = NlAttr::nested(CTRL_ATTR_MCAST_GROUPS, &nested_payload);
        let bytes = outer.encode();

        let (decoded, consumed) = NlAttr::decode(&bytes).unwrap();
        assert_eq!(consumed, bytes.len());
        assert!(decoded.is_nested());
        assert_eq!(decoded.attr_type(), CTRL_ATTR_MCAST_GROUPS);
        let back = decoded.parse_nested().unwrap();
        assert_eq!(back, inner.to_vec());
    }

    #[test]
    fn roundtrip_encode_decode_message() {
        let original = fx::dev_up_request();
        let (msg, consumed) = NlMsg::decode(&original).unwrap();
        assert_eq!(consumed, original.len());
        let reencoded = msg.encode();
        assert_eq!(reencoded, original);
    }

    #[test]
    fn truncated_input_errors() {
        assert!(NlMsgHeader::decode(&[0u8; 8]).is_err());
        assert!(GenlMsgHeader::decode(&[0u8; 2]).is_err());
        assert!(NlAttr::decode(&[0u8; 2]).is_err());
        // valid header but nlmsg_len smaller than header
        let mut buf = fx::dev_up_request();
        buf[0] = 4; // nlmsg_len = 4
        assert!(NlMsg::decode(&buf).is_err());
    }

    #[test]
    fn errno_on_non_error_is_err() {
        let msgs = parse_messages(&fx::getfamily_reply()).unwrap();
        assert!(msgs[0].errno().is_err());
    }

    #[test]
    fn header_field_positions() {
        let b = fx::getfamily_request();
        assert_eq!(u32_ne(&b, 0), 28); // nlmsg_len
        assert_eq!(u16_ne(&b, 4), GENL_ID_CTRL);
        assert_eq!(u16_ne(&b, 6), NLM_F_REQUEST | NLM_F_ACK);
        assert_eq!(u32_ne(&b, 8), 42); // seq
        assert_eq!(u32_ne(&b, 12), 0); // pid
        assert_eq!(b[16], CTRL_CMD_GETFAMILY); // genl cmd
        assert_eq!(b[17], 1); // genl version
    }
}
