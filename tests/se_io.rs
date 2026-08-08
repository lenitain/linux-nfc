//! Integration tests for the asynchronous SE_IO request/reply exchange.

mod common;

use common::fixtures::ctrl as fctrl;
use common::fixtures::nl as fnl;
use common::mock::{MockNetlink, NetlinkState, with_seq};

use linux_nfc::ctrl::{
    NFC_ATTR_DEVICE_INDEX, NFC_ATTR_SE_APDU, NFC_ATTR_SE_INDEX, NFC_CMD_SE_IO, Nfc,
};
use linux_nfc::nl::{self, GenlMsgHeader, NlAttr, NlMsgHeader};

fn nfc() -> (Nfc, NetlinkState) {
    let (transport, state) = MockNetlink::new();
    state.script(vec![with_seq(fnl::getfamily_reply(), 1)]);
    let nfc = Nfc::with_transport(Box::new(transport)).expect("family resolution");
    (nfc, state)
}

/// Build an SE_IO reply message with the given response APDU.
fn se_io_reply(dev: u32, idx: u32, apdu: &[u8], seq: u32) -> Vec<u8> {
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

#[test]
fn se_io_request_matches_fixture_bytes_and_parses_response() {
    let (mut nfc, state) = nfc();
    // ACK for the request (async doit returns immediately), then the reply
    state.script(vec![
        with_seq(fnl::error_reply_eperm(), 2) // ACK placeholder; set errno 0 below
            .into_iter()
            .collect::<Vec<_>>()
            .pipe(),
        se_io_reply(0, 1, &[0x90, 0x00], 2),
    ]);

    let resp = nfc.se_io(0, 1, &[0x00, 0xa4, 0x04]).unwrap();
    assert_eq!(resp, vec![0x90, 0x00]);

    // the request bytes match the fixture (with the impl's seq = 2)
    assert_eq!(
        state.sent().last(),
        Some(&with_seq(fctrl::se_io_request(), 2))
    );
}

trait PipeAck {
    fn pipe(self) -> Vec<u8>;
}
impl PipeAck for Vec<u8> {
    fn pipe(mut self) -> Vec<u8> {
        // set errno = 0 (ACK)
        self[32..36].copy_from_slice(&0i32.to_ne_bytes());
        self
    }
}

#[test]
fn se_io_reply_with_seq_zero_multicast_variant() {
    let (mut nfc, state) = nfc();
    state.script(vec![se_io_reply(0, 1, &[0x61, 0x6e], 0)]);
    let resp = nfc.se_io(0, 1, &[0x00, 0xa4, 0x04]).unwrap();
    assert_eq!(resp, vec![0x61, 0x6e]);
}

#[test]
fn se_io_wrong_device_reply_is_skipped() {
    let (mut nfc, state) = nfc();
    state.script(vec![
        se_io_reply(7, 7, &[0xde, 0xad], 2),
        se_io_reply(0, 1, &[0x90, 0x00], 2),
    ]);
    let resp = nfc.se_io(0, 1, &[0x00, 0xa4, 0x04]).unwrap();
    assert_eq!(resp, vec![0x90, 0x00]);
}
