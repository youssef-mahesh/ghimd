#!/bin/sh
# Builds the vendored mbedTLS on the host with this project's own configuration
# and runs tools/tls-host-check.c against it. The point is a differential: the
# same library, the same config.h, the same client setup, with the machine taken
# out of the question. A handshake that fails here is a configuration fault; one
# that succeeds here and fails on the target is the target's.
#
#   tools/tls-host-check.sh          # the known-answer vectors
#   tools/tls-host-check.sh tls      # a real handshake with example.com:443
#
# Needs gcc, ar and the vendored tree; nothing else.
set -e
root=$(cd "$(dirname "$0")/.." && pwd)
out=${TMPDIR:-/tmp}/tls-host-check
mkdir -p "$out/obj"
cfg="$root/prog/browser/mbedtls/config.h"
for source in "$root"/vendor/mbedtls/library/*.c; do
    name=$(basename "$source" .c)
    [ -f "$out/obj/$name.o" ] && continue
    gcc -c -O2 -std=gnu11 -U_FORTIFY_SOURCE -DMBEDTLS_CONFIG_FILE="\"$cfg\"" \
        -I"$root/vendor/mbedtls/include" -I"$root/vendor/mbedtls/library" \
        "$source" -o "$out/obj/$name.o"
done
ar rcs "$out/libmbedtls.a" "$out"/obj/*.o
gcc -O2 -std=gnu11 -U_FORTIFY_SOURCE -DMBEDTLS_CONFIG_FILE="\"$cfg\"" \
    -I"$root/vendor/mbedtls/include" -I"$root/vendor/mbedtls/library" \
    "$root/tools/tls-host-check.c" "$out/libmbedtls.a" -o "$out/check"
exec "$out/check" "$@"
