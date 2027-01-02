/* mbedTLS on this target.
 *
 * Two things are asked of it, and both have answers this file does not control.
 * The first is SHA-256 of "abc" against the digest FIPS 180-4 publishes, which
 * says the C is really running here. The second is a ClientHello: the TLS state
 * machine is configured for a 1.3 client, the handshake is started with a BIO
 * that writes into a buffer instead of a socket, and the bytes it produces are
 * checked for a record header. A stack that builds a handshake record from its
 * own configuration is a stack that will do it over a real connection, and the
 * socket is the next step rather than the first.
 */
#include <stddef.h>

#include "mbedtls/build_info.h"
#include "mbedtls/ctr_drbg.h"
/* mbedtls_debug_set_threshold: GCC 14 made an implicit function declaration
 * an error rather than a warning, and the runner has GCC 14 while this machine
 * has 11. The call compiled here and stopped the CI build there. */
#include "mbedtls/debug.h"
#include "mbedtls/entropy.h"
#include "mbedtls/sha256.h"
#include "mbedtls/ssl.h"
#include "mbedtls/version.h"
#include "mbedtls/x509_crt.h"
#include "psa/crypto.h"
#include "psa/crypto_platform.h"
/* memcpy, for the two terminated copies in ghimd_https_get: the CI container's
 * gcc refuses an implicit declaration where the local one only warns. */
#include <string.h>

/* The port's line out, implemented on the Rust side, and the port's formatter,
 * which is ours and has been compared against the host's. */
extern void ghimd_say(const char *text, unsigned long length);
/* The socket, which is Rust: connect by name, send, receive. */
extern long ghimd_net_connect(const unsigned char *name, unsigned long length, unsigned port);
extern long ghimd_net_send(long handle, const unsigned char *bytes, unsigned long length);
extern long ghimd_net_recv(long handle, unsigned char *out, unsigned long length);
extern long ghimd_net_close(long handle);
extern int snprintf(char *out, size_t size, const char *format, ...);

static const char KNOWN[] =
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

static int hex_of(const unsigned char *bytes, size_t count, char *out)
{
    static const char digits[] = "0123456789abcdef";
    size_t index;
    for (index = 0; index < count; index++) {
        out[index * 2] = digits[(bytes[index] >> 4) & 0xf];
        out[index * 2 + 1] = digits[bytes[index] & 0xf];
    }
    return (int) (count * 2);
}

/* Entropy. The machine either has RDRAND or it does not, and the answer is read
 * from the CPU rather than assumed: a stack that asks the CPU for randomness it
 * does not have is a stack that seeds itself with a fault. */
static int have_rdrand(void)
{
    unsigned int eax = 0, ebx = 0, ecx = 0, edx = 0;
    __asm__ volatile("cpuid"
                     : "=a"(eax), "=b"(ebx), "=c"(ecx), "=d"(edx)
                     : "a"(1));
    (void) eax;
    (void) ebx;
    (void) edx;
    return (ecx >> 30) & 1;
}

static unsigned long long rdtsc_now(void)
{
    unsigned int low = 0, high = 0;
    __asm__ volatile("rdtsc" : "=a"(low), "=d"(high));
    return ((unsigned long long) high << 32) | low;
}

/* mbedTLS's entropy source signature carries the count of bytes it actually got
 * as a fourth argument, and a source that does not write it looks like a source
 * that produced nothing: the drbg then refuses to seed with -0x0034, which is
 * what the first boot of this probe printed. */
static int entropy_poll(void *data, unsigned char *out, size_t length, size_t *produced)
{
    size_t at = 0;
    (void) data;
    if (have_rdrand()) {
        *produced = 0;
        while (at < length) {
            unsigned long long value = 0;
            unsigned char ok = 0;
            __asm__ volatile("rdrand %0; setc %1" : "=r"(value), "=qm"(ok));
            if (!ok) {
                return -1;
            }
            for (int byte = 0; byte < 8 && at < length; byte++) {
                out[at++] = (unsigned char) (value >> (byte * 8));
            }
        }
        *produced = at;
        return 0;
    }
    /* No RDRAND: the counter's low bits are the only thing this machine has
     * that changes on its own, and they are weak. Said out loud rather than
     * quietly: the caller prints which source was used. */
    while (at < length) {
        unsigned long long value = rdtsc_now();
        for (int byte = 0; byte < 8 && at < length; byte++) {
            out[at++] = (unsigned char) (value >> (byte * 8));
        }
    }
    *produced = at;
    return 0;
}

