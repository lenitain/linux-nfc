#!/usr/bin/env bash
# Third-tier verification: real NFC hardware (PLAN.md §5.1–5.5).
#
# Requires a kernel-supported NFC device (pn533_usb / port100 / nxp-nci ...)
# with at least one card/tag for the discovery tests, and root or udev
# permissions for /dev/nfc*.
#
# All extra arguments are passed through to the example, e.g.:
#   sudo scripts/verify_real_hw.sh --dev 0 --card-timeout-ms 30000
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ ! -d /sys/class/nfc ]] || [[ -z "$(ls -A /sys/class/nfc 2>/dev/null)" ]]; then
    echo "ERROR: no NFC device under /sys/class/nfc." >&2
    echo "       check: ls /sys/class/nfc ; modprobe <driver> ; ls -l /dev/nfc*" >&2
    echo "       supported drivers: pn533_usb (ACR122U...), port100 (RC-S380), nxp-nci, ..." >&2
    exit 1
fi

if [[ $EUID -ne 0 ]]; then
    echo "NOTE: running as non-root; /dev/nfc* access needs udev rules/group membership." >&2
    echo "      if reads fail with PermissionDenied, retry with: sudo $0 $*" >&2
fi

echo "[env] devices found: $(ls /sys/class/nfc | tr '\n' ' ')"
echo "[env] building verify_real_hw..."
cargo build --release --quiet --example verify_real_hw

echo "[run] cargo run --release --example verify_real_hw -- $*"
cargo run --release --example verify_real_hw -- "$@"
rc=$?
echo
echo "verify_real_hw exit code: $rc (0 = all PASS, 1 = some FAIL, 2 = usage)"
echo "update PLAN.md §6 rows 10–14 with these results."
exit $rc
