# Rung two, part one: TLS

The ladder in `docs/roadmap.md` puts TLS before JavaScript, and this is the plan
for it: what has to exist first, which library to take and why, what we validate
and what we refuse to pretend to validate, and what it costs. It is a plan, not a
stage: no code is written until it has been read.

Two decisions are made here rather than left open. **mbedTLS under Apache-2.0**,
because hand-written TLS is the one place in this project where a subtle bug is a
security failure rather than a wrong picture. **smoltcp (0BSD) for the network**,
for the same reason layout went to Taffy: a tested TCP implementation is better
than one written here tonight.

## What has to exist before TLS can be tested at all

Not a network: there is one. `kernel/src/drivers/net.rs` is 1,820 lines and it
runs on the target - ARP, DHCP, ICMP, a TCP handshake, a DNS question and an
HTTP 200 are all in `docs/stages.md` with the log lines that proved them. What
does not exist is a *stack*. The limits, in that document's own words: one card
and one driver (the 82574L), a polled receive path rather than an interrupt one,
and a TCP side of "one handshake, one request and one 512-byte response, with no
retransmission or segmentation beyond that".

So rung two's first stage is not "build a network". It is "make the network a
real one", which is smaller, better defined, and testable against the thing that
already works:

* retransmission, with a timer and a backoff;
* segmentation and reassembly at the peer's MSS, and a receive path that copes
  with a segment arriving in two pieces;
* a window that is not "the whole thing fits";
* more than one connection at a time, because a page is never one;
* interrupts instead of polling, or a stated reason why polling stays.

Only then is there something for TLS to sit on, and only then can a handshake be
proved against a real server rather than against a transcript.

## What the client has to do, whether we write it or take it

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
| smoltcp | **0BSD** (`Cargo.toml`, `license = "0BSD"`) | a TCP/IP stack written for bare metal, in Rust, no heap - priced below |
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

## smoltcp, priced

smoltcp is the same argument that took layout away from litehtml: 0BSD, written
for bare metal, with a tested TCP implementation, and no reason to believe a
hand-rolled one would be better than it. Whether it fits this kernel is a
question with specifics, so here they are.

**What it needs from us.** A `smoltcp::phy::Device` implementation over the
82574L's descriptor rings - `receive` and `transmit` returning a buffer we own,
which is a thin wrapper on the driver that already exists. An `Instant` from the
TSC, in the milliseconds smoltcp asks for. A `poll()` driven from the timer
interrupt or the frame loop. Sockets either with `alloc` (the kernel has an
arena) or from fixed buffers with `managed`.

**What it replaces.** The ARP, IPv4, ICMP, UDP and TCP in `net.rs`, which is most
of its 1,820 lines. What stays ours: the driver itself, DHCP's client side if we
keep our own, and the DNS question - smoltcp has a DNS socket, so that may go too.

**What it costs.** 15-25 hours: the `Device` shim, the clock, the poll loop, a
socket layer that the browser and any future program can share, and tests that
compare its behaviour against what `net.rs` already proves (the same handshake,
the same 512-byte response, plus the retransmission and segmentation cases that
are the point of the change).

**What could make it not fit.** If the kernel's allocator cannot give smoltcp
stable buffers across a `poll`, or if the version's MSRV is above this toolchain
- it declares `rust-version = "1.91"` and `edition = "2024"`, which is the first
thing to check. If either blocks, the answer is to take the parts that do not
need them, not to write a TCP stack from scratch by default.

## The fit check, run

The two things that could have stopped smoltcp before any work started were the
toolchain and the shape of the socket layer. Both are answered:

* **The toolchain takes it.** This repository pins `nightly`; the machine has
  rustc 1.103.0-nightly (86e1353db 2026-12-29). smoltcp 0.14.0 declares
  `rust-version = "1.91"` and `edition = "2024"`, which is 1.85 and later, so
  both are satisfied with room to spare. That was the ten-minute fact worth
  knowing first, and it is a fact rather than a hope.
* **It builds for `x86_64-unknown-none` with no allocator.** A scratch crate with
  `default-features = false` and `medium-ethernet, proto-ipv4, socket-tcp,
  socket-udp, socket-dhcpv4, proto-dhcpv4, socket-dns` compiles, and so does the
  code that matters: a `Device` implementation over fixed buffers, an
  `Interface` with a static IPv4 address, a `SocketSet` over a fixed
  `[SocketStorage; N]`, and a `TcpSocket` over fixed `SocketBuffer`s. Nothing in
  that path needs an allocator, which is the property the kernel cares about.

What is left is the part that cannot be done in a scratch crate: the `Device`
over the 82574L's actual descriptor rings, the clock from the TSC, the poll loop,
and the test that says it completes the same handshake and the same 512-byte
response that `net.rs` already proves. That is the day, and if it overruns the
answer is to keep `net.rs` and harden it rather than to force the swap.

## mbedTLS, priced on this target