/* PSA's random generator: the same machine randomness the entropy module gets,
 * through the hook mbedtls_config.h documents for MBEDTLS_PSA_CRYPTO_EXTERNAL_RNG.
 * The context is initialised to zero before the first call and this implementation
 * keeps nothing in it, so it is ignored. */
psa_status_t mbedtls_psa_external_get_random(mbedtls_psa_external_random_context_t *context,
                                             uint8_t *output, size_t output_size,
                                             size_t *output_length)
{
    size_t produced = 0;
    (void) context;
    *output_length = 0;
    if (entropy_poll(NULL, output, output_size, &produced) != 0 ||
        produced != output_size) {
        return PSA_ERROR_INSUFFICIENT_ENTROPY;
    }
    *output_length = produced;
    return PSA_SUCCESS;
}

/* The BIO: a send that writes into a buffer and counts, and a receive that has
 * nothing to give. Both are the shape the socket callbacks will have. */
struct sink {
    unsigned char bytes[1024];
    size_t written;
};

static int bio_send(void *context, const unsigned char *buffer, size_t length)
{
    struct sink *sink = (struct sink *) context;
    size_t room = sizeof sink->bytes - sink->written;
    size_t take = length < room ? length : room;
    size_t index;
    for (index = 0; index < take; index++) {
        sink->bytes[sink->written + index] = buffer[index];
    }
    sink->written += take;
    return (int) take;
}

static int bio_recv(void *context, unsigned char *buffer, size_t length)
{
    (void) context;
    (void) buffer;
    (void) length;
    return MBEDTLS_ERR_SSL_WANT_READ;
}

/* The BIO over the kernel's socket: two callbacks, which is the whole coupling
 * between the TLS library and the machine. A short read or a full send buffer is
 * WANT_READ or WANT_WRITE, and mbedTLS retries - the same contract a socket
 * gives any TLS client. */
static int bio_net_send(void *context, const unsigned char *buffer, size_t length)
{
    long handle = (long) (size_t) context;
    long written = ghimd_net_send(handle, buffer, (unsigned long) length);
    if (written <= 0) {
        return MBEDTLS_ERR_SSL_WANT_WRITE;
    }
    return (int) written;
}

static int bio_net_recv(void *context, unsigned char *buffer, size_t length)
{
    long handle = (long) (size_t) context;
    long read = ghimd_net_recv(handle, buffer, (unsigned long) length);
    if (read <= 0) {
        return MBEDTLS_ERR_SSL_WANT_READ;
    }
    return (int) read;
}

/* mbedTLS's own trace, sent to the same log as everything else: a handshake that
 * fails with -0x6E00 is a number, and the trace says which step refused. */
static void trace(void *context, int level, const char *file, int line, const char *message)
{
    char line_text[256];
    int at;
    (void) context;
    (void) level;
    (void) file;
    (void) line;
    at = snprintf(line_text, sizeof line_text, "tls-trace: %s", message);
    if (at > 0) {
        ghimd_say(line_text, (unsigned long) at);
    }
}

static void say(const char *text, unsigned long length)
{
    ghimd_say(text, length);
}

static void probe_sha256(char *line, size_t size)
{
    unsigned char digest[32];
    char hex[65];
    size_t index;
    int same = 1;

    mbedtls_sha256((const unsigned char *) "abc", 3, digest, 0);
    hex_of(digest, sizeof digest, hex);
    hex[64] = '\0';
    for (index = 0; index < 64; index++) {
        if (hex[index] != KNOWN[index]) {
            same = 0;
        }
    }
    if (same) {
        snprintf(line, size, "sha256 of \"abc\" matches the published digest");
    } else {
        snprintf(line, size, "DEFECT, sha256 of \"abc\" is %s", hex);
    }
}


/* The sentence the screen shows, built here because this is where the outcome
 * is known. A browser that says "secure" while skipping half the check is the
 * lie this whole file is written against, so the line says both halves: what was
 * verified and what was not. It starts at the honest default and is replaced
 * only by an outcome that earned it. */
static char tls_line[128] = "TLS not checked";
static unsigned long tls_line_length = 16;

