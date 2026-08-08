//! Integration tests for LLC parameter access and SDP service queries.

mod common;

use common::fixtures::ctrl as fctrl;
use common::fixtures::event as fevent;
use common::fixtures::nl as fnl;
use common::mock::{MockNetlink, NetlinkState, with_seq};

use linux_nfc::ctrl::Nfc;
use linux_nfc::device::{LlcParams, NfcEvent};

fn nfc() -> (Nfc, NetlinkState) {
    let (transport, state) = MockNetlink::new();
    state.script(vec![with_seq(fnl::getfamily_reply(), 1)]);
    let nfc = Nfc::with_transport(Box::new(transport)).expect("family resolution");
    (nfc, state)
}

#[test]
fn llc_get_set_params_roundtrip() {
    let (mut nfc, state) = nfc();
    state.script(vec![with_seq(fctrl::llc_get_params_reply(), 2)]);
    let p = nfc.llc_get_params(0).unwrap();
    assert_eq!(
        p,
        LlcParams {
            lto: 0x64,
            rw: 0x01,
            miux: 0x003f
        }
    );

    // set params: ACK success, request bytes match fixture
    state.script(vec![with_seq(fnl::error_reply_eperm(), 3).pipe()]);
    nfc.llc_set_params(0, &p).unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fctrl::llc_set_params_request(), 3))
    );
}

trait PipeAck {
    fn pipe(self) -> Vec<u8>;
}
impl PipeAck for Vec<u8> {
    fn pipe(mut self) -> Vec<u8> {
        self[32..36].copy_from_slice(&0i32.to_ne_bytes());
        self
    }
}

#[test]
fn llc_sdreq_request_bytes_and_sdres_event() {
    let (mut nfc, state) = nfc();
    // ACK for the SDREQ request
    state.script(vec![with_seq(fnl::error_reply_eperm(), 2).pipe()]);
    nfc.llc_sdreq(0, "sn:", 0x10).unwrap();
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fctrl::llc_sdreq_request(), 2))
    );

    // the SDRES event arrives via multicast
    state.script_nowait(vec![fevent::event_llc_sdres()]);
    let events = nfc.events().unwrap();
    assert_eq!(events.len(), 1);
    match &events[0] {
        NfcEvent::LlcSdres { dev, services } => {
            assert_eq!(*dev, 0);
            assert_eq!(services.len(), 1);
            assert_eq!(services[0].uri, "sn:");
            assert_eq!(services[0].sap, 0x10);
        }
        other => panic!("expected LlcSdres, got {other:?}"),
    }
}
