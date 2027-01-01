#!/bin/bash
# The licence rule, checked instead of trusted.
#
# ADR 0005 says the browser is built from permissive parts only: litehtml
# (BSD-3), Lexbor (Apache-2.0), and NetSurf's MIT libraries where they earn their
# place. Nothing GPL, LGPL or AGPL enters either repository. A rule that lives in
# a document is a rule somebody has to remember, so this is the shape
# check-no-bypass has: the tree fails when the rule is broken, not when somebody
# notices.
#
# It reads three places:
#   1. every dependency manifest (Cargo.toml, Cargo.lock), for a copyleft licence
#      identifier in a `license` field or a package entry;
#   2. every vendored tree under vendor/, for a licence file that is copyleft;
#   3. every copied source header, for a copyleft notice in the first 40 lines.
#
# This file is the one exception to (3): it names the identifiers it looks for.
set -u
# The root is an argument so the rule can be tested against fixtures that are not
# this tree: a gate nobody can test is a gate nobody knows the shape of.
root="${1:-$(dirname "$0")/..}"
cd "$root" || exit 1

# The identifiers that would change the licence of the project. Matched as words
# with the punctuation variants real licences use.
COPYLEFT='(GNU[[:space:]]+(Lesser[[:space:]]+|Affero[[:space:]]+)?General[[:space:]]+Public[[:space:]]+License|GPL-[0-9]|GPLv[0-9]|LGPL-[0-9]|LGPLv[0-9]|AGPL-[0-9]|AGPLv[0-9])'

# The licences this project takes. A dual grant is not a copyleft grant: when a
# file or a library offers "Apache-2.0 OR GPL-2.0-or-later", taking the Apache
# branch is lawful and is what ADR 0006 records. The identifiers are listed here
# so the two rules below can say which branch is being taken rather than trusting
# a word in a comment.
PERMISSIVE='(Apache-2\.0|MIT|BSD-2-Clause|BSD-3-Clause|0BSD|ISC)'

status=0
checked_manifests=0
checked_vendors=0
checked_sources=0

echo "==> licences: manifests"
while IFS= read -r manifest; do
    checked_manifests=$((checked_manifests + 1))
    hits=$(grep -nEi "$COPYLEFT" "$manifest" 2>/dev/null)
    if [ -n "$hits" ]; then
        echo "FAIL: $manifest names a copyleft licence:"
        echo "$hits" | sed 's/^/    /'
        status=1
    fi
done < <(find . -name Cargo.toml -o -name Cargo.lock | grep -v '^./target/' | sort)

