//! NFC generic netlink control plane.
//!
//! Provides [`Nfc`], a RAII client for the kernel `CONFIG_NFC` control
//! plane: family resolution, `"events"` multicast subscription, device /
//! target / secure-element / LLC commands, and typed event delivery.
//!
//! Transport is injectable through [`crate::ctrl::NetlinkTransport`], so the whole
//! command flow (including success and error paths) is testable without a
//! real kernel. [`crate::ctrl::NetlinkSocket`] (feature `std`) is the real
//! `NETLINK_GENERIC` transport.
//!
//! Policy is left to the caller: `se_io` waits synchronously for the reply
//! (the kernel decides when it arrives); callers who need their own timeout
//! use [`Nfc::as_fd`] / [`Nfc::recv_raw`] escape hatches.

use std::collections::VecDeque;
use std::io;
use std::os::fd::BorrowedFd;
#[cfg(feature = "std")]
use std::os::fd::{AsFd, AsRawFd, FromRawFd, RawFd};

use crate::device::{
    LlcParams, LlcSdpService, NfcDevice, NfcEvent, NfcTarget, ProtocolSet, RawAttr, SeType,
    SecureElement,
};
use crate::error::{Errno, NfcError, NfcResult};
use crate::nl::{self, NlAttr, NlBuilder, NlMsg};

// ---------------------------------------------------------------------------
// NFC generic netlink constants (from /usr/include/linux/nfc.h)
// ---------------------------------------------------------------------------

/// `NFC_GENL_NAME` — the generic netlink family name.
pub const NFC_GENL_NAME: &str = "nfc";
/// `NFC_GENL_VERSION` — family version.
pub const NFC_GENL_VERSION: u8 = 1;
/// `NFC_GENL_MCAST_EVENT_NAME` — the event multicast group name.
pub const NFC_GENL_MCAST_EVENT_NAME: &str = "events";

/// `NFC_CMD_GET_DEVICE` = 1.
pub const NFC_CMD_GET_DEVICE: u8 = 1;
/// `NFC_CMD_DEV_UP` = 2.
pub const NFC_CMD_DEV_UP: u8 = 2;
/// `NFC_CMD_DEV_DOWN` = 3.
pub const NFC_CMD_DEV_DOWN: u8 = 3;
/// `NFC_CMD_DEP_LINK_UP` = 4.
pub const NFC_CMD_DEP_LINK_UP: u8 = 4;
/// `NFC_CMD_DEP_LINK_DOWN` = 5.
pub const NFC_CMD_DEP_LINK_DOWN: u8 = 5;
/// `NFC_CMD_START_POLL` = 6.
pub const NFC_CMD_START_POLL: u8 = 6;
/// `NFC_CMD_STOP_POLL` = 7.
pub const NFC_CMD_STOP_POLL: u8 = 7;
/// `NFC_CMD_GET_TARGET` = 8.
pub const NFC_CMD_GET_TARGET: u8 = 8;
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
/// `NFC_EVENT_LLC_SDRES` = 20.
pub const NFC_EVENT_LLC_SDRES: u8 = 20;
/// `NFC_CMD_FW_DOWNLOAD` = 21.
pub const NFC_CMD_FW_DOWNLOAD: u8 = 21;
/// `NFC_EVENT_SE_ADDED` = 22.
pub const NFC_EVENT_SE_ADDED: u8 = 22;
/// `NFC_EVENT_SE_REMOVED` = 23.
pub const NFC_EVENT_SE_REMOVED: u8 = 23;
/// `NFC_EVENT_SE_CONNECTIVITY` = 24.
pub const NFC_EVENT_SE_CONNECTIVITY: u8 = 24;
/// `NFC_EVENT_SE_TRANSACTION` = 25.
pub const NFC_EVENT_SE_TRANSACTION: u8 = 25;
/// `NFC_CMD_GET_SE` = 26.
pub const NFC_CMD_GET_SE: u8 = 26;
/// `NFC_CMD_SE_IO` = 27.
pub const NFC_CMD_SE_IO: u8 = 27;
/// `NFC_CMD_ACTIVATE_TARGET` = 28.
pub const NFC_CMD_ACTIVATE_TARGET: u8 = 28;
/// `NFC_CMD_VENDOR` = 29.
pub const NFC_CMD_VENDOR: u8 = 29;
/// `NFC_CMD_DEACTIVATE_TARGET` = 30.
pub const NFC_CMD_DEACTIVATE_TARGET: u8 = 30;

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
/// `NFC_ATTR_TARGET_SENSB_RES` = 8.
pub const NFC_ATTR_TARGET_SENSB_RES: u16 = 8;
/// `NFC_ATTR_TARGET_SENSF_RES` = 9.
pub const NFC_ATTR_TARGET_SENSF_RES: u16 = 9;
/// `NFC_ATTR_COMM_MODE` = 10.
pub const NFC_ATTR_COMM_MODE: u16 = 10;
/// `NFC_ATTR_RF_MODE` = 11.
pub const NFC_ATTR_RF_MODE: u16 = 11;
/// `NFC_ATTR_DEVICE_POWERED` = 12.
pub const NFC_ATTR_DEVICE_POWERED: u16 = 12;
/// `NFC_ATTR_IM_PROTOCOLS` = 13.
pub const NFC_ATTR_IM_PROTOCOLS: u16 = 13;
/// `NFC_ATTR_TM_PROTOCOLS` = 14.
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
/// `NFC_ATTR_FIRMWARE_NAME` = 20.
pub const NFC_ATTR_FIRMWARE_NAME: u16 = 20;
/// `NFC_ATTR_SE_INDEX` = 21.
pub const NFC_ATTR_SE_INDEX: u16 = 21;
/// `NFC_ATTR_SE_TYPE` = 22.
pub const NFC_ATTR_SE_TYPE: u16 = 22;
/// `NFC_ATTR_SE_AID` = 23.
pub const NFC_ATTR_SE_AID: u16 = 23;
/// `NFC_ATTR_FIRMWARE_DOWNLOAD_STATUS` = 24.
pub const NFC_ATTR_FIRMWARE_DOWNLOAD_STATUS: u16 = 24;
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

/// `NFC_SDP_ATTR_URI` = 1 (inside `NFC_ATTR_LLC_SDP`).
pub const NFC_SDP_ATTR_URI: u16 = 1;
/// `NFC_SDP_ATTR_SAP` = 2 (inside `NFC_ATTR_LLC_SDP`).
pub const NFC_SDP_ATTR_SAP: u16 = 2;

/// `NFC_COMM_ACTIVE` = 0.
pub const NFC_COMM_ACTIVE: u8 = 0;
/// `NFC_COMM_PASSIVE` = 1.
pub const NFC_COMM_PASSIVE: u8 = 1;

// ---------------------------------------------------------------------------
// Transport
// ---------------------------------------------------------------------------