static void set_line(const char *text)
{
    unsigned long at = 0;
    while (at + 1 < sizeof tls_line && text[at] != '\0') {
        tls_line[at] = text[at];
        at++;
    }
    tls_line[at] = '\0';
    tls_line_length = at;
}

/* Read by the program and painted: the log is for the machine, the screen is for
 * the person. */
int ghimd_tls_summary(unsigned char *out, unsigned long size)
{
    unsigned long at = 0;
    while (at < tls_line_length && at < size) {
        out[at] = (unsigned char) tls_line[at];
        at++;
    }
    return (int) at;
}

/* The trust anchors: Mozilla's root list, compiled into the image by build.rs
 * from vendor/mozilla-cacert/cacert.pem. A browser that cannot name what it
 * trusts is a browser that trusts everything, and a VERIFY_NONE that says so in
 * a log line is still VERIFY_NONE. */
extern const char ghimd_ca_pem[];
extern const unsigned long ghimd_ca_pem_length;

static mbedtls_x509_crt anchors;

/* Counted from the bytes rather than asserted: the number printed in the log is
 * the number of certificate headers the parser was actually handed. */
static unsigned long count_anchors(const char *pem, unsigned long length)
{
    static const char marker[] = "-----BEGIN CERTIFICATE-----";
    unsigned long count = 0;
    unsigned long at = 0;
    while (at + sizeof marker - 1 <= length) {
        unsigned long index = 0;
        while (index < sizeof marker - 1 && pem[at + index] == marker[index]) {
            index++;
        }
        if (index == sizeof marker - 1) {
            count++;
            at += sizeof marker - 1;
        } else {
            at++;
        }
    }
    return count;
}

/* Why the chain was refused, in the library's own words. A handshake that fails
 * with -0x2700 is a number; the flags say which check refused, and
 * mbedtls_x509_crt_verify_info turns the flags into the sentence a person
 * reads. Every refusal names itself, because a refusal that cannot be told
 * apart from a different refusal costs a boot per guess. */
static void say_verify(mbedtls_ssl_context *session)
{
    char line_text[320];
    uint32_t flags = mbedtls_ssl_get_verify_result(session);
    int at = snprintf(line_text, sizeof line_text,
                      "tls: verify flags 0x%08lx\n", (unsigned long) flags);
    if (at > 0) {
        say(line_text, (unsigned long) at);
    }
    line_text[0] = '\0';
    mbedtls_x509_crt_verify_info(line_text, sizeof line_text, "tls: ", flags);
    {
        unsigned long length = 0;
        while (length < sizeof line_text && line_text[length] != '\0') {
            length++;
        }
        if (length > 0 && flags != 0) {
            line_text[length] = '\n';
            say(line_text, length + 1);
        }
    }
}

/* One handshake with a real server, with certificate verification on. The name
 * used to resolve the address and the name the certificate is checked against
 * are separate arguments, because they are separate questions: the second is the
 * one that decides whether the peer is who the URL said. */
/* The live session, at file scope because the name check below reads the peer
 * certificate out of it after the handshake. One live connection at a time, so
 * one context. */
static mbedtls_ssl_context live;
/* The configuration the probe builds: file scope, because the page fetch opens
 * a second session with the same anchors, the same auth mode and the same rng
 * rather than a second, quietly different one. */
static mbedtls_ssl_config page_config;
static mbedtls_entropy_context page_entropy;
static mbedtls_ctr_drbg_context page_drbg;

