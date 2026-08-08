//! Unit tests for the NFC control plane, driven through an injected mock
//! transport and the P0 fixture bytes.

#![cfg(test)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::rc::Rc;

use crate::ctrl::{
    NFC_ATTR_DEVICE_INDEX, NFC_ATTR_SE_APDU, NFC_ATTR_SE_INDEX, NFC_CMD_SE_IO, NetlinkTransport,
    Nfc, parse_event,
};
use crate::device::{LlcParams, NfcDevice, NfcEvent, ProtocolSet, SeType};
use crate::error::NfcError;
use crate::nl::{self, GenlMsgHeader, NlAttr, NlMsgHeader};

// P0 fixture bytes, shared verbatim with the integration tests. Each
// fixture file is included as its own module (they define overlapping
// constants).
#[allow(dead_code)]
mod fctrl {
    include!("../tests/common/fixtures/ctrl.rs");
}
#[allow(dead_code)]
mod fevent {
    include!("../tests/common/fixtures/event.rs");
}
#[allow(dead_code)]
mod fnl {
    include!("../tests/common/fixtures/nl.rs");
}
use fctrl as fx;

/// Patch the sequence number field of a netlink message byte stream.
fn with_seq(mut bytes: Vec<u8>, seq: u32) -> Vec<u8> {
    bytes[8..12].copy_from_slice(&seq.to_ne_bytes());
    bytes
}

/// Shared, inspectable state of the mock transport.
#[derive(Default)]
struct MockState {
    sent: Rc<RefCell<Vec<Vec<u8>>>>,
    inbound: Rc<RefCell<VecDeque<Vec<u8>>>>,
    nowait: Rc<RefCell<VecDeque<Vec<u8>>>>,
    join_calls: Rc<RefCell<Vec<u32>>>,
}

/// Patch the sequence field of every message in a concatenated dump.
fn dump_with_seq(concat: Vec<u8>, seq: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut off = 0usize;
    while off < concat.len() {
        let len = u32::from_ne_bytes(concat[off..off + 4].try_into().unwrap()) as usize;
        let mut msg = concat[off..off + len].to_vec();
        msg[8..12].copy_from_slice(&seq.to_ne_bytes());
        out.extend_from_slice(&msg);
        off += (len + 3) & !3;
    }
    out
}

/// Scripted transport: records sends, plays back scripted datagrams.
struct MockTransport {
    state: MockState,
}

impl MockTransport {
    fn new() -> (Self, MockState) {
        let state = MockState::default();
        let transport = MockTransport {
            state: MockState {
                sent: Rc::clone(&state.sent),
                inbound: Rc::clone(&state.inbound),
                nowait: Rc::clone(&state.nowait),
                join_calls: Rc::clone(&state.join_calls),
            },
        };
        (transport, state)
    }
}

impl MockState {
    fn script(&self, datagrams: Vec<Vec<u8>>) {
        self.inbound.borrow_mut().extend(datagrams);
    }
    fn script_nowait(&self, datagrams: Vec<Vec<u8>>) {
        self.nowait.borrow_mut().extend(datagrams);
    }
    fn sent(&self) -> Vec<Vec<u8>> {
        self.sent.borrow().clone()
    }
    fn join_calls(&self) -> Vec<u32> {
        self.join_calls.borrow().clone()
    }
}

