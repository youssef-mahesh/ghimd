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

The keyboard boot's serial log is committed to the `ci-logs` branch of this
repository, as `ci-logs/usb-keyboard.txt` and `.raw`. It goes to its own branch
and not to the branch the workflow was built from: a CI that commits to master
makes every local push race it, and the push that loses is a rebase somebody has
to do at midnight. The step runs on every keyboard boot, green or red, because a
green run's log is evidence too - and a step that only runs when something is
already wrong is a step nobody has ever seen work.
