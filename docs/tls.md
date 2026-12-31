# Rung two, part one: TLS

The ladder in `docs/roadmap.md` puts TLS before JavaScript, and this is the plan
for it: what a minimal TLS 1.3 client needs for the pages we care about, which
permissive sources exist, what we validate and what we refuse to pretend to
validate, and what it costs. It is a plan, not a stage: no code is written until
it has been read.

## What has to exist before TLS can be tested at all

TLS is a conversation over TCP, and there is no TCP yet. Stage three is the
network: a NIC driver, ARP, IPv4, ICMP, UDP for DNS, TCP for the connection, and
a DNS resolver. Until that exists, a TLS client has nothing to talk to except a
loopback and a recorded transcript.

That ordering is not a technicality. A TLS implementation that has never
completed a handshake with a real server is a pile of code with tests, and this
project has already learned what that is worth: the keyboard driver was written
and could not be proved until a machine that could run it existed.

So rung two is two stages, in this order:

1. **the network** - NIC, ARP, IPv4, ICMP, UDP, DNS, TCP;
2. **TLS 1.3** - the handshake and the record layer, over that TCP.

## What a minimal TLS 1.3 client needs

Not a subset of TLS 1.2 with pieces removed: 1.3 is a different handshake, and a
client that speaks only 1.3 is smaller than one that speaks both.

* **The record layer.** 1.3 hides everything but the initial ClientHello in
  "application data" records; the outer content type is a field inside the
  encrypted payload, and padding is zeros. About 200 lines.
* **The handshake.** ClientHello with `supported_versions` (0x0304),
  `key_share` (X25519), `signature_algorithms`, `server_name` (SNI), and
  `application_layer_protocol_negotiation` for `http/1.1`. Then
  EncryptedExtensions, Certificate, CertificateVerify, Finished - and the client
  Finished. HelloRetryRequest can be refused with a clean error rather than
  implemented, at the cost of failing on servers that insist on a group we did
  not offer.
* **The key schedule.** HKDF-SHA256 over the transcript: early secret (unused
  without PSK), handshake secret, master secret, and the traffic keys derived
  from each. This is the part that is easy to get subtly wrong and easy to test
  against the RFC's own vectors.
* **One cipher suite, then two.** `TLS_AES_128_GCM_SHA256` is mandatory for every
  1.3 implementation and is the one to build first; `TLS_CHACHA20_POLY1305_SHA256`
  is what a phone without AES acceleration prefers, and it is the second.
  `TLS_AES_256_GCM_SHA384` needs SHA-384 and can wait.
* **Certificate validation.** Parse the DER, walk the chain to a trust anchor,
  verify each signature (RSA-PSS with SHA-256, or ECDSA P-256 with SHA-256 - the
  two that cover essentially every public site), check the name against the
  subjectAltName, check the validity window, and check that the leaf is not a CA.
* **A trust store.** See below: this is the decision, not a detail.

What can be left out, and is: session resumption and PSK, 0-RTT, client
certificates, OCSP and CRL fetching, certificate transparency verification,
HTTP/2, and every version before 1.3.

## The trust store, and the clock

A browser that skips certificate validation is a browser that lies to its user
about who it is talking to. That is not a trade this project makes, so the plan
has to say where trust comes from.

**The anchors.** Bundle a copy of the Mozilla root store - the CA certificates
themselves are public data, and the store is published for exactly this - as DER
in the image. That is roughly 150 roots and about 200 KiB, which this kernel can
carry. Pinning a handful of roots (Let's Encrypt's ISRG Root X1 and two or three
others) is smaller and covers most personal sites, but it turns every other site
into an error page, and an error page that says "untrusted" when the truth is
"not in my list" is its own kind of lie. Bundle the store; say which store and
which date it was taken from.

**The clock.** A validity window needs a current time, and this machine starts
its clock at zero. Options, in order of honesty:

* read the firmware's RTC if the machine has one, and say so;
* otherwise, treat "the certificate's window contains the time we have" as
  unverifiable, and *report that in the browser's own UI* - not in a log - as
  "dates not checked: no clock". A user who is told is not being lied to; a user
  who is not is.

There is no third option that involves trusting the server's own `Date` header,
because that is the party the certificate is supposed to identify.

**What we validate, in plain words, and what we do not:** chain to a bundled
anchor, signature, hostname, validity window (when a clock exists), and that the
leaf is not a CA. We do not check revocation, we do not check certificate
transparency, and we do not preload HSTS. Each of those is a named gap in the
UI, not a footnote in a document.

## Which permissive sources exist

Read first, take second - and take only what the licence allows, with the source
named in the commit.

| source | licence, read from the source | what it is for |
| --- | --- | --- |
| smoltcp | **0BSD** (`Cargo.toml`, `license = "0BSD"`) | a TCP/IP stack written for bare metal, in Rust, no heap. This is stage three's starting point, not a dependency to take blindly |
| rustls | Apache-2.0 OR MIT OR ISC (`LICENSE`) | a TLS 1.3 implementation in Rust; the question is whether its no-std mode fits a machine with an arena and no OS |
| mbedTLS | Apache-2.0 OR GPL-2.0-or-later (`LICENSE`) - take it under Apache-2.0 | C, TLS 1.2 and 1.3, and an X.509 parser worth reading even if not taken |
| BearSSL | MIT (`LICENSE.txt`) | TLS 1.2 only, but the cleanest small C implementation to read for structure |
| wolfSSL | GPLv2 or commercial | **out**: the only permissive option is a purchase |

The interesting choice is between *taking* rustls and *writing* the client
against the RFCs with mbedTLS and BearSSL open beside it. Taking rustls means a
dependency whose crypto comes from a provider (ring or aws-lc-rs) that carries
assembly and its own licences; writing it means a handshake, a key schedule and
two cipher suites, which is exactly the kind of code this project has learned to
distrust unless a host comparison exists for it.

## What it costs

| step | hours |
| --- | --- |
| stage three: NIC, ARP, IPv4, ICMP, UDP, DNS | 30-50 |
| stage three: TCP (handshake, retransmit, window, close) | 25-40 |
| TLS 1.3 handshake and record layer | 25-35 |
| the primitives: SHA-256, HKDF, AES-GCM, ChaCha20-Poly1305, X25519, and the RSA-PSS and ECDSA verifiers | 40-60 to write; 15-25 to take from a permissive source and test |
| X.509 parsing and chain building | 15-25 |
| the trust store, and the clock's honesty | 5-10 |
| **total** | **140-220 hours** |

That is not a weekend and the plan says so. It is also the largest single thing
between this machine and a browser that can open a page on the internet, which is
why it comes before JavaScript: a page that opens and renders without its scripts
is worth more than a page that runs scripts and cannot be fetched.

## The first step, when the time comes

Stage three, and inside it the smallest thing that can be proved: a NIC driver
that sends and receives one frame, with the runner's QEMU in user-mode networking
as the other end. Everything above it - ARP, IP, TCP, TLS - is built on a frame
that actually moved.
