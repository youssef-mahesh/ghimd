# Dependencies and their licences: ghimd

Generated 30 December 2026 at `815a75c`. Every row was read from the crate's own
`Cargo.toml` `license` field **and** confirmed against the licence files shipped
in the crate, not from a badge, a README or memory. Re-generate when
`Cargo.lock` changes.

**Headline: nothing from crates.io is linked into the shipped program.** The only
registry crates in the tree are `fontdue` and `rustybuzz`, and they are
**build-dependencies** of `crates/type`: they run on the build machine to
rasterise the typeface into an atlas. The image the kernel loads
(`build/program.elf`) contains this project's code, the atlas they produced, and
the font files. The commands and their output are in §6, because the sentence
above is the one that decides whether a notice obligation reaches the artifact.

---

## 1. Direct dependencies

| crate | version | licence (from the crate) | declared as | obligation | verdict |
| --- | --- | --- | --- | --- | --- |
| `fontdue` | 0.9.5 | MIT OR Apache-2.0 OR Zlib | build-dep of `crates/type` | keep whichever notices apply; it also vendors two pieces of code (below) | compatible |
| `rustybuzz` | 0.14.1 | MIT | build-dep of `crates/type` | keep the MIT notice; it is a Rust port of HarfBuzz and its `LICENSE` names "HarfBuzz developers" and Evgeniy Reizner | compatible |

`fontdue` also vendors, under `licenses/`:

| vendored inside fontdue | licence | obligation |
| --- | --- | --- |
| `rust-lang/libm` | MIT, "Copyright (c) 2018 Jorge Aparicio" | notice travels with fontdue's |
| `xi-editor/xi-unicode` | Apache-2.0 | Apache notice and patent clause apply to that code |

## 2. Transitive dependencies

All 15 are reached only through the two above. Every one of them has its licence
files present in the published crate.

| crate | version | licence | reached through | obligation |
| --- | --- | --- | --- | --- |
| `hashbrown` | 0.15.5 | MIT OR Apache-2.0 | fontdue | notice |
| `allocator-api2` | 0.2.22 | MIT OR Apache-2.0 | hashbrown | notice |
| `equivalent` | 1.0.3 | Apache-2.0 OR MIT | hashbrown | notice |
| `foldhash` | 0.1.5 | Zlib | hashbrown | notice |
| `ttf-parser` | 0.25.1 | MIT OR Apache-2.0 | fontdue | notice |
| `ttf-parser` | 0.21.1 | MIT OR Apache-2.0 | rustybuzz | notice |
| `core_maths` | 0.1.1 | MIT | ttf-parser 0.25.1 | notice |
| `libm` | 0.2.16 | MIT | core_maths | notice |
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 | rustybuzz | notice |
| `bytemuck` | 1.25.2 | Zlib OR Apache-2.0 OR MIT | rustybuzz | notice |
| `smallvec` | 1.16.7 | MIT OR Apache-2.0 | rustybuzz | notice |
| `unicode-bidi-mirroring` | 0.2.0 | MIT/Apache-2.0 | rustybuzz | notice |
| `unicode-ccc` | 0.2.0 | MIT/Apache-2.0 | rustybuzz | notice |
| `unicode-properties` | 0.1.5 | (MIT OR Apache-2.0) **AND** Unicode-3.0 | rustybuzz | notice, **including the Unicode copyright and permission notice** |
| `unicode-script` | 0.5.9 | MIT OR Apache-2.0 | rustybuzz | notice |

Two `ttf-parser` versions are present because the two direct crates pin
different majors (0.25 through fontdue, 0.21 through rustybuzz). They do not
interact.

`unicode-properties` is the one row that is not a plain choice: its licence is
`(MIT OR Apache-2.0) AND Unicode-3.0`, so the Unicode licence obligations apply
whether or not the MIT branch is taken.

## 3. Vendored files that are not crates