/// The send/receive/bind boundary of the control-plane transport.
///
/// Implemented by [`crate::ctrl::NetlinkSocket`] for real kernels and by test doubles
/// for injected tests.
pub trait NetlinkTransport {
    /// Send a raw netlink message.
    /// ```
    /// use std::io;
    /// use linux_nfc::ctrl::NetlinkTransport;
    /// struct M;
    /// impl NetlinkTransport for M {
    ///     fn send(&mut self, m: &[u8]) -> io::Result<()> { assert_eq!(m, b"hi"); Ok(()) }
    ///     fn recv(&mut self, _b: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn recv_nowait(&mut self, _b: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn join_group(&mut self, _g: u32) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut m = M;
    /// m.send(b"hi").unwrap();
    /// ```
    fn send(&mut self, msg: &[u8]) -> io::Result<()>;
    /// Receive one message, blocking.
    /// ```
    /// use std::io;
    /// use linux_nfc::ctrl::NetlinkTransport;
    /// struct M;
    /// impl NetlinkTransport for M {
    ///     fn send(&mut self, m: &[u8]) -> io::Result<()> { assert_eq!(m, b"hi"); Ok(()) }
    ///     fn recv(&mut self, _b: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn recv_nowait(&mut self, _b: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn join_group(&mut self, _g: u32) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut m = M;
    /// let mut buf = [0u8; 64];
    /// let _ = m.recv(&mut buf).unwrap();
    /// ```
    fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize>;
    /// Receive one message without blocking; `WouldBlock` if none pending.
    /// ```
    /// use std::io;
    /// use linux_nfc::ctrl::NetlinkTransport;
    /// struct M;
    /// impl NetlinkTransport for M {
    ///     fn send(&mut self, m: &[u8]) -> io::Result<()> { assert_eq!(m, b"hi"); Ok(()) }
    ///     fn recv(&mut self, _b: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn recv_nowait(&mut self, _b: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn join_group(&mut self, _g: u32) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut m = M;
    /// let mut buf = [0u8; 64];
    /// let _ = m.recv_nowait(&mut buf).unwrap();
    /// ```
    fn recv_nowait(&mut self, buf: &mut [u8]) -> io::Result<usize>;
    /// Subscribe the socket to a multicast group by its kernel-reported id
    /// (`setsockopt(NETLINK_ADD_MEMBERSHIP)`).
    /// ```
    /// use std::io;
    /// use linux_nfc::ctrl::NetlinkTransport;
    /// struct M;
    /// impl NetlinkTransport for M {
    ///     fn send(&mut self, m: &[u8]) -> io::Result<()> { assert_eq!(m, b"hi"); Ok(()) }
    ///     fn recv(&mut self, _b: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn recv_nowait(&mut self, _b: &mut [u8]) -> io::Result<usize> { Ok(0) }
    ///     fn join_group(&mut self, _g: u32) -> io::Result<()> { Ok(()) }
    /// }
    /// let mut m = M;
    /// m.join_group(2).unwrap();
    /// ```
    fn join_group(&mut self, group: u32) -> io::Result<()>;
    /// Borrow the underlying fd, if this transport has one (escape hatch).
    /// ```
    /// use linux_nfc::ctrl::NetlinkTransport;
    /// struct M;
    /// impl NetlinkTransport for M {
    ///     fn send(&mut self, _m: &[u8]) -> std::io::Result<()> { Ok(()) }
    ///     fn recv(&mut self, _b: &mut [u8]) -> std::io::Result<usize> { Ok(0) }
    ///     fn recv_nowait(&mut self, _b: &mut [u8]) -> std::io::Result<usize> { Ok(0) }
    ///     fn join_group(&mut self, _g: u32) -> std::io::Result<()> { Ok(()) }
    /// }
    /// let m = M;
    /// assert!(m.as_fd().is_none());
    /// ```
    fn as_fd(&self) -> Option<BorrowedFd<'_>> {
        None
    }
}

/// The real `NETLINK_GENERIC` transport (feature `std`).
#[cfg(feature = "std")]
#[derive(Debug)]
pub struct NetlinkSocket {
    fd: std::os::fd::OwnedFd,
}

#[cfg(feature = "std")]
impl NetlinkSocket {
    /// Open `socket(AF_NETLINK, SOCK_RAW|SOCK_CLOEXEC, NETLINK_GENERIC)`.
    /// ```
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::NetlinkSocket;
    /// use std::os::fd::AsRawFd;
    /// // NETLINK_GENERIC sockets exist on any Linux; some sandboxes deny
    /// // socket(2), so tolerate that and still exercise the happy path.
    /// if let Ok(sock) = NetlinkSocket::open() {
    ///     assert!(sock.as_fd().as_raw_fd() >= 0);
    /// }
    /// # }
    /// ```
    pub fn open() -> io::Result<Self> {
        // SAFETY: a valid syscall with a correct protocol constant; the
        // returned fd is owned by us.
        let fd = unsafe {
            let raw = libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_RAW | libc::SOCK_CLOEXEC,
                nl::NETLINK_GENERIC,
            );
            if raw < 0 {
                return Err(io::Error::last_os_error());
            }
            std::os::fd::OwnedFd::from_raw_fd(raw)
        };
        Ok(Self { fd })
    }

    /// Access the raw fd (escape hatch).
    /// ```
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::NetlinkSocket;
    /// use std::os::fd::AsRawFd;
    /// if let Ok(sock) = NetlinkSocket::open() {
    ///     assert!(sock.as_fd().as_raw_fd() >= 0);
    /// }
    /// # }
    /// ```
    pub fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }

    /// The raw fd number.
    /// ```
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::NetlinkSocket;
    /// if let Ok(sock) = NetlinkSocket::open() {
    ///     assert!(sock.raw_fd() >= 0);
    /// }
    /// # }
    /// ```
    pub fn raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }
}

#[cfg(feature = "std")]
impl NetlinkTransport for NetlinkSocket {
    fn send(&mut self, msg: &[u8]) -> io::Result<()> {
        let mut addr: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
        addr.nl_family = libc::AF_NETLINK as u16;
        // SAFETY: sendto with a correctly-initialised sockaddr_nl; the
        // buffer lives for the duration of the call.
        let ret = unsafe {
            libc::sendto(
                self.fd.as_raw_fd(),
                msg.as_ptr().cast(),
                msg.len(),
                0,
                (&addr as *const libc::sockaddr_nl).cast(),
                std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
            )
        };
        if ret < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.recv_flags(buf, 0)
    }

    fn recv_nowait(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.recv_flags(buf, libc::MSG_DONTWAIT)
    }

    fn join_group(&mut self, group: u32) -> io::Result<()> {
        // setsockopt(NETLINK_ADD_MEMBERSHIP) with the kernel-reported group
        // id. A bind(2) with nl_groups would fail here with EINVAL: the
        // GETFAMILY exchange auto-bound the socket (portid set), and
        // re-binding with nl_pid=0 is then rejected.
        let group = group as libc::c_int;
        // SAFETY: setsockopt on a live netlink fd with a valid c_int.
        let ret = unsafe {
            libc::setsockopt(
                self.fd.as_raw_fd(),
                libc::SOL_NETLINK,
                libc::NETLINK_ADD_MEMBERSHIP,
                (&group as *const libc::c_int).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            )
        };
        if ret < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn as_fd(&self) -> Option<BorrowedFd<'_>> {
        Some(self.fd.as_fd())
    }
}

#[cfg(feature = "std")]
impl std::os::fd::AsFd for NetlinkSocket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