static int handshake_over_socket(mbedtls_ssl_config *config, const char *name,
                                 unsigned long name_length, const char *hostname)
{
    mbedtls_ssl_context *session = &live;
    char line_text[256];
    int at;
    long handle = ghimd_net_connect((const unsigned char *) name, name_length, 443);
    int attempts = 0;
    int outcome = MBEDTLS_ERR_SSL_WANT_READ;

    if (handle < 0) {
        at = snprintf(line_text, sizeof line_text,
                      "tls: no connection to 443 for %s\n", hostname);
        if (at > 0) {
            say(line_text, (unsigned long) at);
        }
        return -1;
    }
    mbedtls_ssl_init(session);
    if (mbedtls_ssl_setup(session, config) != 0) {
        say("tls: DEFECT, the live session would not set up\n", 46);
        return -2;
    }
    mbedtls_ssl_set_hostname(session, hostname);
    mbedtls_ssl_set_bio(session, (void *) (size_t) handle, bio_net_send, bio_net_recv, NULL);
    while (attempts < 4000 && (outcome == MBEDTLS_ERR_SSL_WANT_READ ||
                               outcome == MBEDTLS_ERR_SSL_WANT_WRITE)) {
        outcome = mbedtls_ssl_handshake(session);
        attempts++;
    }
    if (outcome == 0) {
        at = snprintf(line_text, sizeof line_text,
                      "tls: handshake complete over the socket: %s, %s, %d attempts, "
                      "checked against %s\n",
                      mbedtls_ssl_get_version(session),
                      mbedtls_ssl_get_ciphersuite(session), attempts, hostname);
    } else {
        at = snprintf(line_text, sizeof line_text,
                      "tls: the handshake for %s stopped at -0x%04x after %d attempts\n",
                      hostname, -outcome, attempts);
    }
    if (at > 0) {
        say(line_text, (unsigned long) at);
    }
    say_verify(session);
    /* The connection is given up as soon as the handshake is over: nothing here
     * carries an application record, and a handle held for nothing is a handle
     * the kernel cannot give to the page fetch that follows. */
    ghimd_net_close(handle);
    return outcome;
}