mbedTLS is the choice: Apache-2.0 (dual-licensed with GPL-2.0-or-later, so take
the Apache), C, built for embedded targets, and it has an X.509 parser and a
TLS 1.3 client. It also needs nothing this target cannot give it:

* **No assembly.** `MBEDTLS_HAVE_ASM` off, `MBEDTLS_AESNI_C` off: the C paths
  for AES, SHA-256, X25519 and the bignum arithmetic are what run, which is the
  same decision already taken for libwebp's SIMD variants.
* **A config header**, which is how it is meant to be built and how libwebp and
  Lexbor are already built here: one `mbedtls_config.h` naming only the modules
  we want, compiled by the same `gcc -ffreestanding` the port uses (with the C++
  caveat from tonight: the C++ units are the ones that must not be freestanding).
* **An entropy source.** TLS needs real randomness. `RDRAND` if the CPU has it,
  a TSC-jitter pool if not, and a stated fallback if neither - mbedTLS will run
  with a weak entropy source and that would be a silent lie, so the config will
  refuse to build without one.
* **A transport.** `mbedtls_ssl_set_bio` over our TCP socket: two callbacks, send
  and receive, and that is the whole coupling.
* **Timing.** `mbedtls_timing_get_ms` from the TSC, and the same clock question
  the certificate dates have.

**Measured, before any of it was assumed.** mbedTLS 3.6.4 (its `LICENSE`: Apache-2.0
OR GPL-2.0-or-later, taken under Apache-2.0) was cloned and compiled for this
target with the same flags the port already uses, `gcc -c -O2 -std=gnu11
-ffreestanding -fno-builtin`:

* **The stock configuration compiles, all of it.** 108 of 108 files in `library/`
  build with no errors, including `ssl_tls.c`, `ssl_tls13_client.c`, `x509_crt.c`
  and `bignum.c`. So the C is not the risk.
* **What it then asks for is the real cost.** With mbedTLS's default config the
  objects leave 63 undefined symbols: sockets, stdio, the filesystem, `time`,
  `clock_gettime`, `errno`, the fortify wrappers. With `prog/browser/mbedtls/config.h`
  - TLS 1.3 client, X.509, AES-GCM, SHA-256, X25519, P-256, RSA-PSS, no net, no
  fs, no stdio, no platform entropy - the same build leaves **18**:
  `memcpy`, `memmove`, `memset`, `memcmp`, `strlen`, `strcmp`, `strchr`, `strstr`,
  `snprintf`, `calloc`, `free`, `inet_pton`, `__udivti3`, and the four fortify
  wrappers `__memcpy_chk`, `__memset_chk`, `__snprintf_chk`, `__explicit_bzero_chk`.
  Every one of those is either already in the port's C shim (`mem*`, `str*`,
  `snprintf`), ours to supply by design (`calloc`/`free` through
  `MBEDTLS_PLATFORM_MEMORY`, `inet_pton` for the IP-address SAN check, or that
  check turned off), or provided by the Rust toolchain (`__udivti3` comes from
  `compiler_builtins`). The fortify wrappers are the host's `_FORTIFY_SOURCE`
  and disappear with `-U_FORTIFY_SOURCE` on the target build.
* **TLS 1.3 in 3.6 is built on PSA.** `check_config.h` requires
  `MBEDTLS_PSA_CRYPTO_CLIENT` plus `PSA_WANT_ALG_HKDF_EXTRACT`,
  `PSA_WANT_ALG_HKDF_EXPAND` and `PSA_WANT_ALG_SHA_256` before it will define
  `MBEDTLS_SSL_PROTO_TLS1_3` at all. That is why the config names the PSA wants
  one by one instead of switching a single "1.3" flag on.

**What it costs.** 20-30 hours: the config, the build integration, entropy,
the BIO, the X.509 verification callback wired to the bundled trust store, and a
test that completes a handshake against a real server from the target.

## What it costs

| step | hours |
| --- | --- |
| the network, made real: smoltcp's `Device`, clock, poll, sockets | 15-25 |
| the network's missing behaviour if smoltcp does not fit: retransmission, segmentation, windows, several connections | 25-40 |
| mbedTLS on this target: config, build, entropy, BIO | 20-30 |
| X.509 verification, chain building and the trust store | 15-25 |
| the clock's honesty in the UI | 5-10 |
| **total** | **80-130** |

That is the honest size now that the premise is right: the network is a
replacement of a working thing rather than a green field, and TLS is a library
with a config rather than a hand-written protocol.

## The first step, when the time comes

Not a NIC driver: there is one, and it has moved frames. The first step is the
smoltcp fit check, which is cheap and decides everything after it: take the
crate, write the `Device` shim over the 82574L's rings, and make it complete the
same handshake and the same 512-byte response that `net.rs` already proves. If
that works, the network stage is a replacement with a test that says the new one
is at least as good. If it does not, the doc says what blocked it before any
behaviour is rewritten.