impl NetlinkTransport for MockTransport {
    fn send(&mut self, msg: &[u8]) -> io::Result<()> {
        self.state.sent.borrow_mut().push(msg.to_vec());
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
    fn recv_nowait(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.state.nowait.borrow_mut().pop_front() {
            Some(d) => {
                let n = d.len().min(buf.len());
                buf[..n].copy_from_slice(&d[..n]);
                Ok(n)
            }
            None => Err(io::Error::from(io::ErrorKind::WouldBlock)),
        }
    }
    fn join_group(&mut self, group: u32) -> io::Result<()> {
        self.state.join_calls.borrow_mut().push(group);
        Ok(())
    }
}

/// A pure ACK (`NLMSG_ERROR` errno 0) for a sequence number.
fn ack(seq: u32) -> Vec<u8> {
    let mut b = fnl::error_reply_eperm();
    b[8..12].copy_from_slice(&seq.to_ne_bytes());
    b[32..36].copy_from_slice(&0i32.to_ne_bytes());
    b
}

/// A kernel error reply (`NLMSG_ERROR` with negative errno).
fn kernel_err(errno: i32, seq: u32) -> Vec<u8> {
    let mut b = fnl::error_reply_eperm();
    b[8..12].copy_from_slice(&seq.to_ne_bytes());
    b[32..36].copy_from_slice(&errno.to_ne_bytes());
    b
}

/// Build an `SE_IO` reply message (unicast seq or multicast seq 0).
fn se_io_reply_msg(dev: u32, idx: u32, apdu: &[u8], seq: u32) -> Vec<u8> {
    let mut payload = GenlMsgHeader {
        cmd: NFC_CMD_SE_IO,
        version: 1,
        reserved: 0,
    }
    .encode()
    .to_vec();
    for a in [
        NlAttr::new(NFC_ATTR_DEVICE_INDEX, &dev.to_ne_bytes()),
        NlAttr::new(NFC_ATTR_SE_INDEX, &idx.to_ne_bytes()),
        NlAttr::new(NFC_ATTR_SE_APDU, apdu),
    ] {
        payload.extend_from_slice(&a.encode());
    }
    let header = NlMsgHeader {
        nlmsg_len: (nl::NLMSG_HDRLEN + payload.len()) as u32,
        nlmsg_type: fnl::NFC_FAMILY_ID,
        nlmsg_flags: 0,
        nlmsg_seq: seq,
        nlmsg_pid: 0,
    };
    let mut out = header.encode().to_vec();
    out.extend_from_slice(&payload);
    out
}

/// Build an `Nfc` over a fresh mock; returns `(nfc, state)`.
fn nfc_with() -> (Nfc, MockState) {
    let (transport, state) = MockTransport::new();
    state.script(vec![with_seq(fnl::getfamily_reply(), 1)]);
    let nfc = Nfc::with_transport(Box::new(transport)).expect("family resolution");
    (nfc, state)
}

// ---------------------------------------------------------------------------
// Family resolution
// ---------------------------------------------------------------------------

#[test]
fn resolve_family_from_fixture_reply() {
    let (nfc, state) = nfc_with();
    assert_eq!(nfc.family_id(), fnl::NFC_FAMILY_ID);
    assert_eq!(nfc.events_group_id(), fnl::EVENTS_GROUP_ID);
    // subscription joins the "events" group id; GETFAMILY used seq 1
    assert_eq!(state.join_calls(), vec![fnl::EVENTS_GROUP_ID]);
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fnl::getfamily_request(), 1))
    );
    assert!(nfc.as_fd().is_none()); // mock has no fd
}

#[test]
fn family_not_found_returns_family_not_found() {
    let (transport, state) = MockTransport::new();
    state.script(vec![kernel_err(-2, 1)]); // -ENOENT
    let err = Nfc::with_transport(Box::new(transport)).unwrap_err();
    assert!(matches!(err, NfcError::FamilyNotFound), "{err:?}");
}

#[test]
fn missing_events_group_is_explicit_error() {
    // family reply with the MCAST_GROUPS attr removed (trim to offset 44)
    let mut trimmed = with_seq(fnl::getfamily_reply()[..44].to_vec(), 1);
    trimmed[0..4].copy_from_slice(&44u32.to_ne_bytes()); // nlmsg_len = 44
    let (transport, state) = MockTransport::new();
    state.script(vec![trimmed]);
    let err = Nfc::with_transport(Box::new(transport)).unwrap_err();
    assert!(matches!(err, NfcError::MulticastGroupNotFound), "{err:?}");
}

#[test]
fn family_reply_with_wrong_name_is_family_not_found() {
    // patch family name "nfc" -> "xyz" (bytes 28..32 in the reply)
    let mut reply = with_seq(fnl::getfamily_reply(), 1);
    // name payload is at offset 32 ("nfc\0")
    reply[32..35].copy_from_slice(b"xyz");
    let (transport, state) = MockTransport::new();
    state.script(vec![reply]);
    let err = Nfc::with_transport(Box::new(transport)).unwrap_err();
    assert!(matches!(err, NfcError::FamilyNotFound), "{err:?}");
}

// ---------------------------------------------------------------------------
// Devices
// ---------------------------------------------------------------------------

