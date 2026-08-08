//! AF_NFC raw-socket NCI data plane.
//!
//! [`NciSocket`] wraps `socket(AF_NFC, SOCK_SEQPACKET,
//! NFC_SOCKPROTO_RAW)` for NCI controllers: `connect` pins a device, target
//! and protocol, enters `SS_CONNECTED` (required before `send`), and RX
//! frames carry a 1-byte NFC header (`NFC_HEADER_SIZE` = 1, value `0x00`)
//! followed by the NCI data payload — verified against the real kernel
//! (`rawsock_data_exchange_complete` pushes `NFC_HEADER_SIZE` and zeroes
//! it). [`NciSocket::recv`] strips that header and returns the NCI bytes in
//! a [`RawFrame`] with `device_index = DEVICE_INDEX_NONE` (the SOCK_SEQPACKET
//! frame does not carry a device index).
//!
//! The 2-byte pseudo-header (`NFC_RAW_HEADER_SIZE` = 2) that some kernel
//! docs describe is only delivered to `SOCK_RAW` *sniffer* sockets
//! (`nfc_send_to_raw_sock` walks the `nfc_rawsockets` list, which
//! `rawsock_create` populates only for `sock->type == SOCK_RAW`). It is
//! parsed by [`crate::rawsock::parse_pseudo_header`] for that mode; a SOCK_SEQPACKET data
//! socket never receives it.
//!
//! TX has no header: the bytes are a pure NCI message, wrapped by the kernel
//! into an NCI DATA frame on the static RF connection. The transport is
//! injectable ([`crate::rawsock::RawSocketTransport`]) so success and error paths are
//! testable without a real kernel.

use std::fmt;
use std::io;
use std::os::fd::BorrowedFd;
#[cfg(feature = "std")]
use std::os::fd::{AsFd, AsRawFd, FromRawFd};

use crate::error::{NciError, NciResult};
use crate::nci::NciMessage;

// ---------------------------------------------------------------------------
// Constants (from /usr/include/linux/nfc.h)
// ---------------------------------------------------------------------------

/// `AF_NFC` = 39.
pub const AF_NFC: i32 = 39;
/// `NFC_SOCKPROTO_RAW` = 0.
pub const NFC_SOCKPROTO_RAW: i32 = 0;
/// `NFC_HEADER_SIZE` = 1 — the 1-byte header the kernel prepends to
/// data-exchange responses delivered to a SOCK_SEQPACKET raw socket
/// (`rawsock_data_exchange_complete` pushes `NFC_HEADER_SIZE` and zeroes
/// it). Not the 2-byte `NFC_RAW_HEADER_SIZE` pseudo-header, which only
/// reaches SOCK_RAW sniffers.
pub const NFC_HEADER_SIZE: usize = 1;

/// `NFC_RAW_HEADER_SIZE` = 2 — the 2-byte pseudo-header delivered to
/// `SOCK_RAW` sniffer sockets (`nfc_send_to_raw_sock`).
pub const NFC_RAW_HEADER_SIZE: usize = 2;

/// `NFC_DIRECTION_RX` = 0x00.
pub const NFC_DIRECTION_RX: u8 = 0x00;
/// `NFC_DIRECTION_TX` = 0x01.
pub const NFC_DIRECTION_TX: u8 = 0x01;

/// `RAW_PAYLOAD_LLCP` = 0.
pub const RAW_PAYLOAD_LLCP: u8 = 0;
/// `RAW_PAYLOAD_NCI` = 1.
pub const RAW_PAYLOAD_NCI: u8 = 1;
/// `RAW_PAYLOAD_HCI` = 2.
pub const RAW_PAYLOAD_HCI: u8 = 2;
/// `RAW_PAYLOAD_DIGITAL` = 3.
pub const RAW_PAYLOAD_DIGITAL: u8 = 3;
/// `RAW_PAYLOAD_PROPRIETARY` = 4.
pub const RAW_PAYLOAD_PROPRIETARY: u8 = 4;

/// Device index 0xff means "no device".
pub const DEVICE_INDEX_NONE: u8 = 0xff;

// ---------------------------------------------------------------------------
// Pseudo-header
// ---------------------------------------------------------------------------

/// Direction of a raw-socket frame (`NFC_DIRECTION_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RxTx {
    /// `NFC_DIRECTION_RX` — the adapter received the frame.
    Rx,
    /// `NFC_DIRECTION_TX` — the adapter transmitted the frame.
    Tx,
}

impl RxTx {
    /// The 1-bit code (bit 0 of the flags byte).
    /// ```
    /// use linux_nfc::rawsock::RxTx;
    /// assert_eq!(RxTx::Tx.code(), 1);
    /// ```
    pub const fn code(self) -> u8 {
        match self {
            Self::Rx => NFC_DIRECTION_RX,
            Self::Tx => NFC_DIRECTION_TX,
        }
    }