echo "==> licences: vendored trees"
for tree in vendor/*/; do
    [ -d "$tree" ] || continue
    # vendor/patches is this project's own diffs against a vendored tree, not a
    # third-party tree: it carries no licence of its own because it is ours.
    case "$tree" in vendor/patches/) continue ;; esac
    checked_vendors=$((checked_vendors + 1))
    licence=""
    for candidate in LICENSE LICENSE.md LICENSE.txt COPYING COPYING.md COPYING.txt; do
        [ -f "$tree$candidate" ] && licence="$tree$candidate" && break
    done
    if [ -z "$licence" ]; then
        # A tree of data rather than code may carry its licence in the file's own
        # header instead of a LICENSE beside it - Mozilla's CA bundle does, and it
        # is not a licence this project takes for code (ADR 0007). The exception
        # is a file in the tree that names the licence, the file it covers and the
        # ADR that granted it, and every part of it is checked: the licence has to
        # be the one the covered file's own header states, and the ADR has to
        # exist. Naming MPL in this script in general would be a widening; this
        # reads the record the tree carries and refuses one that does not hold up.
        exception="${tree}LICENCE-EXCEPTION"
        if [ -f "$exception" ]; then
            covered=$(awk 'NR==1 {print $3}' "$exception")
            named=$(awk 'NR==1 {print $1}' "$exception")
            adr=$(awk 'NR==1 {print $2}' "$exception")
            # The fourth field onwards is the sentence the covered file is
            # expected to carry, because an SPDX id is not what a data file's
            # header says: Mozilla's bundle says "Mozilla Public License 2.0".
            stated=$(awk 'NR==1 {$1=""; $2=""; $3=""; sub(/^ +/, ""); print}' "$exception")
            if [ -z "$covered" ] || [ ! -f "$tree$covered" ]; then
                echo "FAIL: $exception names '$covered', which is not in the tree"
                status=1
                continue
            fi
            if [ -z "$stated" ]; then
                stated="$named"
            fi
            if ! head -25 "$tree$covered" | grep -qF "$stated"; then
                echo "FAIL: $exception says $named but $tree$covered does not state '$stated'"
                status=1
                continue
            fi
            number=$(echo "$adr" | sed 's/^ADR-//')
            if ! ls docs/adr/"$number"* >/dev/null 2>&1; then
                echo "FAIL: $exception cites $adr, which does not exist in docs/adr"
                status=1
                continue
            fi
            echo "    $tree: $named by $exception ($adr), stated in $covered's own header"
            continue
        fi
        echo "FAIL: $tree has no licence file, so what it is licensed under is unknown"
        status=1
        continue
    fi
    if grep -qEi "$COPYLEFT" "$licence"; then
        # A licence file that names a copyleft option may still be permissive to
        # take: mbedTLS's LICENSE offers "Apache-2.0 OR GPL-2.0-or-later". What
        # makes that safe is a recorded choice in the tree, and the choice has to
        # be one the licence actually offers - a TAKEN-UNDER file that names a
        # licence the text does not grant is a lie, and this refuses it.
        taken="${tree}TAKEN-UNDER"
        if [ ! -f "$taken" ]; then
            echo "FAIL: $licence offers a copyleft option and $tree records no choice:"
            grep -nEi "$COPYLEFT" "$licence" | head -3 | sed 's/^/    /'
            echo "    add $taken with the permissive licence this project takes from it"
            status=1
            continue
        fi
        choice=$(head -1 "$taken" | tr -d '[:space:]')
        if ! echo "$choice" | grep -qE "^$PERMISSIVE$"; then
            echo "FAIL: $taken names '$choice', which is not one of the permissive licences this project takes"
            status=1
            continue
        fi
        if ! grep -qF "$choice" "$licence"; then
            echo "FAIL: $taken says '$choice' but $licence does not offer it"
            status=1
            continue
        fi
        echo "    $tree: $choice, taken from $licence which also offers a copyleft option"
        continue
    fi
    family="unknown"
    grep -q 'Permission is hereby granted, free of charge' "$licence" && family="MIT"
    grep -q 'Redistribution and use in source and binary forms' "$licence" && family="BSD"
    grep -q 'Apache License' "$licence" && family="Apache-2.0"
    echo "    $tree: $family ($licence)"
    if [ "$family" = "unknown" ]; then
        echo "FAIL: $licence is not one of the permissive families this project allows"
        status=1
    fi
done

# A library's licence is not the licence of everything in its repository. Two
# cases are already known and both are traps:
#   * libstdc++ is GPLv3 with the GCC Runtime Library Exception, so linking
#     against it is allowed and copying its source into this tree is not;
#   * picolibc is BSD-like, but three of its files are not: test/printf-tests.c
#     and test/testcases.c are GPLv2 or later, and
#     scripts/GeneratePicolibcCrossFile.sh is AGPLv3 or later.
# The header scan below would catch those three if they arrived as source files
# with their notices intact. It would not catch them if the notice were trimmed
# in a vendoring step, so the paths themselves are checked here as well.
echo "==> licences: known copyleft paths inside permissive libraries"
for path in \
    vendor/picolibc/test/printf-tests.c \
    vendor/picolibc/test/testcases.c \
    vendor/picolibc/scripts/GeneratePicolibcCrossFile.sh \
    vendor/libstdcxx \
    vendor/gcc; do
    if [ -e "$path" ]; then
        echo "FAIL: $path is a copyleft file from a permissive-looking library; it must not be vendored"
        status=1
    fi
done

echo "==> licences: copied source headers"
while IFS= read -r source; do
    case "$source" in ./tools/check-licences.sh) continue ;; esac
    checked_sources=$((checked_sources + 1))
    hits=$(head -40 "$source" 2>/dev/null | grep -nEi "$COPYLEFT")
    [ -z "$hits" ] && continue
    # A dual grant in an SPDX expression is not a copyleft notice: the file
    # offers a permissive licence as one of its options, and that is the option
    # this project takes. Every copyleft hit that is not such an expression is
    # still a failure, including a prose GPL notice with no SPDX line at all.
    unresolved=""
    while IFS= read -r hit; do
        line=${hit#*:}
        if echo "$line" | grep -qE 'SPDX-License-Identifier:' &&
           echo "$line" | grep -qEi "$PERMISSIVE" &&
           echo "$line" | grep -qE '[[:space:]]OR[[:space:]]'; then
            continue
        fi
        unresolved="$unresolved$hit
"
    done <<< "$hits"
    if [ -n "$unresolved" ]; then
        echo "FAIL: $source carries a copyleft notice:"
        printf '%s' "$unresolved" | sed 's/^/    /'
        status=1
    fi
done < <(find . -path ./target -prune -o \( -name '*.rs' -o -name '*.c' -o -name '*.h' -o -name '*.cpp' -o -name '*.hpp' \) -print | sort)

echo "==> licences: $checked_manifests manifests, $checked_vendors vendored trees, $checked_sources sources"
if [ $status -ne 0 ]; then
    echo "FAIL: something in the tree is not permissive (ADR 0005)"
    exit 1
fi
echo "==> licences: every dependency, vendored tree and copied header is permissive"