#[test]
fn devices_dump_parses_entries() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![dump_with_seq(fnl::get_device_dump(), 2)]);
    let devs = nfc.devices().unwrap();
    assert_eq!(devs.len(), 2);
    assert_eq!(
        devs[0],
        NfcDevice {
            index: 0,
            name: "nfc0".into(),
            protocols: ProtocolSet::from_bits_truncate(0xe0),
            powered: true,
        }
    );
    assert_eq!(devs[1].name, "nfc1");
    assert!(!devs[1].powered);
    // dump request sent with seq 2 (GETFAMILY consumed seq 1)
    let sent = state.sent();
    assert_eq!(
        sent.last(),
        Some(&with_seq(fx::get_device_dump_request(), 2))
    );
}

#[test]
fn dev_up_sends_expected_bytes_and_accepts_ack() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2)]);
    nfc.dev_up(0).unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fnl::dev_up_request(), 2))
    );
}

#[test]
fn dev_up_kernel_error_is_typed() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![kernel_err(-16, 2)]); // -EBUSY
    let err = nfc.dev_up(0).unwrap_err();
    match err {
        NfcError::Kernel { errno, operation } => {
            assert_eq!(errno, crate::error::Errno::EBUSY);
            assert_eq!(operation, "dev_up");
        }
        other => panic!("expected Kernel error, got {other:?}"),
    }
}

#[test]
fn events_arriving_during_command_are_buffered_and_recovered() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![fevent::event_device_added(), ack(2)]);
    nfc.dev_up(0).unwrap();
    let events = nfc.events().unwrap();
    assert_eq!(events.len(), 1);
    match &events[0] {
        NfcEvent::DeviceAdded(d) => assert_eq!(d.index, 0),
        other => panic!("expected DeviceAdded, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// START_POLL shapes
// ---------------------------------------------------------------------------

#[test]
fn start_poll_shapes_match_fixtures() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2)]);
    nfc.start_poll(0, ProtocolSet::NFC_DEP).unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fx::start_poll_request(), 2))
    );

    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2)]);
    nfc.start_poll_target(0, ProtocolSet::NFC_DEP).unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fx::start_poll_target_request(), 2))
    );

    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2)]);
    nfc.start_poll_both(0, ProtocolSet::NFC_DEP, ProtocolSet::ISO14443)
        .unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fx::start_poll_both_request(), 2))
    );
}

#[test]
fn start_poll_empty_protocols_rejected_without_send() {
    let (mut nfc, state) = nfc_with();
    assert!(matches!(
        nfc.start_poll(0, ProtocolSet::empty()),
        Err(NfcError::NoProtocols)
    ));
    assert!(matches!(
        nfc.start_poll_target(0, ProtocolSet::empty()),
        Err(NfcError::NoProtocols)
    ));
    assert!(matches!(
        nfc.start_poll_both(0, ProtocolSet::empty(), ProtocolSet::empty()),
        Err(NfcError::NoProtocols)
    ));
    assert!(state.sent().len() == 1); // only the GETFAMILY request
}

#[test]
fn start_poll_kernel_busy_is_typed() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![kernel_err(-16, 2)]);
    let err = nfc.start_poll(0, ProtocolSet::NFC_DEP).unwrap_err();
    match err {
        NfcError::Kernel { errno, operation } => {
            assert_eq!(errno, crate::error::Errno::EBUSY);
            assert_eq!(operation, "start_poll");
        }
        other => panic!("expected Kernel error, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Targets
// ---------------------------------------------------------------------------

#[test]
fn targets_dump_parses_full_and_minimal() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![
        dump_with_seq(fx::get_target_dump_entry_full(), 2),
        dump_with_seq(fx::get_target_dump_entry_minimal(), 2),
        with_seq(fnl::dump_done(), 2),
    ]);
    let targets = nfc.targets(0).unwrap();
    assert_eq!(targets.len(), 2);

    let full = &targets[0];
    assert_eq!(full.index, 1);
    assert_eq!(full.protocols, ProtocolSet::from_bits_truncate(0x20));
    assert_eq!(full.sens_res, Some([0x04, 0x00]));
    assert_eq!(full.sel_res, Some(0x20));
    assert_eq!(full.nfcid1, Some(vec![0x04, 0x7d, 0x14, 0x3a]));
    assert_eq!(full.ats, Some(vec![0x78, 0x00, 0x91, 0x02]));
    assert!(full.raw.is_empty());

    let minimal = &targets[1];
    assert_eq!(minimal.index, 1);
    assert_eq!(minimal.sens_res, None);
    assert_eq!(minimal.sel_res, None);
    assert_eq!(minimal.ats, None);
    assert_eq!(minimal.nfcid1, Some(vec![0x04, 0x7d, 0x14, 0x3a]));
}