| what | where | licence | obligation | state |
| --- | --- | --- | --- | --- |
| IBM Plex Sans / Mono, 5 `.ttf` | `assets/fonts/` | SIL OFL 1.1, "Copyright © 2017 IBM Corp. with Reserved Font Name Plex" | ship `OFL.txt` with the fonts; do not sell the fonts alone; a modified font may not use the reserved name | `OFL.txt` is present and ships with them |
| IBM Plex Sans Arabic Regular 1.005, `.ttf` | `assets/fonts/` | SIL OFL 1.1, "Copyright © 2019 IBM Corp. with Reserved Font Name Plex" | the same `OFL.txt` covers it: one licence text, one reserved name, shipped with the fonts | `OFL.txt` is present and ships with them; source `https://github.com/IBM/plex` tag `v6.4.2`, path `packages/plex-sans-arabic/fonts/complete/ttf/IBMPlexSansArabic-Regular.ttf` |
| design screenshots and the demo video | `docs/screenshots/`, `docs/video/` | this project's own | none | fine |

## 4. The compatibility verdict

Everything above is permissive and compatible with distributing this repository
under MIT. Three obligations are real and are currently met:

1. **The font licence ships with the font.** `assets/fonts/OFL.txt` is in the
   tree, and the fonts are embedded in the program image.
2. **No Apache-2.0 dependency ships in a binary.** All of them are build-time, so
   no `NOTICE` needs to travel in `program.elf`. If any becomes a runtime
   dependency, this line changes and a `NOTICE` file becomes mandatory.
3. **Attribution for the atlas.** The atlas is generated, not copied, so it
   carries no obligation of its own; the crates that generated it are named here
   and in `crates/type/Cargo.toml`.

## 5. Open items

1. **Two copies of `crates/abi`.** `ghimd/crates/abi` and `lubb/crates/abi` are
   the same contract kept as two files, and they are **not identical**: this
   repository's copy carries `service/network.rs`, a `NetworkService` trait, a
   `detail` field on the display info and a mock network implementation that
   lubb's copy does not have. There is no licence problem (one copyright holder,
   same licence on both sides), but a licence or provenance review of one copy is
   not a review of the other, and `DEPENDENCIES.md` in each repository describes
   only its own tree.
2. **No patent statement anywhere.** Nothing in the tree touches a known
   patent-encumbered format today: the file system is FAT32 (Microsoft holds
   patents on exFAT and on some long-filename behaviour; plain FAT32 read/write
   has been the subject of litigation historically), the audio path is one
   stream to one codec, the network path is ARP and DHCP. The moment a codec, a
   compressed file system or a modern bus protocol with a licensing programme
   arrives, it needs the patent question answered before the code lands. This is
   recorded so it is not rediscovered late.
3. **`docs/` cites other kernels by name.** That is a design reference, not
   copied code, and it is allowed by the policy. It is listed here because the
   first thing a reader of a GPL-heavy reference implementation will ask is
   whether any of it was copied; the answer is in `LICENSE-POLICY.md` §2 and the
   review in lubb's `DEPENDENCIES.md`.

## 6. How this file was produced

```bash
# the graph
python3 - <<'PY'   # every [[package]] in Cargo.lock with its dependencies
PY
# the licences, from the crates themselves
ls ~/.cargo/registry/src/*/ | sort            # 17 crates
for d in ~/.cargo/registry/src/*/*/; do
  grep -m1 '^license' "$d/Cargo.toml"; ls "$d" | grep -iE '^(licen[cs]e|copying|notice)'
done
# the linkage boundary
cargo tree --edges normal | grep -v '^ghimd'   # empty: no registry crate at runtime
cargo tree -p ghimd-type --edges build         # fontdue, rustybuzz
```

## 7. Evidence: nothing registry-side reaches the program

Run at `815a75c` with the workspace's pinned nightly. The first two are the claim;
the third shows where the 17 actually are.

    $ cargo tree -p ghimd-prog-desktop --edges normal --prefix none | sort -u
    ghimd-abi v0.1.0 (/workspace/src/ghimd/crates/abi)
    ghimd-desktop v0.1.0 (/workspace/src/ghimd/desktop)
    ghimd-font v0.1.0 (/workspace/src/ghimd/crates/font)
    ghimd-gfx v0.1.0 (/workspace/src/ghimd/crates/gfx)
    ghimd-glass v0.1.0 (/workspace/src/ghimd/crates/glass)
    ghimd-kit v0.1.0 (/workspace/src/ghimd/kit)
    ghimd-motion v0.1.0 (/workspace/src/ghimd/crates/motion)
    ghimd-prog-desktop v0.1.0 (/workspace/src/ghimd/prog/desktop)
    ghimd-scene v0.1.0 (/workspace/src/ghimd/crates/scene)
    ghimd-std v0.1.0 (/workspace/src/ghimd/crates/std)
    ghimd-tokens v0.1.0 (/workspace/src/ghimd/crates/tokens)
    ghimd-type v0.1.0 (/workspace/src/ghimd/crates/type)
    ghimd-widgets v0.1.0 (/workspace/src/ghimd/crates/widgets)