    /// Decode the 1-bit code.
    /// ```
    /// use linux_nfc::rawsock::RxTx;
    /// assert_eq!(RxTx::from_code(1), RxTx::Tx);
    /// ```
    pub const fn from_code(code: u8) -> Self {
        if code & 0x01 == NFC_DIRECTION_TX {
            Self::Tx
        } else {
            Self::Rx
        }
    }
}

/// Payload type of a raw-socket frame (`RAW_PAYLOAD_*`).
///
/// Unknown values (5–7) degrade to [`PayloadType::Unknown`] and are
/// preserved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadType {
    /// `RAW_PAYLOAD_LLCP` = 0.
    Llcp,
    /// `RAW_PAYLOAD_NCI` = 1.
    Nci,
    /// `RAW_PAYLOAD_HCI` = 2.
    Hci,
    /// `RAW_PAYLOAD_DIGITAL` = 3.
    Digital,
    /// `RAW_PAYLOAD_PROPRIETARY` = 4.
    Proprietary,
    /// Unknown value, preserved raw.
    Unknown(u8),
}

impl PayloadType {
    /// The 3-bit code (bits 1–3 of the flags byte).
    /// ```
    /// use linux_nfc::rawsock::PayloadType;
    /// assert_eq!(PayloadType::Nci.code(), 1);
    /// ```
    pub const fn code(self) -> u8 {
        match self {
            Self::Llcp => RAW_PAYLOAD_LLCP,
            Self::Nci => RAW_PAYLOAD_NCI,
            Self::Hci => RAW_PAYLOAD_HCI,
            Self::Digital => RAW_PAYLOAD_DIGITAL,
            Self::Proprietary => RAW_PAYLOAD_PROPRIETARY,
            Self::Unknown(v) => v,
        }
    }

    /// Decode the 3-bit code; unknown values map to `Unknown`.
    /// ```
    /// use linux_nfc::rawsock::PayloadType;
    /// assert_eq!(PayloadType::from_code(4), PayloadType::Proprietary);
    /// ```
    pub const fn from_code(code: u8) -> Self {
        match code & 0x07 {
            RAW_PAYLOAD_LLCP => Self::Llcp,
            RAW_PAYLOAD_NCI => Self::Nci,
            RAW_PAYLOAD_HCI => Self::Hci,
            RAW_PAYLOAD_DIGITAL => Self::Digital,
            RAW_PAYLOAD_PROPRIETARY => Self::Proprietary,
            other => Self::Unknown(other),
        }
    }
}

/// A parsed raw-socket frame.
///
/// For a SOCK_SEQPACKET data socket ([`NciSocket::recv`]) this is the NCI
/// payload after the 1-byte NFC header, with the implied
/// `device_index = DEVICE_INDEX_NONE` / `Rx` / `Nci`. For a SOCK_RAW
/// sniffer ([`parse_pseudo_header`]) the fields come from the 2-byte
/// pseudo-header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFrame {
    /// Device index from `data[0]` (`0xff` = no device).
    pub device_index: u8,
    /// Direction (bit 0 of `data[1]`).
    pub direction: RxTx,
    /// Payload type (bits 1–3 of `data[1]`).
    pub payload_type: PayloadType,
    /// Frame payload after the pseudo-header.
    pub data: Vec<u8>,
}

impl fmt::Display for RawFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "raw frame dev={:#04x} dir={} type={} len={}",
            self.device_index,
            match self.direction {
                RxTx::Rx => "RX",
                RxTx::Tx => "TX",
            },
            self.payload_type.code(),
            self.data.len()
        )
    }
}

/// Encode the flags byte of a pseudo-header.
/// ```
/// use linux_nfc::rawsock::{flags_byte, PayloadType, RxTx};
/// // direction in bit 0, payload type in bits 1-3
/// assert_eq!(flags_byte(RxTx::Rx, PayloadType::Nci, 0), 0x02);
/// assert_eq!(flags_byte(RxTx::Tx, PayloadType::Llcp, 0), 0x01);
/// ```
pub fn flags_byte(direction: RxTx, payload_type: PayloadType, reserved: u8) -> u8 {
    (direction.code() & 0x01) | ((payload_type.code() & 0x07) << 1) | (reserved & 0xf0)
}

/// Encode a 2-byte pseudo-header (primarily for tests and tooling).
/// ```
/// use linux_nfc::rawsock::{pseudo_header, PayloadType, RxTx};
/// assert_eq!(pseudo_header(0x42, RxTx::Rx, PayloadType::Nci), [0x42, 0x02]);
/// ```
pub fn pseudo_header(device_index: u8, direction: RxTx, payload_type: PayloadType) -> [u8; 2] {
    [device_index, flags_byte(direction, payload_type, 0)]
}