#[cfg(feature = "std")]
impl NetlinkSocket {
    fn recv_flags(&self, buf: &mut [u8], flags: i32) -> io::Result<usize> {
        loop {
            // SAFETY: recv into a live buffer with its length.
            let ret = unsafe {
                libc::recv(
                    self.fd.as_raw_fd(),
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    flags,
                )
            };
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
}

// ---------------------------------------------------------------------------
// Nfc
// ---------------------------------------------------------------------------

/// RAII control-plane client for the kernel NFC subsystem.
///
/// `Nfc` owns a netlink transport, the resolved NFC family id, the
/// `"events"` multicast subscription, a sequence counter and a buffer of
/// messages that arrived out of order (multicast events interleaved with
/// command replies). Messages are never silently dropped: non-matching
/// messages are buffered and surface through [`Nfc::events`] /
/// [`Nfc::recv_raw`].
pub struct Nfc {
    transport: Box<dyn NetlinkTransport>,
    family_id: u16,
    events_group_id: u32,
    seq: u32,
    pending: VecDeque<NlMsg>,
}

impl Nfc {
    /// Open a `NETLINK_GENERIC` socket, resolve the `"nfc"` family and
    /// subscribe to the `"events"` multicast group (feature `std`).
    ///
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    ///
    /// // Requires a kernel with the NFC subsystem (CONFIG_NFC).
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// # }
    /// ```
    #[cfg(feature = "std")]
    pub fn new() -> NfcResult<Self> {
        let sock = NetlinkSocket::open()?;
        Self::new_with_sock(sock)
    }

    /// Construct from an already-open [`crate::ctrl::NetlinkSocket`], performing family
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::{NetlinkSocket, Nfc};
    /// let sock = NetlinkSocket::open().expect("open netlink socket");
    /// let mut nfc = Nfc::new_with_sock(sock).expect("resolve NFC family");
    /// # }
    /// ```
    /// resolution and multicast subscription (feature `std`).
    #[cfg(feature = "std")]
    pub fn new_with_sock(sock: NetlinkSocket) -> NfcResult<Self> {
        Self::with_transport(Box::new(sock))
    }

    /// Construct over an injected transport, performing family resolution
    /// and multicast subscription through it. This is the test injection
    /// point and the constructor for custom transports.
    ///
    /// ```
    /// use std::io;
    /// use linux_nfc::ctrl::{NetlinkTransport, Nfc};
    /// use linux_nfc::nl::{self, NlAttr, NlMsgHeader, GenlMsgHeader};
    ///
    /// // A transport that answers GETFAMILY("nfc") with the NFC family
    /// // (id 0x24, "events" multicast group id 2).
    /// struct Scripted;
    /// impl NetlinkTransport for Scripted {
    ///     fn send(&mut self, _msg: &[u8]) -> io::Result<()> { Ok(()) }
    ///     fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
    ///         let mut payload = GenlMsgHeader { cmd: 1, version: 2, reserved: 0 }.encode().to_vec();
    ///         payload.extend_from_slice(&NlAttr::new(1, &0x24u16.to_ne_bytes()).encode()); // FAMILY_ID
    ///         payload.extend_from_slice(&NlAttr::new(2, b"nfc\0").encode());              // FAMILY_NAME
    ///         payload.extend_from_slice(&NlAttr::new(3, &1u32.to_ne_bytes()).encode());    // VERSION
    ///         let mut grp = Vec::new(); // one container per group: GRP_ID + GRP_NAME
    ///         grp.extend_from_slice(&NlAttr::new(2, &2u32.to_ne_bytes()).encode());
    ///         grp.extend_from_slice(&NlAttr::new(1, b"events\0").encode());
    ///         let groups = NlAttr::nested(1, &grp).encode(); // container [1]
    ///         payload.extend_from_slice(&NlAttr::nested(7, &groups).encode());
    ///         let header = NlMsgHeader {
    ///             nlmsg_len: (nl::NLMSG_HDRLEN + payload.len()) as u32,
    ///             nlmsg_type: nl::GENL_ID_CTRL, nlmsg_flags: 0,
    ///             nlmsg_seq: 1, nlmsg_pid: 0,
    ///         };
    ///         let mut reply = header.encode().to_vec();
    ///         reply.extend_from_slice(&payload);
    ///         let n = reply.len().min(buf.len());
    ///         buf[..n].copy_from_slice(&reply[..n]);
    ///         Ok(n)
    ///     }
    ///     fn recv_nowait(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
    ///         Err(io::Error::from(io::ErrorKind::WouldBlock))
    ///     }
    ///     fn join_group(&mut self, _g: u32) -> io::Result<()> { Ok(()) }
    /// }
    ///
    /// let nfc = Nfc::with_transport(Box::new(Scripted)).unwrap();
    /// assert_eq!(nfc.family_id(), 0x24);
    /// assert_eq!(nfc.events_group_id(), 2);
    /// ```
    pub fn with_transport(transport: Box<dyn NetlinkTransport>) -> NfcResult<Self> {
        let mut this = Self {
            transport,
            family_id: 0,
            events_group_id: 0,
            seq: 0,
            pending: VecDeque::new(),
        };
        this.resolve_family()?;
        Ok(this)
    }

    /// The NFC family id resolved from `GETFAMILY`.
    /// ```
    /// use std::io;
    /// use linux_nfc::ctrl::{NetlinkTransport, Nfc};
    /// use linux_nfc::nl::{self, NlAttr, NlMsgHeader, GenlMsgHeader};
    /// struct Scripted;
    /// impl NetlinkTransport for Scripted {
    ///     fn send(&mut self, _msg: &[u8]) -> io::Result<()> { Ok(()) }
    ///     fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
    ///         let mut p = GenlMsgHeader { cmd: 1, version: 2, reserved: 0 }.encode().to_vec();
    ///         p.extend_from_slice(&NlAttr::new(1, &0x24u16.to_ne_bytes()).encode());
    ///         p.extend_from_slice(&NlAttr::new(2, b"nfc\0").encode());
    ///         p.extend_from_slice(&NlAttr::new(3, &1u32.to_ne_bytes()).encode());
    ///         let mut grp = Vec::new(); // one container per group: GRP_ID + GRP_NAME
    ///         grp.extend_from_slice(&NlAttr::new(2, &2u32.to_ne_bytes()).encode());
    ///         grp.extend_from_slice(&NlAttr::new(1, b"events\0").encode());
    ///         let g = NlAttr::nested(1, &grp).encode(); // container [1]
    ///         p.extend_from_slice(&NlAttr::nested(7, &g).encode());
    ///         let h = NlMsgHeader { nlmsg_len: (nl::NLMSG_HDRLEN + p.len()) as u32,
    ///                               nlmsg_type: nl::GENL_ID_CTRL, nlmsg_flags: 0,
    ///                               nlmsg_seq: 1, nlmsg_pid: 0 };
    ///         let mut r = h.encode().to_vec();
    ///         r.extend_from_slice(&p);
    ///         let n = r.len().min(buf.len());
    ///         buf[..n].copy_from_slice(&r[..n]);
    ///         Ok(n)
    ///     }
    ///     fn recv_nowait(&mut self, _b: &mut [u8]) -> io::Result<usize> {
    ///         Err(io::Error::from(io::ErrorKind::WouldBlock))
    ///     }
    ///     fn join_group(&mut self, _g: u32) -> io::Result<()> { Ok(()) }
    /// }
    /// let nfc = Nfc::with_transport(Box::new(Scripted)).unwrap();
    /// assert_eq!(nfc.family_id(), 0x24);
    /// assert_eq!(nfc.events_group_id(), 2);
    /// ```
    pub fn family_id(&self) -> u16 {
        self.family_id
    }

    /// The `"events"` multicast group id resolved from `GETFAMILY`.
    /// ```
    /// use std::io;
    /// use linux_nfc::ctrl::{NetlinkTransport, Nfc};
    /// use linux_nfc::nl::{self, NlAttr, NlMsgHeader, GenlMsgHeader};
    /// struct Scripted;
    /// impl NetlinkTransport for Scripted {
    ///     fn send(&mut self, _msg: &[u8]) -> io::Result<()> { Ok(()) }
    ///     fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
    ///         let mut p = GenlMsgHeader { cmd: 1, version: 2, reserved: 0 }.encode().to_vec();
    ///         p.extend_from_slice(&NlAttr::new(1, &0x24u16.to_ne_bytes()).encode());
    ///         p.extend_from_slice(&NlAttr::new(2, b"nfc\0").encode());
    ///         p.extend_from_slice(&NlAttr::new(3, &1u32.to_ne_bytes()).encode());
    ///         let mut grp = Vec::new(); // one container per group: GRP_ID + GRP_NAME
    ///         grp.extend_from_slice(&NlAttr::new(2, &2u32.to_ne_bytes()).encode());
    ///         grp.extend_from_slice(&NlAttr::new(1, b"events\0").encode());
    ///         let g = NlAttr::nested(1, &grp).encode(); // container [1]
    ///         p.extend_from_slice(&NlAttr::nested(7, &g).encode());
    ///         let h = NlMsgHeader { nlmsg_len: (nl::NLMSG_HDRLEN + p.len()) as u32,
    ///                               nlmsg_type: nl::GENL_ID_CTRL, nlmsg_flags: 0,
    ///                               nlmsg_seq: 1, nlmsg_pid: 0 };
    ///         let mut r = h.encode().to_vec();
    ///         r.extend_from_slice(&p);
    ///         let n = r.len().min(buf.len());
    ///         buf[..n].copy_from_slice(&r[..n]);
    ///         Ok(n)
    ///     }
    ///     fn recv_nowait(&mut self, _b: &mut [u8]) -> io::Result<usize> {
    ///         Err(io::Error::from(io::ErrorKind::WouldBlock))
    ///     }
    ///     fn join_group(&mut self, _g: u32) -> io::Result<()> { Ok(()) }
    /// }
    /// let nfc = Nfc::with_transport(Box::new(Scripted)).unwrap();
    /// // bind mask = 1 << (group id - 1)
    /// assert_eq!(nfc.events_group_id(), 2);
    /// ```
    pub fn events_group_id(&self) -> u32 {
        self.events_group_id
    }

    /// The next sequence number (each request consumes one).
    fn next_seq(&mut self) -> u32 {
        self.seq += 1;
        self.seq
    }

    /// `GETFAMILY("nfc")` → parse family id / version / groups → bind.
    fn resolve_family(&mut self) -> NfcResult<()> {
        let seq = self.next_seq();
        // The genl controller types CTRL_ATTR_FAMILY_NAME as NLA_NUL_STRING
        // (genetlink.c `ctrl_policy_family`): a name without the trailing
        // NUL fails validation and is rejected with -EINVAL.
        let mut name = NFC_GENL_NAME.as_bytes().to_vec();
        name.push(0);
        let req = NlBuilder::new(nl::GENL_ID_CTRL, seq).request(
            nl::CTRL_CMD_GETFAMILY,
            &[NlAttr::new(nl::CTRL_ATTR_FAMILY_NAME, &name)],
        );
        self.transport.send(&req)?;

        let reply = loop {
            // search buffered messages first
            if let Some(pos) = self.pending.iter().position(|m| m.header.nlmsg_seq == seq) {
                break self.pending.remove(pos).unwrap();
            }
            let msgs = self.recv_blocking()?;
            let mut found = None;
            for m in msgs {
                if m.header.nlmsg_seq == seq {
                    if found.is_none() {
                        found = Some(m);
                    } else {
                        self.buffer(m);
                    }
                } else {
                    self.buffer(m);
                }
            }
            match found {
                Some(m) => break m,
                None => continue,
            }
        };

        if reply.is_error() {
            // family does not exist (or was rejected)
            return Err(NfcError::FamilyNotFound);
        }
        let genl = reply.genl()?;
        if genl.cmd != nl::CTRL_CMD_NEWFAMILY {
            return Err(NfcError::FamilyNotFound);
        }

        let attrs = reply.parse_attrs()?;
        let get = |t: u16| attrs.iter().find(|a| a.attr_type() == t);

        let family_id = get(nl::CTRL_ATTR_FAMILY_ID)
            .ok_or(NfcError::FamilyNotFound)?
            .as_u16()?;
        let name = get(nl::CTRL_ATTR_FAMILY_NAME)
            .ok_or(NfcError::FamilyNotFound)?
            .as_string()?;
        if name != NFC_GENL_NAME {
            return Err(NfcError::FamilyNotFound);
        }
        // The NFC family version is carried by CTRL_ATTR_VERSION (the genl
        // header version of this reply is the controller's, which is 2).
        let version = get(nl::CTRL_ATTR_VERSION)
            .ok_or(NfcError::FamilyNotFound)?
            .as_u32()?;
        if version as u8 != NFC_GENL_VERSION {
            return Err(NfcError::FamilyNotFound);
        }
        let groups = get(nl::CTRL_ATTR_MCAST_GROUPS).ok_or(NfcError::MulticastGroupNotFound)?;
        // The kernel nests each group in an indexed container attr holding
        // a GRP_ID / GRP_NAME pair (genetlink.c `ctrl_fill_mcast_group`,
        // `nla_nest_start_noflag`: no NLA_F_NESTED flag on the wire).
        let mut found = None;
        for container in groups.parse_nested()? {
            let mut id = None;
            let mut is_events = false;
            for grp in container.parse_nested()? {
                match grp.attr_type() {
                    nl::CTRL_ATTR_MCAST_GRP_ID => id = Some(grp.as_u32()?),
                    nl::CTRL_ATTR_MCAST_GRP_NAME => {
                        is_events = grp
                            .as_string()
                            .map(|s| s == NFC_GENL_MCAST_EVENT_NAME)
                            .unwrap_or(false);
                    }
                    _ => {}
                }
            }
            if is_events {
                found = id;
                break;
            }
        }
        let events_group_id = found.ok_or(NfcError::MulticastGroupNotFound)?;

        self.family_id = family_id;
        self.events_group_id = events_group_id;
        self.transport.join_group(events_group_id)?;
        Ok(())
    }

    /// Receive one datagram (blocking) and parse all contained messages.
    fn recv_blocking(&mut self) -> NfcResult<Vec<NlMsg>> {
        let mut buf = [0u8; 1 << 16];
        let n = self.transport.recv(&mut buf)?;
        Ok(nl::parse_messages(&buf[..n])?)
    }

    /// Receive one datagram (non-blocking) and parse all contained messages.
    fn recv_nowait(&mut self) -> NfcResult<Vec<NlMsg>> {
        let mut buf = [0u8; 1 << 16];
        match self.transport.recv_nowait(&mut buf) {
            Ok(n) => Ok(nl::parse_messages(&buf[..n])?),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(Vec::new()),
            Err(e) => Err(NfcError::Io(e)),
        }
    }

    /// Buffer a message that arrived outside the current request/response
    /// exchange. Stale ACKs (`NLMSG_ERROR` errno 0) are consumed here;
    /// everything else (events, replies for other requests) is preserved.
    fn buffer(&mut self, m: NlMsg) {
        if m.is_error() && matches!(m.errno(), Ok(0)) {
            return; // stale ACK, already consumed
        }
        self.pending.push_back(m);
    }

    /// Take the first buffered message matching `pred`, or block on the
    /// transport until one arrives. `NLMSG_ERROR` with non-zero errno is
    /// mapped to [`NfcError::Kernel`] with `operation`.
    fn take_matching(&mut self, seq: u32, operation: &'static str) -> NfcResult<NlMsg> {
        loop {
            if let Some(pos) = self.pending.iter().position(|m| m.header.nlmsg_seq == seq) {
                let m = self.pending.remove(pos).unwrap();
                return self.check_error(m, operation);
            }
            let msgs = self.recv_blocking()?;
            let mut found = None;
            for m in msgs {
                if m.header.nlmsg_seq == seq {
                    if found.is_none() {
                        found = Some(m);
                    } else {
                        self.buffer(m);
                    }
                } else {
                    self.buffer(m);
                }
            }
            if let Some(m) = found {
                return self.check_error(m, operation);
            }
        }
    }

    /// Map an `NLMSG_ERROR` message to [`NfcError::Kernel`] (or consume it
    /// as an ACK when errno is 0, returning the message unchanged for the
    /// caller to interpret).
    fn check_error(&self, m: NlMsg, operation: &'static str) -> NfcResult<NlMsg> {
        if m.is_error() {
            let errno = m.errno()?;
            if errno != 0 {
                return Err(NfcError::Kernel {
                    errno: Errno::from_negative(errno),
                    operation,
                });
            }
        }
        Ok(m)
    }

    /// Send a command request; returns the request sequence number.
    fn send_request(&mut self, cmd: u8, attrs: &[NlAttr]) -> NfcResult<u32> {
        let seq = self.next_seq();
        let req = NlBuilder::new(self.family_id, seq).request(cmd, attrs);
        self.transport.send(&req)?;
        Ok(seq)
    }

    /// Wait for the reply to a command request. Returns `Ok(None)` for a
    /// pure ACK (no data reply) and `Ok(Some(msg))` for a data reply.
    fn reply(&mut self, seq: u32, operation: &'static str) -> NfcResult<Option<NlMsg>> {
        let m = self.take_matching(seq, operation)?;
        if m.is_error() {
            // errno == 0 ACK
            return Ok(None);
        }
        Ok(Some(m))
    }

    /// Run a dump request and collect all data messages until `NLMSG_DONE`.
    fn dump(
        &mut self,
        cmd: u8,
        attrs: &[NlAttr],
        operation: &'static str,
    ) -> NfcResult<Vec<NlMsg>> {
        let seq = self.next_seq();
        let req = NlBuilder::new(self.family_id, seq).dump(cmd, attrs);
        self.transport.send(&req)?;
        let mut out = Vec::new();
        loop {
            let m = self.take_matching(seq, operation)?;
            if m.is_done() {
                return Ok(out);
            }
            out.push(m);
        }
    }

    // ------------------------------------------------------------------
    // Devices
    // ------------------------------------------------------------------

    /// Enumerate all NFC devices (`GET_DEVICE` dump).
    ///
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    ///
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// for dev in nfc.devices().expect("enumerate devices") {
    ///     println!("{} powered={}", dev.name, dev.powered);
    /// }
    /// # }
    /// ```
    pub fn devices(&mut self) -> NfcResult<Vec<NfcDevice>> {
        let msgs = self.dump(NFC_CMD_GET_DEVICE, &[], "devices")?;
        msgs.iter().map(parse_device).collect()
    }

    /// Power up a device (`DEV_UP`).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.dev_up(0).expect("power up device 0");
    /// # }
    /// ```
    pub fn dev_up(&mut self, dev: u32) -> NfcResult<()> {
        let seq = self.send_request(
            NFC_CMD_DEV_UP,
            &[NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes())],
        )?;
        self.reply(seq, "dev_up")?;
        Ok(())
    }

    /// Power down a device (`DEV_DOWN`).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.dev_down(0).expect("power down device 0");
    /// # }
    /// ```
    pub fn dev_down(&mut self, dev: u32) -> NfcResult<()> {
        let seq = self.send_request(
            NFC_CMD_DEV_DOWN,
            &[NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes())],
        )?;
        self.reply(seq, "dev_down")?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Polling
    // ------------------------------------------------------------------

    /// Start initiator-mode polling with the given protocol mask
    /// (`NFC_ATTR_PROTOCOLS`, legacy-compatible on all kernels).
    ///
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// use linux_nfc::device::ProtocolSet;
    ///
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.dev_up(0).expect("power up");
    /// nfc.start_poll(0, ProtocolSet::NFC_DEP | ProtocolSet::ISO14443)
    ///     .expect("start polling");
    /// # }
    /// ```
    pub fn start_poll(&mut self, dev: u32, protocols: ProtocolSet) -> NfcResult<()> {
        if protocols.is_empty() {
            return Err(NfcError::NoProtocols);
        }
        let seq = self.send_request(
            NFC_CMD_START_POLL,
            &[
                NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_PROTOCOLS, &protocols.bits().to_ne_bytes()),
            ],
        )?;
        self.reply(seq, "start_poll")?;
        Ok(())
    }

