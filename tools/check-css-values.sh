#!/usr/bin/env bash
# The known answers for every CSS value the browser parses itself.
#
# Runs on the host in about a second, which is the point: the alternative is a
# boot that takes a minute and shows a blank frame when a parser is wrong. Four
# faults of the same shape landed in one day - rgba's alpha read as an integer, a
# fifth colour component walking off a four-element array, a gradient stop that
# was calc(), and #RGBA refused as if it were not CSS - and none of them failed
# loudly on their own.
#
#   tools/check-css-values.sh
set -euo pipefail
cd "$(dirname "$0")/.."
out="$(mktemp -d)/css-values-check"
g++ -std=c++17 -O1 -Wall -Wextra -o "$out" tools/css-values-check.cpp prog/browser/port/css_values.cpp
"$out"