/// Parse a raw-socket frame: 2-byte pseudo-header + payload.
///
/// ```
/// use linux_nfc::rawsock::{parse_pseudo_header, PayloadType, RxTx};
///
/// // device 0x42, direction RX, payload type NCI, then the NCI bytes
/// let frame = parse_pseudo_header(&[0x42, 0x02, 0x20, 0x00, 0x01, 0x01]).unwrap();
/// assert_eq!(frame.device_index, 0x42);
/// assert_eq!(frame.direction, RxTx::Rx);
/// assert_eq!(frame.payload_type, PayloadType::Nci);
/// assert_eq!(frame.data, [0x20, 0x00, 0x01, 0x01]);
/// ```
pub fn parse_pseudo_header(bytes: &[u8]) -> Result<RawFrame, NciError> {
    if bytes.len() < NFC_RAW_HEADER_SIZE {
        return Err(NciError::PseudoHeaderTooShort { len: bytes.len() });
    }
    let device_index = bytes[0];
    let flags = bytes[1];
    Ok(RawFrame {
        device_index,
        direction: RxTx::from_code(flags & 0x01),
        payload_type: PayloadType::from_code((flags >> 1) & 0x07),
        data: bytes[NFC_RAW_HEADER_SIZE..].to_vec(),
    })
}

// ---------------------------------------------------------------------------
// Transport
// ---------------------------------------------------------------------------

/// The send/receive/connect boundary of the AF_NFC data plane.
///
/// Implemented by [`crate::rawsock::RawSocket`] for real kernels and by test doubles.
pub trait RawSocketTransport {
    /// Send raw bytes (a pure NCI message — no pseudo-header on TX).
    /// ```
    /// use std::io;
    /// use linux_nfc::rawsock::RawSocketTransport;
    /// struct M;
    /// impl RawSocketTransport for M {
    ///     fn send(&mut self, d: &[u8]) -> io::Result<()> { assert_eq!(d, b"nci"); Ok(()) }
    ///     fn recv(&mut self, _b: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn connect(&mut self) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut m = M;
    /// m.send(b"nci").unwrap();
    /// ```
    fn send(&mut self, data: &[u8]) -> io::Result<()>;
    /// Receive one frame (blocking).
    /// ```
    /// use std::io;
    /// use linux_nfc::rawsock::RawSocketTransport;
    /// struct M;
    /// impl RawSocketTransport for M {
    ///     fn send(&mut self, d: &[u8]) -> io::Result<()> { assert_eq!(d, b"nci"); Ok(()) }
    ///     fn recv(&mut self, _b: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn connect(&mut self) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut m = M;
    /// let mut buf = [0u8; 64];
    /// let _ = m.recv(&mut buf).unwrap();
    /// ```
    fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize>;
    /// `connect()` the socket (`SS_CONNECTED`, required before send).
    /// ```
    /// use std::io;
    /// use linux_nfc::rawsock::RawSocketTransport;
    /// struct M;
    /// impl RawSocketTransport for M {
    ///     fn send(&mut self, d: &[u8]) -> io::Result<()> { assert_eq!(d, b"nci"); Ok(()) }
    ///     fn recv(&mut self, _b: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn connect(&mut self) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut m = M;
    /// m.connect().unwrap();
    /// ```
    fn connect(&mut self) -> io::Result<()>;
    /// Borrow the underlying fd, if this transport has one (escape hatch).
    /// ```
    /// use linux_nfc::rawsock::RawSocketTransport;
    /// struct M;
    /// impl RawSocketTransport for M {
    ///     fn send(&mut self, _d: &[u8]) -> std::io::Result<()> { Ok(()) }
    ///     fn recv(&mut self, _b: &mut [u8]) -> std::io::Result<usize> { Ok(0) }
    ///     fn connect(&mut self) -> std::io::Result<()> { Ok(()) }
    /// }
    /// let m = M;
    /// assert!(m.as_fd().is_none());
    /// ```
    fn as_fd(&self) -> Option<BorrowedFd<'_>> {
        None
    }
}

/// The real `AF_NFC` raw socket (feature `std`).
#[cfg(feature = "std")]
#[derive(Debug)]
pub struct RawSocket {
    fd: std::os::fd::OwnedFd,
    addr: [u8; 16],
}