    /// Start target-mode (card emulation) listening with the given
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// use linux_nfc::device::ProtocolSet;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.start_poll_target(0, ProtocolSet::NFC_DEP).expect("listen in target mode");
    /// # }
    /// ```
    /// protocol mask (`NFC_ATTR_TM_PROTOCOLS`, kernel 4.9+).
    pub fn start_poll_target(&mut self, dev: u32, protocols: ProtocolSet) -> NfcResult<()> {
        if protocols.is_empty() {
            return Err(NfcError::NoProtocols);
        }
        let seq = self.send_request(
            NFC_CMD_START_POLL,
            &[
                NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_TM_PROTOCOLS, &protocols.bits().to_ne_bytes()),
            ],
        )?;
        self.reply(seq, "start_poll_target")?;
        Ok(())
    }

    /// Start both initiator and target polling (`NFC_ATTR_IM_PROTOCOLS` +
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// use linux_nfc::device::ProtocolSet;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.start_poll_both(0, ProtocolSet::NFC_DEP, ProtocolSet::ISO14443)
    ///     .expect("poll both directions");
    /// # }
    /// ```
    /// `NFC_ATTR_TM_PROTOCOLS`); at least one mask must be non-empty.
    pub fn start_poll_both(&mut self, dev: u32, im: ProtocolSet, tm: ProtocolSet) -> NfcResult<()> {
        if im.is_empty() && tm.is_empty() {
            return Err(NfcError::NoProtocols);
        }
        let seq = self.send_request(
            NFC_CMD_START_POLL,
            &[
                NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_IM_PROTOCOLS, &im.bits().to_ne_bytes()),
                NlAttr::new(NFC_ATTR_TM_PROTOCOLS, &tm.bits().to_ne_bytes()),
            ],
        )?;
        self.reply(seq, "start_poll_both")?;
        Ok(())
    }

    /// Stop polling (`STOP_POLL`).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.stop_poll(0).expect("stop polling");
    /// # }
    /// ```
    pub fn stop_poll(&mut self, dev: u32) -> NfcResult<()> {
        let seq = self.send_request(
            NFC_CMD_STOP_POLL,
            &[NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes())],
        )?;
        self.reply(seq, "stop_poll")?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Targets
    // ------------------------------------------------------------------

    /// Enumerate targets found by the previous poll (`GET_TARGET` dump).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// for t in nfc.targets(0).expect("list targets") {
    ///     println!("target {}: {}", t.index, t.protocols);
    /// }
    /// # }
    /// ```
    pub fn targets(&mut self, dev: u32) -> NfcResult<Vec<NfcTarget>> {
        let msgs = self.dump(
            NFC_CMD_GET_TARGET,
            &[NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes())],
            "targets",
        )?;
        msgs.iter().map(parse_target).collect()
    }

    /// Activate a discovered target (`ACTIVATE_TARGET`).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::{Nfc, NFC_COMM_PASSIVE};
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.activate_target(0, 1, 4, NFC_COMM_PASSIVE).expect("activate target");
    /// # }
    /// ```
    pub fn activate_target(
        &mut self,
        dev: u32,
        target: u32,
        protocol: u32,
        comm: u8,
    ) -> NfcResult<()> {
        let seq = self.send_request(
            NFC_CMD_ACTIVATE_TARGET,
            &[
                NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_TARGET_INDEX, &target.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_PROTOCOLS, &protocol.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_COMM_MODE, &[comm]),
            ],
        )?;
        self.reply(seq, "activate_target")?;
        Ok(())
    }

    /// Deactivate a target (`DEACTIVATE_TARGET`).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.deactivate_target(0, 1).expect("deactivate target");
    /// # }
    /// ```
    pub fn deactivate_target(&mut self, dev: u32, target: u32) -> NfcResult<()> {
        let seq = self.send_request(
            NFC_CMD_DEACTIVATE_TARGET,
            &[
                NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_TARGET_INDEX, &target.to_ne_bytes()),
            ],
        )?;
        self.reply(seq, "deactivate_target")?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // LLC
    // ------------------------------------------------------------------

    /// Read LLC/LLCP parameters (`LLC_GET_PARAMS`).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// let p = nfc.llc_get_params(0).expect("read LLC params");
    /// println!("lto={} rw={} miux={}", p.lto, p.rw, p.miux);
    /// # }
    /// ```
    pub fn llc_get_params(&mut self, dev: u32) -> NfcResult<LlcParams> {
        let seq = self.send_request(
            NFC_CMD_LLC_GET_PARAMS,
            &[NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes())],
        )?;
        let reply = self
            .reply(seq, "llc_get_params")?
            .ok_or(NfcError::FamilyNotFound)?;
        parse_llc_params(&reply)
    }

    /// Write LLC/LLCP parameters (`LLC_SET_PARAMS`; LTO must be set before
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// use linux_nfc::device::LlcParams;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.llc_set_params(0, &LlcParams { lto: 100, rw: 1, miux: 0 }).expect("set LLC params");
    /// # }
    /// ```
    /// link-up, otherwise the kernel replies `EINPROGRESS`).
    pub fn llc_set_params(&mut self, dev: u32, params: &LlcParams) -> NfcResult<()> {
        let seq = self.send_request(
            NFC_CMD_LLC_SET_PARAMS,
            &[
                NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_LLC_PARAM_LTO, &[params.lto]),
                NlAttr::new(NFC_ATTR_LLC_PARAM_RW, &[params.rw]),
                NlAttr::new(NFC_ATTR_LLC_PARAM_MIUX, &params.miux.to_ne_bytes()),
            ],
        )?;
        self.reply(seq, "llc_set_params")?;
        Ok(())
    }

    /// Send an SDP service-name query (`LLC_SDREQ`): ask the peer for the
    /// SAP of a service URI. The result arrives as [`NfcEvent::LlcSdres`].
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    ///
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.llc_sdreq(0, "urn:nfc:sn:com.example", 0x10)
    ///     .expect("send SDP query");
    /// # }
    /// ```
    pub fn llc_sdreq(&mut self, dev: u32, uri: &str, sap: u8) -> NfcResult<()> {
        let mut sdp = Vec::new();
        sdp.extend_from_slice(&NlAttr::new(NFC_SDP_ATTR_URI, uri.as_bytes()).encode());
        sdp.extend_from_slice(&NlAttr::new(NFC_SDP_ATTR_SAP, &[sap]).encode());
        let seq = self.send_request(
            NFC_CMD_LLC_SDREQ,
            &[
                NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes()),
                NlAttr::nested(NFC_ATTR_LLC_SDP, &sdp),
            ],
        )?;
        self.reply(seq, "llc_sdreq")?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Secure elements
    // ------------------------------------------------------------------

    /// Enable a secure element (`ENABLE_SE`).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.enable_se(0, 1).expect("enable secure element");
    /// # }
    /// ```
    pub fn enable_se(&mut self, dev: u32, idx: u32) -> NfcResult<()> {
        let seq = self.send_request(
            NFC_CMD_ENABLE_SE,
            &[
                NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_SE_INDEX, &idx.to_ne_bytes()),
            ],
        )?;
        self.reply(seq, "enable_se")?;
        Ok(())
    }

    /// Disable a secure element (`DISABLE_SE`).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.disable_se(0, 1).expect("disable secure element");
    /// # }
    /// ```
    pub fn disable_se(&mut self, dev: u32, idx: u32) -> NfcResult<()> {
        let seq = self.send_request(
            NFC_CMD_DISABLE_SE,
            &[
                NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_SE_INDEX, &idx.to_ne_bytes()),
            ],
        )?;
        self.reply(seq, "disable_se")?;
        Ok(())
    }

    /// Enumerate secure elements (`GET_SE` dump).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// for se in nfc.secure_elements(0).expect("list secure elements") {
    ///     println!("SE {}: {}", se.index, se.se_type);
    /// }
    /// # }
    /// ```
    pub fn secure_elements(&mut self, dev: u32) -> NfcResult<Vec<SecureElement>> {
        let msgs = self.dump(
            NFC_CMD_GET_SE,
            &[NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes())],
            "secure_elements",
        )?;
        msgs.iter().map(parse_se).collect()
    }

    /// Exchange an APDU with a secure element (`SE_IO`).
    ///
    /// `SE_IO` is asynchronous: the request returns immediately and the
    /// response APDU arrives later as a second `NFC_CMD_SE_IO` message on
    /// the same socket. This method waits synchronously for that reply,
    /// matching by sequence number (and falling back to device/SE-index
    /// matching for kernels that deliver it as a multicast message). The
    /// timeout policy is left to the caller — use [`Nfc::as_fd`] /
    /// [`Nfc::recv_raw`] to implement one.
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    ///
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// let resp = nfc.se_io(0, 1, &[0x00, 0xa4, 0x04, 0x00])
    ///     .expect("APDU exchange");
    /// # }
    /// ```
    pub fn se_io(&mut self, dev: u32, idx: u32, apdu: &[u8]) -> NfcResult<Vec<u8>> {
        let seq = self.send_request(
            NFC_CMD_SE_IO,
            &[
                NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_SE_INDEX, &idx.to_ne_bytes()),
                NlAttr::new(NFC_ATTR_SE_APDU, apdu),
            ],
        )?;
        loop {
            if let Some(pos) = self
                .pending
                .iter()
                .position(|m| is_se_io_reply(m, dev, idx, seq))
            {
                let m = self.pending.remove(pos).unwrap();
                return parse_se_io_reply(m);
            }
            let msgs = self.recv_blocking()?;
            let mut found = None;
            for m in msgs {
                if is_se_io_reply(&m, dev, idx, seq) {
                    if found.is_none() {
                        found = Some(m);
                    } else {
                        self.buffer(m);
                    }
                } else {
                    self.buffer(m);
                }
            }
            if let Some(m) = found {
                return parse_se_io_reply(m);
            }
        }
    }

    // ------------------------------------------------------------------
    // Events
    // ------------------------------------------------------------------

    /// Read all pending multicast events without blocking.
    ///
    /// Returns an empty list when no event is pending (`EAGAIN` → empty).
    /// Messages that are not events (e.g. replies to a concurrent
    /// [`Nfc::se_io`]) are preserved internally.
    ///
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    ///
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// for ev in nfc.events().expect("read events") {
    ///     println!("{}", ev.name());
    /// }
    /// # }
    /// ```
    pub fn events(&mut self) -> NfcResult<Vec<NfcEvent>> {
        let mut out = Vec::new();

        // drain internal buffer
        let mut buffered = VecDeque::new();
        std::mem::swap(&mut buffered, &mut self.pending);
        for m in buffered {
            self.route_event(m, &mut out)?;
        }

        // non-blocking recv until EAGAIN
        loop {
            let msgs = self.recv_nowait()?;
            if msgs.is_empty() {
                break;
            }
            for m in msgs {
                self.route_event(m, &mut out)?;
            }
        }
        Ok(out)
    }

    fn route_event(&mut self, m: NlMsg, out: &mut Vec<NfcEvent>) -> NfcResult<()> {
        match parse_event(&m) {
            Ok(Some(ev)) => {
                out.push(ev);
                Ok(())
            }
            Ok(None) => {
                // not an event message; preserve for other consumers
                self.buffer(m);
                Ok(())
            }
            Err(e) => {
                // Malformed event: degrade to Unknown rather than failing
                // the whole batch (data-preservation rule).
                let cmd = m.genl().map(|g| g.cmd).unwrap_or(0);
                out.push(NfcEvent::Unknown {
                    cmd,
                    payload: m
                        .payload
                        .get(nl::GENL_HDRLEN..)
                        .unwrap_or_default()
                        .to_vec(),
                });
                let _ = e;
                Ok(())
            }
        }
    }

    // ------------------------------------------------------------------
    // Escape hatches
    // ------------------------------------------------------------------

    /// Borrow the underlying socket fd, when the transport has one, for
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// use std::os::fd::AsRawFd;
    /// let nfc = Nfc::new().expect("open NFC control plane");
    /// if let Some(fd) = nfc.as_fd() {
    ///     println!("fd {}", fd.as_raw_fd());
    /// }
    /// # }
    /// ```
    /// poll/select integration (escape hatch).
    pub fn as_fd(&self) -> Option<BorrowedFd<'_>> {
        self.transport.as_fd()
    }

    /// Send raw bytes on the netlink socket (escape hatch).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// nfc.send_raw(&[0x10, 0, 0, 0]).expect("send raw netlink bytes");
    /// # }
    /// ```
    pub fn send_raw(&mut self, msg: &[u8]) -> NfcResult<()> {
        self.transport.send(msg)?;
        Ok(())
    }

    /// Receive one raw netlink datagram (escape hatch; blocking).
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # {
    /// use linux_nfc::ctrl::Nfc;
    /// let mut nfc = Nfc::new().expect("open NFC control plane");
    /// let raw = nfc.recv_raw().expect("receive raw netlink datagram");
    /// # }
    /// ```
    pub fn recv_raw(&mut self) -> NfcResult<Vec<u8>> {
        let mut buf = vec![0u8; 1 << 16];
        let n = self.transport.recv(&mut buf)?;
        Ok(buf[..n].to_vec())
    }
}

