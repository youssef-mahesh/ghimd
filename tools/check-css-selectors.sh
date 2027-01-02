#!/usr/bin/env bash
# What litehtml's own tokenizer makes of the two CSS forms his page is built
# out of: an escaped selector, and the responsive variant with an escaped colon.
#
# Runs on the host in about a second. The alternative is a boot that takes a
# minute and shows a blank frame.
#
#   tools/check-css-selectors.sh
set -euo pipefail
cd "$(dirname "$0")/.."
out="$(mktemp -d)/css-selector-check"
g++ -std=c++17 -O1 -Wall -Wextra \
    -I vendor/litehtml/include -I vendor/litehtml/include/litehtml \
    -o "$out" tools/css-selector-check.cpp \
    vendor/litehtml/src/css_tokenizer.cpp vendor/litehtml/src/utf8_strings.cpp
"$out"
