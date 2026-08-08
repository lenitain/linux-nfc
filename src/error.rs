//! Typed error types for the control plane ([`NfcError`]) and the NCI data
//! plane ([`NciError`]).
//!
//! Both wrap the lower-level parse errors ([`crate::nl::Error`],
//! [`crate::nci::Error`]) and syscall errors ([`std::io::Error`]). Kernel
//! `NLMSG_ERROR` replies carry their errno as a typed [`Errno`] value that
//! preserves the raw number (unknown values are never dropped).

use std::error::Error as StdError;
use std::fmt;
use std::io;

use crate::nci;
use crate::nl;

// ---------------------------------------------------------------------------
// Errno
// ---------------------------------------------------------------------------

/// A positive Linux errno value, kept raw so unknown numbers survive.
///
/// Construct with [`Errno::from_negative`] (from an `NLMSG_ERROR` field,
/// which is the negative errno) or [`Errno::from_raw`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Errno(i32);

#[allow(non_upper_case_globals)]
impl Errno {
    /// `EPERM` (1).
    pub const EPERM: Errno = Errno(1);
    /// `ENOENT` (2).
    pub const ENOENT: Errno = Errno(2);
    /// `EINTR` (4).
    pub const EINTR: Errno = Errno(4);
    /// `EIO` (5).
    pub const EIO: Errno = Errno(5);
    /// `ENXIO` (6).
    pub const ENXIO: Errno = Errno(6);
    /// `EBADF` (9).
    pub const EBADF: Errno = Errno(9);
    /// `EAGAIN` (11).
    pub const EAGAIN: Errno = Errno(11);
    /// `ENOMEM` (12).
    pub const ENOMEM: Errno = Errno(12);
    /// `EACCES` (13).
    pub const EACCES: Errno = Errno(13);
    /// `EBUSY` (16).
    pub const EBUSY: Errno = Errno(16);
    /// `ENODEV` (19).
    pub const ENODEV: Errno = Errno(19);
    /// `EINVAL` (22).
    pub const EINVAL: Errno = Errno(22);
    /// `ENOTTY` (25).
    pub const ENOTTY: Errno = Errno(25);
    /// `ERANGE` (34).
    pub const ERANGE: Errno = Errno(34);
    /// `ENOSYS` (38).
    pub const ENOSYS: Errno = Errno(38);
    /// `EOPNOTSUPP` (95, same value as `ENOTSUPP` on Linux).
    pub const EOPNOTSUPP: Errno = Errno(95);
    /// `ENETDOWN` (100).
    pub const ENETDOWN: Errno = Errno(100);
    /// `ENETUNREACH` (101).
    pub const ENETUNREACH: Errno = Errno(101);
    /// `ECONNRESET` (104).
    pub const ECONNRESET: Errno = Errno(104);
    /// `ENOBUFS` (105).
    pub const ENOBUFS: Errno = Errno(105);
    /// `EISCONN` (106).
    pub const EISCONN: Errno = Errno(106);
    /// `ENOTCONN` (107).
    pub const ENOTCONN: Errno = Errno(107);
    /// `ETIMEDOUT` (110).
    pub const ETIMEDOUT: Errno = Errno(110);
    /// `ECONNREFUSED` (111).
    pub const ECONNREFUSED: Errno = Errno(111);
    /// `EHOSTUNREACH` (113).
    pub const EHOSTUNREACH: Errno = Errno(113);
    /// `EINPROGRESS` (115).
    pub const EINPROGRESS: Errno = Errno(115);

    /// Wrap a positive errno value.
    /// ```
    /// use linux_nfc::error::Errno;
    /// assert_eq!(Errno::from_raw(22), Errno::EINVAL);
    /// ```
    pub const fn from_raw(value: i32) -> Self {
        if value < 0 { Self(-value) } else { Self(value) }
    }

    /// Wrap a negative errno value as found in the `error` field of an
    /// ```
    /// use linux_nfc::error::Errno;
    /// assert_eq!(Errno::from_negative(-115), Errno::EINPROGRESS);
    /// ```
    /// `NLMSG_ERROR` message.
    pub const fn from_negative(value: i32) -> Self {
        if value < 0 { Self(-value) } else { Self(value) }
    }

    /// The positive errno value.
    /// ```
    /// use linux_nfc::error::Errno;
    /// assert_eq!(Errno::EBUSY.value(), 16);
    /// ```
    pub const fn value(self) -> i32 {
        self.0
    }

