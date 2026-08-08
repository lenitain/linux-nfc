//! Integration tests for the NFC control plane: full happy path and every
//! error variant, driven through the injectable netlink transport.

mod common;

use common::fixtures::{ctrl as fctrl, event as fevent, nl as fnl};
use common::mock::{MockNetlink, NetlinkState, dump_with_seq, with_seq};

use linux_nfc::ctrl::{NFC_COMM_PASSIVE, Nfc};
use linux_nfc::device::{LlcParams, NfcEvent, ProtocolSet};
use linux_nfc::error::{Errno, NfcError};

/// Build an Nfc over a fresh mock whose family resolution succeeds.
fn nfc() -> (Nfc, NetlinkState) {
    let (transport, state) = MockNetlink::new();
    state.script(vec![with_seq(fnl::getfamily_reply(), 1)]);
    let nfc = Nfc::with_transport(Box::new(transport)).expect("family resolution");
    (nfc, state)
}

/// A pure ACK for a sequence number.
fn ack(seq: u32) -> Vec<u8> {
    let mut b = fnl::error_reply_eperm();
    b[8..12].copy_from_slice(&seq.to_ne_bytes());
    b[32..36].copy_from_slice(&0i32.to_ne_bytes());
    b
}

/// A kernel error reply.
fn kernel_err(errno: i32, seq: u32) -> Vec<u8> {
    let mut b = fnl::error_reply_eperm();
    b[8..12].copy_from_slice(&seq.to_ne_bytes());
    b[32..36].copy_from_slice(&errno.to_ne_bytes());
    b
}

#[test]
fn full_control_flow_happy_path() {
    let (mut nfc, state) = nfc();
    let mut target_dump = dump_with_seq(fctrl::get_target_dump_entry_full(), 5);
    target_dump.extend_from_slice(&with_seq(fnl::dump_done(), 5));
    state.script(vec![
        dump_with_seq(fnl::get_device_dump(), 2),
        ack(3),
        ack(4),
        target_dump,
        ack(6),
        ack(7),
        ack(8),
        ack(9),
    ]);

    let devs = nfc.devices().unwrap();
    assert_eq!(devs.len(), 2);
    assert_eq!(devs[0].name, "nfc0");
    assert!(devs[0].powered);

    nfc.dev_up(0).unwrap();
    nfc.start_poll(0, ProtocolSet::NFC_DEP).unwrap();

    let targets = nfc.targets(0).unwrap();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].sens_res, Some([0x04, 0x00]));

    nfc.activate_target(0, targets[0].index, 4, NFC_COMM_PASSIVE)
        .unwrap();
    nfc.deactivate_target(0, targets[0].index).unwrap();
    nfc.stop_poll(0).unwrap();
    nfc.dev_down(0).unwrap();
}

#[test]
fn dev_up_enodev_is_typed() {
    let (mut nfc, state) = nfc();
    state.script(vec![kernel_err(-19, 2)]); // -ENODEV
    let err = nfc.dev_up(99).unwrap_err();
    match err {
        NfcError::Kernel { errno, operation } => {
            assert_eq!(errno, Errno::ENODEV);
            assert_eq!(operation, "dev_up");
        }
        other => panic!("expected Kernel error, got {other:?}"),
    }
}

#[test]
fn start_poll_eperm_is_typed() {
    let (mut nfc, state) = nfc();
    state.script(vec![kernel_err(-1, 2)]); // -EPERM
    let err = nfc.start_poll(0, ProtocolSet::NFC_DEP).unwrap_err();
    match err {
        NfcError::Kernel { errno, operation } => {
            assert_eq!(errno, Errno::EPERM);
            assert_eq!(operation, "start_poll");
        }
        other => panic!("expected Kernel error, got {other:?}"),
    }
}

#[test]
fn llc_set_params_einprogress_after_linkup() {
    let (mut nfc, state) = nfc();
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
            assert_eq!(errno, Errno::EINPROGRESS);
            assert_eq!(operation, "llc_set_params");
        }
        other => panic!("expected Kernel error, got {other:?}"),
    }
}

#[test]
fn events_multiple_in_one_datagram_merged() {
    let (mut nfc, state) = nfc();
    let mut datagram = fevent::event_device_added();
    datagram.extend_from_slice(&fevent::event_targets_found());
    state.script_nowait(vec![datagram]);
    let events = nfc.events().unwrap();
    assert_eq!(events.len(), 2);
    assert!(matches!(&events[0], NfcEvent::DeviceAdded(_)));
    assert!(matches!(&events[1], NfcEvent::TargetsFound(0, t) if t.is_empty()));
}

#[test]
fn events_across_two_datagrams_merged() {
    let (mut nfc, state) = nfc();
    state.script_nowait(vec![
        fevent::event_device_added(),
        fevent::event_device_removed(),
    ]);
    let events = nfc.events().unwrap();
    assert_eq!(events.len(), 2);
    assert!(matches!(&events[0], NfcEvent::DeviceAdded(_)));
    assert!(matches!(&events[1], NfcEvent::DeviceRemoved(0)));
}
