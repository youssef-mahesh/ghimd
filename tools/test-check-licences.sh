#!/bin/bash
# The licence gate's own tests.
#
# A rule that has never been made to fail is a rule nobody knows the shape of, so
# every case below is a fixture built in a scratch directory and run through
# tools/check-licences.sh, and every case says which answer it expects. The two
# dual-licence cases are the reason this file exists: before ADR 0006 the gate
# refused a file whose SPDX line offered "Apache-2.0 OR GPL-2.0-or-later", which
# is the licence mbedTLS actually carries, and a gate that refuses a lawful
# licence is a gate that will be switched off by whoever hits it next.
set -u
checker="$(cd "$(dirname "$0")" && pwd)/check-licences.sh"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
passed=0
failed=0

# expect <pass|fail> <name> <directory>
expect() {
    want=$1
    name=$2
    dir=$3
    if "$checker" "$dir" >"$scratch/out.txt" 2>&1; then got=pass; else got=fail; fi
    if [ "$got" = "$want" ]; then
        echo "ok    $name: $got, as it should"
        passed=$((passed + 1))
    else
        echo "FAIL  $name: expected $want, got $got"
        sed 's/^/        /' "$scratch/out.txt"
        failed=$((failed + 1))
    fi
}

case_dir() {
    dir="$scratch/$1"
    mkdir -p "$dir/src"
    printf '%s\n' "$dir"
}

# 1. A dual grant in an SPDX line: lawful to take the permissive branch.
dir=$(case_dir dual-header)
cat > "$dir/src/dual.c" <<'C'
/* SPDX-License-Identifier: Apache-2.0 OR GPL-2.0-or-later */
int dual(void) { return 0; }
C
expect pass "a dual-licensed header" "$dir"

# 2. GPL alone in an SPDX line: refused, whatever else is in the file.
dir=$(case_dir gpl-only-header)
cat > "$dir/src/gpl.c" <<'C'
/* SPDX-License-Identifier: GPL-2.0-or-later */
int gpl(void) { return 0; }
C
expect fail "a GPL-only header" "$dir"

# 3. A prose GPL notice with no SPDX line: refused, because there is no option
#    to take and the SPDX rule must not become a way around prose.
dir=$(case_dir prose-header)
cat > "$dir/src/prose.c" <<'C'
/* This program is free software: you can redistribute it under the terms of the
 * GNU General Public License as published by the Free Software Foundation. */
int prose(void) { return 0; }
C
expect fail "a prose GPL notice" "$dir"

# 4. A vendored tree whose licence offers a copyleft option, with the choice
#    recorded: lawful, and the option is printed so a reader sees which one.
dir=$(case_dir taken-under)
mkdir -p "$dir/vendor/dual"
cat > "$dir/vendor/dual/LICENSE" <<'L'
This library is provided under a dual Apache-2.0 OR GPL-2.0-or-later license.
L
echo "Apache-2.0" > "$dir/vendor/dual/TAKEN-UNDER"
expect pass "a vendored dual licence with TAKEN-UNDER" "$dir"

# 5. The same tree with no recorded choice: refused, because nothing says which
#    branch the project took.
dir=$(case_dir no-choice)
mkdir -p "$dir/vendor/dual"
cat > "$dir/vendor/dual/LICENSE" <<'L'
This library is provided under a dual Apache-2.0 OR GPL-2.0-or-later license.
L
expect fail "a vendored dual licence with no TAKEN-UNDER" "$dir"

# 6. A TAKEN-UNDER that names a licence the text does not offer: refused, so the
#    file cannot be used to claim a choice nobody granted.
dir=$(case_dir lying-choice)
mkdir -p "$dir/vendor/dual"
cat > "$dir/vendor/dual/LICENSE" <<'L'
This library is provided under a dual Apache-2.0 OR GPL-2.0-or-later license.
L
echo "MIT" > "$dir/vendor/dual/TAKEN-UNDER"
expect fail "a TAKEN-UNDER naming a licence the text does not offer" "$dir"

# 7. A GPL-only licence file with a TAKEN-UNDER naming Apache-2.0: refused, for
#    the same reason, and this is the case that matters most.
dir=$(case_dir gpl-only-tree)
mkdir -p "$dir/vendor/gpl"
cat > "$dir/vendor/gpl/LICENSE" <<'L'
This library is licensed under the GNU General Public License version 2 or later.
L
echo "Apache-2.0" > "$dir/vendor/gpl/TAKEN-UNDER"
expect fail "a GPL-only licence file with a TAKEN-UNDER" "$dir"

# 8. A tree with no licence file at all: refused, as before.
dir=$(case_dir no-licence)
mkdir -p "$dir/vendor/unknown"
echo "int x;" > "$dir/vendor/unknown/x.c"
expect fail "a vendored tree with no licence file" "$dir"

# 9. A tree of data whose licence is in the file's own header, recorded in a
# LICENCE-EXCEPTION beside it and granted by an ADR that exists: passes, and the
# gate says which ADR. This is the Mozilla CA bundle's shape (ADR 0007).
dir=$(case_dir named-exception)
mkdir -p "$dir/vendor/data" "$dir/docs/adr"
printf 'This file is subject to the Mozilla Public License 2.0.\n' > "$dir/vendor/data/bundle.pem"
echo "MPL-2.0 ADR-0009 bundle.pem Mozilla Public License 2.0" > "$dir/vendor/data/LICENCE-EXCEPTION"
echo "# ADR 0009: a fixture" > "$dir/docs/adr/0009-a-fixture.md"
expect pass "a data tree with a named licence exception" "$dir"

# 10. The same exception naming a licence the covered file does not state: refused.
# The record has to hold up, or it is just a claim in a file.
dir=$(case_dir exception-that-lies)
mkdir -p "$dir/vendor/data" "$dir/docs/adr"
printf 'This file is subject to the MIT License.\n' > "$dir/vendor/data/bundle.pem"
echo "MPL-2.0 ADR-0009 bundle.pem Mozilla Public License 2.0" > "$dir/vendor/data/LICENCE-EXCEPTION"
echo "# ADR 0009: a fixture" > "$dir/docs/adr/0009-a-fixture.md"
expect fail "a LICENCE-EXCEPTION the covered file does not state" "$dir"

# 11. An exception citing an ADR that is not in the tree: refused, because an
# exception nobody decided is not an exception.
dir=$(case_dir exception-without-adr)
mkdir -p "$dir/vendor/data"
printf 'This file is subject to the Mozilla Public License 2.0.\n' > "$dir/vendor/data/bundle.pem"
echo "MPL-2.0 ADR-0009 bundle.pem Mozilla Public License 2.0" > "$dir/vendor/data/LICENCE-EXCEPTION"
expect fail "a LICENCE-EXCEPTION citing an ADR that does not exist" "$dir"

echo
echo "licence gate: $passed passed, $failed failed"
[ "$failed" -eq 0 ]
