# ADR 0006: the licence gate reads a dual grant, and refuses everything else

- **Status:** accepted
- **Date:** 1 January 2027
- **Decision owner:** Youssef Mahesh (copyright holder)
- **Applies to:** `youssef-mahesh/ghimd` (the gate, `tools/check-licences.sh`, and
  the mbedTLS tree it will guard).
- **Supersedes:** nothing. ADR 0005 sets the policy - nothing copyleft enters either
  tree. This does not change that policy; it makes the gate able to read a licence
  that offers a permissive option alongside a copyleft one.

## Context

The policy is unchanged and this ADR does not touch it: **no GPL, LGPL or AGPL code
enters either repository.** What changed is the shape of a licence the project
actually needs.

mbedTLS, the TLS library chosen in `docs/tls.md`, is licensed
**Apache-2.0 OR GPL-2.0-or-later**. Its `LICENSE` says so in its first paragraph, and
every one of its 108 source files carries the same expression on an
`SPDX-License-Identifier:` line. Taking the Apache branch is lawful and keeps the
project MIT; that was never in doubt.

The gate refused it anyway, in two places, and it was right to: it had only ever
been asked to answer "is there copyleft text here", which is not the same question
as "is this licence one we may take". Verbatim, with mbedTLS copied in:

```
FAIL: ./third_party/mbedtls/library/x509_csr.c carries a copyleft notice:
    5: *  SPDX-License-Identifier: Apache-2.0 OR GPL-2.0-or-later
...
FAIL: vendor/taken/LICENSE is copyleft:
```

That is not a defect in mbedTLS and not a defect in the policy. It is the gate
missing a case: a licence that offers a choice. Left as it was, the only ways
forward would have been to stop using mbedTLS or to weaken the check, and both are
worse than teaching the check the distinction.

## Decision

The gate learns two rules, and nothing else changes.

1. **A copied source header passes when every copyleft hit sits on an SPDX
   expression that also names a permissive licence** (Apache-2.0, MIT,
   BSD-2-Clause, BSD-3-Clause, 0BSD, ISC) **and offers it as an alternative.** A
   GPL-only SPDX line still fails. A prose GPL notice with no SPDX line still
   fails - the SPDX exemption must not become a way around prose.
2. **A vendored tree whose licence file names a copyleft option must record which
   option the project takes**, in a one-line `TAKEN-UNDER` file at the tree's root,
   naming a permissive licence. The gate then checks that the licence text really
   offers that option: a `TAKEN-UNDER` naming something the text does not grant is
   refused, so the file cannot be used to claim a choice nobody made. A tree with
   no licence file at all is still refused, as before.

Both rules are tested, in the same commit, by `tools/test-check-licences.sh`, which
builds eight fixtures in a scratch directory and runs the real checker over each.
Two of them are the cases above; the rest exist so the looser rule cannot be read
as a hole:

| fixture | expected |
| --- | --- |
| a dual-licensed header | pass |
| a GPL-only header | fail |
| a prose GPL notice | fail |
| a vendored dual licence with `TAKEN-UNDER` | pass |
| a vendored dual licence with no `TAKEN-UNDER` | fail |
| a `TAKEN-UNDER` naming a licence the text does not offer | fail |
| a GPL-only licence file with a `TAKEN-UNDER` | fail |
| a vendored tree with no licence file | fail |

Before this change the first and fourth fixtures failed, which is the evidence that
the rule is doing something rather than describing what was already true.

## Consequences

- mbedTLS can be vendored with `vendor/mbedtls/TAKEN-UNDER` containing
  `Apache-2.0`, and its `LICENSE` in the tree keeps the dual grant it was published
  with - the gate requires that the text still offers the option, so the licence is
  not edited to look simpler than it is.
- The next dual-licensed dependency costs one file and one line, not an argument.
- The gate is stricter in one respect: a `TAKEN-UNDER` that does not match its
  licence is now itself a failure, so the record can be checked instead of believed.
- A prose GPL mention in a header of ours is still refused, which is why
  `prog/browser/mbedtls/config.h` says "its LICENSE offers two options and this
  project takes the Apache one" instead of naming the other one. That is the gate
  working: a header of ours that names a copyleft licence has to justify itself, and
  a comment does not need to.

## Revisit

If a dependency offers only a copyleft licence, this ADR does not apply and the
answer is still no. If a future dependency is dual-licensed with something
permissive that is not on the list, the list is the thing to argue about, in a new
ADR, rather than a one-off exception in the script.
