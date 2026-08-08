//! # linux-nfc
//!
//! Complete mechanism layer for the Linux kernel NFC subsystem
//! (`CONFIG_NFC`): a generic netlink control plane (devices, targets,
//! secure elements, LLC, event multicast) plus an AF_NFC raw-socket NCI
//! data plane.
//!
//! The crate deliberately stops at the mechanism layer: event loops,
//! threading, and policy decisions are left to the caller. Raw escape
//! hatches (`as_fd`, `send_raw`/`recv_raw`, NCI raw bytes) are provided so
//! callers can integrate their own event loop without re-parsing anything
//! this crate already models.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]
#![cfg_attr(not(target_os = "linux"), allow(unused_imports))]
#![warn(missing_docs)]

#[cfg(not(target_os = "linux"))]
compile_error!("linux-nfc only supports Linux");

/// Generic netlink message layer (pure functions).
pub mod nl;

/// NCI message encode/decode (pure functions).
pub mod nci;

/// Typed errors for the control plane and the NCI data plane.
pub mod error;

/// Device, target, secure-element, LLC and event types.
pub mod device;

/// NFC control plane (netlink).
pub mod ctrl;

#[cfg(test)]
#[path = "ctrl_tests.rs"]
mod ctrl_tests;

/// AF_NFC raw-socket NCI data plane.
pub mod rawsock;

// ---------------------------------------------------------------------------
// Crate-root re-exports of the main entry types.
// ---------------------------------------------------------------------------

/// NFC control-plane client (netlink). See [`ctrl`] for details.
pub use crate::ctrl::Nfc;
/// Errors of the control plane.
pub use crate::error::{Errno, NciError, NfcError};
/// AF_NFC raw-socket NCI client. See [`rawsock`] for details.
pub use crate::rawsock::NciSocket;

/// Result alias for the NCI data plane.
pub use crate::error::NciResult;
/// Result alias for the control plane.
pub use crate::error::NfcResult;

/// Device, target, secure-element, LLC and event types.
pub use crate::device::{
    LlcParams, LlcSdpService, NfcDevice, NfcEvent, NfcTarget, Protocol, ProtocolSet, RawAttr,
    SeType, SecureElement,
};
/// NCI message types and the message itself.
pub use crate::nci::{NciMessage, NciMsgType, NciStatus, Pbf};
/// A raw-socket frame with the pseudo-header parsed off.
pub use crate::rawsock::{PayloadType, RawFrame, RxTx};
