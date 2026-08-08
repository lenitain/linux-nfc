#!/usr/bin/env bash
# Second-tier verification: real kernel, no NFC hardware (PLAN.md §4).
#
# Loads the kernel's built-in NFC simulators and drives them with the
# linux-nfc verification program:
#   --path nfcsim       -> modprobe nfcsim  (control plane + NFC-DEP/TM)
#   --path virtual-nci  -> modprobe virtual_ncidev (control plane + NCI data plane)
#   --path all          -> both (default)
#
# Requires root (modprobe + /dev/virtual_nci). All extra arguments are
# passed through to the example (e.g. --timeout-ms 20000 --init-rsp-hex ...).
set -euo pipefail

cd "$(dirname "$0")/.."

# Build as the invoking (non-root) user so target/ stays user-owned and the
# user's own rust toolchain is used; root is only needed for modprobe,
# /dev/virtual_nci and the netlink admin commands.
if [[ $EUID -ne 0 ]]; then
    echo "[env] building verify_kernel_no_hw (as current user)..."
    cargo build --release --quiet --example verify_kernel_no_hw
    echo "[env] re-executing as root: sudo $0 $*"
    exec sudo "$0" "$@"
fi

bin="$(pwd)/target/release/examples/verify_kernel_no_hw"
if [[ ! -x $bin ]]; then
    echo "ERROR: $bin missing; build it first as a normal user:" >&2
    echo "       cargo build --release --example verify_kernel_no_hw" >&2
    exit 1
fi

path="all"
passthru=()
while [[ $# -gt 0 ]]; do
    case "$1" in
        --path)
            path="${2:-all}"
            shift 2
            ;;
        *)
            passthru+=("$1")
            shift
            ;;
    esac
done

case "$path" in
    nfcsim|virtual-nci|all) ;;
    *) echo "unknown --path '$path' (nfcsim|virtual-nci|all)" >&2; exit 2 ;;
esac

# modules we may load; remembered so we can unload them afterwards.
loaded=()
cleanup() {
    for m in "${loaded[@]:-}"; do
        modprobe -r "$m" >/dev/null 2>&1 || true
        echo "[cleanup] unloaded $m"
    done
}
trap cleanup EXIT

if [[ "$path" == "nfcsim" || "$path" == "all" ]]; then
    modprobe nfc_digital 2>/dev/null || true
    modprobe nfcsim || { echo "ERROR: modprobe nfcsim failed" >&2; exit 1; }
    loaded+=(nfcsim nfc_digital)
    echo "[env] nfcsim loaded; /sys/class/nfc should now show nfc0/nfc1"
fi

if [[ "$path" == "virtual-nci" || "$path" == "all" ]]; then
    # nfcsim and virtual NCI both register devices; the example picks the
    # virtual one via ioctl, but keep paths separate for clean results.
    if [[ "$path" == "all" ]]; then
        echo
        echo "NOTE: --path all runs nfcsim first; run --path virtual-nci separately"
        echo "      for an uncluttered virtual-NCI device list."
    fi
    modprobe virtual_ncidev || { echo "ERROR: modprobe virtual_ncidev failed" >&2; exit 1; }
    loaded+=(virtual_ncidev)
    if [[ ! -e /dev/virtual_nci ]]; then
        echo "ERROR: /dev/virtual_nci missing after modprobe" >&2
        exit 1
    fi
    echo "[env] virtual_ncidev loaded; /dev/virtual_nci present"
fi

echo "[run] $bin --path $path ${passthru[*]}"
rc=0
"$bin" --path "$path" "${passthru[@]}" || rc=$?
echo
echo "verify_kernel_no_hw exit code: $rc (0 = all PASS)"
exit $rc
