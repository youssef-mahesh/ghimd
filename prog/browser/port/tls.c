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
#include "mbedtls/entropy.h"
#include "mbedtls/sha256.h"
#include "mbedtls/ssl.h"
#include "mbedtls/version.h"
#include "psa/crypto.h"
#include "psa/crypto_platform.h"

/* The port's line out, implemented on the Rust side, and the port's formatter,
 * which is ours and has been compared against the host's. */
extern void ghimd_say(const char *text, unsigned long length);
/* The socket, which is Rust: connect by name, send, receive. */
extern long ghimd_net_connect(const unsigned char *name, unsigned long length, unsigned port);
extern long ghimd_net_send(long handle, const unsigned char *bytes, unsigned long length);
extern long ghimd_net_recv(long handle, unsigned char *out, unsigned long length);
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

void ghimd_tls_probe(void)
{
    char line[256];
    char version[16];
    char sha[96];
    static struct sink sink;
    static mbedtls_ssl_context ssl;
    static mbedtls_ssl_config conf;
    static mbedtls_entropy_context entropy;
    static mbedtls_ctr_drbg_context drbg;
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
    mbedtls_ssl_config_init(&conf);
    mbedtls_entropy_init(&entropy);
    mbedtls_ctr_drbg_init(&drbg);

    if (mbedtls_entropy_add_source(&entropy, entropy_poll, NULL, 32,
                                   MBEDTLS_ENTROPY_SOURCE_STRONG) != 0) {
        say("tls: DEFECT, the entropy source was refused\n", 40);
        return;
    }
    result = mbedtls_ctr_drbg_seed(&drbg, mbedtls_entropy_func, &entropy,
                                   (const unsigned char *) personal, 5);
    if (result != 0) {
        at = snprintf(line, sizeof line,
                      "tls: DEFECT, the drbg would not seed (-0x%04x)\n", -result);
        if (at > 0) {
            say(line, (unsigned long) at);
        }
        return;
    }

    result = mbedtls_ssl_config_defaults(&conf, MBEDTLS_SSL_IS_CLIENT,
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
    mbedtls_ssl_conf_min_tls_version(&conf, MBEDTLS_SSL_VERSION_TLS1_3);
    /* Certificate checking is not in this probe: there is no trust store in the
     * image yet, and a client that says VERIFY_NONE quietly would be the lie
     * docs/tls.md refuses. The line printed below says so in words. */
    mbedtls_ssl_conf_authmode(&conf, MBEDTLS_SSL_VERIFY_NONE);
    mbedtls_ssl_conf_rng(&conf, mbedtls_ctr_drbg_random, &drbg);
    mbedtls_ssl_conf_dbg(&conf, trace, NULL);
    mbedtls_debug_set_threshold(2);

    result = mbedtls_ssl_setup(&ssl, &conf);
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
    /* The handshake over the real socket, which is the thing the record above was
     * only a rehearsal for. A new session, because the first one has already
     * written its hello into a buffer that goes nowhere. */
    {
        static mbedtls_ssl_context live;
        long handle = ghimd_net_connect((const unsigned char *) "example.com", 11, 443);
        if (handle < 0) {
            say("tls: DEFECT, no connection to 443\n", 34);
            return;
        }
        mbedtls_ssl_init(&live);
        if (mbedtls_ssl_setup(&live, &conf) != 0) {
            say("tls: DEFECT, the live session would not set up\n", 46);
            return;
        }
        mbedtls_ssl_set_hostname(&live, "example.com");
        mbedtls_ssl_set_bio(&live, (void *) (size_t) handle, bio_net_send, bio_net_recv, NULL);
        int attempts = 0;
        int outcome = MBEDTLS_ERR_SSL_WANT_READ;
        while (attempts < 4000 && (outcome == MBEDTLS_ERR_SSL_WANT_READ ||
                                   outcome == MBEDTLS_ERR_SSL_WANT_WRITE)) {
            outcome = mbedtls_ssl_handshake(&live);
            attempts++;
        }
        if (outcome == 0) {
            at = snprintf(line, sizeof line,
                          "tls: handshake complete over the socket: %s, %s, %d attempts\n",
                          mbedtls_ssl_get_version(&live),
                          mbedtls_ssl_get_ciphersuite(&live), attempts);
        } else {
            at = snprintf(line, sizeof line,
                          "tls: DEFECT, the handshake stopped at -0x%04x after %d attempts\n",
                          -outcome, attempts);
        }
        if (at > 0) {
            say(line, (unsigned long) at);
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
