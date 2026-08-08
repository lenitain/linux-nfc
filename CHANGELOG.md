# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-08-08

Initial release: a complete userspace mechanism layer for the Linux kernel NFC subsystem (`CONFIG_NFC`), with a zero-dependency core (`default-features = false` builds with no dependencies).

### Added

- **Generic netlink message layer** (`nl`): `nlmsghdr` / `genlmsghdr` / `nlattr` encode/decode with `NLA_ALIGN` and `NLA_F_NESTED`, multipart dump parsing, `NLMSG_ERROR` → errno mapping, and request builders.
- **NCI message encode/decode** (`nci`): 3-byte header bit-fields (MT/PBF/GID/OID/PLEN and ConnID), payload-length boundaries (`NCI_MAX_PAYLOAD_SIZE` = 255), typed status codes, and typed command constructors (`core_reset`, `core_init`, `rf_discover`, `rf_discover_select`, `rf_deactivate`).
- **Netlink control plane** (`ctrl`): family resolution (`GETFAMILY "nfc"`), `"events"` multicast subscription, device / target / secure-element / LLC commands, typed kernel-errno errors, and typed multicast events with unknown-command degradation.
- **AF_NFC raw-socket NCI data plane** (`rawsock`): `NciSocket` RAII client over `SOCK_SEQPACKET` (connect → `nfc_activate_target`), data-exchange TX/RX (1-byte NFC header `[0x00]` + NCI payload stripped by `recv`), the 2-byte pseudo-header parser for SOCK_RAW sniffers, `connect`-before-`send` enforcement, and NCI frame decode.
- **Typed errors** (`error`): `NfcError` / `NciError` with full `Display`/`source` chains and raw errno preservation.
- **Device/target/SE/LLC types** (`device`): `NfcDevice`, `NfcTarget` (tolerant optional attributes, unknown attributes preserved raw), `ProtocolSet`, `SecureElement`, `LlcParams`, `NfcEvent`.
- **Escapes**: `as_fd`, `send_raw`/`recv_raw`, raw NCI byte send.
- Examples: `list_devices`, `subscribe`, `virtual_nci`, `nfcsim`.
- **Verification tooling (PLAN.md §4/§5)**: `examples/verify_kernel_no_hw` (nfcsim control plane + virtual NCI handshake/data plane with an NCI responder thread) and `examples/verify_real_hw` (§5.1–5.5 control/data plane, error paths, end-to-end), driven by `scripts/verify_kernel_no_hw.sh` and `scripts/verify_real_hw.sh` (root/module management + PASS/FAIL report).

### Tested

- Fixture suite (P0): kernel behaviour locked into expected bytes.
- 100+ unit/integration tests on both feature sets, including injected transport success/error paths and doctests.