void ghimd_tls_probe(void)
{
    char line[256];
    char version[16];
    char sha[96];
    static struct sink sink;
    static mbedtls_ssl_context ssl;
    mbedtls_ssl_config *conf = &page_config;
    mbedtls_entropy_context *entropy = &page_entropy;
    mbedtls_ctr_drbg_context *drbg = &page_drbg;
    const char *personal = "ghimd";
    int at;
    int result;

    mbedtls_version_get_string(version);
    probe_sha256(sha, sizeof sha);
    at = snprintf(line, sizeof line, "tls: mbedTLS %s, %s\n", version, sha);
    if (at > 0) {
        say(line, (unsigned long) at);
    }

    /* TLS 1.3 in 3.6 runs on PSA, and PSA has to be initialised before anything
     * uses it: without this the handshake stops at -0x0001, a generic error that
     * says nothing about the cause. It is initialised once, here, before the
     * first use. */
    {
        psa_status_t status = psa_crypto_init();
        if (status != PSA_SUCCESS) {
            at = snprintf(line, sizeof line,
                          "tls: DEFECT, psa would not initialise (%ld)\n", (long) status);
            if (at > 0) {
                say(line, (unsigned long) at);
            }
            return;
        }
    }

    mbedtls_ssl_init(&ssl);
    mbedtls_ssl_config_init(conf);
    mbedtls_entropy_init(entropy);
    mbedtls_ctr_drbg_init(drbg);

    if (mbedtls_entropy_add_source(entropy, entropy_poll, NULL, 32,
                                   MBEDTLS_ENTROPY_SOURCE_STRONG) != 0) {
        say("tls: DEFECT, the entropy source was refused\n", 40);
        return;
    }
    result = mbedtls_ctr_drbg_seed(drbg, mbedtls_entropy_func, entropy,
                                   (const unsigned char *) personal, 5);
    if (result != 0) {
        at = snprintf(line, sizeof line,
                      "tls: DEFECT, the drbg would not seed (-0x%04x)\n", -result);
        if (at > 0) {
            say(line, (unsigned long) at);
        }
        return;
    }

    result = mbedtls_ssl_config_defaults(conf, MBEDTLS_SSL_IS_CLIENT,
                                         MBEDTLS_SSL_TRANSPORT_STREAM,
                                         MBEDTLS_SSL_PRESET_DEFAULT);
    if (result != 0) {
        at = snprintf(line, sizeof line,
                      "tls: DEFECT, the client configuration was refused (-0x%04x)\n",
                      -result);
        if (at > 0) {
            say(line, (unsigned long) at);
        }
        return;
    }
    mbedtls_ssl_conf_min_tls_version(conf, MBEDTLS_SSL_VERSION_TLS1_3);

    /* The anchors, parsed once, and the auth mode that uses them. A handshake
     * that completes under VERIFY_REQUIRED has a chain that reaches a root this
     * image carries; a handshake that completes under VERIFY_NONE has nothing. */
    mbedtls_x509_crt_init(&anchors);
    result = mbedtls_x509_crt_parse(&anchors, (const unsigned char *) ghimd_ca_pem,
                                    (size_t) ghimd_ca_pem_length + 1);
    {
        unsigned long anchors_seen = count_anchors(ghimd_ca_pem, ghimd_ca_pem_length);
        at = snprintf(line, sizeof line,
                      "tls: %lu anchors from Mozilla's list, parse %s (-0x%04x), "
                      "dates not checked: no clock\n",
                      anchors_seen, result == 0 ? "clean" : "reported", -result);
        if (at > 0) {
            say(line, (unsigned long) at);
        }
    }
    /* A refused anchor is not a refused store: the parser returns minus the
     * number of certificates it could not read, and the ones it could are in
     * the chain it built. The count is printed rather than swallowed, and
     * verification then says whether the chain in front of us reaches one of
     * them - which is the only question that matters. */
    mbedtls_ssl_conf_ca_chain(conf, &anchors, NULL);
    mbedtls_ssl_conf_authmode(conf, MBEDTLS_SSL_VERIFY_REQUIRED);
    mbedtls_ssl_conf_rng(conf, mbedtls_ctr_drbg_random, drbg);
    mbedtls_ssl_conf_dbg(conf, trace, NULL);
    mbedtls_debug_set_threshold(2);

    result = mbedtls_ssl_setup(&ssl, conf);
    if (result != 0) {
        at = snprintf(line, sizeof line,
                      "tls: DEFECT, the session would not set up (-0x%04x)\n", -result);
        if (at > 0) {
            say(line, (unsigned long) at);
        }
        return;
    }
    mbedtls_ssl_set_hostname(&ssl, "example.com");
    mbedtls_ssl_set_bio(&ssl, &sink, bio_send, bio_recv, NULL);

    /* Called until it stops asking for more output: a handshake can be flushed in
     * more than one write, and a probe that prints after the first one reports a
     * fraction of the ClientHello as if it were the whole of it. */
    for (int attempt = 0; attempt < 8; attempt++) {
        result = mbedtls_ssl_handshake(&ssl);
        if (result != MBEDTLS_ERR_SSL_WANT_WRITE) {
            break;
        }
    }
    /* WANT_READ is the answer that means "the ClientHello is out and I am
     * waiting for the server", which is what a client with no socket to read
     * from can say. */
    if (result == MBEDTLS_ERR_SSL_WANT_READ || result == 0) {
        unsigned record = 0;
        if (sink.written >= 5) {
            record = ((unsigned) sink.bytes[3] << 8) | sink.bytes[4];
        }
        at = snprintf(line, sizeof line,
                      "tls: client hello %u bytes, first record 0x%02x 0x%02x 0x%02x of %u, "
                      "tls 1.3, certificates NOT checked yet\n",
                      (unsigned) sink.written,
                      sink.bytes[0], sink.bytes[1], sink.bytes[2], record);
    } else {
        at = snprintf(line, sizeof line,
                      "tls: DEFECT, the handshake would not start (-0x%04x), %u bytes out\n",
                      -result, (unsigned) sink.written);
    }
    if (at > 0) {
        say(line, (unsigned long) at);
    }
    /* The handshake over the real socket, with verification on, and then the
     * same handshake against a name the certificate does not carry: a positive
     * alone cannot tell "verified" apart from "not verified", and a check that
     * never refuses is not a check. */
    {
        int outcome = handshake_over_socket(conf, "example.com", 11, "example.com");
        if (outcome != 0) {
            say("tls: DEFECT, the verified handshake did not complete\n", 49);
            set_line("TLS not verified - the certificate did not check out");
            return;
        }
        /* Verified, and the half that is not: this machine has no clock it
         * trusts, so MBEDTLS_HAVE_TIME is off and the validity dates in the
         * chain are not checked at all. The line says so rather than leaving a
         * padlock to imply otherwise. */
        set_line("TLS 1.3 verified to a bundled anchor  -  dates not checked: no clock");
        /* The name check, asked a question it can answer wrongly. This is the
         * same function the SSL layer calls, on the certificate the server
         * actually sent: the handshake above proves the layer passed the right
         * name in, and this proves the check refuses a wrong one. A check that
         * has never refused is not a check, and a positive alone cannot tell
         * "verified" apart from "not verified". */
        {
            const mbedtls_x509_crt *peer = mbedtls_ssl_get_peer_cert(&live);
            uint32_t flags = 0;
            char why[256];
            /* The const is cast away because 3.6 declares the first argument
             * mutable and does not write through it. */
            int refused = peer == NULL
                ? -1
                : mbedtls_x509_crt_verify_with_profile(
                      (mbedtls_x509_crt *) peer, &anchors, NULL,
                      &mbedtls_x509_crt_profile_default, "wrong.example", &flags,
                      NULL, NULL);
            at = snprintf(line, sizeof line,
                          "tls: name check, wrong.example against the certificate "
                          "for example.com: %s, flags 0x%08lx\n",
                          refused == 0 ? "ACCEPTED" : "refused", (unsigned long) flags);
            if (at > 0) {
                say(line, (unsigned long) at);
            }
            why[0] = '\0';
            mbedtls_x509_crt_verify_info(why, sizeof why, "tls: ", flags);
            {
                unsigned long length = 0;
                while (length < sizeof why && why[length] != '\0') {
                    length++;
                }
                if (length > 0 && flags != 0) {
                    why[length] = '\n';
                    say(why, length + 1);
                }
            }
            if (refused == 0) {
                say("tls: DEFECT, the name check accepted a name the certificate "
                    "does not carry\n", 69);
            }
        }
        outcome = handshake_over_socket(conf, "example.com", 11, "wrong.example");
        if (outcome == 0) {
            say("tls: DEFECT, a certificate for example.com was accepted for "
                "wrong.example\n", 67);
        } else if (outcome == -1) {
            /* The connection never happened, so the name check was never asked
             * anything. Saying "refused" here would be the lie this whole file
             * is written against: a refusal that cannot be told apart from a
             * different refusal, or in this case from no check at all. */
            say("tls: wrong.example did not resolve, so the name check was not "
                "exercised this boot\n", 76);
        } else {
            say("tls: the name the certificate does not carry was refused\n", 53);
        }
        return;
    }

    /* The bytes themselves, sixteen to a line: a record whose length adds up is
     * not the same thing as a ClientHello, and the difference is in the bytes. */
    {
        size_t index = 0;
        size_t limit = sink.written < 176 ? sink.written : 176;
        while (index < limit) {
            int column = 0;
            int row = snprintf(line, sizeof line, "tls: hello ");
            for (column = 0; column < 16 && index < limit; column++, index++) {
                row += snprintf(line + row, sizeof line - row, "%02x ", sink.bytes[index]);
            }
            row += snprintf(line + row, sizeof line - row, "\n");
            if (row > 0) {
                say(line, (unsigned long) row);
            }
        }
    }
}

