/* mbedTLS on this target, asked to do one thing and checked against an answer it
 * does not control.
 *
 * The library is vendored and compiled (vendor/mbedtls, prog/browser/mbedtls/
 * config.h), but a static archive only pulls in what something references: the
 * build succeeding proved the C compiles, not that any of it reaches the image.
 * This is the reference, and the check is SHA-256 of "abc" against the digest
 * FIPS 180-4 publishes, so a wrong answer here is a wrong answer about the C
 * running on bare metal rather than about a linker.
 */
#include <stddef.h>

#include "mbedtls/build_info.h"
#include "mbedtls/sha256.h"
#include "mbedtls/version.h"

/* The port's line out, implemented on the Rust side, and the port's formatter,
 * which is ours and has been compared against the host's. */
extern void ghimd_say(const char *text, unsigned long length);
extern int snprintf(char *out, size_t size, const char *format, ...);

static const char KNOWN[] =
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

void ghimd_tls_probe(void)
{
    char line[192];
    char hex[65];
    char version[16];
    unsigned char digest[32];
    size_t index;
    int at;
    int same = 1;

    mbedtls_version_get_string(version);
    mbedtls_sha256((const unsigned char *) "abc", 3, digest, 0);
    for (index = 0; index < sizeof digest; index++) {
        snprintf(hex + index * 2, 3, "%02x", digest[index]);
    }
    for (index = 0; index < 64; index++) {
        if (hex[index] != KNOWN[index]) {
            same = 0;
        }
    }

    if (same) {
        at = snprintf(line, sizeof line,
                      "tls: mbedTLS %s, sha256 of \"abc\" matches the published digest\n",
                      version);
    } else {
        at = snprintf(line, sizeof line,
                      "tls: DEFECT, mbedTLS %s gave sha256 %s for \"abc\"\n",
                      version, hex);
    }
    if (at > 0) {
        ghimd_say(line, (unsigned long) at);
    }
}
