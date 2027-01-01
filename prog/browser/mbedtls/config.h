/* The mbedTLS configuration for this system: a TLS 1.3 client and an X.509
 * parser, and nothing else. No filesystem, no sockets, no stdio, no platform
 * entropy, no timing from an OS: the kernel supplies the transport, the clock
 * and the entropy, and the browser supplies the rest.
 *
 * mbedTLS 3.6.4, taken under Apache-2.0: its LICENSE offers two options and
 * this project takes the Apache one, which vendor/mbedtls/TAKEN-UNDER records
 * and ADR 0006 explains. This file is ours, not theirs: it is the list of what
 * gets compiled.
 *
 * Measured on 1 January 2027, x86_64-unknown-linux-gnu gcc with the same flags
 * the port uses (-ffreestanding -fno-builtin): all 108 files of mbedTLS's
 * library/ compile against this configuration, and the symbols they leave for
 * us to provide are memcpy, memmove, memset, memcmp, strlen, strcmp, strchr,
 * strstr, snprintf, calloc, free, inet_pton, __udivti3 and the four fortify
 * wrappers (__memcpy_chk, __memset_chk, __snprintf_chk, __explicit_bzero_chk),
 * which come from the host's headers and not from mbedTLS. With mbedTLS's own
 * default configuration the same build leaves 63, most of them sockets, stdio
 * and the filesystem: that difference is what this file is for. */
#ifndef LUBB_MBEDTLS_CONFIG_H
#define LUBB_MBEDTLS_CONFIG_H

/* Error strings and the debug trace: a handshake that fails says -0x6E00 and
 * nothing else, which is a number to guess at. With these two the library says
 * which step refused and why. */
#define MBEDTLS_ERROR_C
#define MBEDTLS_DEBUG_C

/* The version string, so a boot can say which library it is running. */
#define MBEDTLS_VERSION_C

/* The platform layer, so calloc/free/time can be ours. */
#define MBEDTLS_PLATFORM_C
#define MBEDTLS_PLATFORM_MEMORY

/* Bignum and the arithmetic the two suites need. */
#define MBEDTLS_BIGNUM_C
#define MBEDTLS_ASN1_PARSE_C
#define MBEDTLS_ASN1_WRITE_C
#define MBEDTLS_OID_C

/* Symmetric: AES-GCM is mandatory for 1.3, SHA-256 for the key schedule. */
#define MBEDTLS_AES_C
#define MBEDTLS_GCM_C
/* SHA-1, for parsing and nothing else: most of Mozilla's older roots are
 * self-signed with sha1WithRSAEncryption, and an AlgorithmIdentifier whose OID
 * the library does not know is a certificate the parser refuses before any
 * verification happens. Measured on the host against the bundle: 56 of 113
 * anchors refused, 54 of them with -0x262E "signature algorithm (oid) is
 * unsupported". A trust anchor's own signature is never verified - it is
 * trusted because it is in the bundle - and the default verification profile
 * still refuses SHA-1 for the signatures in a chain, so this widens what can be
 * read without widening what is accepted. */
/* MBEDTLS_SHA1_C also sets PSA_WANT_ALG_SHA_1, through the legacy mapping in
 * config_adjust_psa_superset_legacy.h, so it is not named here twice. */
#define MBEDTLS_SHA1_C
#define MBEDTLS_SHA256_C
#define MBEDTLS_SHA512_C
/* SHA-384 is its own module in 3.6 and is not implied by SHA-512. Without it
 * the OID table has no entry for sha384WithRSAEncryption or
 * ecdsa-with-SHA384, and every certificate carrying one is refused at parse:
 * 53 of Mozilla's 113 anchors, measured on the host, which is where this
 * number came from rather than from a boot per guess. */
#define MBEDTLS_SHA384_C
#define MBEDTLS_MD_C
#define MBEDTLS_CIPHER_C

/* Public key: X25519 for the key share, ECDSA-P256 and RSA-PSS for the chain. */
#define MBEDTLS_ECP_C
#define MBEDTLS_ECDH_C
#define MBEDTLS_ECDSA_C
#define MBEDTLS_ECP_DP_SECP256R1_ENABLED
/* P-384, because a chain is only as good as its worst certificate: the leaf
 * example.com serves is P-256 and the transit CA above it is P-384, and without
 * this curve the parser stops at the transit CA with -0x3A00, an unknown named
 * curve, measured on the host before the target ever saw it. The signature that
 * CA carries is ecdsa-with-SHA384, which is why SHA-384 is wanted below. */
