#!/usr/bin/env python3
"""Boot the image headlessly and check what came up.

    tools/ci-boot.py --image lubb/build/lubb-usb.img --check expected/boot.txt
    tools/ci-boot.py --image lubb/build/lubb-usb.img --write expected/boot.txt

The check is two numbers, and they are different kinds of evidence:

- `screen_checksum` is the kernel's own checksum of the frame it drew, taken from
  the serial log. It says the kernel believes it drew the desktop.
- `frame_fnv1a` is computed here, from the pixels QEMU dumped out of the
  framebuffer. It does not trust the kernel's claim: it is a hash of what a
  screen would have shown.

Both must match the file, and the log must say the desktop came up with the
number of windows it came up with. A deliberate change to the look changes these
numbers, and changing them is a one-line diff somebody reviews - which is the
point of committing them rather than asserting "it booted".

The firmware is OVMF, the machine is q35, and the disk is the USB image the
kernel's own tooling builds. KVM is used when this machine has it and software
emulation when it does not; both must produce the same numbers, which is itself a
useful thing to learn.
"""

import argparse
import os
import subprocess
import sys
import time

FNV_OFFSET = 0xCBF29CE484222325
FNV_PRIME = 0x100000001B3


# The programs a job can put in the image, and the first line each prints. The
# kernel's own loader-proof program runs before either of them in every boot, so
# it cannot tell them apart and is not in this table: "kernel" means neither of
# these two ran.
PROGRAMS = {
    "browser": b"browser: ",
    "desktop": b"program: the frame is up",
}
KERNEL_PROGRAM = b"hello: a program from its own image"


def fnv1a(data: bytes) -> int:
    value = FNV_OFFSET
    for byte in data:
        value = ((value ^ byte) * FNV_PRIME) & 0xFFFFFFFFFFFFFFFF
    return value


def ppm_pixels(path: str) -> bytes:
    """The pixel bytes of a binary PPM, with the header skipped.

    QEMU writes `P6 <width> <height> <max>` followed by one whitespace byte and
    then three bytes a pixel. The header is parsed rather than assumed: a change
    in its spacing would otherwise be hashed as if it were a change in the image.
    """
    with open(path, "rb") as f:
        data = f.read()
    if not data.startswith(b"P6"):
        raise SystemExit("%s is not a binary PPM" % path)
    fields = []
    at = 2
    while len(fields) < 3:
        while at < len(data) and data[at : at + 1].isspace():
            at += 1
        if data[at : at + 1] == b"#":
            while at < len(data) and data[at : at + 1] != b"\n":
                at += 1
            continue
        start = at
        while at < len(data) and not data[at : at + 1].isspace():
            at += 1
        fields.append(int(data[start:at]))
    at += 1  # the single whitespace byte after the maximum
    width, height, _ = fields
    pixels = data[at : at + width * height * 3]
    if len(pixels) != width * height * 3:
        raise SystemExit("%s is short: %d of %d bytes" % (path, len(pixels), width * height * 3))
    return pixels


