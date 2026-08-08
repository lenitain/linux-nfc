//! Integration tests for NFC multicast event mapping: every event command
//! shape, multi-event reads, and unknown-command degradation.

mod common;

use common::fixtures::event as fevent;
use common::fixtures::nl as fnl;
use common::mock::{MockNetlink, NetlinkState, with_seq};

use linux_nfc::ctrl::Nfc;
use linux_nfc::device::{NfcEvent, SeType};

fn nfc() -> (Nfc, NetlinkState) {
    let (transport, state) = MockNetlink::new();
    state.script(vec![with_seq(fnl::getfamily_reply(), 1)]);
    let nfc = Nfc::with_transport(Box::new(transport)).expect("family resolution");
    (nfc, state)
}

#[test]
fn all_event_types_map_to_typed_events() {
    let (mut nfc, state) = nfc();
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
    assert!(matches!(&events[4], NfcEvent::TmActivated(0, p) if p.bits() == 0x20));
    assert!(matches!(&events[5], NfcEvent::TmDeactivated(0)));
    match &events[6] {
        NfcEvent::LlcSdres { dev, services } => {
            assert_eq!(*dev, 0);
            assert_eq!(
                services,
                &vec![linux_nfc::device::LlcSdpService {
                    uri: "sn:".into(),
                    sap: 0x10
                }]
            );
        }
        other => panic!("expected LlcSdres, got {other:?}"),
    }
    assert!(
        matches!(&events[7], NfcEvent::SeAdded(0, se) if se.index == 1 && se.se_type == SeType::Uicc)
    );
    assert!(matches!(&events[8], NfcEvent::SeRemoved(0, 1)));
    assert!(matches!(&events[9], NfcEvent::SeConnectivity(0, 1)));
    match &events[10] {
        NfcEvent::SeTransaction {
            dev,
            se_index,
            aid,
            params,
        } => {
            assert_eq!((*dev, *se_index), (0, 1));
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
            assert_eq!((*dev, *vendor_id, *subcmd), (0, 0x4fcc, 1));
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
fn eagain_returns_empty_event_list() {
    let (mut nfc, _state) = nfc();
    assert!(nfc.events().unwrap().is_empty());
}

#[test]
fn unknown_event_does_not_fail_batch() {
    let (mut nfc, state) = nfc();
    state.script_nowait(vec![fevent::event_unknown(), fevent::event_device_added()]);
    let events = nfc.events().unwrap();
    assert_eq!(events.len(), 2);
    assert!(matches!(&events[0], NfcEvent::Unknown { cmd: 99, .. }));
    assert!(matches!(&events[1], NfcEvent::DeviceAdded(_)));
}