#define MBEDTLS_ECP_DP_SECP384R1_ENABLED
#define MBEDTLS_ECP_DP_CURVE25519_ENABLED
#define MBEDTLS_PK_C
#define MBEDTLS_PK_PARSE_C
#define MBEDTLS_RSA_C
#define MBEDTLS_PKCS1_V15
#define MBEDTLS_PKCS1_V21
/* RSASSA-PSS certificates. Without this the X.509 OID table has no entry for
 * the PSS signature algorithm and the parser refuses the certificate with
 * "signature algorithm (oid) is unsupported" before any verification: the
 * remaining refused anchors of Mozilla's bundle are mostly signed that way. */
#define MBEDTLS_X509_RSASSA_PSS_SUPPORT

/* X.509, to walk a chain to a bundled anchor. */
#define MBEDTLS_X509_USE_C
#define MBEDTLS_X509_CRT_PARSE_C
#define MBEDTLS_PEM_PARSE_C
#define MBEDTLS_BASE64_C

/* TLS 1.3 client only. In 3.6 the 1.3 path is built on the PSA crypto layer. */
#define MBEDTLS_SSL_TLS_C
#define MBEDTLS_SSL_CLI_C
#define MBEDTLS_SSL_PROTO_TLS1_3
#define MBEDTLS_USE_PSA_CRYPTO
#define MBEDTLS_PSA_CRYPTO_C
#define MBEDTLS_PSA_CRYPTO_CLIENT

/* What the PSA layer must be able to do, named one by one: the key schedule
 * (HKDF over SHA-256), the key share (ECDH on X25519 and P-256), and the two
 * signature schemes a public chain actually uses. */
/* The key schedule's HKDF: the TLS 1.3 code derives through PSA's HKDF, and
 * naming only the extract and expand halves left evolve_secret returning
 * FEATURE_UNAVAILABLE at the first ServerHello. */
/* PSA's algorithms come from the legacy switches unless PSA_CRYPTO_CONFIG is
 * used, so the HKDF the key schedule asks for is enabled here as a module too:
 * without it psa_key_derivation_setup answers NOT_SUPPORTED and mbedTLS reports
 * FEATURE_UNAVAILABLE at the first ServerHello. */
#define MBEDTLS_HKDF_C
#define PSA_WANT_ALG_HKDF
#define PSA_WANT_ALG_HKDF_EXTRACT
#define PSA_WANT_ALG_HKDF_EXPAND
#define PSA_WANT_ALG_SHA_256
#define PSA_WANT_ALG_SHA_384
#define PSA_WANT_ALG_ECDH
#define PSA_WANT_ALG_ECDSA
#define PSA_WANT_ALG_RSA_PSS
#define PSA_WANT_ALG_RSA_PKCS1V15_SIGN
#define PSA_WANT_KEY_TYPE_ECC_KEY_PAIR_BASIC
#define PSA_WANT_KEY_TYPE_ECC_KEY_PAIR_IMPORT
#define PSA_WANT_KEY_TYPE_ECC_KEY_PAIR_GENERATE
#define PSA_WANT_KEY_TYPE_ECC_PUBLIC_KEY
#define PSA_WANT_ECC_SECP_R1_256
#define PSA_WANT_ECC_SECP_R1_384
#define PSA_WANT_ECC_MONTGOMERY_255
#define PSA_WANT_KEY_TYPE_RSA_KEY_PAIR_BASIC
#define PSA_WANT_KEY_TYPE_RSA_PUBLIC_KEY
#define MBEDTLS_SSL_KEEP_PEER_CERTIFICATE
/* Two extensions the first ClientHello did not carry, and a 1.3 server will not
 * accept a hello without them: key_share is written only when the ephemeral key
 * exchange mode is enabled (ssl_tls13_client.c guards every extension on it), and
 * server_name only when SNI is. The record went from 61 bytes to what the next
 * boot prints; the bytes are the proof, not this comment. */
#define MBEDTLS_SSL_TLS1_3_KEY_EXCHANGE_MODE_EPHEMERAL_ENABLED
#define MBEDTLS_SSL_SERVER_NAME_INDICATION

/* PSA gets its randomness from the machine too. TLS 1.3 runs on PSA, PSA's own
 * generator wants a platform entropy source, and this system has none by design,
 * so the machine's RDRAND (or the counter when there is no RDRAND) is handed to
 * PSA through this hook. Without it psa_crypto_init returns -148,
 * insufficient entropy, which is what the first boot of the TLS probe printed. */
#define MBEDTLS_PSA_CRYPTO_EXTERNAL_RNG

/* Entropy comes from the machine, not from the platform. */
#define MBEDTLS_ENTROPY_C
#define MBEDTLS_CTR_DRBG_C
#define MBEDTLS_NO_PLATFORM_ENTROPY

#endif
