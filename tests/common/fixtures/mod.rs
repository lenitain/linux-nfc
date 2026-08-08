//! P0 fixtures — kernel behaviour locked into bytes.
//!
//! Submodules:
//! - [`nl`]    — generic netlink message-layer expected bytes (nlmsghdr /
//!   genlmsghdr / nlattr), family-resolution reply, dump reply, `NLMSG_ERROR`,
//!   multicast group id / bind mask.
//! - [`ctrl`]  — NFC control-plane command message bytes (START_POLL three
//!   shapes, SE_IO request+reply, LLC GET/SET_PARAMS, LLC_SDREQ nested,
//!   SE enable/disable, activate/deactivate, GET_TARGET/GET_SE dumps).
//! - [`event`] — NFC multicast event message bytes (all 12 event commands +
//!   unknown-command degradation).
//! - [`nci`]   — NCI message header bit-fields and payload-length boundaries.
//! - [`raw`]   — AF_NFC raw-socket 2-byte pseudo-header bit combinations.
//!
//! Fixture helpers are pure data; any single test references a subset, so
//! dead-code warnings are expected and suppressed here.
#![allow(dead_code)]

pub mod ctrl;
pub mod event;
pub mod nci;
pub mod nl;
pub mod raw;