impl std::fmt::Debug for Nfc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Nfc")
            .field("family_id", &self.family_id)
            .field("events_group_id", &self.events_group_id)
            .field("seq", &self.seq)
            .field("pending", &self.pending.len())
            .finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

/// Parse a device from a `GET_DEVICE` dump entry or `DEVICE_ADDED` event.
pub(crate) fn parse_device(msg: &NlMsg) -> NfcResult<NfcDevice> {
    let attrs = msg.parse_attrs()?;
    let get = |t: u16| attrs.iter().find(|a| a.attr_type() == t);
    let index = get(NFC_ATTR_DEVICE_INDEX)
        .ok_or(NfcError::MissingAttribute {
            name: "NFC_ATTR_DEVICE_INDEX",
        })?
        .as_u32()?;
    let name = get(NFC_ATTR_DEVICE_NAME)
        .map(|a| a.as_string())
        .transpose()?
        .unwrap_or_default();
    let protocols = get(NFC_ATTR_PROTOCOLS)
        .map(|a| a.as_u32())
        .transpose()?
        .map(ProtocolSet::from_bits_truncate)
        .unwrap_or_default();
    let powered = get(NFC_ATTR_DEVICE_POWERED)
        .map(|a| a.as_u8())
        .transpose()?
        .map(|v| v != 0)
        .unwrap_or(false);
    Ok(NfcDevice {
        index,
        name,
        protocols,
        powered,
    })
}

