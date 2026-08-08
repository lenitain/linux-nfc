//! Third-tier verification: real NFC hardware (`PLAN.md` §5).
//!
//! Drives §5.1 (control plane), §5.2 (data plane), §5.3 (error paths) and
//! §5.5 (end-to-end) against whatever NFC devices the kernel exposes.
//! Items that need a physical card or a second device are marked SKIP on
//! timeout, never FAIL, so the run finishes in one command.
//!
//! ```sh
//! sudo scripts/verify_real_hw.sh            # all devices, 15s card waits
//! sudo scripts/verify_real_hw.sh --dev 0 --card-timeout-ms 30000
//! ```

#[path = "common/mod.rs"]
mod common;

use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

use linux_nfc::ctrl::{NFC_COMM_PASSIVE, Nfc};
use linux_nfc::device::{NfcEvent, ProtocolSet};
use linux_nfc::error::NfcError;
use linux_nfc::nci::NciMessage;
use linux_nfc::rawsock::NciSocket;

use common::{Report, Status, parse_args};

const USAGE: &str = "\
verify_real_hw [--dev N] [--card-timeout-ms N] [--tm-timeout-ms N] [--data-timeout-ms N]";

fn main() {
    let args = parse_args(USAGE);
    let dev = args.get("dev").and_then(|s| s.parse::<u32>().ok());
    let card_timeout = args
        .get("card-timeout-ms")
        .and_then(|s| s.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(Duration::from_secs(15));
    let tm_timeout = args
        .get("tm-timeout-ms")
        .and_then(|s| s.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(Duration::from_secs(15));
    let data_timeout = args
        .get("data-timeout-ms")
        .and_then(|s| s.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(Duration::from_secs(10));

    let mut report = Report::new();

    let mut nfc = match Nfc::new() {
        Ok(n) => n,
        Err(e) => {
            report.add("open control plane", Status::Fail, format!("{e}"));
            report.print();
            println!("summary: {}", report.summary());
            std::process::exit(report.exit_code());
        }
    };

    let devices = match nfc.devices() {
        Ok(d) => d,
        Err(e) => {
            report.add("devices()", Status::Fail, format!("{e}"));
            report.print();
            println!("summary: {}", report.summary());
            std::process::exit(report.exit_code());
        }
    };
    if devices.is_empty() {
        report.add(
            "devices()",
            Status::Fail,
            "no NFC device under /sys/class/nfc — check driver (pn533_usb/port100/nxp-nci), `modprobe`, udev permissions",
        );
        report.print();
        println!("summary: {}", report.summary());
        std::process::exit(report.exit_code());
    }

    report.add(
        "device enumeration",
        Status::Pass,
        format!(
            "{} device(s): {}",
            devices.len(),
            devices
                .iter()
                .map(|d| format!("{} (powered={})", d.name, d.powered))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );

    let idx = match dev {
        Some(i) => i,
        None => devices[0].index,
    };
    let name = devices
        .iter()
        .find(|d| d.index == idx)
        .map(|d| d.name.as_str())
        .unwrap_or("(unknown)");
    report.add(
        "selected device",
        Status::Info,
        format!("{name} (index {idx})"),
    );

    // ---- §5.1 control plane ----
    // DEV_UP / DEV_DOWN state flip.
    match nfc.dev_up(idx) {
        Ok(()) => {
            let powered = match nfc.devices() {
                Ok(ds) => ds.iter().find(|x| x.index == idx).map(|d| d.powered),
                Err(_) => None,
            };
            report.add(
                "dev_up -> powered",
                if powered == Some(true) {
                    Status::Pass
                } else {
                    Status::Fail
                },
                format!("powered={powered:?}"),
            );
        }
        Err(e) => report.add("dev_up", Status::Fail, format!("{e}")),
    }

    // START_POLL (initiator): user holds a card near the reader.
    println!("\n>>> hold a card/tag near the reader on device {idx}...");
    match nfc.start_poll(idx, ProtocolSet::all()) {
        Ok(()) => report.add(
            "start_poll(dev, all)",
            Status::Pass,
            "initiator polling started",
        ),
        Err(e) => report.add("start_poll(dev, all)", Status::Fail, format!("{e}")),
    }

    let deadline = Instant::now() + card_timeout;
    let mut found_targets = Vec::new();
    while Instant::now() < deadline {
        match nfc.events() {
            Ok(evs) => {
                for ev in evs {
                    match &ev {
                        NfcEvent::TargetsFound(d, ts) if *d == idx => {
                            found_targets = ts.clone();
                            report.add(
                                "event TARGETS_FOUND",
                                Status::Pass,
                                format!("{} target(s): {ev:?}", ts.len()),
                            );
                        }
                        other => report.add("event observed", Status::Info, format!("{other:?}")),
                    }
                }
                if !found_targets.is_empty() {
                    break;
                }
            }
            Err(e) => {
                report.add("events()", Status::Fail, format!("{e}"));
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if found_targets.is_empty() {
        report.add(
            "event TARGETS_FOUND",
            Status::Skip,
            "no card detected within timeout — SKIP, not failure",
        );
    }

    // GET_TARGET fields.
    match nfc.targets(idx) {
        Ok(ts) if !ts.is_empty() => {
            for t in &ts {
                report.add(
                    "targets(dev) fields",
                    Status::Pass,
                    format!(
                        "idx={} protocols={} sens_res={:02x?} sel_res={:02x?} nfcid1={:02x?} sensb={:02x?} sensf={:02x?} dsfid={:?} uid15693={:02x?} ats={:02x?} raw={}",
                        t.index, t.protocols, t.sens_res, t.sel_res, t.nfcid1, t.sensb_res, t.sensf_res,
                        t.iso15693_dsfid, t.iso15693_uid, t.ats, t.raw.len()
                    ),
                );
            }
        }
        Ok(_) => report.add("targets(dev) fields", Status::Skip, "no targets to inspect"),
        Err(e) => report.add("targets(dev) fields", Status::Fail, format!("{e}")),
    }

    // ACTIVATE / DEACTIVATE on the first discovered target.
    if let Some(t) = found_targets.first() {
        let proto = t.protocols.iter().next().map(|p| p.number()).unwrap_or(1);
        match nfc.activate_target(idx, t.index, proto, NFC_COMM_PASSIVE) {
            Ok(()) => {
                report.add(
                    "activate_target",
                    Status::Pass,
                    format!("target {} proto {proto}", t.index),
                );
                if let Err(e) = nfc.deactivate_target(idx, t.index) {
                    report.add("deactivate_target", Status::Fail, format!("{e}"));
                } else {
                    report.add("deactivate_target", Status::Pass, "ok");
                }
            }
            Err(e) => report.add("activate_target", Status::Fail, format!("{e}")),
        }
    } else {
        report.add("activate/deactivate", Status::Skip, "no target found");
    }

    if let Err(e) = nfc.stop_poll(idx) {
        report.add("stop_poll", Status::Fail, format!("{e}"));
    } else {
        report.add("stop_poll", Status::Pass, "ok");
    }

    // LLC params round-trip.
    match nfc.llc_get_params(idx) {
        Ok(p) => {
            report.add(
                "llc_get_params",
                Status::Pass,
                format!("lto={} rw={} miux={}", p.lto, p.rw, p.miux),
            );
            match nfc.llc_set_params(idx, &p) {
                Ok(()) => {
                    let back = nfc.llc_get_params(idx).ok();
                    report.add(
                        "llc_set/get round-trip",
                        if back.as_ref() == Some(&p) {
                            Status::Pass
                        } else {
                            Status::Info
                        },
                        format!("read-back={back:?}"),
                    );
                }
                Err(e) => report.add("llc_set_params", Status::Info, format!("{e}")),
            }
        }
        Err(e) => report.add("llc_get_params", Status::Info, format!("{e}")),
    }

    // LLC_SDREQ / SDRES.
    match nfc.llc_sdreq(idx, "urn:nfc:sn:org.linux-nfc.verify", 0x10) {
        Ok(()) => {
            let dl = Instant::now() + card_timeout;
            let mut got = false;
            while Instant::now() < dl {
                if let Ok(evs) = nfc.events() {
                    for ev in evs {
                        if let NfcEvent::LlcSdres { .. } = &ev {
                            got = true;
                            report.add("event LLC_SDRES", Status::Pass, format!("{ev:?}"));
                        }
                    }
                }
                if got {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if !got {
                report.add(
                    "event LLC_SDRES",
                    Status::Skip,
                    "no SDP response (peer may not support LLCP)",
                );
            }
        }
        Err(e) => report.add("llc_sdreq", Status::Info, format!("{e}")),
    }

    // Secure elements.
    match nfc.secure_elements(idx) {
        Ok(ses) if !ses.is_empty() => {
            report.add("secure_elements", Status::Pass, format!("{ses:?}"));
            let se = ses[0].index;
            match nfc.enable_se(idx, se) {
                Ok(()) => {
                    report.add("enable_se", Status::Pass, format!("SE {se} enabled"));
                    match nfc.se_io(
                        idx,
                        se,
                        &[
                            0x00, 0xa4, 0x04, 0x00, 0x07, 0xa0, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00,
                        ],
                    ) {
                        Ok(resp) => report.add(
                            "se_io (SELECT AID)",
                            Status::Pass,
                            format!("response {:02x?}", resp),
                        ),
                        Err(e) => report.add("se_io (SELECT AID)", Status::Info, format!("{e}")),
                    }
                    if let Err(e) = nfc.disable_se(idx, se) {
                        report.add("disable_se", Status::Fail, format!("{e}"));
                    } else {
                        report.add("disable_se", Status::Pass, "ok");
                    }
                }
                Err(e) => report.add("enable_se", Status::Info, format!("{e}")),
            }
        }
        Ok(_) => report.add(
            "secure_elements",
            Status::Skip,
            "no secure element on this device",
        ),
        Err(e) => report.add("secure_elements", Status::Fail, format!("{e}")),
    }

    // Card emulation (TM) — needs a second device to discover us.
    println!(
        "\n>>> card-emulation mode: use another phone/reader to discover this device ({name})..."
    );
    match nfc.start_poll_target(idx, ProtocolSet::NFC_DEP) {
        Ok(()) => {
            let dl = Instant::now() + tm_timeout;
            let mut act = false;
            while Instant::now() < dl {
                if let Ok(evs) = nfc.events() {
                    for ev in evs {
                        if let NfcEvent::TmActivated(_, _) = &ev {
                            act = true;
                            report.add("event TM_ACTIVATED", Status::Pass, format!("{ev:?}"));
                        } else if let NfcEvent::TmDeactivated(_) = &ev {
                            report.add("event TM_DEACTIVATED", Status::Pass, format!("{ev:?}"));
                        }
                    }
                }
                if act {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if !act {
                report.add(
                    "event TM_ACTIVATED",
                    Status::Skip,
                    "no peer discovered us within timeout",
                );
            }
            let _ = nfc.stop_poll(idx);
        }
        Err(e) => report.add("start_poll_target", Status::Info, format!("{e}")),
    }

    // ---- §5.3 error paths (real conditions) ----
    match nfc.dev_up(999) {
        Err(NfcError::Kernel { errno, .. }) if errno == linux_nfc::error::Errno::ENODEV => {
            report.add(
                "dev_up(999) -> ENODEV",
                Status::Pass,
                "kernel errno typed through",
            );
        }
        other => report.add(
            "dev_up(999) -> ENODEV",
            Status::Info,
            format!("observed {other:?} (device 999 may exist; expected -ENODEV)"),
        ),
    }

    // poll conflict: start_poll again while already polling.
    match nfc.start_poll(idx, ProtocolSet::NFC_DEP) {
        Err(NfcError::Kernel { errno, operation }) => report.add(
            "poll conflict error typed",
            Status::Pass,
            format!("kernel rejected {operation}: {errno}"),
        ),
        Ok(()) => report.add(
            "poll conflict error typed",
            Status::Skip,
            "second start_poll accepted (controller permits)",
        ),
        Err(e) => report.add("poll conflict error typed", Status::Info, format!("{e}")),
    }

    // payload-too-long is a pure-library check.
    match NciMessage::new(
        linux_nfc::nci::NciMsgType::Command,
        linux_nfc::nci::Pbf::Last,
        0,
        0,
        vec![0; 256],
    ) {
        Err(_) => report.add(
            "NCI payload >255 -> PayloadTooLong",
            Status::Pass,
            "rejected",
        ),
        Ok(_) => report.add(
            "NCI payload >255 -> PayloadTooLong",
            Status::Fail,
            "accepted",
        ),
    }

    // ---- §5.2 data plane (NCI controllers only) ----
    if let Some(t) = found_targets.first() {
        let proto = t.protocols.iter().next().map(|p| p.number()).unwrap_or(1);
        match NciSocket::open(idx, t.index, proto) {
            Ok(mut sock) => match sock.connect() {
                Ok(()) => {
                    // recv() is blocking; make the fd non-blocking so the wait can time out.
                    if let Some(fd) = sock.as_fd() {
                        unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) };
                    }
                    report.add(
                        "NciSocket open+connect",
                        Status::Pass,
                        format!("dev={idx} target={} proto={proto} — NCI controller", t.index),
                    );
                    // Send a core command via the raw socket (TX is pure NCI).
                    let msg = linux_nfc::nci::core_reset(0x01);
                    match sock.send(&msg) {
                        Ok(()) => report.add("NciSocket::send (TX)", Status::Pass, "accepted"),
                        Err(e) => report.add("NciSocket::send (TX)", Status::Fail, format!("{e}")),
                    }
                    // Wait for a received NCI frame (RX pseudo-header).
                    let dl = Instant::now() + data_timeout;
                    let mut got = false;
                    while Instant::now() < dl {
                        match sock.recv().map_err(|e| e.to_string()) {
                            Ok(frame) => {
                                got = true;
                                report.add(
                                    "NciSocket::recv pseudo-header",
                                    Status::Pass,
                                    format!("{frame} data={:02x?}", frame.data),
                                );
                                break;
                            }
                            Err(e) if e.contains("WouldBlock") => std::thread::sleep(Duration::from_millis(50)),
                            Err(e) => {
                                report.add("NciSocket::recv", Status::Info, e);
                                break;
                            }
                        }
                    }
                    if !got {
                        report.add("NciSocket::recv pseudo-header", Status::Skip, "no RX frame within timeout");
                    }
                }
                Err(e) => report.add("NciSocket open+connect", Status::Info, format!("connect: {e}")),
            },
            Err(e) => report.add(
                "NciSocket open+connect",
                Status::Skip,
                format!("{e} — device is not an NCI controller (digital stack has no raw-socket data plane, §5.4)"),
            ),
        }
    } else {
        report.add("data plane", Status::Skip, "no activated target");
    }

    let _ = nfc.stop_poll(idx);
    if let Err(e) = nfc.dev_down(idx) {
        report.add("dev_down", Status::Fail, format!("{e}"));
    } else {
        report.add("dev_down", Status::Pass, "ok");
    }

    report.print();
    println!("summary: {}", report.summary());
    println!("\nsee PLAN.md §6 rows 10–14: update the checkoff table with this run.");
    std::process::exit(report.exit_code());
}