#[cfg(feature = "std")]
impl RawSocket {
    /// Open `socket(AF_NFC, SOCK_SEQPACKET, NFC_SOCKPROTO_RAW)` and remember a
    /// `sockaddr_nfc{dev, target, protocol}` for `connect_sock`.
    ///
    /// AF_NFC raw sockets have **no `bind` implementation** (the kernel
    /// answers `EOPNOTSUPP`); the device/target association is established by
    /// `connect()` with a `sockaddr_nfc` (`rawsock.c`:
    /// `nfc_raw_sock_connect` -> `nfc_activate_target`), which must be done
    /// *after* the target exists (e.g. after a poll found it).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::rawsock::RawSocket;
    /// // Requires an NFC device and an activated target (real kernel).
    /// let sock = RawSocket::open(0, 0, 1).expect("open AF_NFC raw socket");
    /// sock.connect_sock().expect("connect to the device/target");
    /// # }
    /// ```
    pub fn open(dev: u32, target: u32, protocol: u32) -> io::Result<Self> {
        // SAFETY: socket with a correct address family; the fd is owned.
        let raw = unsafe {
            libc::socket(
                AF_NFC,
                libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
                NFC_SOCKPROTO_RAW,
            )
        };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: from_raw_fd takes ownership.
        let fd = unsafe { std::os::fd::OwnedFd::from_raw_fd(raw) };
        let addr = sockaddr_nfc(dev, target, protocol);
        Ok(Self { fd, addr })
    }

    /// Access the raw fd (escape hatch).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::rawsock::RawSocket;
    /// use std::os::fd::AsRawFd;
    /// let sock = RawSocket::open(0, 0, 1).expect("open AF_NFC raw socket");
    /// assert!(sock.as_fd().as_raw_fd() >= 0);
    /// # }
    /// ```
    pub fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }

    /// `connect()` the socket.
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::rawsock::RawSocket;
    /// let sock = RawSocket::open(0, 0, 1).expect("open AF_NFC raw socket");
    /// sock.connect_sock().expect("connect");
    /// # }
    /// ```
    pub fn connect_sock(&self) -> io::Result<()> {
        // SAFETY: connect with the stored sockaddr_nfc{dev, target, protocol}.
        let ret = unsafe {
            libc::connect(
                self.fd.as_raw_fd(),
                self.addr.as_ptr().cast(),
                std::mem::size_of_val(&self.addr) as libc::socklen_t,
            )
        };
        if ret < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

/// Build a `sockaddr_nfc` byte layout (native order, as the kernel expects).
///
/// `struct sockaddr_nfc { __kernel_sa_family_t sa_family; __u32 dev_idx;
/// __u32 target_idx; __u32 nfc_protocol; }` — the `__u32` fields are aligned
/// to 4, so there are **2 padding bytes after `sa_family`**: dev_idx lives at
/// offset 4, target_idx at 8, nfc_protocol at 12 (verified against
/// `/usr/include/linux/nfc.h`; writing the fields at offsets 2/6/10 shifts
/// every field by 2 and the kernel misreads them).
#[cfg(feature = "std")]
fn sockaddr_nfc(dev: u32, target: u32, protocol: u32) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[0..2].copy_from_slice(&(AF_NFC as u16).to_ne_bytes());
    b[4..8].copy_from_slice(&dev.to_ne_bytes());
    b[8..12].copy_from_slice(&target.to_ne_bytes());
    b[12..16].copy_from_slice(&protocol.to_ne_bytes());
    b
}

#[cfg(feature = "std")]
impl RawSocketTransport for RawSocket {
    fn send(&mut self, data: &[u8]) -> io::Result<()> {
        // SAFETY: send on a connected socket with a live buffer.
        let ret = unsafe { libc::send(self.fd.as_raw_fd(), data.as_ptr().cast(), data.len(), 0) };
        if ret < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            // SAFETY: recv into a live buffer with its length.
            let ret =
                unsafe { libc::recv(self.fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) };
            if ret < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(err);
            }
            return Ok(ret as usize);
        }
    }

    fn connect(&mut self) -> io::Result<()> {
        self.connect_sock()
    }

    fn as_fd(&self) -> Option<BorrowedFd<'_>> {
        Some(self.fd.as_fd())
    }
}

#[cfg(feature = "std")]
impl std::os::fd::AsFd for RawSocket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

// ---------------------------------------------------------------------------
// NciSocket
// ---------------------------------------------------------------------------

/// RAII AF_NFC raw-socket client for NCI data.
///
/// - [`NciSocket::send`] encodes an [`NciMessage`] to pure NCI bytes (no
///   pseudo-header on TX);
/// - [`NciSocket::recv`] parses the 2-byte RX pseudo-header into a
///   [`RawFrame`];
/// - [`NciSocket::recv_nci`] additionally requires `payload_type == NCI`
///   and decodes the NCI header;
/// - [`NciSocket::send_bytes`] / [`NciSocket::as_fd`] are raw escape
///   hatches.
///
/// `connect` is required before `send` (the kernel requires
/// `SS_CONNECTED`); `send` before `connect` fails with
/// [`NciError::NotConnected`].
pub struct NciSocket {
    transport: Box<dyn RawSocketTransport>,
    connected: bool,
}