/// Parse a target from a `GET_TARGET` dump entry or `TARGETS_FOUND` event.
///
/// Optional attributes are tolerant: missing → `None`; unknown attributes
/// are preserved in [`NfcTarget::raw`].
pub(crate) fn parse_target(msg: &NlMsg) -> NfcResult<NfcTarget> {
    let attrs = msg.parse_attrs()?;
    let get = |t: u16| attrs.iter().find(|a| a.attr_type() == t);

    let index = get(NFC_ATTR_TARGET_INDEX)
        .ok_or(NfcError::MissingAttribute {
            name: "NFC_ATTR_DEVICE_INDEX",
        })?
        .as_u32()?;
    let protocols = get(NFC_ATTR_PROTOCOLS)
        .map(|a| a.as_u32())
        .transpose()?
        .map(ProtocolSet::from_bits_truncate)
        .unwrap_or_default();

    let sens_res: Option<Option<[u8; 2]>> = get(NFC_ATTR_TARGET_SENS_RES)
        .map(|a| {
            let b = a.as_bytes();
            if b.len() == 2 {
                Ok::<Option<[u8; 2]>, nl::Error>(Some([b[0], b[1]]))
            } else {
                Ok(None)
            }
        })
        .transpose()?;
    let sens_res = sens_res.flatten();
    let sel_res = get(NFC_ATTR_TARGET_SEL_RES)
        .map(|a| a.as_u8())
        .transpose()?;
    let nfcid1 = get(NFC_ATTR_TARGET_NFCID1).map(|a| a.as_bytes().to_vec());
    let sensb_res = get(NFC_ATTR_TARGET_SENSB_RES).map(|a| a.as_bytes().to_vec());
    let sensf_res = get(NFC_ATTR_TARGET_SENSF_RES).map(|a| a.as_bytes().to_vec());
    let iso15693_dsfid = get(NFC_ATTR_TARGET_ISO15693_DSFID)
        .map(|a| a.as_u8())
        .transpose()?;
    let iso15693_uid = get(NFC_ATTR_TARGET_ISO15693_UID).map(|a| a.as_bytes().to_vec());
    let ats = get(NFC_ATTR_TARGET_ATS).map(|a| a.as_bytes().to_vec());

    let known = [
        NFC_ATTR_DEVICE_INDEX,
        NFC_ATTR_TARGET_INDEX,
        NFC_ATTR_PROTOCOLS,
        NFC_ATTR_TARGET_SENS_RES,
        NFC_ATTR_TARGET_SEL_RES,
        NFC_ATTR_TARGET_NFCID1,
        NFC_ATTR_TARGET_SENSB_RES,
        NFC_ATTR_TARGET_SENSF_RES,
        NFC_ATTR_TARGET_ISO15693_DSFID,
        NFC_ATTR_TARGET_ISO15693_UID,
        NFC_ATTR_TARGET_ATS,
    ];
    let raw = attrs
        .iter()
        .filter(|a| !known.contains(&a.attr_type()))
        .map(|a| RawAttr {
            nla_type: a.nla_type,
            payload: a.payload.clone(),
        })
        .collect();

    Ok(NfcTarget {
        index,
        protocols,
        sens_res,
        sel_res,
        nfcid1,
        sensb_res,
        sensf_res,
        iso15693_dsfid,
        iso15693_uid,
        ats,
        raw,
    })
}