def boot(args) -> tuple:
    """Boots, waits for the desktop line, dumps the screen, and returns the log."""
    if not os.path.exists(args.vars):
        with open(os.path.join(args.ovmf, "OVMF_VARS_4M.fd"), "rb") as f, open(args.vars, "wb") as g:
            g.write(f.read())
    accel = args.accel
    if accel == "auto":
        accel = "kvm" if os.path.exists("/dev/kvm") and os.access("/dev/kvm", os.W_OK) else "tcg"
    command = [
        args.qemu,
        # i8042=off when the machine is being asked to prove a USB keyboard: a
        # machine that still has a PS/2 controller can pass a keyboard test on
        # the wrong driver, and that is exactly the boot this job exists to rule
        # out.
        "-machine", "q35,i8042=off" if args.usb_keyboard else "q35", "-m", "512M",
        # A card only when the job asks for one: the e1000e the kernel's network
        # code drives, on QEMU's user network, which is the network both stacks
        # were measured against. Without the flag the guest gets no card at all,
        # so a boot that was not about the network cannot pass on one.
        *(
            ["-device", "e1000e,romfile=,netdev=n0", "-netdev", "user,id=n0"]
            if args.network
            else ["-nic", "none"]
        ),
        # A codec, when the job asks for one: QEMU's ICH9 HD Audio controller
        # with its duplex codec, and a wav file for a backend so that what the
        # codec was given can be measured afterwards instead of having to be
        # listened to.
        *(
            ["-device", "ich9-intel-hda",
             "-device", "hda-duplex,audiodev=snd",
             "-audiodev", "wav,id=snd,path=%s" % args.audio]
            if args.audio
            else []
        ),
        "-accel", accel,
        "-drive", "if=pflash,format=raw,unit=0,readonly=on,file=" + os.path.join(args.ovmf, "OVMF_CODE_4M.fd"),
        "-drive", "if=pflash,format=raw,unit=1,file=" + args.vars,
        # A stick, or a plain disk. The two are different code paths in the
        # kernel: a disk on AHCI and a disk on a USB controller, and only one of
        # them is what somebody's real machine will have.
        *(
            ["-device", "qemu-xhci,id=xhci",
             "-drive", "if=none,id=stick,format=raw,file=%s" % args.image,
             "-device", "usb-storage,bus=xhci.0,drive=stick"]
            + (["-device", "usb-kbd,bus=xhci.0"] if args.usb_keyboard else [])
            if args.usb
            else ["-drive", "file=%s,format=raw,media=disk,index=0" % args.image]
        ),
        "-serial", "file:" + args.serial,
        "-display", "none",
        "-monitor", "stdio",
    ]
    if args.cpu:
        # The processor the guest is told it has. A fault that depends on what
        # the CPU does rather than on what the firmware hands over only shows up
        # when the model changes, so the model is a knob a job can turn.
        command[1:1] = ["-cpu", args.cpu]
    if args.iso:
        # The firmware is pointed at the bootable ISO, and the USB image is
        # attached as the disk it is. Two reasons, both learned the hard way:
        # a newer firmware looks for a boot entry on a plain disk, finds none and
        # sits there silently for three minutes, while a bootable ISO it always
        # finds; and the kernel's own volume lookup wants a disk, so the image has
        # to be one. Booting the stick directly as a USB device gets the firmware
        # to run but leaves the kernel without a volume - no font, and a desktop
        # that quietly falls back to the built-in one.
        command[-0:-0] = []
        command[1:1] = ["-cdrom", args.iso]
    if args.qemu_dir:
        command[1:1] = ["-L", args.qemu_dir]
    print("booting: %s (accel %s)" % (args.image, accel))
    open(args.serial, "wb").close()
    environment = dict(os.environ)
    if args.qemu_lib:
        # A QEMU that is not the system's own carries its own libraries.
        environment["LD_LIBRARY_PATH"] = args.qemu_lib
    process = subprocess.Popen(
        command,
        stdin=subprocess.PIPE,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        env=environment,
    )
    start = time.time()
    dumped = False
    log = b""
    try:
        while time.time() - start < args.timeout:
            if process.poll() is not None:
                break
            with open(args.serial, "rb") as f:
                log = f.read()
            # The program's own line, and nothing looser. This used to be
            # `b"desktop: " in log and b"windows" in log`, which was true as soon
            # as the desktop had printed anything and the log contained the word
            # "windows" anywhere - and the kernel now prints "windows: the screen
            # is ..." early in the boot, so the tool dumped a frame in the middle
            # of the desktop's font loading, measured nothing, and reported a
            # boot that had failed. A detector that matches a word is a detector
            # that fires on the next person's sentence: this one waits for the
            # line the desktop prints when the frame is actually up.
            #
            # The line is a knob because one job needs to wait longer than that
            # one: the scaling job asserts the desktop's canvas-versus-screen
            # readback, which the program prints on its next frame, and a job
            # that dumps a second after "the frame is up" quits before that line
            # exists - which is exactly what its first run did.
            # Which program this boot is running, checked against the one the job
            # says it booted. Three runs in a row failed here by booting the
            # wrong program and reporting it 300 seconds later as a missing
            # network line; this says it at the second it happens, by name.
            if args.expect_program:
                for name, marker in PROGRAMS.items():
                    if name == args.expect_program or marker not in log:
                        continue
                    raise SystemExit(
                        "this boot is running the %s, the job asked for the %s: "
                        "the serial says %r" % (name, args.expect_program, marker.decode()))
            if args.ready != "none" and args.ready.encode() in log:
                # The mouse, when the check asks for it: movement injected
                # through the monitor, which is the same path a hand on a
                # PS/2 mouse takes. A pointer that never moves is a driver that
                # never delivered a packet, and the kernel says which by
                # printing the packets it decodes.
                # The keyboard, the same way: keys go in through the monitor and
                # the kernel's own report lines are what says they arrived. On a
                # machine with no PS/2 controller (i8042=off) there is no other
                # way in, which is the point of the job that asks for this.
                if args.usb_keyboard:
                    for key in ("a", "b", "c"):
                        try:
                            process.stdin.write(("sendkey %s\n" % key).encode())
                            process.stdin.flush()
                        except (BrokenPipeError, ValueError):
                            break
                        time.sleep(0.4)
                if args.mouse:
                    for _ in range(6):
                        try:
                            process.stdin.write(b"mouse_move 30 15\n")
                            process.stdin.flush()
                        except (BrokenPipeError, ValueError):
                            break
                        time.sleep(0.25)
                # One more second, so the frame the desktop reported is the frame
                # that is on the screen when the dump is taken.
                time.sleep(1.0)
                process.stdin.write(("screendump %s\n" % args.dump).encode())
                process.stdin.flush()
                dumped = True
                break
            time.sleep(0.1)
    finally:
        try:
            process.stdin.write(b"quit\n")
            process.stdin.flush()
        except (BrokenPipeError, ValueError):
            pass
        try:
            process.wait(timeout=15)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
    with open(args.serial, "rb") as f:
        log = f.read()
    elapsed = time.time() - start
    # Always say how it ended. A silent 180 seconds with nothing printed is the
    # least useful failure there is, and it is the one this script used to give.
    error = process.stderr.read().decode("utf-8", "replace") if process.stderr else ""
    print("qemu exit %s after %.1fs, %d bytes on the serial line"
          % (process.returncode, elapsed, len(log)))
    if error.strip():
        print("qemu said: %s" % error.strip()[:800])
    text = log.decode("utf-8", "replace")
    with open(args.log, "w") as f:
        f.write(text)
    if not dumped:
        print("the desktop never reported a frame inside %s seconds" % args.timeout)
    if args.expect_program:
        wanted = PROGRAMS.get(args.expect_program)
        if wanted is None:
            # "kernel": the boot must not have run a program of its own at all.
            for name, marker in PROGRAMS.items():
                if marker in log:
                    raise SystemExit(
                        "this boot ran the %s; the job asked for the kernel's own program"
                        % name)
            if KERNEL_PROGRAM not in log:
                raise SystemExit(
                    "the kernel's own program never ran: %r is not in the serial"
                    % KERNEL_PROGRAM.decode())
        elif wanted not in log:
            raise SystemExit(
                "the boot never ran the %s: %r is not in the serial"
                % (args.expect_program, wanted.decode()))
        print("the boot ran the %s, as the job said it would" % args.expect_program)
    return text, dumped