Every line is this project. No registry crate appears, so the program image links
none.

    $ cargo tree --workspace --edges normal --prefix none | grep -v '^ghimd-'
    (no output)

The same holds for the whole workspace, not only the program: the only registry
edges in this tree are build edges.

    $ cargo tree -p ghimd-type --target x86_64-unknown-linux-gnu --edges normal,build --prefix none
    allocator-api2 v0.2.22        core_maths v0.1.1       libm v0.2.16
    bitflags v2.13.2              equivalent v1.0.3       rustybuzz v0.14.1
    bytemuck v1.25.2              foldhash v0.1.5         smallvec v1.16.7
    fontdue v0.9.5                hashbrown v0.15.5       ttf-parser v0.21.1
    unicode-bidi-mirroring v0.2.0 ttf-parser v0.25.1      unicode-ccc v0.2.0
    unicode-properties v0.1.5     unicode-script v0.5.9

Seventeen, and the count in §2 is the same seventeen. They are resolved for the
build machine (`--target x86_64-unknown-linux-gnu`) because that is the only
machine they are ever compiled for.

**What that means for the artifact.** The obligations that reach
`build/program.elf`, and through it the kernel image and the ISO, are the font
licence (the faces are embedded bytes) and this project's own MIT notice. None of
the 17 reaches it, so none of their notices has to travel in the image. If a
future change turns one of them into a normal dependency, this section is the one
that changes first, and the artifact needs a `NOTICE`.

---

## 7. Vendored source: the browser (added 31 December 2026, ADR 0005)

Stage 7 vendors two source trees rather than linking them from a package index.
Both are read from their own licence files, and both are pinned to a commit.

| tree | upstream | tag | commit | licence (from the tree) | obligation |
| --- | --- | --- | --- | --- | --- |
| `vendor/litehtml` | litehtml/litehtml | `v0.10` | `9bc84b8` | BSD-3-Clause, "Copyright (c) 2013, Yuri Kobets (tordex)" | keep the copyright line, the three conditions and the disclaimer in the source and in a binary's documentation |
| `vendor/lexbor` | lexbor/lexbor | `v3.0.1` | `7e278c0` | Apache-2.0, "Copyright 2018-2020 Alexander Borisov" | keep `LICENSE` and `NOTICE`, state the changes made, and carry the patent grant |

Neither is GPL: NetSurf's engine, which is the obvious alternative, is GPL-2.0
with an OpenSSL exception, and that is what ADR 0005 rules out. The check is
`tools/check-licences.sh`, run by CI on every push.

## 8. Vendored source: mbedTLS (added 1 January 2027, ADR 0006)

| tree | version | licence, read from the tree | what is taken | obligation |
| --- | --- | --- | --- | --- |
| `vendor/mbedtls/` | 3.6.4 (`git clone --branch v3.6.4`) | Apache-2.0 OR GPL-2.0-or-later (`vendor/mbedtls/LICENSE`, first paragraph) | **Apache-2.0**, recorded in `vendor/mbedtls/TAKEN-UNDER` | the Apache notice and patent clause travel with the tree; the GPL option is not taken and grants nothing here |

`library/` and `include/` are the tree, and `LICENSE` travels with them; the
upstream build system, tests, programs and docs are not vendored. The
configuration this project compiles it with is `prog/browser/mbedtls/config.h`,
which is ours and names only what a TLS 1.3 client and an X.509 parser need. What
that configuration leaves for us to provide - 18 symbols, measured, not assumed -
is listed in `docs/tls.md`.

The gate reads this tree as a dual grant with a recorded choice: it prints
`vendor/mbedtls/: Apache-2.0, taken from vendor/mbedtls/LICENSE which also offers
a copyleft option`, and it refuses the tree if the LICENSE ever stops offering the
option that `TAKEN-UNDER` names.