    /// The symbolic name for a known errno, or `None` for unknown values.
    /// ```
    /// use linux_nfc::error::Errno;
    /// assert_eq!(Errno::EAGAIN.name(), Some("EAGAIN"));
    /// ```
    pub const fn name(self) -> Option<&'static str> {
        Some(match self.0 {
            1 => "EPERM",
            2 => "ENOENT",
            4 => "EINTR",
            5 => "EIO",
            6 => "ENXIO",
            9 => "EBADF",
            11 => "EAGAIN",
            12 => "ENOMEM",
            13 => "EACCES",
            16 => "EBUSY",
            19 => "ENODEV",
            22 => "EINVAL",
            25 => "ENOTTY",
            34 => "ERANGE",
            38 => "ENOSYS",
            95 => "EOPNOTSUPP",
            100 => "ENETDOWN",
            101 => "ENETUNREACH",
            104 => "ECONNRESET",
            105 => "ENOBUFS",
            106 => "EISCONN",
            107 => "ENOTCONN",
            110 => "ETIMEDOUT",
            111 => "ECONNREFUSED",
            113 => "EHOSTUNREACH",
            115 => "EINPROGRESS",
            _ => return None,
        })
    }

    /// Whether this is `EAGAIN` (used to signal "no data right now").
    /// ```
    /// use linux_nfc::error::Errno;
    /// assert!(Errno::EAGAIN.is_again());
    /// ```
    pub const fn is_again(self) -> bool {
        self.0 == 11
    }
}

impl fmt::Display for Errno {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(name) => write!(f, "{name} ({})", self.0),
            None => write!(f, "errno {}", self.0),
        }
    }
}

/// The errno value of an [`io::Error`], if it carries one.
/// ```
/// use linux_nfc::error::errno_of;
/// use std::io;
/// let e = io::Error::from_raw_os_error(11); // EAGAIN
/// assert_eq!(errno_of(&e).map(|e| e.value()), Some(11));
/// ```
pub fn errno_of(err: &io::Error) -> Option<Errno> {
    err.raw_os_error().map(Errno::from_raw)
}

// ---------------------------------------------------------------------------
// NfcError — control plane
// ---------------------------------------------------------------------------

/// Errors from the generic netlink control plane ([`crate::Nfc`]).
#[derive(Debug)]
pub enum NfcError {
    /// A syscall (socket, send, recv, bind) failed.
    Io(io::Error),
    /// Malformed generic netlink data could not be parsed.
    Netlink(nl::Error),
    /// The kernel answered `NLMSG_ERROR` with a non-zero errno for the
    /// operation.
    Kernel {
        /// The errno carried by the kernel reply.
        errno: Errno,
        /// The operation that was rejected (e.g. `"start_poll"`).
        operation: &'static str,
    },
    /// `GETFAMILY("nfc")` did not return the NFC family (absent, or the
    /// reply was malformed).
    FamilyNotFound,
    /// The NFC family resolved, but its multicast groups do not include an
    /// `"events"` group, so event subscription is impossible.
    MulticastGroupNotFound,
    /// A synchronous `se_io` wait found no matching `NFC_CMD_SE_IO` reply
    /// before the caller abandoned the wait through the `try_` escape
    /// hatch.
    SeIoNoReply {
        /// The request sequence number that went unanswered.
        seq: u32,
    },
    /// `start_poll`/`start_poll_both` was called with an empty protocol
    /// mask; the kernel would reject it with `EINVAL`.
    NoProtocols,
    /// A reply was missing an attribute that is required to interpret it.
    MissingAttribute {
        /// The attribute that was required (e.g. `"NFC_ATTR_DEVICE_INDEX"`).
        name: &'static str,
    },
}

impl fmt::Display for NfcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "NFC control plane: {e}"),
            Self::Netlink(e) => write!(f, "NFC control plane: {e}"),
            Self::Kernel { errno, operation } => {
                write!(f, "NFC control plane: kernel rejected {operation}: {errno}")
            }
            Self::FamilyNotFound => {
                write!(
                    f,
                    "NFC control plane: generic netlink family \"nfc\" not found"
                )
            }
            Self::MulticastGroupNotFound => {
                write!(
                    f,
                    "NFC control plane: \"events\" multicast group not found in family"
                )
            }
            Self::SeIoNoReply { seq } => {
                write!(f, "NFC control plane: no SE_IO reply for sequence {seq}")
            }
            Self::NoProtocols => {
                write!(
                    f,
                    "NFC control plane: start_poll requires at least one protocol"
                )
            }
            Self::MissingAttribute { name } => {
                write!(
                    f,
                    "NFC control plane: required attribute {name} missing in reply"
                )
            }
        }
    }
}

