/* The same mbedTLS, the same configuration, on the host.
 *
 * Two questions, one binary each. Does the library this project configures
 * agree with published known answers (SHA-256 multi-block, AES-128-GCM NIST
 * case 2, RFC 5869 HKDF case 1)? And does a TLS 1.3 client set up exactly the
 * way port/tls.c sets it up complete a handshake against the same server the
 * target talks to? If the host answers yes to both, the configuration and the
 * usage are not the fault and the fault is in what the target's build does with
 * them.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <netdb.h>
#include <netinet/in.h>
#include <netinet/tcp.h>

#include "mbedtls/build_info.h"
#include "mbedtls/ctr_drbg.h"
#include "mbedtls/entropy.h"
#include "mbedtls/debug.h"
#include "mbedtls/ssl.h"
#include "mbedtls/version.h"
#include "psa/crypto.h"

static int hexcmp(const unsigned char *bytes, size_t count, const char *want)
{
    char hex[512];
    static const char digits[] = "0123456789abcdef";
    size_t index;
    if (count * 2 + 1 > sizeof hex) {
        return 0;
    }
    for (index = 0; index < count; index++) {
        hex[index * 2] = digits[(bytes[index] >> 4) & 0xf];
        hex[index * 2 + 1] = digits[bytes[index] & 0xf];
    }
    hex[count * 2] = '\0';
    if (strcmp(hex, want) != 0) {
        printf("  got %s\n  want %s\n", hex, want);
        return 0;
    }
    return 1;
}

/* The machine's randomness on the host: the platform's own, which is the one
 * thing this file cannot share with the target. */
psa_status_t mbedtls_psa_external_get_random(mbedtls_psa_external_random_context_t *context,
                                            uint8_t *output, size_t output_size,
                                            size_t *output_length)
{
    int fd;
    size_t at = 0;
    (void) context;
    *output_length = 0;
    fd = open("/dev/urandom", O_RDONLY);
    if (fd < 0) {
        return PSA_ERROR_INSUFFICIENT_ENTROPY;
    }
    while (at < output_size) {
        ssize_t got = read(fd, output + at, output_size - at);
        if (got <= 0) {
            close(fd);
            return PSA_ERROR_INSUFFICIENT_ENTROPY;
        }
        at += (size_t) got;
    }
    close(fd);
    *output_length = at;
    return PSA_SUCCESS;
}

static int entropy_poll(void *data, unsigned char *out, size_t length, size_t *produced)
{
    psa_status_t status;
    (void) data;
    status = mbedtls_psa_external_get_random(NULL, out, length, produced);
    return status == PSA_SUCCESS ? 0 : -1;
}

