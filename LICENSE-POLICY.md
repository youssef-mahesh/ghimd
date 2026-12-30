# Licence policy: ghimd

The rule for this repository, and the process for anything that arrives in it.
Read this before adding a dependency, copying code from another project, or
vendoring a binary.

**Status of this repository: MIT.** The text is in `LICENSE` at the root:
"MIT License, Copyright (c) 2026 Youssef Mahesh". It is not to be changed without
an ADR (see `docs/adr/0001-licence-mit.md`).

---

## 1. What MIT means here

MIT is a permissive licence. Anyone may use, copy, modify, merge, publish,
distribute, sublicense and sell this code, including in closed products, as long
as they keep the copyright notice and the permission notice with it.

| | |
| --- | --- |
| Permitted | commercial use, modification, redistribution, sublicensing, private use, static or dynamic linking into anything |
| Required | the copyright line and the MIT permission text travel with every copy or substantial portion, in source and in binary distributions |
| Forbidden | using the author's name to endorse a derived product; anything the licence does not grant |
| Not granted | **no patent licence**, **no trademark rights**, **no warranty**, no liability accepted |

Two consequences that matter for this project and are easy to miss:

- **MIT gives no patent peace.** If a file system, a codec or a bus protocol in
  here turns out to be covered by someone's patent, MIT offers no defence and no
  grant. A patent grant is the main thing Apache-2.0 adds, and it is the reason
  a future dependency review has to ask about patents and not only about
  copyright.
- **MIT gives no rights in the name.** "Ghimd" and "Lubb" are not protected by
  the licence. A trademark is a separate act; the licence does not create one,
  and someone may lawfully say their fork "is based on Ghimd" as long as they do
  not imply endorsement.

---

## 2. What may come in

Verdicts are about **combining the code into this tree and distributing the
result under MIT**. Nothing here is legal advice; where a case is not on this
list, it needs a decision before the code lands, not after.

### Allowed, with the obligation named

| licence | obligation when it comes in | notes |
| --- | --- | --- |
| MIT, ISC, 0BSD, Zlib | keep the copyright and permission notice | the same shape as this project's own |
| BSD-2-Clause | keep the copyright notice and the disclaimer | |
| BSD-3-Clause | as BSD-2, plus do not use the author's name to endorse | |
| Apache-2.0 | keep `LICENSE`, ship a `NOTICE` if the crate has one, state that files were changed, and honour the patent-termination clause | compatible with an MIT-licensed whole; not compatible with GPL-2.0-only code in the same work |
| Unicode-3.0 (`unicode-properties` carries `(MIT OR Apache-2.0) AND Unicode-3.0`) | keep the Unicode copyright and permission notice | the `AND` means the Unicode notice is required as well |
| SIL OFL 1.1 (fonts) | ship `OFL.txt` with the font, do not sell the font on its own, do not use a Reserved Font Name for a modified version | already the case in `assets/fonts/` |
| public domain / CC0 | record where it came from and that it was public domain | provenance still has to be written down |
| MPL-2.0 | the MPL'd files stay MPL; the rest of the tree may stay MIT | file-level copyleft, workable but a lasting obligation; needs an ADR |

### Not allowed in this tree

| licence | why |
| --- | --- |
| GPL-2.0, GPL-3.0, AGPL | copyleft: the distributed work would have to be GPL. Copying Linux kernel code (GPL-2.0-only) into this tree would force that. See `docs/adr/0001-licence-mit.md` for what that would take |
| LGPL (statically linked) | a kernel and its programs are one static artifact; there is no meaningful dynamic boundary to hide behind |
| CDDL, SSPL, BUSL, Commons Clause, "source available" licences | either file-level copyleft with practical problems or restrictions on use that MIT cannot carry forward |
| CC-BY-NC, CC-BY-SA, CC-BY | not software licences; NC forbids the commercial use MIT allows, SA is copyleft |
| "no licence", unmarked GitHub repositories, code with no author | no grant at all: the default is all rights reserved. A repository being public is not permission |

### The grey zone: facts, interfaces, and code

These distinctions decide most real cases, and they are the ones this project
actually runs into, because the drivers here were written by reading Linux,
SerenityOS and the hardware specifications.

- **Allowed.** Register names and offsets from a specification; protocol
  structures from a published standard; a hardware manual's sequence of steps;
  the behaviour of a published interface; error numbers and their meanings; test
  vectors from a specification.
- **Allowed with care.** The *name* of a function in another kernel cited as a
  design reference ("the order is Linux's `azx_init_cmd_io`"). Naming a source is
  honest and it is what this tree does today, but the code under that name must
  be this project's own, and the citation should point at the specification where
  one exists.
- **Not allowed.** Copying a function body, a table, a comment block, or a
  constant table out of a GPL or otherwise incompatible project, then rewording
  the names. Translation, renaming and "tidying up" do not change the licence of
  what was copied.
- **Structs from a permissively licensed header.** Copying a protocol struct
  layout out of Limine's `limine.h` (BSD-2-Clause) is permitted; BSD-2 requires
  the notice to travel with it. See the open items in `DEPENDENCIES.md`.

If a piece of code cannot be written without reading an incompatible
implementation line by line, the answer is to write it from the specification,
or to accept the licence change. It is never to copy quietly.

