# ADR 0007: Mozilla's CA certificates, an exception named in one place

- **Status:** accepted
- **Date:** 1 January 2027
- **Decision owner:** Youssef Mahesh (copyright holder)
- **Applies to:** `youssef-mahesh/ghimd`, `vendor/mozilla-cacert/`.
- **Supersedes:** nothing. ADR 0005's policy is unchanged, and ADR 0006's
  permissive list is unchanged. This records one named exception and the checks
  that keep it from becoming a habit.

## Context

A TLS client that cannot name what it trusts trusts everything. `docs/tls.md`
refused `MBEDTLS_SSL_VERIFY_NONE` for that reason, and the client now runs with
`VERIFY_REQUIRED` against a store carried in the image.

That store is Mozilla's root certificate list, as curl extracts it
(`https://curl.se/ca/cacert.pem`, 113 certificates, fetched 1 January 2027,
certificate data from Mozilla as of 3 December 2026). Its own header says:

> This file is subject to the terms of the Mozilla Public License 2.0.

MPL-2.0 is not on the list this project takes for code: MIT, Apache-2.0,
BSD-2-Clause, BSD-3-Clause, 0BSD, ISC. The licence gate refused the tree, correctly
and by name:

```
FAIL: vendor/mozilla-cacert/ has no licence file, so what it is licensed under is unknown
```

## Decision

Keep the bundle in the tree, and record the exception rather than widening the
rule.

1. **MPL-2.0 is file-level copyleft, so it cannot reach this project's code.**
   It obliges a recipient of *the file it covers* to keep that file's terms; it
   does not travel into the work that includes or links against it. Nothing about
   it can make any part of `ghimd` or `lubb` MPL.
2. **The file is unmodified data.** Its header, including the licence sentence, is
   the one it was downloaded with. The README beside it records the source URL,
   the fetch date, Mozilla's date stamp, both SHA-256 hashes (the file's, and the
   one mk-ca-bundle.pl computes over the certificate text alone), and the licence.
3. **It is on the same footing as a font already in this tree.** IBM Plex is in
   the tree under OFL, which is not permissive either, because a typeface is not
   code and its licence travels with it. A certificate bundle is that same kind of
   artifact: public keys and signatures, not authorship.
4. **The gate learns one named path, not a licence family.** A vendored tree with
   no `LICENSE` may instead carry `LICENCE-EXCEPTION`, one line:

   ```
   MPL-2.0 ADR-0007 cacert.pem Mozilla Public License 2.0
   ```

   Four fields: the SPDX identifier, the ADR that granted it, the file it covers,
   and the sentence that file is expected to carry - an SPDX id is not what a data
   file's header says, and Mozilla's bundle says "Mozilla Public License 2.0". The
   gate checks all of it: the covered file exists, its own first lines state that
   sentence, and the cited ADR exists. A record that does not
   hold up is a failure, so the exception is checked rather than believed - the
   same reasoning as `TAKEN-UNDER` in ADR 0006. The permissive list in the script
   is untouched, and nothing in it now accepts MPL in general.

## Rejected alternative

**Fetch the anchors at boot instead of carrying them.** Rejected. The anchors are
what the client trusts: if they arrive over the network at boot, then whoever
answers that request decides whom the machine will believe, and the trust decision
moves from the image the user can inspect to whatever the network hands over. The
whole point of `VERIFY_REQUIRED` is that the set of roots is known before the
first connection, not negotiated during it.

## Consequences

- The image carries 113 roots, and the browser verifies chains to them. Measured
  on the target: `tls: 113 anchors from Mozilla's list, parse reported
  (-0xffffffff)` - one refused, a non-NIST curve the library does not implement -
  and `tls: verify flags 0x00000000` after a completed handshake.
- Updating the store is a deliberate commit that changes the file, the hash in its
  README and the date, so the change is visible in history rather than happening
  silently.
- The next exception of this kind costs one line and one ADR, and cannot be made
  by editing a list.

## Revisit

If a second data file needs the same treatment, this ADR is the pattern to follow
and the gate rule is already general enough to check it - but the licence it names
still needs its own decision, because "data with a licence" is a judgement about
the artifact, not a rule about the licence. If the Mozilla list ever stops being
data with a header and starts shipping code, this exception does not cover it.
