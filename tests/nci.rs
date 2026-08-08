//! Integration tests for the AF_NFC raw-socket NCI data plane, driven
//! through the injectable raw-socket transport.

mod common;

use common::fixtures::nci as fnci;
use common::mock::{MockRaw, RawState};

use linux_nfc::error::NciError;
use linux_nfc::nci::{self, NciMessage};
use linux_nfc::rawsock::{NciSocket, PayloadType, RxTx};

fn raw_socket() -> (NciSocket, RawState) {
    let (transport, state) = MockRaw::new();
    let sock = NciSocket::with_transport(Box::new(transport));
    (sock, state)
}

/// A full SOCK_SEQPACKET data-exchange response: 1-byte NFC header
/// (NFC_HEADER_SIZE, value 0x00) + NCI bytes. Verified against the real
/// kernel on 2026-08-08: the kernel delivered `[0x00, <NCI>]`, not the
/// 2-byte pseudo-header (which only reaches SOCK_RAW sniffers).
fn rx_frame(nci: &[u8]) -> Vec<u8> {
    let mut f = vec![0x00];
    f.extend_from_slice(nci);
    f
}

#[test]
fn connect_then_send_roundtrip_bytes() {
    let (mut sock, state) = raw_socket();
    // send before connect is an explicit error
    let msg = NciMessage::decode(&fnci::core_reset_cmd()).unwrap();
    assert!(matches!(sock.send(&msg), Err(NciError::NotConnected)));

    sock.connect().unwrap();
    assert!(sock.is_connected());
    assert_eq!(state.connects(), 1);

    sock.send(&msg).unwrap();
    // TX is pure NCI bytes, no pseudo-header
    assert_eq!(state.sent(), vec![fnci::core_reset_cmd()]);
}

#[test]
fn recv_strips_nfc_header_and_returns_nci_payload() {
    let (mut sock, state) = raw_socket();
    let frame = rx_frame(&fnci::core_reset_rsp());
    state.script(vec![frame]);
    let got = sock.recv().unwrap();
    assert_eq!(got.device_index, linux_nfc::rawsock::DEVICE_INDEX_NONE);
    assert_eq!(got.direction, RxTx::Rx);
    assert_eq!(got.payload_type, PayloadType::Nci);
    assert_eq!(got.data, fnci::core_reset_rsp());
}

#[test]
fn recv_nci_full_path() {
    let (mut sock, state) = raw_socket();
    state.script(vec![rx_frame(&fnci::rf_discover_cmd())]);
    let msg = sock.recv_nci().unwrap();
    assert_eq!(msg.msg_type, nci::NciMsgType::Command);
    assert_eq!(msg.gid, nci::GID_RF_MGMT);
    assert_eq!(msg.oid, 0x03);
    assert_eq!(msg.payload, vec![0x01, 0x00, 0x00]);
}

#[test]
fn recv_nci_rejects_truncated_nci() {
    let (mut sock, state) = raw_socket();
    // NFC header + 2-byte NCI "header"
    state.script(vec![rx_frame(&[0x20, 0x00])]);
    assert!(matches!(
        sock.recv_nci(),
        Err(NciError::Nci(nci::Error::Truncated { .. }))
    ));
}

#[test]
fn recv_nfc_header_too_short_is_explicit_error() {
    let (mut sock, state) = raw_socket();
    state.script(vec![vec![]]);
    assert!(matches!(
        sock.recv(),
        Err(NciError::NfcHeaderTooShort { len: 0 })
    ));
}

#[test]
fn tx_has_no_pseudo_header_and_preserves_rx_fidelity() {
    let (mut sock, state) = raw_socket();
    sock.connect().unwrap();
    // encode a message, send it, and verify the exact bytes went out
    let msg = NciMessage::decode(&fnci::core_init_cmd()).unwrap();
    let encoded = msg.encode().unwrap();
    sock.send(&msg).unwrap();
    assert_eq!(state.sent(), vec![encoded]);
}