static int kat(void)
{
    int bad = 0;
    /* SHA-256 over two blocks: the transcript hash is never one block, and a
     * digest that is right on "abc" is not evidence about the multi-block path. */
    {
        static const char message[] =
            "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        unsigned char digest[32];
        size_t at = 0;
        psa_status_t status = psa_hash_compute(PSA_ALG_SHA_256,
                                               (const uint8_t *) message,
                                               strlen(message), digest, sizeof digest, &at);
        printf("sha256 two blocks: ");
        if (status != PSA_SUCCESS || at != 32 ||
            !hexcmp(digest, 32, "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1")) {
            printf("FAILED (%ld)\n", (long) status);
            bad++;
        } else {
            printf("ok\n");
        }
    }
    /* AES-128-GCM, NIST's second test case: all-zero key, all-zero 96-bit IV,
     * sixteen zero bytes of plaintext, no additional data. */
    {
        unsigned char key[16] = {0};
        unsigned char iv[12] = {0};
        unsigned char plain[16] = {0};
        unsigned char out[64];
        size_t olen = 0;
        psa_key_attributes_t attr = PSA_KEY_ATTRIBUTES_INIT;
        mbedtls_svc_key_id_t handle = 0;
        psa_status_t status;
        psa_set_key_type(&attr, PSA_KEY_TYPE_AES);
        psa_set_key_bits(&attr, 128);
        psa_set_key_usage_flags(&attr, PSA_KEY_USAGE_ENCRYPT);
        psa_set_key_algorithm(&attr, PSA_ALG_GCM);
        status = psa_import_key(&attr, key, sizeof key, &handle);
        if (status == PSA_SUCCESS) {
            status = psa_aead_encrypt(handle, PSA_ALG_GCM, iv, sizeof iv, NULL, 0,
                                      plain, sizeof plain, out, sizeof out, &olen);
        }
        printf("aes-128-gcm nist case 2: ");
        if (status != PSA_SUCCESS || olen != 32 ||
            !hexcmp(out, 16, "0388dace60b6a392f328c2b971b2fe78") ||
            !hexcmp(out + 16, 16, "ab6e47d42cec13bdf53a67b21257bddf")) {
            printf("FAILED (%ld, %zu bytes)\n", (long) status, olen);
            bad++;
        } else {
            printf("ok\n");
        }
        psa_reset_key_attributes(&attr);
    }
    /* HKDF-SHA-256, RFC 5869 test case 1: the derivation the key schedule is
     * built on, through the same PSA interface the key schedule uses. */
    {
        unsigned char ikm[22];
        unsigned char salt[13];
        unsigned char info[10];
        unsigned char okm[42];
        psa_key_derivation_operation_t op = PSA_KEY_DERIVATION_OPERATION_INIT;
        psa_status_t status;
        size_t index;
        for (index = 0; index < sizeof ikm; index++) {
            ikm[index] = 0x0b;
        }
        for (index = 0; index < sizeof salt; index++) {
            salt[index] = (unsigned char) index;
        }
        for (index = 0; index < sizeof info; index++) {
            info[index] = (unsigned char) (0xf0 + index);
        }
        status = psa_key_derivation_setup(&op, PSA_ALG_HKDF(PSA_ALG_SHA_256));
        if (status == PSA_SUCCESS) {
            status = psa_key_derivation_input_bytes(&op, PSA_KEY_DERIVATION_INPUT_SALT,
                                                    salt, sizeof salt);
        }
        if (status == PSA_SUCCESS) {
            status = psa_key_derivation_input_bytes(&op, PSA_KEY_DERIVATION_INPUT_SECRET,
                                                    ikm, sizeof ikm);
        }
        if (status == PSA_SUCCESS) {
            status = psa_key_derivation_input_bytes(&op, PSA_KEY_DERIVATION_INPUT_INFO,
                                                    info, sizeof info);
        }
        if (status == PSA_SUCCESS) {
            status = psa_key_derivation_output_bytes(&op, okm, sizeof okm);
        }
        printf("hkdf-sha256 rfc 5869 case 1: ");
        if (status != PSA_SUCCESS ||
            !hexcmp(okm, 42, "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865")) {
            printf("FAILED (%ld)\n", (long) status);
            bad++;
        } else {
            printf("ok\n");
        }
        psa_key_derivation_abort(&op);
    }
    return bad;
}

static void trace(void *context, int level, const char *file, int line, const char *message)
{
    (void) context;
    (void) level;
    (void) file;
    (void) line;
    printf("tls-trace: %s\n", message);
    fflush(stdout);
}

static int sock_send(void *context, const unsigned char *buffer, size_t length)
{
    int fd = (int) (size_t) context;
    ssize_t written = send(fd, buffer, length, 0);
    if (written <= 0) {
        return MBEDTLS_ERR_SSL_WANT_WRITE;
    }
    return (int) written;
}

static int sock_recv(void *context, unsigned char *buffer, size_t length)
{
    int fd = (int) (size_t) context;
    ssize_t got = recv(fd, buffer, length, 0);
    if (got <= 0) {
        return MBEDTLS_ERR_SSL_WANT_READ;
    }
    return (int) got;
}