/// Parse a secure element from a `GET_SE` dump entry or `SE_ADDED` event.
pub(crate) fn parse_se(msg: &NlMsg) -> NfcResult<SecureElement> {
    let attrs = msg.parse_attrs()?;
    let get = |t: u16| attrs.iter().find(|a| a.attr_type() == t);
    let index = get(NFC_ATTR_SE)
        .ok_or(NfcError::MissingAttribute {
            name: "NFC_ATTR_DEVICE_INDEX",
        })?
        .as_u32()?;
    let se_type = get(NFC_ATTR_SE_TYPE)
        .map(|a| a.as_u32())
        .transpose()?
        .map(SeType::from_code)
        .unwrap_or(SeType::Unknown(0));
    Ok(SecureElement { index, se_type })
}

/// Parse LLC parameters from an `LLC_GET_PARAMS` reply.
fn parse_llc_params(msg: &NlMsg) -> NfcResult<LlcParams> {
    let attrs = msg.parse_attrs()?;
    let get = |t: u16| attrs.iter().find(|a| a.attr_type() == t);
    let lto = get(NFC_ATTR_LLC_PARAM_LTO)
        .ok_or(NfcError::MissingAttribute {
            name: "NFC_ATTR_LLC_PARAM_LTO",
        })?
        .as_u8()?;
    let rw = get(NFC_ATTR_LLC_PARAM_RW)
        .ok_or(NfcError::MissingAttribute {
            name: "NFC_ATTR_LLC_PARAM_RW",
        })?
        .as_u8()?;
    let miux = get(NFC_ATTR_LLC_PARAM_MIUX)
        .ok_or(NfcError::MissingAttribute {
            name: "NFC_ATTR_LLC_PARAM_MIUX",
        })?
        .as_u16()?;
    Ok(LlcParams { lto, rw, miux })
}

/// Whether a message is the async `SE_IO` reply for `(dev, idx)`: command
/// `NFC_CMD_SE_IO` with a matching sequence number (unicast delivery), or
/// sequence 0 (multicast delivery on kernels that do that).
fn is_se_io_reply(m: &NlMsg, dev: u32, idx: u32, request_seq: u32) -> bool {
    let Ok(genl) = m.genl() else {
        return false;
    };
    if genl.cmd != NFC_CMD_SE_IO {
        return false;
    }
    if m.header.nlmsg_seq != request_seq && m.header.nlmsg_seq != 0 {
        return false;
    }
    let Ok(attrs) = m.parse_attrs() else {
        return false;
    };
    let dev_ok = attrs
        .iter()
        .find(|a| a.attr_type() == NFC_ATTR_DEVICE_INDEX)
        .and_then(|a| a.as_u32().ok())
        .map(|v| v == dev)
        .unwrap_or(false);
    let idx_ok = attrs
        .iter()
        .find(|a| a.attr_type() == NFC_ATTR_SE_INDEX)
        .and_then(|a| a.as_u32().ok())
        .map(|v| v == idx)
        .unwrap_or(false);
    dev_ok && idx_ok
}

