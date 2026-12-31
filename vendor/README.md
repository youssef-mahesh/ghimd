# Vendored: the browser's parser and layout engine

ADR 0005 decides what the seventh stage is built from. This directory is where
those parts live, pinned to a commit, with the command that fetched them written
down so the pin can be reproduced rather than believed.

| directory | upstream | tag | commit | licence |
| --- | --- | --- | --- | --- |
| `litehtml/` | https://github.com/litehtml/litehtml | `v0.10` | `9bc84b8b8d15a4e50f18b327aa30955048b441c2` | BSD-3-Clause (Yuri Kobets, 2013) |
| `lexbor/` | https://github.com/lexbor/lexbor | `v3.0.1` | `7e278c0188489bfce6b71ced0cc900cbb31e6244` | Apache-2.0 (Alexander Borisov) |

## How it was fetched

    curl -sL -o litehtml.tar.gz https://codeload.github.com/litehtml/litehtml/tar.gz/refs/tags/v0.10
    curl -sL -o lexbor.tar.gz   https://codeload.github.com/lexbor/lexbor/tar.gz/refs/tags/v3.0.1
    tar xzf litehtml.tar.gz && tar xzf lexbor.tar.gz

## What was left out, and why

The tarballs are larger than what a browser here needs. Nothing that was left out
is code the program links:

- `litehtml`: `containers/` (example containers for other toolkits), `cmake/`,
  `doc/`, the Visual Studio project files.
- `lexbor`: `test/`, `examples/`, `benchmarks/`, `utils/`, `docs/`, and
  `source/lexbor/ports/` - the port directory is the part Lexbor expects an
  embedder to supply, and this project supplies its own under
  `prog/browser/port/`, because the allocator here is the kernel's heap and the
  only libc functions that exist are the ones we wrote.

Kept: every source file, every header, and each tree's own `LICENSE` and
`NOTICE`. `tools/check-licences.sh` reads those licence files on every build.

## Updating

A new version is a new commit in this file and a new commit in the tree, with the
licence file re-read. Upstream tracking is not a dependency; a commit is.