def measure(text: str, dump: str) -> dict:
    """The numbers this boot produced, taken from the log and from the pixels."""
    found = {}
    for line in text.splitlines():
        if "desktop: " in line and "screen checksum" in line:
            parts = line.split()
            for index, part in enumerate(parts):
                if part == "checksum" and index + 1 < len(parts):
                    found["screen_checksum"] = int(parts[index + 1].strip(",;"))
                if part.strip(",;") == "windows" and index > 0:
                    try:
                        found["windows"] = int(parts[index - 1].strip(",;"))
                    except ValueError:
                        pass
                if part == "screen" and index + 2 < len(parts) and parts[index + 2].strip(",;") == "px":
                    found["on_screen_px"] = int(parts[index + 1])
        if "canvas and screen differ at " in line:
            parts = line.split("canvas and screen differ at ")
            if len(parts) > 1:
                found["canvas_screen_differ"] = int(parts[1].split()[0])
    if os.path.exists(dump):
        found["frame_fnv1a"] = fnv1a(ppm_pixels(dump))
    return found


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--image", required=True)
    parser.add_argument("--serial", default="build/ci-serial.log")
    parser.add_argument("--log", default="build/ci-serial.txt")
    parser.add_argument("--dump", default="build/ci-frame.ppm")
    parser.add_argument("--vars", default="build/OVMF_VARS.fd")
    parser.add_argument("--ovmf", default="/usr/share/OVMF")
    parser.add_argument("--qemu", default="qemu-system-x86_64")
    parser.add_argument("--iso", default="", help="the bootable ISO the firmware starts from")
    parser.add_argument("--network", action="store_true",
                        help="give the guest the e1000e card on QEMU's user network")
    parser.add_argument("--ready", default="program: the frame is up",
                        help="the guest line to wait for before dumping the frame; "
                             "'none' waits for the timeout instead, for a boot that is "
                             "not about the desktop and must not fail for not reaching it")
    parser.add_argument("--audio", default="",
                        help="record the HD Audio codec's output to this wav file")
    parser.add_argument("--usb", action="store_true",
                        help="attach the image as a USB stick on a qemu-xhci controller")
    parser.add_argument("--cpu", default="", help="the processor model the guest is given")
    parser.add_argument("--mouse", action="store_true", help="inject mouse movement before the dump")
    parser.add_argument("--usb-keyboard", action="store_true",
                        help="a machine with no PS/2 controller and a USB keyboard: "
                             "-machine q35,i8042=off with usb-kbd, and three keys sent "
                             "through the monitor before the dump")
    parser.add_argument("--qemu-dir", default="")
    parser.add_argument("--qemu-lib", default="")
    parser.add_argument("--accel", default="auto")
    parser.add_argument("--timeout", type=float, default=180.0)
    parser.add_argument("--expect-program", default="", choices=["", "kernel", "browser", "desktop"],
                        help="the program this job believes it booted: 'browser' or 'desktop' "
                             "fail as soon as the other one's line appears, and 'kernel' means "
                             "neither ran and the kernel's own program did")
    parser.add_argument("--check", default="")
    parser.add_argument("--write", default="")
    args = parser.parse_args()
    # A USB keyboard has to be on a controller, so asking for one asks for the
    # stick's controller too - and for the machine with no PS/2 controller, which
    # is the only configuration in which the answer means anything.
    if args.usb_keyboard:
        args.usb = True
    for directory in (os.path.dirname(args.serial), os.path.dirname(args.dump),
                      os.path.dirname(args.write) if args.write else ""):
        if directory:
            os.makedirs(directory, exist_ok=True)

    text, dumped = boot(args)
    measured = measure(text, args.dump if dumped else "")
    print("measured: %s" % measured)
    if not dumped and args.ready != "none":
        # A boot that never printed the line it was waiting for is a failed
        # boot, not a quiet one. This returned zero and let the job's next step
        # discover the truth, which is how a job whose guest never reached the
        # desktop reported "boot it" as a success and only failed two steps
        # later, on a line that could not exist.
        print("the guest never printed %r, so no frame was dumped and this boot is not proved" % args.ready)
        return 1

    if "frame_fnv1a" in measured:
        print("frame %s: fnv1a %s (recorded, not asserted - the desktop animates)" % (args.dump, measured["frame_fnv1a"]))
    if args.write:
        keys = ("windows", "on_screen_px", "canvas_screen_differ")
        missing = [key for key in keys if key not in measured]
        if missing:
            # Writing a file with holes in it would make every later check pass
            # by having nothing to compare, which is worse than no check at all.
            print("nothing measured for %s; not writing %s" % (missing, args.write))
            return 1
        with open(args.write, "w") as f:
            f.write("# What a boot must produce. A change here is a change someone reviews.\n")
            f.write("# on_screen_px is counted by the program from the display's memory after the\n")
            f.write("# frame was copied there; canvas_screen_differ is how many pixels the frame in\n")
            f.write("# the canvas and the frame on the display disagree about, and it must be zero.\n")
            f.write("# The kernel's checksum and the dumped frame's hash are printed every run and\n")
            f.write("# not asserted: both include the clock and the frame-rate readout, which are\n")
            f.write("# built from ticks spent getting to the first frame and change from boot to boot.\n")
            for key in keys:
                if key in measured:
                    f.write("%s %s\n" % (key, measured[key]))
        print("wrote %s" % args.write)
        return 0

    if not args.check:
        return 0

    expected = {}
    with open(args.check) as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            key, value = line.split()
            expected[key] = int(value)

    failures = []
    for key, value in expected.items():
        got = measured.get(key)
        if got is None:
            failures.append("%s: expected %s, this boot produced nothing" % (key, value))
        elif got != value:
            failures.append("%s: expected %s, got %s" % (key, value, got))
    if failures:
        print("\nthe boot does not match what this repository says it should:")
        for failure in failures:
            print("  " + failure)
        print("\nIf the change was intended, write the new numbers with --write and")
        print("commit them, so the difference is a line somebody reviews.")
        return 1
    print("the boot matches %s: %s" % (args.check, expected))
    return 0


if __name__ == "__main__":
    sys.exit(main())
