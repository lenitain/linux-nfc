//! Shared test support for integration tests.
//!
//! - `fixtures` — the P0 fixture suite: hand-computed expected bytes for
//!   the netlink message layer, NCI frames, and the raw-socket
//!   pseudo-header (same files are `include!`d into the library unit tests).
//! - `mock` — injectable scripted transports for the control plane and the
//!   AF_NFC data plane, plus byte-patching helpers.
pub mod fixtures;
pub mod mock;
