# The runner is the machine, and its step names are the log

The boot workflow splits each job into one step per assertion. That is not
tidiness: a job's step names and their conclusions are readable without any
rights, while its log needs them, so one step that checks six things says only
"failed" and six steps say which one. This file records what that bought, because
it has already earned its place twice.

## What it said about stage two

On the first run that got past the build, the keyboard job's steps read:

    boot it with no PS/2 controller and a USB keyboard, and press keys  success
    the machine has no PS/2 controller and says so                     success
    the keyboard was discovered on a port                              success
    the interrupt endpoint was armed                                   success
    the event ring is being polled                                     success
    a key report reached the kernel                                    FAILED
    the keyboard path reported no defect                               skipped

That is a diagnosis, not a red job: the machine was the one the job asked for,
the device was found, the endpoint was armed, the ring was polled, and no report
was decoded. The serial log it handed back carried sixteen lines of
`usb: event kind 32, code 13`, and code 13 is Short Packet - the normal
completion of an interrupt IN transfer, which the poll was not treating as a
report. The bulk path had accepted 1 or 13 for months; the interrupt path had
not. The fix is one condition in `kernel/src/drivers/xhci.rs`, and the step that
found it is the step that had to exist.

## What it said about the build

Before that, every run failed at `build the system`, which is `./build.sh`, and
the keyboard job was skipped rather than failing - so "the keyboard is unproven
on the runner" was the wrong reading of a red tree. The log, which the token can
read, named the cause: libstdc++ 13 refuses its own headers in freestanding mode,
and the C++ translation units were compiled with `-ffreestanding`. It built on
the machine it was written on and not on the runner, which is the definition of a
build that is only true in one place.

Two lessons, both cheap to state and expensive to learn:

* a skipped job is not a passing job, and a red step at the top of the list hides
  every step below it;
* the step names are public and the log is not, so the assertions belong in step
  names and the evidence belongs in an artifact.

## Where the logs live
CI does not write to this repository. Every log, frame and serial a job produces
is uploaded as an artifact on the run, and that is the only channel.

Two things used to write here and both are gone. The keyboard and network jobs
pushed their serials to a `ci-logs` branch, which kept them out of master but still
made the repository a thing CI mutates. Worse, the boot job had a step that rewrote
`expected/boot.txt`, committed it and pushed it to the branch the run was for
whenever a frame assertion failed, which turned every frame assertion here into a
check that could not fail: the machine that drew a wrong frame wrote the new truth,
and a real regression in the paint would have arrived as a green commit from CI.

What happens now: a frame mismatch fails the job, prints what it measured, and
uploads the frame and serial as `boot-frame-this-runner`. A person compares them
and, if the change was intended, updates `expected/boot.txt` with
`tools/ci-boot.py --write expected/boot.txt` and commits it with a message that says
the frame changed on purpose and why. That command is a local tool; no workflow
runs it.