#[test]
fn activate_and_deactivate_match_fixtures() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2)]);
    nfc.activate_target(0, 2, 4, crate::ctrl::NFC_COMM_PASSIVE)
        .unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fx::activate_target_request(), 2))
    );

    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2)]);
    nfc.deactivate_target(0, 2).unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fx::deactivate_target_request(), 2))
    );
}

// ---------------------------------------------------------------------------
// LLC
// ---------------------------------------------------------------------------

#[test]
fn llc_get_params_parses_reply() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![with_seq(fx::llc_get_params_reply(), 2)]);
    let p = nfc.llc_get_params(0).unwrap();
    assert_eq!(
        p,
        LlcParams {
            lto: 0x64,
            rw: 0x01,
            miux: 0x003f
        }
    );
}

#[test]
fn llc_set_params_matches_fixture() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2)]);
    nfc.llc_set_params(
        0,
        &LlcParams {
            lto: 0x64,
            rw: 0x01,
            miux: 0x003f,
        },
    )
    .unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fx::llc_set_params_request(), 2))
    );
}

#[test]
fn llc_sdreq_matches_fixture() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2)]);
    nfc.llc_sdreq(0, "sn:", 0x10).unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fx::llc_sdreq_request(), 2))
    );
}

#[test]
fn llc_set_params_after_linkup_inprogress_is_typed() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![kernel_err(-115, 2)]); // -EINPROGRESS
    let err = nfc
        .llc_set_params(
            0,
            &LlcParams {
                lto: 1,
                rw: 1,
                miux: 0,
            },
        )
        .unwrap_err();
    match err {
        NfcError::Kernel { errno, operation } => {
            assert_eq!(errno, crate::error::Errno::EINPROGRESS);
            assert_eq!(operation, "llc_set_params");
        }
        other => panic!("expected Kernel error, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Secure elements
// ---------------------------------------------------------------------------

#[test]
fn secure_elements_dump_parses() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![
        dump_with_seq(fx::get_se_dump_entry(), 2),
        with_seq(fnl::dump_done(), 2),
    ]);
    let ses = nfc.secure_elements(0).unwrap();
    assert_eq!(ses.len(), 1);
    assert_eq!(ses[0].index, 1);
    assert_eq!(ses[0].se_type, SeType::Uicc);
}

#[test]
fn enable_disable_se_match_fixtures() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2)]);
    nfc.enable_se(0, 1).unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fx::enable_se_request(), 2))
    );

    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2)]);
    nfc.disable_se(0, 1).unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fx::disable_se_request(), 2))
    );
}

#[test]
fn se_io_roundtrip_with_unicast_reply() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2), se_io_reply_msg(0, 1, &[0x90, 0x00], 2)]);
    let resp = nfc.se_io(0, 1, &[0x00, 0xa4, 0x04]).unwrap();
    assert_eq!(resp, vec![0x90, 0x00]);
    assert_eq!(state.sent().last(), Some(&with_seq(fx::se_io_request(), 2)));
}

#[test]
fn se_io_roundtrip_with_multicast_reply() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![ack(2), se_io_reply_msg(0, 1, &[0x90, 0x00], 0)]);
    let resp = nfc.se_io(0, 1, &[0x00, 0xa4, 0x04]).unwrap();
    assert_eq!(resp, vec![0x90, 0x00]);
}

