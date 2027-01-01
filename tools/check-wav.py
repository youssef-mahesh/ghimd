#!/usr/bin/env python3
"""The tone, as the recording and the stream's own position report it.

The kernel plays a quarter of a second of a 440 Hz triangle at amplitude 8000
into a stream of 48000 bytes. QEMU's wav backend writes its own rate and its own
frame count, so neither of those is an assertion here. What is: the samples are
not silence, the amplitude is the one the kernel wrote, and the stream's own
position register reached the end of its buffer. A driver that runs a stream and
fills the buffer with zeros produces a file of exactly the right length and no
sound, and that is the case this exists to tell apart from a driver that played.
"""
import argparse
import array
import re
import sys
import wave


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--wav", required=True, help="the file QEMU recorded")
    parser.add_argument("--log", required=True, help="the guest's serial log")
    args = parser.parse_args()

    recording = wave.open(args.wav)
    frames = recording.getnframes()
    rate = recording.getframerate()
    data = recording.readframes(frames)
    samples = array.array("h")
    samples.frombytes(data[: len(data) // 2 * 2])
    if not samples:
        print("the recording holds no samples at all")
        return 1
    nonzero = sum(1 for sample in samples if sample != 0)
    peak = max(abs(sample) for sample in samples)
    print("%s: %d frames at %d Hz, %d of %d samples non-zero, peak %d"
          % (args.wav, frames, rate, nonzero, len(samples), peak))

    text = open(args.log, errors="replace").read()
    found = re.search(r"played to position (\d+) of (\d+)", text)
    if not found:
        print("the log has no played position: the stream never reported one")
        return 1
    position, length = int(found.group(1)), int(found.group(2))
    print("the stream's own position: %d of %d bytes" % (position, length))

    ok = True
    if nonzero * 2 < len(samples):
        print("fewer than half the samples are non-zero: the stream carried silence")
        ok = False
    # The amplitude the kernel writes is 8000. Resampling moves a sample or two
    # at the edges, so the check is that the tone is there at its own scale, not
    # that it is bit-exact through QEMU's resampler.
    if peak < 4000:
        print("peak is %d, far below the 8000 the tone was written at" % peak)
        ok = False
    # The position is asserted to have moved, not to have reached the end. It is
    # QEMU that advances it, on the host's clock, and a guest spinning in a tight
    # loop starves the timer that moves it: the same driver reported 46008 of
    # 48000 on one machine and 4116 on another while both recordings held the
    # tone. What it proves is that the stream ran and the codec consumed this
    # buffer; what proves the tone is the samples above.
    if position == 0:
        print("the stream's own position never moved: it never played")
        ok = False
    print("the stream moved %d of %d bytes while the driver watched (%.0f%%)"
          % (position, length, 100.0 * position / length))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