impl NciSocket {
    /// Open a real AF_NFC raw socket bound to a device/target/protocol
    /// (feature `std`).
    ///
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::rawsock::NciSocket;
    ///
    /// // Requires an activated NCI target on device 0 (real kernel).
    /// let mut sock = NciSocket::open(0, 0, 1).expect("open raw socket");
    /// sock.connect().expect("connect");
    /// # }
    /// ```
    #[cfg(feature = "std")]
    pub fn open(dev: u32, target: u32, protocol: u32) -> NciResult<Self> {
        let sock = RawSocket::open(dev, target, protocol)?;
        Ok(Self::with_transport(Box::new(sock)))
    }

    /// Construct over an injected transport (test injection point).
    ///
    /// ```
    /// use linux_nfc::rawsock::{NciSocket, RawSocketTransport};
    /// use linux_nfc::nci::NciMessage;
    /// use std::io;
    ///
    /// struct Echo { sent: Vec<u8> }
    /// impl RawSocketTransport for Echo {
    ///     fn send(&mut self, data: &[u8]) -> io::Result<()> { self.sent = data.to_vec(); Ok(()) }
    ///     fn recv(&mut self, _buf: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn connect(&mut self) -> io::Result<()> { Ok(()) }
    /// }
    ///
    /// let mut sock = NciSocket::with_transport(Box::new(Echo { sent: vec![] }));
    /// sock.connect().unwrap();
    /// let msg = NciMessage::decode(&[0x20, 0x01, 0x00]).unwrap();
    /// sock.send(&msg).unwrap();
    /// ```
    pub fn with_transport(transport: Box<dyn RawSocketTransport>) -> Self {
        Self {
            transport,
            connected: false,
        }
    }

    /// Whether `connect` has been called successfully.
    /// ```
    /// use linux_nfc::rawsock::{NciSocket, RawSocketTransport};
    /// use linux_nfc::nci::NciMessage;
    /// use std::io;
    /// struct Mock { inbound: Vec<u8> }
    /// impl RawSocketTransport for Mock {
    ///     fn send(&mut self, _d: &[u8]) -> io::Result<()> { Ok(()) }
    ///     fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
    ///         let n = self.inbound.len().min(buf.len());
    ///         buf[..n].copy_from_slice(&self.inbound[..n]);
    ///         Ok(n)
    ///     }
    ///     fn connect(&mut self) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut sock = NciSocket::with_transport(Box::new(Mock { inbound: vec![] }));
    /// assert!(!sock.is_connected());
    /// sock.connect().unwrap();
    /// assert!(sock.is_connected());
    /// ```
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// `connect()` the socket, entering `SS_CONNECTED` (required before
    /// ```
    /// use linux_nfc::rawsock::{NciSocket, RawSocketTransport};
    /// use linux_nfc::nci::NciMessage;
    /// use std::io;
    /// struct Mock { inbound: Vec<u8> }
    /// impl RawSocketTransport for Mock {
    ///     fn send(&mut self, _d: &[u8]) -> io::Result<()> { Ok(()) }
    ///     fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
    ///         let n = self.inbound.len().min(buf.len());
    ///         buf[..n].copy_from_slice(&self.inbound[..n]);
    ///         Ok(n)
    ///     }
    ///     fn connect(&mut self) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut sock = NciSocket::with_transport(Box::new(Mock { inbound: vec![] }));
    /// sock.connect().unwrap();
    /// assert!(sock.is_connected());
    /// ```
    /// `send`).
    pub fn connect(&mut self) -> NciResult<()> {
        self.transport.connect()?;
        self.connected = true;
        Ok(())
    }

    /// Send an NCI message as pure NCI bytes (no pseudo-header).
    /// ```
    /// use linux_nfc::rawsock::{NciSocket, RawSocketTransport};
    /// use linux_nfc::nci::NciMessage;
    /// use std::io;
    /// struct Mock { inbound: Vec<u8> }
    /// impl RawSocketTransport for Mock {
    ///     fn send(&mut self, _d: &[u8]) -> io::Result<()> { Ok(()) }
    ///     fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
    ///         let n = self.inbound.len().min(buf.len());
    ///         buf[..n].copy_from_slice(&self.inbound[..n]);
    ///         Ok(n)
    ///     }
    ///     fn connect(&mut self) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut sock = NciSocket::with_transport(Box::new(Mock { inbound: vec![] }));
    /// sock.connect().unwrap();
    /// sock.send(&NciMessage::decode(&[0x20, 0x01, 0x00]).unwrap()).unwrap();
    /// ```
    pub fn send(&mut self, nci: &NciMessage) -> NciResult<()> {
        let bytes = nci.encode()?;
        self.send_bytes(&bytes)
    }

