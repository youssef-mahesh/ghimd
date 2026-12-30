#!/bin/sh
# Ghimd, the desktop, in QEMU. One file: run it, look at the window.
#
# It keeps everything it downloads next to itself, so running it again is
# instant. Each file is checked against the checksum below: a file left from an
# earlier version is replaced rather than booted, because booting the wrong image
# is exactly the kind of quiet mistake that wastes an afternoon.
set -u
cd "$(dirname "$0")" || exit 1

RELEASE=https://github.com/youssef-mahesh/ghimd/releases/download/v0.2-desktop
IMAGE=lubb-usb.img
IMAGE_MD5=dd660a06b4f3e15be0f49562b82baef0
ISO=kernel.iso
ISO_MD5=e2363225cb7e176c219c78accba2392a
# Where Ubuntu's ovmf package puts the firmware. GHIMD_FIRMWARE and
# GHIMD_VARS_TEMPLATE override the two paths, for a machine that has it
# somewhere else.
FIRMWARE=${GHIMD_FIRMWARE:-/usr/share/OVMF/OVMF_CODE_4M.fd}
VARS_TEMPLATE=${GHIMD_VARS_TEMPLATE:-/usr/share/OVMF/OVMF_VARS_4M.fd}

matches() {
    [ -f "$1" ] || return 1
    [ "$(md5sum "$1" 2>/dev/null | cut -d' ' -f1)" = "$2" ]
}

fetch() {
    if matches "$1" "$2"; then
        return 0
    fi
    rm -f "$1"
    echo "getting $1"
    curl -fL --progress-bar -O "$RELEASE/$1" || {
        echo "could not download $1 from $RELEASE"
        exit 1
    }
    if ! matches "$1" "$2"; then
        echo "$1 did not match its checksum after downloading; not booting it"
        exit 1
    fi
}

fetch "$IMAGE" "$IMAGE_MD5"
fetch "$ISO" "$ISO_MD5"

if [ ! -f "$FIRMWARE" ] || [ ! -f "$VARS_TEMPLATE" ]; then
    echo "the UEFI firmware is not installed: sudo apt install ovmf"
    exit 1
fi
if ! command -v qemu-system-x86_64 >/dev/null 2>&1; then
    echo "qemu-system-x86_64 is not installed: sudo apt install qemu-system-x86"
    exit 1
fi
if [ ! -f VARS.fd ]; then
    cp "$VARS_TEMPLATE" VARS.fd || exit 1
fi

echo "starting Ghimd. Close the window or press Ctrl-C to stop it."
# grab-on-hover: the emulated machine has a PS/2 mouse, and a windowed QEMU only
# sends it movement once the pointer is grabbed. Without this the mouse looks
# broken until somebody thinks to click inside the window.
qemu-system-x86_64 -machine q35,accel=kvm:tcg -m 512M -nic none \
    -display gtk,grab-on-hover=on \
    -drive if=pflash,format=raw,unit=0,readonly=on,file="$FIRMWARE" \
    -drive if=pflash,format=raw,unit=1,file=./VARS.fd \
    -cdrom "$ISO" \
    -drive file="$IMAGE",format=raw,media=disk,index=0 \
    -serial file:ghimd-serial.txt
status=$?
if [ "$status" -ne 0 ]; then
    echo "Ghimd stopped with exit code $status. Send me the file ghimd-serial.txt from this folder, and this line."
fi
exit "$status"
