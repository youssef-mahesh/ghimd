#!/bin/bash
# The standard-library shim, tested on the host where a failure is cheap.
#
#   ./tools/stdcxx-repro.sh [page.html]
#
# The shim in prog/browser/port/stdcxx.cpp provides symbols libstdc++ also
# provides. That is what makes it testable without a boot: link a host binary
# with our definitions first (--allow-multiple-definition) and the page goes
# through litehtml, gumbo and the container exactly as it does on the target -
# but a hang or a wrong answer costs two seconds instead of a 90-second boot and
# one register.
#
# It found the current fault: with our red-black tree insert enabled the page
# lays out to height 0 and the tree walks hang; with those functions left to
# libstdc++ the same page lays out at 193 px, paints 6 rectangles and 65 pieces
# of text. So the bug is in our _Rb_tree_insert_and_rebalance, not in litehtml.
set -euo pipefail
cd "$(dirname "$0")/.."

PAGE=${1:-prog/browser/page/first.html}
WORK=${TMPDIR:-/tmp}/stdcxx-repro
mkdir -p "$WORK"

# litehtml, patched, as the target builds it.
if [ ! -d "$WORK/litehtml" ]; then
    cp -r vendor/litehtml "$WORK/litehtml"
    for patch in vendor/patches/*.patch; do
        (cd "$WORK/litehtml" && patch -p1 --forward --silent -i "$PWD/../../$patch" >/dev/null 2>&1 || true)
    done
fi

cat > "$WORK/main.cpp" <<'MAIN'
#include <cstdio>
#include <cstddef>
#include <vector>
#include <litehtml.h>
static int rects = 0, texts = 0;
extern "C" void ghimd_say(const char *text, size_t length) { fwrite(text, 1, length, stdout); fflush(stdout); }
extern "C" void *ghimd_alloc(size_t size) { return malloc(size); }
extern "C" size_t ghimd_used() { return 0; }
extern "C" void ghimd_paint_rect(int, int, int, int, unsigned int) { rects++; }
extern "C" void ghimd_paint_text(int, int, const char *, size_t, int, unsigned int) { texts++; }
extern "C" int ghimd_text_width(const char *text, size_t length, int px) { return (int) (length * px / 2); }
extern "C" litehtml::document_container *ghimd_container_create(int, int);
extern "C" int ghimd_render_page(litehtml::document_container *, const char *, size_t, int, int);
int main(int argc, char **argv) {
    FILE *file = fopen(argv[1], "rb");
    if (!file) { printf("no file %s\n", argv[1]); return 1; }
    std::vector<char> bytes; char buffer[4096]; size_t got;
    while ((got = fread(buffer, 1, sizeof(buffer), file)) > 0) bytes.insert(bytes.end(), buffer, buffer + got);
    fclose(file);
    printf("page %zu bytes\n", bytes.size());
    auto *container = ghimd_container_create(1280, 800);
    int height = ghimd_render_page(container, bytes.data(), bytes.size(), 1280, 800);
    printf("height %d, rects %d, texts %d\n", height, rects, texts);
    return 0;
}
MAIN

INCLUDES="-I $WORK/litehtml/include -I $WORK/litehtml/include/litehtml -I $WORK/litehtml/src/gumbo/include -I $WORK/litehtml/src/gumbo/include/gumbo -I prog/browser/port"

mkdir -p "$WORK/obj"
if [ -z "$(ls -A "$WORK/obj" 2>/dev/null)" ]; then
    for source in $(find "$WORK/litehtml/src" -name '*.c'); do
        gcc -c -O1 -w $INCLUDES "$source" -o "$WORK/obj/$(basename "$source" .c).o"
    done
    for source in $(find "$WORK/litehtml/src" -name '*.cpp' | grep -v gumbo); do
        g++ -c -O1 -w -std=c++17 $INCLUDES "$source" -o "$WORK/obj/$(echo "$source" | tr '/' '_').o"
    done
fi

g++ -std=c++17 -O1 -w $INCLUDES "$WORK/main.cpp" prog/browser/port/container.cpp \
    prog/browser/port/stdcxx.cpp "$WORK"/obj/*.o -o "$WORK/repro" -Wl,--allow-multiple-definition

timeout 30 "$WORK/repro" "$PAGE"