/// Extract the response APDU from an `SE_IO` reply message.
fn parse_se_io_reply(m: NlMsg) -> NfcResult<Vec<u8>> {
    let attrs = m.parse_attrs()?;
    attrs
        .iter()
        .find(|a| a.attr_type() == NFC_ATTR_SE_APDU)
        .map(|a| a.as_bytes().to_vec())
        .ok_or(NfcError::MissingAttribute {
            name: "NFC_ATTR_SE_APDU",
        })
}

/// Decode one netlink message into an [`NfcEvent`]; `Ok(None)` for
/// messages that are not events (e.g. reply data, `NLMSG_ERROR`).
pub(crate) fn parse_event(msg: &NlMsg) -> NfcResult<Option<NfcEvent>> {
    let genl = msg.genl()?;
    match genl.cmd {
        NFC_EVENT_DEVICE_ADDED => Ok(Some(NfcEvent::DeviceAdded(parse_device(msg)?))),
        NFC_EVENT_DEVICE_REMOVED => {
            let attrs = msg.parse_attrs()?;
            let index = attrs
                .iter()
                .find(|a| a.attr_type() == NFC_ATTR_DEVICE_INDEX)
                .ok_or(NfcError::MissingAttribute {
                    name: "NFC_ATTR_DEVICE_INDEX",
                })?
                .as_u32()?;
            Ok(Some(NfcEvent::DeviceRemoved(index)))
        }
        NFC_EVENT_TARGETS_FOUND => {
            // The kernel notification carries only the device index
            // (`nfc_genl_targets_found`); the discovered targets are
            // fetched with `targets()`.
            let attrs = msg.parse_attrs()?;
            let dev = get_u32(&attrs, NFC_ATTR_DEVICE_INDEX)?;
            Ok(Some(NfcEvent::TargetsFound(dev, Vec::new())))
        }
        NFC_EVENT_TARGET_LOST => {
            let attrs = msg.parse_attrs()?;
            let dev = get_u32(&attrs, NFC_ATTR_DEVICE_INDEX)?;
            let target = get_u32(&attrs, NFC_ATTR_TARGET_INDEX)?;
            Ok(Some(NfcEvent::TargetLost(dev, target)))
        }
        NFC_EVENT_TM_ACTIVATED => {
            let attrs = msg.parse_attrs()?;
            let dev = get_u32(&attrs, NFC_ATTR_DEVICE_INDEX)?;
            let tm = get_u32(&attrs, NFC_ATTR_TM_PROTOCOLS)
                .map(ProtocolSet::from_bits_truncate)
                .unwrap_or_default();
            Ok(Some(NfcEvent::TmActivated(dev, tm)))
        }
        NFC_EVENT_TM_DEACTIVATED => {
            let attrs = msg.parse_attrs()?;
            let dev = get_u32(&attrs, NFC_ATTR_DEVICE_INDEX)?;
            Ok(Some(NfcEvent::TmDeactivated(dev)))
        }
        NFC_EVENT_LLC_SDRES => {
            let attrs = msg.parse_attrs()?;
            let dev = get_u32(&attrs, NFC_ATTR_DEVICE_INDEX)?;
            let mut services = Vec::new();
            // The nested NFC_ATTR_LLC_SDP contains URI/SAP child pairs.
            let mut uri = None;
            let mut sap = None;
            for sub in attrs
                .iter()
                .find(|a| a.attr_type() == NFC_ATTR_LLC_SDP)
                .map(|a| a.parse_nested())
                .transpose()?
                .into_iter()
                .flatten()
            {
                match sub.attr_type() {
                    NFC_SDP_ATTR_URI => uri = Some(sub.as_string()?),
                    NFC_SDP_ATTR_SAP => sap = Some(sub.as_u8()?),
                    _ => {}
                }
            }
            if let (Some(uri), Some(sap)) = (uri, sap) {
                services.push(LlcSdpService { uri, sap });
            }
            Ok(Some(NfcEvent::LlcSdres { dev, services }))
        }
        NFC_EVENT_SE_ADDED => {
            // SE events carry the index in NFC_ATTR_SE_INDEX (the GET_SE
            // dump uses NFC_ATTR_SE).
            let attrs = msg.parse_attrs()?;
            let dev = get_u32(&attrs, NFC_ATTR_DEVICE_INDEX)?;
            let index = get_u32(&attrs, NFC_ATTR_SE_INDEX)?;
            let se_type = attrs
                .iter()
                .find(|a| a.attr_type() == NFC_ATTR_SE_TYPE)
                .map(|a| a.as_u32())
                .transpose()?
                .map(SeType::from_code)
                .unwrap_or(SeType::Unknown(0));
            Ok(Some(NfcEvent::SeAdded(
                dev,
                SecureElement { index, se_type },
            )))
        }
        NFC_EVENT_SE_REMOVED => {
            let attrs = msg.parse_attrs()?;
            let dev = get_u32(&attrs, NFC_ATTR_DEVICE_INDEX)?;
            let se_index = get_u32(&attrs, NFC_ATTR_SE_INDEX)?;
            Ok(Some(NfcEvent::SeRemoved(dev, se_index)))
        }
        NFC_EVENT_SE_CONNECTIVITY => {
            let attrs = msg.parse_attrs()?;
            let dev = get_u32(&attrs, NFC_ATTR_DEVICE_INDEX)?;
            let se_index = get_u32(&attrs, NFC_ATTR_SE_INDEX)?;
            Ok(Some(NfcEvent::SeConnectivity(dev, se_index)))
        }
        NFC_EVENT_SE_TRANSACTION => {
            let attrs = msg.parse_attrs()?;
            let dev = get_u32(&attrs, NFC_ATTR_DEVICE_INDEX)?;
            let se_index = get_u32(&attrs, NFC_ATTR_SE_INDEX)?;
            let aid = attrs
                .iter()
                .find(|a| a.attr_type() == NFC_ATTR_SE_AID)
                .map(|a| a.as_bytes().to_vec())
                .unwrap_or_default();
            let params = attrs
                .iter()
                .find(|a| a.attr_type() == NFC_ATTR_SE_PARAMS)
                .map(|a| a.as_bytes().to_vec())
                .unwrap_or_default();
            Ok(Some(NfcEvent::SeTransaction {
                dev,
                se_index,
                aid,
                params,
            }))
        }
        NFC_CMD_VENDOR => {
            let attrs = msg.parse_attrs()?;
            let dev = get_u32(&attrs, NFC_ATTR_DEVICE_INDEX)?;
            let vendor_id = get_u32(&attrs, NFC_ATTR_VENDOR_ID).unwrap_or(0);
            let subcmd = get_u32(&attrs, NFC_ATTR_VENDOR_SUBCMD).unwrap_or(0);
            let data = attrs
                .iter()
                .find(|a| a.attr_type() == NFC_ATTR_VENDOR_DATA)
                .map(|a| a.as_bytes().to_vec())
                .unwrap_or_default();
            Ok(Some(NfcEvent::Vendor {
                dev,
                vendor_id,
                subcmd,
                data,
            }))
        }
        other => Ok(Some(NfcEvent::Unknown {
            cmd: other,
            payload: msg
                .payload
                .get(nl::GENL_HDRLEN..)
                .unwrap_or_default()
                .to_vec(),
        })),
    }
}

fn get_u32(attrs: &[NlAttr], t: u16) -> NfcResult<u32> {
    attrs
        .iter()
        .find(|a| a.attr_type() == t)
        .ok_or(NfcError::MissingAttribute {
            name: "NFC_ATTR_DEVICE_INDEX",
        })?
        .as_u32()
        .map_err(NfcError::Netlink)
}

// Keep the compiler honest about the event-command set (9–14, 20, 22–25,
// vendor 29) documented in DESIGN.md.
#[allow(dead_code)]
const EVENT_COMMANDS: &[u8] = &[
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
];