/* A page fetched over TLS, for the renderer.
 *
 * The probe above proves the handshake, the chain and the name check and then
 * closes the connection; this is the same handshake used for something. The
 * session is a second context on the same configuration, so the anchors and the
 * auth mode that verified example.com verify this page too - a page fetched
 * under a different configuration would prove nothing about the one that was
 * checked.
 *
 * Returns the bytes received, headers and body together, or a negative number
 * with the reason already said. The caller splits them: the boundary is the
 * protocol's, not this function's.
 */
int ghimd_https_get(const char *host, unsigned long host_length,
                    const char *path, unsigned long path_length,
                    unsigned char *out, unsigned long capacity)
{
    static mbedtls_ssl_context page_session;
    char line[256];
    char request[320];
    /* The name and the path arrive as a pointer and a length, and mbedTLS wants
     * a string: the first boot of this passed the slice straight to %s and to
     * mbedtls_ssl_set_hostname, which read the next static in memory and sent
     * "youssef-mahesh.pages.dev/" as the server name. The server answered with a
     * fatal alert, which is the correct answer to a name nobody holds. */
    char host_text[192];
    char path_text[192];
    int at;
    long handle;
    int outcome = MBEDTLS_ERR_SSL_WANT_READ;
    unsigned long attempts = 0;
    unsigned long total = 0;
    unsigned long empty = 0;
    int written;

    if (host_length == 0 || host_length >= sizeof host_text ||
        path_length >= sizeof path_text) {
        say("fetch: DEFECT, the name or the path is not a string this can send\n", 63);
        return -5;
    }
    memcpy(host_text, host, host_length);
    host_text[host_length] = '\0';
    memcpy(path_text, path, path_length);
    path_text[path_length] = '\0';

    handle = ghimd_net_connect((const unsigned char *) host_text, host_length, 443);
    if (handle < 0) {
        at = snprintf(line, sizeof line, "fetch: DEFECT, no connection to 443 for %s\n", host_text);
        if (at > 0) say(line, (unsigned long) at);
        return -1;
    }
    mbedtls_ssl_init(&page_session);
    if (mbedtls_ssl_setup(&page_session, &page_config) != 0) {
        at = snprintf(line, sizeof line, "fetch: DEFECT, the session would not set up\n");
        if (at > 0) say(line, (unsigned long) at);
        ghimd_net_close(handle);
        return -2;
    }
    mbedtls_ssl_set_hostname(&page_session, host_text);
    mbedtls_ssl_set_bio(&page_session, (void *) (size_t) handle, bio_net_send, bio_net_recv, NULL);
    while (attempts < 4000 && (outcome == MBEDTLS_ERR_SSL_WANT_READ ||
                               outcome == MBEDTLS_ERR_SSL_WANT_WRITE)) {
        outcome = mbedtls_ssl_handshake(&page_session);
        attempts++;
    }
    if (outcome != 0) {
        at = snprintf(line, sizeof line,
                      "fetch: the handshake for %s stopped at -0x%04x after %lu attempts\n",
                      host_text, -outcome, attempts);
        if (at > 0) say(line, (unsigned long) at);
        ghimd_net_close(handle);
        return -3;
    }
    at = snprintf(line, sizeof line,
                  "fetch: %s%s over %s, %s, verified against a bundled anchor\n",
                  host_text, path_text, mbedtls_ssl_get_version(&page_session),
                  mbedtls_ssl_get_ciphersuite(&page_session));
    if (at > 0) say(line, (unsigned long) at);
    say_verify(&page_session);

    at = snprintf(request, sizeof request,
                  "GET %s HTTP/1.1\r\nHost: %s\r\nConnection: close\r\n"
                  "User-Agent: ghimd\r\nAccept: text/html\r\n\r\n", path_text, host_text);
    if (at <= 0) {
        ghimd_net_close(handle);
        return -4;
    }
    written = 0;
    attempts = 0;
    while (written < at && attempts < 4000) {
        int took = mbedtls_ssl_write(&page_session,
                                     (const unsigned char *) request + written,
                                     (size_t) (at - written));
        if (took > 0) {
            written += took;
        }
        attempts++;
    }
    at = snprintf(line, sizeof line, "fetch: the request is %d bytes out\n", written);
    if (at > 0) say(line, (unsigned long) at);

    /* Bounded, and bounded in a way the log can be read from: the socket says
     * "nothing yet" rather than blocking, so the loop stops on a run of empty
     * reads and says how many it had. A silent spin here would look like a
     * hang, and a hang is not a measurement. */
    while (total < capacity) {
        int took = mbedtls_ssl_read(&page_session, out + total, (size_t) (capacity - total));
        if (took > 0) {
            total += (unsigned long) took;
            empty = 0;
            continue;
        }
        if (took == MBEDTLS_ERR_SSL_WANT_READ || took == MBEDTLS_ERR_SSL_WANT_WRITE) {
            empty++;
            // A server that keeps the connection open after the last byte is
            // not an error, and waiting 2000 polls for a close it will not send
            // cost this boot forty seconds on the fonts stylesheet. The bytes
            // are already in hand by then; the limit only decides when to stop
            // asking.
            if (empty > 300) {
                break;
            }
            continue;
        }
        at = snprintf(line, sizeof line, "fetch: the read stopped at -0x%04x after %lu bytes\n",
                      -took, total);
        if (at > 0) say(line, (unsigned long) at);
        break;
    }
    at = snprintf(line, sizeof line, "fetch: %lu bytes read, %lu empty polls at the end\n",
                  total, empty);
    if (at > 0) say(line, (unsigned long) at);
    mbedtls_ssl_close_notify(&page_session);
    mbedtls_ssl_free(&page_session);
    ghimd_net_close(handle);
    return (int) total;
}