#[test]
fn se_io_wrong_dev_or_se_is_skipped() {
    let (mut nfc, state) = nfc_with();
    // a reply for a different device/SE must not satisfy our wait
    state.script(vec![
        ack(2),
        se_io_reply_msg(7, 7, &[0xde, 0xad], 2), // wrong dev/se, matching seq
        se_io_reply_msg(0, 1, &[0x90, 0x00], 2),
    ]);
    let resp = nfc.se_io(0, 1, &[0x00, 0xa4, 0x04]).unwrap();
    assert_eq!(resp, vec![0x90, 0x00]);
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

#[test]
fn events_eagain_returns_empty() {
    let (mut nfc, _state) = nfc_with();
    assert!(nfc.events().unwrap().is_empty());
}

#[test]
fn events_parse_all_types() {
    let (mut nfc, state) = nfc_with();
    state.script_nowait(vec![
        fevent::event_device_added(),
        fevent::event_device_removed(),
        fevent::event_targets_found(),
        fevent::event_target_lost(),
        fevent::event_tm_activated(),
        fevent::event_tm_deactivated(),
        fevent::event_llc_sdres(),
        fevent::event_se_added(),
        fevent::event_se_removed(),
        fevent::event_se_connectivity(),
        fevent::event_se_transaction(),
        fevent::event_vendor(),
        fevent::event_unknown(),
    ]);
    let events = nfc.events().unwrap();

    assert_eq!(events.len(), 13);
    assert!(matches!(&events[0], NfcEvent::DeviceAdded(d) if d.index == 0));
    assert!(matches!(&events[1], NfcEvent::DeviceRemoved(0)));
    assert!(matches!(&events[2], NfcEvent::TargetsFound(0, t) if t.is_empty()));
    assert!(matches!(&events[3], NfcEvent::TargetLost(0, 1)));
    assert!(matches!(&events[4], NfcEvent::TmActivated(0, p) if !p.is_empty()));
    assert!(matches!(&events[5], NfcEvent::TmDeactivated(0)));
    match &events[6] {
        NfcEvent::LlcSdres { dev, services } => {
            assert_eq!(*dev, 0);
            assert_eq!(services.len(), 1);
            assert_eq!(services[0].uri, "sn:");
            assert_eq!(services[0].sap, 0x10);
        }
        other => panic!("expected LlcSdres, got {other:?}"),
    }
    assert!(matches!(&events[7], NfcEvent::SeAdded(0, se) if se.se_type == SeType::Uicc));
    assert!(matches!(&events[8], NfcEvent::SeRemoved(0, 1)));
    assert!(matches!(&events[9], NfcEvent::SeConnectivity(0, 1)));
    match &events[10] {
        NfcEvent::SeTransaction {
            dev,
            se_index,
            aid,
            params,
        } => {
            assert_eq!(*dev, 0);
            assert_eq!(*se_index, 1);
            assert_eq!(aid, &vec![0xa0, 0x00, 0x00, 0x00, 0x03]);
            assert_eq!(params, &vec![0x01, 0x02]);
        }
        other => panic!("expected SeTransaction, got {other:?}"),
    }
    match &events[11] {
        NfcEvent::Vendor {
            dev,
            vendor_id,
            subcmd,
            data,
        } => {
            assert_eq!(*dev, 0);
            assert_eq!(*vendor_id, 0x4fcc);
            assert_eq!(*subcmd, 1);
            assert_eq!(data, &vec![0xde, 0xad]);
        }
        other => panic!("expected Vendor, got {other:?}"),
    }
    match &events[12] {
        NfcEvent::Unknown { cmd, payload } => {
            assert_eq!(*cmd, 99);
            assert_eq!(
                payload,
                &vec![0x08, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00]
            );
        }
        other => panic!("expected Unknown, got {other:?}"),
    }
}

#[test]
fn parse_event_directly_on_fixtures() {
    let (m, _) = nl::NlMsg::decode(&fevent::event_tm_activated()).unwrap();
    let ev = parse_event(&m).unwrap().unwrap();
    assert_eq!(ev.name(), "TM_ACTIVATED");

    let (m, _) = nl::NlMsg::decode(&fevent::event_unknown()).unwrap();
    let ev = parse_event(&m).unwrap().unwrap();
    assert_eq!(ev.name(), "UNKNOWN");
}

#[test]
fn send_raw_and_recv_raw_escape_hatches() {
    let (mut nfc, state) = nfc_with();
    state.script(vec![fevent::event_device_added()]);
    nfc.send_raw(b"hello").unwrap();
    assert_eq!(state.sent().last(), Some(&b"hello".to_vec()));
    let raw = nfc.recv_raw().unwrap();
    assert_eq!(raw, fevent::event_device_added());
}
