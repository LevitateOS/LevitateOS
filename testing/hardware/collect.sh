#!/bin/sh
# The hardware collector: what this machine is and how the installed system
# found it, as plain text on stdout, for the ledger entry beside the filled
# checklist (testing/hardware/checklist.md; cargo xtask gate record-hardware).
# It only reads, and sends nothing anywhere. POSIX sh: runs under bash and
# busybox ash. Run it as root for the kernel log; without root that part says so.
#   sh testing/hardware/collect.sh > <machine>.collect.txt

section() {
    printf '\n== %s ==\n' "$1"
}

# The contents of each readable file given, one "path: value" line each.
values() {
    for f in "$@"; do
        [ -r "$f" ] && printf '%s: %s\n' "$f" "$(cat "$f" 2>/dev/null)"
    done
    return 0
}

# The driver bound to a device folder, or "none".
driver_of() {
    if [ -e "$1/driver" ]; then
        d=$(readlink "$1/driver")
        echo "${d##*/}"
    else
        echo none
    fi
}

echo "hardware collector report, $(date -u '+%Y-%m-%dT%H:%M:%SZ' 2>/dev/null)"

section "System"
values /etc/os-release
for r in /usr/share/levitate/release.json /etc/levitate/release.json /usr/lib/release.json; do
    [ -r "$r" ] && printf 'release.json (%s): %s\n' "$r" "$(tr -d '\n' < "$r" | sed 's/.*"serial"[[:space:]]*:[[:space:]]*\([0-9]*\).*/serial \1/')"
done
echo "kernel: $(uname -r) $(uname -m)"
values /sys/class/dmi/id/sys_vendor /sys/class/dmi/id/product_name /sys/class/dmi/id/product_version \
    /sys/class/dmi/id/board_name /sys/class/dmi/id/bios_version /sys/class/dmi/id/bios_date
if [ -d /sys/firmware/efi ]; then echo "firmware: UEFI"; else echo "firmware: not UEFI"; fi

section "CPU"
grep -m1 '^model name' /proc/cpuinfo
grep -m1 '^microcode' /proc/cpuinfo
echo "cpus: $(grep -c '^processor' /proc/cpuinfo)"
for v in /sys/devices/system/cpu/vulnerabilities/*; do
    [ -r "$v" ] && printf '%s: %s\n' "${v##*/}" "$(cat "$v")"
done

section "PCI devices (vendor:device class driver)"
for d in /sys/bus/pci/devices/*; do
    [ -d "$d" ] || continue
    printf '%s %s:%s %s %s\n' "${d##*/}" "$(cat "$d/vendor")" "$(cat "$d/device")" "$(cat "$d/class")" "$(driver_of "$d")"
done

section "USB devices (vendor:product name driver)"
for d in /sys/bus/usb/devices/*; do
    [ -r "$d/idVendor" ] || continue
    printf '%s %s:%s %s %s\n' "${d##*/}" "$(cat "$d/idVendor")" "$(cat "$d/idProduct")" \
        "$(cat "$d/product" 2>/dev/null || echo '?')" "$(driver_of "$d")"
done

section "Firmware loads that failed (kernel log)"
if log=$(dmesg 2>/dev/null); then
    echo "$log" | grep -i 'firmware' | grep -i -E 'fail|error|not found|unable' || echo "none"
else
    echo "the kernel log needs root; run the collector as root for this part"
fi

section "Failed services"
if command -v systemctl >/dev/null 2>&1; then
    systemctl --failed --no-legend --no-pager 2>/dev/null || echo "systemctl could not list them"
elif command -v rc-status >/dev/null 2>&1; then
    # --crashed leaves out a service that is stopped or did not start.
    rc-status --crashed 2>/dev/null
    rc-status --format ini sysinit boot default 2>/dev/null | awk -F' = ' '$2 ~ /stopped|crashed|failed/'
else
    echo "no systemctl or rc-status"
fi

section "Sound cards"
cat /proc/asound/cards 2>/dev/null || echo "no /proc/asound/cards"

section "Screens (DRM connectors)"
for c in /sys/class/drm/card*-*; do
    [ -r "$c/status" ] || continue
    printf '%s %s %s\n' "${c##*/}" "$(cat "$c/status")" "$(head -n1 "$c/modes" 2>/dev/null)"
done

section "Power supplies"
for p in /sys/class/power_supply/*; do
    [ -d "$p" ] || continue
    printf '%s type=%s status=%s capacity=%s\n' "${p##*/}" "$(cat "$p/type" 2>/dev/null)" \
        "$(cat "$p/status" 2>/dev/null)" "$(cat "$p/capacity" 2>/dev/null)"
done

section "Network interfaces"
for n in /sys/class/net/*; do
    [ -d "$n" ] || continue
    dev=none
    [ -e "$n/device" ] && dev=$(driver_of "$n/device")
    printf '%s state=%s driver=%s\n' "${n##*/}" "$(cat "$n/operstate" 2>/dev/null)" "$dev"
done

section "Session processes"
for p in /proc/[0-9]*; do
    exe=$(readlink "$p/exe" 2>/dev/null) || continue
    case "${exe##*/}" in
        kwin_wayland|kwin_x11|plasmashell|Xorg|Xlibre|X|lxqt-session|lxqt-panel|pipewire|wireplumber|reclogind|reclogin-greeter|NetworkManager|bluetoothd)
            printf '%s %s uid=%s\n' "${p#/proc/}" "${exe##*/}" "$(awk '/^Uid:/ { print $2 }' "$p/status" 2>/dev/null)"
            ;;
    esac
done