    /// Send raw NCI bytes (escape hatch; no pseudo-header).
    /// ```
    /// use linux_nfc::rawsock::{NciSocket, RawSocketTransport};
    /// use linux_nfc::nci::NciMessage;
    /// use std::io;
    /// struct Mock { inbound: Vec<u8> }
    /// impl RawSocketTransport for Mock {
    ///     fn send(&mut self, _d: &[u8]) -> io::Result<()> { Ok(()) }
    ///     fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
    ///         let n = self.inbound.len().min(buf.len());
    ///         buf[..n].copy_from_slice(&self.inbound[..n]);
    ///         Ok(n)
    ///     }
    ///     fn connect(&mut self) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut sock = NciSocket::with_transport(Box::new(Mock { inbound: vec![] }));
    /// sock.connect().unwrap();
    /// sock.send_bytes(&[0x20, 0x01, 0x00]).unwrap();
    /// ```
    pub fn send_bytes(&mut self, bytes: &[u8]) -> NciResult<()> {
        if !self.connected {
            return Err(NciError::NotConnected);
        }
        self.transport.send(bytes)?;
        Ok(())
    }

    /// Receive one data-exchange response, stripping the kernel's 1-byte
    /// NFC header (`NFC_HEADER_SIZE`, value `0x00`) that
    /// `rawsock_data_exchange_complete` prepends to SOCK_SEQPACKET frames.
    /// The returned [`RawFrame`] carries the NCI payload in `data`;
    /// `device_index` is [`DEVICE_INDEX_NONE`] because the SOCK_SEQPACKET
    /// frame does not carry one, and `direction`/`payload_type` are the
    /// implied `Rx`/`Nci` of the data-exchange path.
    ///
    /// (The 2-byte pseudo-header from `nfc_send_to_raw_sock` only reaches
    /// SOCK_RAW sniffers; parse it with [`parse_pseudo_header`] instead.)
    /// ```
    /// use linux_nfc::rawsock::{NciSocket, RawSocketTransport};
    /// use linux_nfc::nci::NciMessage;
    /// use std::io;
    /// struct Mock { inbound: Vec<u8> }
    /// impl RawSocketTransport for Mock {
    ///     fn send(&mut self, _d: &[u8]) -> io::Result<()> { Ok(()) }
    ///     fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
    ///         let n = self.inbound.len().min(buf.len());
    ///         buf[..n].copy_from_slice(&self.inbound[..n]);
    ///         Ok(n)
    ///     }
    ///     fn connect(&mut self) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut sock = NciSocket::with_transport(Box::new(Mock {
    ///     inbound: vec![0x00, 0x20, 0x01, 0x00], // NFC header + CORE_INIT
    /// }));
    /// let frame = sock.recv().unwrap();
    /// assert_eq!(frame.device_index, linux_nfc::rawsock::DEVICE_INDEX_NONE);
    /// assert_eq!(frame.payload_type, linux_nfc::rawsock::PayloadType::Nci);
    /// assert_eq!(frame.data, [0x20, 0x01, 0x00]);
    /// ```
    pub fn recv(&mut self) -> NciResult<RawFrame> {
        let mut buf = vec![0u8; 1 << 16];
        let n = self.transport.recv(&mut buf)?;
        let bytes = &buf[..n];
        if bytes.len() < NFC_HEADER_SIZE {
            return Err(NciError::NfcHeaderTooShort { len: bytes.len() });
        }
        Ok(RawFrame {
            device_index: DEVICE_INDEX_NONE,
            direction: RxTx::Rx,
            payload_type: PayloadType::Nci,
            data: bytes[NFC_HEADER_SIZE..].to_vec(),
        })
    }

    /// Receive one data-exchange response and decode it as an NCI message.
    ///
    /// The SOCK_SEQPACKET data-exchange path always delivers NCI payload
    /// (the 1-byte NFC header is stripped by [`NciSocket::recv`]), so this
    /// only fails when the bytes are not a valid NCI message.
    /// ```
    /// use linux_nfc::rawsock::{NciSocket, RawSocketTransport};
    /// use linux_nfc::nci::NciMessage;
    /// use std::io;
    /// struct Mock { inbound: Vec<u8> }
    /// impl RawSocketTransport for Mock {
    ///     fn send(&mut self, _d: &[u8]) -> io::Result<()> { Ok(()) }
    ///     fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
    ///         let n = self.inbound.len().min(buf.len());
    ///         buf[..n].copy_from_slice(&self.inbound[..n]);
    ///         Ok(n)
    ///     }
    ///     fn connect(&mut self) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut sock = NciSocket::with_transport(Box::new(Mock {
    ///     inbound: vec![0x00, 0x20, 0x01, 0x00], // NFC header + CORE_INIT
    /// }));
    /// let msg = sock.recv_nci().unwrap();
    /// assert_eq!(msg.oid, 0x01);
    /// ```
    pub fn recv_nci(&mut self) -> NciResult<NciMessage> {
        let frame = self.recv()?;
        NciMessage::decode(&frame.data).map_err(NciError::Nci)
    }