impl StdError for NfcError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Netlink(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for NfcError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<nl::Error> for NfcError {
    fn from(e: nl::Error) -> Self {
        Self::Netlink(e)
    }
}

/// Convenience result alias for the control plane.
pub type NfcResult<T> = Result<T, NfcError>;

// ---------------------------------------------------------------------------
// NciError — data plane
// ---------------------------------------------------------------------------

/// Errors from the AF_NFC raw-socket NCI data plane ([`crate::NciSocket`]).
#[derive(Debug)]
pub enum NciError {
    /// A syscall (socket, bind, connect, send, recv) failed.
    Io(io::Error),
    /// NCI encode/decode failed.
    Nci(nci::Error),
    /// A received frame was shorter than the 3-byte NCI header.
    InvalidNciHeader {
        /// Bytes actually received.
        len: usize,
    },
    /// A received frame was shorter than the 1-byte NFC header
    /// (`NFC_HEADER_SIZE`) that SOCK_SEQPACKET data-exchange responses carry.
    NfcHeaderTooShort {
        /// Bytes actually received.
        len: usize,
    },
    /// A received frame was shorter than the 2-byte pseudo-header.
    PseudoHeaderTooShort {
        /// Bytes actually received.
        len: usize,
    },
    /// `recv_nci` was called on a frame whose payload type is not NCI.
    NotNciPayload {
        /// The raw payload type from the pseudo-header.
        payload_type: u8,
    },
    /// The raw socket received a frame with an unrecognized payload type.
    UnknownPayloadType {
        /// The raw payload type from the pseudo-header.
        payload_type: u8,
    },
    /// `send` was called before `connect` (the kernel requires
    /// `SS_CONNECTED`).
    NotConnected,
}

impl fmt::Display for NciError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "NCI raw socket: {e}"),
            Self::Nci(e) => write!(f, "NCI raw socket: {e}"),
            Self::InvalidNciHeader { len } => {
                write!(
                    f,
                    "NCI raw socket: frame too short for NCI header: {len} bytes"
                )
            }
            Self::NfcHeaderTooShort { len } => {
                write!(
                    f,
                    "NCI raw socket: frame shorter than 1-byte NFC header: {len} bytes"
                )
            }
            Self::PseudoHeaderTooShort { len } => {
                write!(
                    f,
                    "NCI raw socket: frame shorter than 2-byte pseudo-header: {len} bytes"
                )
            }
            Self::NotNciPayload { payload_type } => {
                write!(
                    f,
                    "NCI raw socket: frame payload type {payload_type} is not NCI"
                )
            }
            Self::UnknownPayloadType { payload_type } => {
                write!(f, "NCI raw socket: unknown payload type {payload_type}")
            }
            Self::NotConnected => {
                write!(f, "NCI raw socket: send requires connect() first")
            }
        }
    }
}

impl StdError for NciError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Nci(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for NciError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<nci::Error> for NciError {
    fn from(e: nci::Error) -> Self {
        Self::Nci(e)
    }
}

/// Convenience result alias for the data plane.
pub type NciResult<T> = Result<T, NciError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errno_from_negative_and_raw() {
        assert_eq!(Errno::from_negative(-1), Errno::EPERM);
        assert_eq!(Errno::from_negative(-22), Errno::EINVAL);
        assert_eq!(Errno::from_negative(-115), Errno::EINPROGRESS);
        assert_eq!(Errno::from_raw(1), Errno::EPERM);
        // unknown values are preserved
        let e = Errno::from_negative(-1234);
        assert_eq!(e.value(), 1234);
        assert_eq!(e.name(), None);
    }

    #[test]
    fn errno_display() {
        assert_eq!(Errno::EPERM.to_string(), "EPERM (1)");
        assert_eq!(Errno::from_negative(-1234).to_string(), "errno 1234");
    }

    #[test]
    fn from_io_sources() {
        let e = io::Error::from_raw_os_error(11);
        assert_eq!(errno_of(&e), Some(Errno::EAGAIN));
        assert!(Errno::EAGAIN.is_again());
        assert!(!Errno::EINVAL.is_again());
    }

    #[test]
    fn source_chain() {
        let e = NfcError::Netlink(nl::Error::NotNested);
        let src = StdError::source(&e).unwrap();
        assert_eq!(src.to_string(), "netlink: expected nested attribute");

        let e = NciError::Nci(nci::Error::PayloadTooLong { len: 300 });
        let src = StdError::source(&e).unwrap();
        assert_eq!(
            src.to_string(),
            "NCI: payload of 300 bytes exceeds NCI_MAX_PAYLOAD_SIZE (255)"
        );
    }

    #[test]
    fn kernel_error_display() {
        let e = NfcError::Kernel {
            errno: Errno::EBUSY,
            operation: "start_poll",
        };
        assert_eq!(
            e.to_string(),
            "NFC control plane: kernel rejected start_poll: EBUSY (16)"
        );
    }
}
