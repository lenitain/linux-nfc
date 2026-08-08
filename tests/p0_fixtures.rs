//! P0 exit gate: the fixture suite compiles and every "correctness point"
//! in DESIGN.md has at least one fixture behind it.
//!
//! Later phases (P1–P7) assert the implementation against these same bytes.

mod common;

use common::fixtures::{ctrl, event, nci, nl, raw};

#[test]
fn netlink_message_layer_fixtures_exist() {
    // GETFAMILY request (family resolution request path)
    assert_eq!(nl::getfamily_request().len(), nl::GETFAMILY_REQUEST_LEN);
    // a plain command request (DEV_UP) with a u32 attribute
    assert_eq!(nl::dev_up_request().len(), nl::DEV_UP_REQUEST_LEN);
    // family-resolution reply: FAMILY_ID / VERSION / MCAST_GROUPS nested,
    // with an "events" group and a fake group; the kernel sends the
    // MCAST_GROUPS attr WITHOUT NLA_F_NESTED (nla_nest_start_noflag) and
    // wraps each group in an indexed container (captured bytes, 2026-08-08)
    let reply = nl::getfamily_reply();
    assert_eq!(reply.len(), nl::GETFAMILY_REPLY_LEN);
    assert!(
        reply.windows(4).any(|w| w == [0x34, 0x00, 0x07, 0x00]),
        "MCAST_GROUPS header (len=52, type=7, no NLA_F_NESTED)"
    );
    assert!(reply.windows(7).any(|w| w == b"events\0"));
    // multicast subscription: join the "events" group id
    assert_eq!(nl::EVENTS_GROUP_ID, 2);
    assert_eq!(nl::FAKE_GROUP_ID, 3);
    // dump reply: two NLM_F_MULTI entries + NLMSG_DONE
    let dump = nl::get_device_dump();
    assert_eq!(dump.len(), nl::GET_DEVICE_DUMP_LEN);
    assert_eq!(nl::dump_device_0().len(), nl::DUMP_ENTRY_LEN);
    assert_eq!(nl::dump_device_1().len(), nl::DUMP_ENTRY_LEN);
    assert_eq!(nl::dump_done().len(), nl::DUMP_DONE_LEN);
    // NLMSG_ERROR errno pass-through cases
    assert_eq!(nl::error_reply_eperm().len(), nl::ERROR_REPLY_LEN);
    for &(errno, bytes, _name) in nl::ERRNO_CASES {
        assert_eq!(i32::from_ne_bytes(bytes), errno);
    }
}

#[test]
fn control_plane_command_fixtures_exist() {
    // START_POLL three shapes use the right attributes
    assert!(
        ctrl::start_poll_request()
            .windows(4)
            .any(|w| w == [0x08, 0x00, 0x03, 0x00])
    );
    assert!(
        ctrl::start_poll_target_request()
            .windows(4)
            .any(|w| w == [0x08, 0x00, 0x0e, 0x00])
    );
    let both = ctrl::start_poll_both_request();
    assert!(both.windows(4).any(|w| w == [0x08, 0x00, 0x0d, 0x00]));
    assert!(both.windows(4).any(|w| w == [0x08, 0x00, 0x0e, 0x00]));
    // SE_IO request + reply are two messages with the same cmd
    assert_eq!(ctrl::se_io_request().len(), 44);
    assert_eq!(ctrl::se_io_reply().len(), 44);
    assert!(
        ctrl::se_io_request()
            .windows(4)
            .any(|w| w == [0x07, 0x00, 0x19, 0x00])
    );
    assert!(
        ctrl::se_io_reply()
            .windows(4)
            .any(|w| w == [0x06, 0x00, 0x19, 0x00])
    );
    // LLC_SDREQ nested attribute
    assert!(
        ctrl::llc_sdreq_request()
            .windows(4)
            .any(|w| w == [0x14, 0x00, 0x13, 0x80])
    );
    assert_eq!(ctrl::llc_sdreq_request().len(), 48);
    // LLC params shapes
    assert_eq!(ctrl::llc_get_params_reply().len(), 52);
    assert_eq!(ctrl::llc_set_params_request().len(), 52);
    // SE enable/disable, activate/deactivate, dumps
    assert_eq!(ctrl::enable_se_request().len(), 36);
    assert_eq!(ctrl::disable_se_request().len(), 36);
    assert_eq!(ctrl::activate_target_request().len(), 52);
    assert_eq!(ctrl::deactivate_target_request().len(), 36);
    assert_eq!(ctrl::get_device_dump_request().len(), 20);
    assert_eq!(ctrl::get_target_dump_request().len(), 28);
    assert_eq!(ctrl::get_se_dump_request().len(), 28);
    assert_eq!(ctrl::get_se_dump_entry().len(), 44);
    // target optional attributes: full vs minimal entries
    assert_eq!(ctrl::get_target_dump_entry_full().len(), 76);
    assert_eq!(ctrl::get_target_dump_entry_minimal().len(), 52);
    // stop_poll / dev_down shapes
    assert_eq!(ctrl::stop_poll_request().len(), 28);
    assert_eq!(ctrl::dev_down_request().len(), 28);
}