    /// Borrow the underlying socket fd, when the transport has one (escape
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::rawsock::NciSocket;
    /// use std::os::fd::AsRawFd;
    /// let sock = NciSocket::open(0, 0, 1).expect("open raw socket");
    /// if let Some(fd) = sock.as_fd() {
    ///     println!("fd {}", fd.as_raw_fd());
    /// }
    /// # }
    /// ```
    /// hatch).
    pub fn as_fd(&self) -> Option<BorrowedFd<'_>> {
        self.transport.as_fd()
    }
}

impl std::fmt::Debug for NciSocket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NciSocket")
            .field("connected", &self.connected)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    // P0 fixture bytes, shared verbatim with the integration tests. Each
    // fixture file is its own module (they define overlapping items).
    #[allow(dead_code)]
    mod fraw {
        include!("../tests/common/fixtures/raw.rs");
    }
    #[allow(dead_code)]
    mod fnci {
        include!("../tests/common/fixtures/nci.rs");
    }

    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use super::*;
    use fraw as fx;

    /// Shared state of a mock raw-socket transport.
    #[derive(Default)]
    struct MockRawState {
        sent: Rc<RefCell<Vec<Vec<u8>>>>,
        inbound: Rc<RefCell<VecDeque<Vec<u8>>>>,
        connect_calls: Rc<RefCell<usize>>,
    }

    struct MockRawTransport {
        state: MockRawState,
    }

    impl MockRawTransport {
        fn new() -> (Self, MockRawState) {
            let state = MockRawState::default();
            let transport = MockRawTransport {
                state: MockRawState {
                    sent: Rc::clone(&state.sent),
                    inbound: Rc::clone(&state.inbound),
                    connect_calls: Rc::clone(&state.connect_calls),
                },
            };
            (transport, state)
        }
    }

    impl MockRawState {
        fn script(&self, frames: Vec<Vec<u8>>) {
            self.inbound.borrow_mut().extend(frames);
        }
        fn sent(&self) -> Vec<Vec<u8>> {
            self.sent.borrow().clone()
        }
        fn connects(&self) -> usize {
            *self.connect_calls.borrow()
        }
    }

    impl RawSocketTransport for MockRawTransport {
        fn send(&mut self, data: &[u8]) -> io::Result<()> {
            self.state.sent.borrow_mut().push(data.to_vec());
            Ok(())
        }
        fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match self.state.inbound.borrow_mut().pop_front() {
                Some(d) => {
                    let n = d.len().min(buf.len());
                    buf[..n].copy_from_slice(&d[..n]);
                    Ok(n)
                }
                None => Err(io::Error::from(io::ErrorKind::WouldBlock)),
            }
        }
        fn connect(&mut self) -> io::Result<()> {
            *self.state.connect_calls.borrow_mut() += 1;
            Ok(())
        }
    }

    #[test]
    fn send_before_connect_is_explicit_error() {
        let (transport, _state) = MockRawTransport::new();
        let mut sock = NciSocket::with_transport(Box::new(transport));
        assert!(!sock.is_connected());
        let msg = NciMessage {
            msg_type: crate::nci::NciMsgType::Command,
            pbf: crate::nci::Pbf::Last,
            gid: crate::nci::GID_CORE,
            oid: 0,
            payload: vec![],
        };
        assert!(matches!(sock.send(&msg), Err(NciError::NotConnected)));
        assert!(matches!(
            sock.send_bytes(&[0x20]),
            Err(NciError::NotConnected)
        ));
    }

    #[test]
    fn send_after_connect_captures_encoded_bytes_no_pseudo_header() {
        let (transport, state) = MockRawTransport::new();
        let mut sock = NciSocket::with_transport(Box::new(transport));
        sock.connect().unwrap();
        assert!(sock.is_connected());
        assert_eq!(state.connects(), 1);
        let msg = crate::nci::NciMessage::decode(&fnci::core_reset_cmd()).unwrap();
        sock.send(&msg).unwrap();
        // TX bytes = encode result, no pseudo-header
        assert_eq!(state.sent(), vec![fnci::core_reset_cmd()]);
    }

    #[test]
    fn recv_strips_nfc_header_and_returns_nci_payload() {
        let (transport, state) = MockRawTransport::new();
        let mut sock = NciSocket::with_transport(Box::new(transport));
        // SOCK_SEQPACKET data-exchange response: 1-byte NFC header (0x00)
        // + NCI payload (verified against the real kernel on 2026-08-08).
        let mut frame = vec![0x00];
        frame.extend_from_slice(&fnci::core_reset_cmd());
        state.script(vec![frame]);
        let got = sock.recv().unwrap();
        assert_eq!(got.device_index, DEVICE_INDEX_NONE);
        assert_eq!(got.direction, RxTx::Rx);
        assert_eq!(got.payload_type, PayloadType::Nci);
        assert_eq!(got.data, fnci::core_reset_cmd());
    }

    #[test]
    fn recv_nfc_header_too_short_is_explicit_error() {
        let (transport, state) = MockRawTransport::new();
        let mut sock = NciSocket::with_transport(Box::new(transport));
        // Empty datagram: shorter than the 1-byte NFC header.
        state.script(vec![vec![]]);
        assert!(matches!(
            sock.recv(),
            Err(NciError::NfcHeaderTooShort { len: 0 })
        ));
    }

    #[test]
    fn recv_nci_decodes_nci_frame() {
        let (transport, state) = MockRawTransport::new();
        let mut sock = NciSocket::with_transport(Box::new(transport));
        let mut frame = vec![0x00]; // NFC header
        frame.extend_from_slice(&fnci::core_reset_rsp());
        state.script(vec![frame]);
        let msg = sock.recv_nci().unwrap();
        assert_eq!(msg.msg_type, crate::nci::NciMsgType::Response);
        assert_eq!(msg.gid, crate::nci::GID_CORE);
        assert_eq!(msg.payload, vec![0x00, 0x10, 0x01]);
    }

    #[test]
    fn recv_nci_short_nci_frame_is_explicit_error() {
        let (transport, state) = MockRawTransport::new();
        let mut sock = NciSocket::with_transport(Box::new(transport));
        // NFC header + only 2 bytes of NCI (header is 3)
        let frame = [0x00u8, 0x20, 0x00];
        state.script(vec![frame.to_vec()]);
        assert!(matches!(
            sock.recv_nci(),
            Err(NciError::Nci(crate::nci::Error::Truncated { .. }))
        ));
    }

    #[test]
    fn parse_pseudo_header_bit_positions() {
        for (d, p) in fx::direction_payload_cases() {
            let dir = RxTx::from_code(d);
            let pt = PayloadType::from_code(p);
            let bytes = pseudo_header(0x42, dir, pt);
            let frame = parse_pseudo_header(&bytes).unwrap();
            assert_eq!(frame.device_index, 0x42);
            assert_eq!(frame.direction, dir);
            assert_eq!(frame.payload_type, pt);
            assert!(frame.data.is_empty());
        }
    }

    #[test]
    fn parse_pseudo_header_device_index_cases() {
        for dev in fx::device_index_cases() {
            let frame = parse_pseudo_header(&[dev, 0x02]).unwrap();
            assert_eq!(frame.device_index, dev);
            assert_eq!(frame.direction, RxTx::Rx);
            assert_eq!(frame.payload_type, PayloadType::Nci);
        }
    }

    #[test]
    fn parse_pseudo_header_reserved_bits_ignored() {
        for r in fx::reserved_bit_cases() {
            let bytes = [0x00, fx::flags_byte(0, 1, r)];
            let frame = parse_pseudo_header(&bytes).unwrap();
            assert_eq!(frame.direction, RxTx::Rx);
            assert_eq!(frame.payload_type, PayloadType::Nci);
            // reserved bits do not leak into the decoded fields
            assert_eq!(
                frame.direction.code() | (frame.payload_type.code() << 1),
                0x02
            );
        }
    }

    #[test]
    fn parse_pseudo_header_short_frame_errors() {
        assert!(matches!(
            parse_pseudo_header(&[]),
            Err(NciError::PseudoHeaderTooShort { len: 0 })
        ));
        assert!(matches!(
            parse_pseudo_header(&[0x42]),
            Err(NciError::PseudoHeaderTooShort { len: 1 })
        ));
    }

    #[test]
    fn unknown_payload_type_preserved() {
        // bits 1-3 = 7 (unknown), reserved bit set
        let frame = parse_pseudo_header(&[0x42, 0x0f]).unwrap();
        assert_eq!(frame.payload_type, PayloadType::Unknown(7));
        assert_eq!(frame.payload_type.code(), 7);
        assert_eq!(PayloadType::from_code(0x0f & 0x07), PayloadType::Unknown(7));
    }

    #[test]
    fn payload_after_pseudo_header_preserved() {
        let frame = parse_pseudo_header(&[0x42, 0x02, 0x20, 0x00, 0x01, 0x01]).unwrap();
        assert_eq!(frame.data, vec![0x20, 0x00, 0x01, 0x01]);
    }

    #[test]
    fn flags_byte_roundtrip() {
        for d in [RxTx::Rx, RxTx::Tx] {
            for p in [
                PayloadType::Llcp,
                PayloadType::Nci,
                PayloadType::Hci,
                PayloadType::Digital,
                PayloadType::Proprietary,
            ] {
                let f = flags_byte(d, p, 0);
                assert_eq!(RxTx::from_code(f & 0x01), d);
                assert_eq!(PayloadType::from_code((f >> 1) & 0x07), p);
            }
        }
    }
}