static int tls(const char *host, const char *port)
{
    struct addrinfo hints;
    struct addrinfo *found = NULL;
    int fd = -1;
    static mbedtls_ssl_context ssl;
    static mbedtls_ssl_config conf;
    static mbedtls_entropy_context entropy;
    static mbedtls_ctr_drbg_context drbg;
    const char *personal = "ghimd";
    int outcome;
    int attempts = 0;

    memset(&hints, 0, sizeof hints);
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;
    if (getaddrinfo(host, port, &hints, &found) != 0) {
        printf("no address for %s\n", host);
        return 2;
    }
    for (struct addrinfo *at = found; at != NULL; at = at->ai_next) {
        fd = socket(at->ai_family, at->ai_socktype, at->ai_protocol);
        if (fd < 0) {
            continue;
        }
        if (connect(fd, at->ai_addr, at->ai_addrlen) == 0) {
            break;
        }
        close(fd);
        fd = -1;
    }
    freeaddrinfo(found);
    if (fd < 0) {
        printf("no connection to %s:%s\n", host, port);
        return 2;
    }
    {
        struct timeval tv = {20, 0};
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof tv);
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof tv);
    }

    mbedtls_ssl_init(&ssl);
    mbedtls_ssl_config_init(&conf);
    mbedtls_entropy_init(&entropy);
    mbedtls_ctr_drbg_init(&drbg);
    mbedtls_entropy_add_source(&entropy, entropy_poll, NULL, 32, MBEDTLS_ENTROPY_SOURCE_STRONG);
    if (mbedtls_ctr_drbg_seed(&drbg, mbedtls_entropy_func, &entropy,
                              (const unsigned char *) personal, 5) != 0) {
        printf("drbg would not seed\n");
        return 2;
    }
    if (mbedtls_ssl_config_defaults(&conf, MBEDTLS_SSL_IS_CLIENT,
                                    MBEDTLS_SSL_TRANSPORT_STREAM,
                                    MBEDTLS_SSL_PRESET_DEFAULT) != 0) {
        printf("config refused\n");
        return 2;
    }
    mbedtls_ssl_conf_min_tls_version(&conf, MBEDTLS_SSL_VERSION_TLS1_3);
    mbedtls_ssl_conf_authmode(&conf, MBEDTLS_SSL_VERIFY_NONE);
    mbedtls_ssl_conf_rng(&conf, mbedtls_ctr_drbg_random, &drbg);
    mbedtls_ssl_conf_dbg(&conf, trace, NULL);
    mbedtls_debug_set_threshold(2);
    if (mbedtls_ssl_setup(&ssl, &conf) != 0) {
        printf("session would not set up\n");
        return 2;
    }
    mbedtls_ssl_set_hostname(&ssl, host);
    mbedtls_ssl_set_bio(&ssl, (void *) (size_t) fd, sock_send, sock_recv, NULL);

    outcome = MBEDTLS_ERR_SSL_WANT_READ;
    while (attempts < 4000 && (outcome == MBEDTLS_ERR_SSL_WANT_READ ||
                               outcome == MBEDTLS_ERR_SSL_WANT_WRITE)) {
        outcome = mbedtls_ssl_handshake(&ssl);
        attempts++;
    }
    if (outcome == 0) {
        printf("handshake complete: %s, %s, %d attempts\n",
               mbedtls_ssl_get_version(&ssl), mbedtls_ssl_get_ciphersuite(&ssl), attempts);
        return 0;
    }
    printf("handshake stopped at -0x%04x after %d attempts\n", -outcome, attempts);
    return 1;
}

int main(int argc, char **argv)
{
    psa_status_t status = psa_crypto_init();
    int result;
    { char full[32]; mbedtls_version_get_string_full(full);
      printf("mbedTLS %s, psa init %ld\n", full, (long) status); }
    if (status != PSA_SUCCESS) {
        return 2;
    }
    if (argc > 1 && strcmp(argv[1], "tls") == 0) {
        return tls(argc > 2 ? argv[2] : "example.com", argc > 3 ? argv[3] : "443");
    }
    result = kat();
    printf("%s\n", result == 0 ? "all known answers agree" : "known answers DISAGREE");
    return result == 0 ? 0 : 1;
}