#[test]
fn event_fixtures_cover_every_event_command_and_unknown_degradation() {
    // all 12 event commands (9-14, 20, 22-25, vendor 29)
    assert_eq!(
        event::event_commands(),
        vec![9, 10, 11, 12, 13, 14, 20, 22, 23, 24, 25, 29]
    );
    assert_eq!(event::event_device_added().len(), 48);
    assert_eq!(event::event_device_removed().len(), 28);
    assert_eq!(event::event_targets_found().len(), 28);
    assert_eq!(event::event_target_lost().len(), 36);
    assert_eq!(event::event_tm_activated().len(), 36);
    assert_eq!(event::event_tm_deactivated().len(), 28);
    assert_eq!(event::event_llc_sdres().len(), 48);
    assert!(
        event::event_llc_sdres()
            .windows(4)
            .any(|w| w == [0x14, 0x00, 0x13, 0x80])
    );
    assert_eq!(event::event_se_added().len(), 44);
    assert_eq!(event::event_se_removed().len(), 36);
    assert_eq!(event::event_se_connectivity().len(), 36);
    assert_eq!(event::event_se_transaction().len(), 56);
    assert_eq!(event::event_vendor().len(), 52);
    // unknown command must degrade to Unknown (preserve raw), not fail
    assert_eq!(event::event_unknown().len(), 28);
    assert_eq!(event::NFC_SE_UICC, 0x1);
    assert_eq!(event::NFC_SE_EMBEDDED, 0x2);
}

#[test]
fn nci_fixtures_cover_header_bitfields_and_boundaries() {
    // header bit-fields: every MT × PBF × GID × OID boundary variant
    for (mt, pbf, gid, oid) in nci::ctrl_variants() {
        let hdr = nci::ctrl_header(mt, pbf, gid, oid, 0);
        assert_eq!(hdr[0], (mt << 5) | (pbf << 4) | gid);
        assert_eq!(hdr[1], oid);
    }
    // data header ConnID boundaries
    for (mt, pbf, conn_id) in nci::data_variants() {
        let hdr = nci::data_header(mt, pbf, conn_id, 0, 0);
        assert_eq!(hdr[0], (mt << 5) | (pbf << 4) | (conn_id & 0x0f));
    }
    // payload-length boundaries: 0 / 1 / 255 accepted, 256 rejected
    for (len, accepted) in nci::payload_length_cases() {
        assert_eq!(len <= nci::NCI_MAX_PAYLOAD_SIZE, accepted, "len {len}");
    }
    // status codes, all named values plus unknown preservation
    assert_eq!(nci::status_codes().len(), 21);
    assert_eq!(nci::UNKNOWN_STATUS, 0x7f);
    // kernel-selftest byte strings
    assert_eq!(nci::core_reset_cmd(), vec![0x20, 0x00, 0x01, 0x01]);
    assert_eq!(nci::core_init_cmd(), vec![0x20, 0x01, 0x00]);
    assert_eq!(
        nci::core_reset_rsp(),
        vec![0x40, 0x00, 0x03, 0x00, 0x10, 0x01]
    );
}

#[test]
fn raw_pseudo_header_fixtures_cover_all_bits() {
    // device index 0x00 / 0x42 / 0xff
    assert_eq!(raw::rx_nci_from_0x00(), [0x00, 0x02]);
    assert_eq!(raw::rx_nci_from_0x42(), [0x42, 0x02]);
    assert_eq!(raw::rx_nci_no_device(), [0xff, 0x02]);
    // direction × payload_type full matrix
    for (d, p) in raw::direction_payload_cases() {
        let hdr = raw::pseudo_header(0x00, d, p, 0x00);
        assert_eq!(hdr[1], (d & 0x01) | ((p & 0x07) << 1));
    }
    // reserved bits 4–7 ignored or preserved
    for r in raw::reserved_bit_cases() {
        let hdr = raw::pseudo_header(0x00, raw::DIRECTION_RX, raw::PAYLOAD_NCI, r);
        assert_eq!(hdr[1] & 0xf0, r);
        assert_eq!(hdr[1] & 0x0f, 0x02);
    }
    assert_eq!(raw::RAW_HEADER_SIZE, 2);
}