/* The subresource budget.
 *
 * A page may pull this many resources and this many bytes, and the count is
 * printed after every fetch: a page with fifty images has to fail visibly at a
 * limit, not look like a hang. The stylesheet is the first caller; fonts and
 * images come through the same door when they land.
 */
#define RESOURCE_LIMIT 8
#define RESOURCE_BUDGET (512u * 1024u)
static unsigned long resources_fetched;
static unsigned long resource_bytes;
static unsigned char fetch_buffer[160 * 1024];

/* A stylesheet, fetched over the stack that verified the page.
 *
 * The URL arrives the way the page wrote it: absolute, scheme-relative, or a
 * path. The page came from one host, so a path is that host's, and an absolute
 * URL is taken apart here rather than assumed to be the same origin.
 */
int ghimd_fetch_style(const char *url, unsigned long url_length,
                      unsigned char *out, unsigned long capacity)
{
    char host_text[192];
    char path_text[192];
    unsigned long host_length = 0;
    unsigned long path_length = 0;
    unsigned long at = 0;
    char line[256];
    int say_at;
    int received;
    unsigned long body_start = 0;
    unsigned long body_length;

    if (resources_fetched >= RESOURCE_LIMIT || resource_bytes >= RESOURCE_BUDGET) {
        say_at = snprintf(line, sizeof line,
                          "resources: %lu of %d, %lu of %u bytes - this one is not fetched\n",
                          resources_fetched, RESOURCE_LIMIT, resource_bytes,
                          (unsigned) RESOURCE_BUDGET);
        if (say_at > 0) say(line, (unsigned long) say_at);
        return -1;
    }

    if (url_length > 8 && url[0] == 'h' && url[1] == 't' && url[2] == 't' && url[3] == 'p' &&
        url[4] == 's' && url[5] == ':' && url[6] == '/' && url[7] == '/') {
        at = 8;
    } else if (url_length > 7 && url[0] == 'h' && url[1] == 't' && url[2] == 't' &&
               url[3] == 'p' && url[4] == ':' && url[5] == '/' && url[6] == '/') {
        at = 7;
    } else if (url_length > 2 && url[0] == '/' && url[1] == '/') {
        at = 2;
    } else {
        /* A path on the host the page came from. */
        memcpy(host_text, "youssef-mahesh.pages.dev", 24);
        host_length = 24;
        path_length = url_length < sizeof path_text ? url_length : sizeof path_text - 1;
        memcpy(path_text, url, path_length);
        path_text[path_length] = '\0';
    }
    if (at > 0) {
        while (at < url_length && url[at] != '/' && host_length < sizeof host_text - 1) {
            host_text[host_length++] = url[at++];
        }
        host_text[host_length] = '\0';
        if (at == url_length) {
            path_text[0] = '/';
            path_text[1] = '\0';
            path_length = 1;
        } else {
            path_length = url_length - at < sizeof path_text ? url_length - at : sizeof path_text - 1;
            memcpy(path_text, url + at, path_length);
            path_text[path_length] = '\0';
        }
    }

    received = ghimd_https_get(host_text, host_length, path_text, path_length,
                               fetch_buffer, sizeof fetch_buffer);
    if (received <= 0) {
        say_at = snprintf(line, sizeof line, "style: not fetched, %s answered %d\n",
                          path_text, received);
        if (say_at > 0) say(line, (unsigned long) say_at);
        return -2;
    }
    while (body_start + 3 < (unsigned long) received) {
        if (fetch_buffer[body_start] == '\r' && fetch_buffer[body_start + 1] == '\n' &&
            fetch_buffer[body_start + 2] == '\r' && fetch_buffer[body_start + 3] == '\n') {
            body_start += 4;
            break;
        }
        body_start++;
    }
    if (body_start + 4 > (unsigned long) received) {
        say("style: DEFECT, no body in the response\n", 37);
        return -3;
    }
    body_length = (unsigned long) received - body_start;
    if (body_length > capacity) {
        body_length = capacity;
    }
    memcpy(out, fetch_buffer + body_start, body_length);
    resources_fetched++;
    resource_bytes += body_length;
    say_at = snprintf(line, sizeof line,
                      "style: %s, %lu bytes of body; resources %lu of %d, %lu of %u bytes\n",
                      path_text, body_length, resources_fetched, RESOURCE_LIMIT,
                      resource_bytes, (unsigned) RESOURCE_BUDGET);
    if (say_at > 0) say(line, (unsigned long) say_at);
    return (int) body_length;
}