---

## 3. How attribution and notices are maintained

| what | where it lives | who keeps it |
| --- | --- | --- |
| the project licence | `LICENSE` at the root of each repository | nobody edits it without an ADR |
| the inventory of everything brought in | `DEPENDENCIES.md`, regenerated at each dependency change | whoever adds the dependency, in the same commit |
| vendored source or binary | its own directory with its own licence file untouched (`limine/` in lubb, `assets/fonts/OFL.txt` here) | whoever vendors it |
| a copied header or protocol definition | a line at the top of the file naming the source, its version, its licence and where the notice is | whoever copies it |
| adapted code (a port with real changes) | the same line, plus "changed from the original: what changed" | whoever adapts it |
| a crate's `NOTICE` file (Apache-2.0 dependencies) | `DEPENDENCIES.md` records that it exists and what it says; the build is build-time only, so nothing ships | whoever adds the dependency |

**An obligation on a binary artifact is discharged inside the artifact, not in the
repository that produced it.** A licence that asks for a notice to accompany a
distribution is asking about the ISO, the stick image and the program the kernel
embeds, not about the tree they were built from. Keeping the notice in `assets/`
or in a vendored directory does not discharge it; copying it into the artifact
does. lubb's build does that for the ISO and the USB image, and
`tools/check-notices.sh` fails the build when either loses one.

The test is not "is there a licence file somewhere". The test is: **someone who
receives the binary can find, without asking, every notice that the licences in
it require.** For this repository that is easy today, because nothing from
crates.io is linked into `build/program.elf`; it stops being easy the first time
a runtime dependency is added, and that is the moment `DEPENDENCIES.md` matters.

---

## 4. The checklist for bringing in outside code

Copy this into the pull request or commit message and fill it in. Ten questions;
if any answer is "no" or "unknown", the code does not land.

1. **What is it, exactly?** Name, version, upstream URL, and the commit or
   release the code was taken from.
2. **What is its licence, from the source, not from memory?** The `LICENSE` file
   in the crate or repository itself. A badge, a README sentence or a registry
   field is a pointer, not the licence.
3. **Is it on the allowed list in §2?** If it is in the grey zone, say which
   category and why.
4. **Is it compatible with MIT distribution of the whole?** Check the copyleft
   column, not the "is it open source" question.
5. **Does it have a patent posture?** Apache-2.0 grants one; MIT does not; some
   codecs and file systems have known patent history. Say what is known.
6. **Is it runtime or build-time?** A build-time dependency never enters the
   shipped image; a runtime one does, and changes the notice obligations.
7. **What notices does it require, and where will they live?** `LICENSE`,
   `NOTICE`, an in-file header, or `DEPENDENCIES.md`. Name the file.
8. **Was any of it copied rather than depended on?** Copied code is a permanent
   obligation and a permanent review burden. Prefer the dependency.
9. **What does it add to the tree?** Lines, transitive dependencies, licence
   surface, and what happens to the tree if it is removed again.
10. **Does it change the licence posture?** If it is copyleft, or if it forces a
    notice the project does not yet carry, it needs an ADR before merge, not
    after.

Then: add the entry to `DEPENDENCIES.md` in the same commit, and run the check in
§6.

---

## 5. Changing the project's own licence

MIT is the approved state. A change needs all of:

1. An ADR in `docs/adr/` that names the trigger, the new licence, and what it
   does to existing users, existing releases, and every dependency in
   `DEPENDENCIES.md`.
2. Youssef's explicit decision. He is the copyright holder today, so the decision
   is his alone; the moment there is an outside contribution, it stops being
   alone (see below).
3. A check of every dependency against the new licence. A move to GPL is
   compatible with everything in this tree; a move to Apache-2.0 is not
   compatible with GPL-2.0-only code, which is one more reason the GPL question
   in the ADR is a one-way door.

**The asymmetry to remember.** While Youssef is the only copyright holder he can
relicense freely, in either direction, for any future version. But a version
already published under MIT stays MIT for everyone who received it: they keep
their permissions forever, and no later change can take them back. Publishing is
therefore the irreversible step, not relicensing. If a copyleft future is
plausible, the time to decide is before the first public release, not after.

**Contributions.** MIT carries no contributor licence agreement. The first
outside contribution makes relicensing need that contributor's consent. If the
project expects contributors and might ever change licence, that is the moment to
adopt a DCO or a CLA, and it is a decision for Youssef, not a default.

---

## 6. Keeping this honest

- `DEPENDENCIES.md` states the commit it was generated at. Re-generate it when
  `Cargo.lock` changes and when anything is vendored.
- A dependency change without a `DEPENDENCIES.md` diff is an incomplete change.
- A new file whose provenance nobody can name is a bug of the same severity as a
  failing test: it is unreviewable by construction.

## 7. Open items in this repository

See the "Open items" section of `DEPENDENCIES.md`. At the time of writing there
are two, and neither is a licence problem in this tree:

1. The Limine protocol structs copied into the kernel's `kernel/src/boot/mod.rs`
   (that is lubb). **Closed**: lubb's `NOTICE` carries Limine's notice and names
   the file.
2. The two repositories carry two copies of `crates/abi` and they are not
   identical, so a provenance review of one is not a review of the other. Open.
