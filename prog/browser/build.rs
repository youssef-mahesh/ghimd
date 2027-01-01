//! Builds the two vendored C libraries for the bare target.
//!
//! Lexbor is C and litehtml is C++, and neither is going to be rewritten in
//! Rust to prove a point. They are compiled here with the host's gcc in
//! freestanding mode: no libc headers beyond the ones a freestanding compiler
//! provides, no red zone (the target is a kernel-less program with interrupts
//! that can arrive at any instruction), no PIC (the image is linked at a fixed
//! address), and no unwinder.
//!
//! Everything Lexbor needs from a platform - an allocator and four libc
//! functions - is in `port/`, because the port directory is the part Lexbor
//! expects an embedder to write.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let vendor = root.join("../../vendor");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let obj = out.join("c");
    std::fs::create_dir_all(&obj).unwrap();

    let mut sources: Vec<PathBuf> = Vec::new();
    collect(&vendor.join("lexbor/source"), &mut sources);
    collect(&root.join("port"), &mut sources);
    sources.sort();

    // litehtml, patched. The tree is copied out of the repository first, so the
    // vendored sources stay upstream's and the patches are a diff a reader can
    // check (vendor/patches/README.md).
    let litehtml = prepare_litehtml(&vendor, &out);
    // Gumbo, litehtml's own HTML parser, which document::createFromString is
    // built on. It is Apache-2.0 and archived upstream: in the tree for the
    // proof, and the thing route 2 removes (ADR 0005).
    collect(&litehtml.join("src/gumbo"), &mut sources);
    let mut litehtml_sources: Vec<PathBuf> = Vec::new();
    collect_cpp(&litehtml.join("src"), &mut litehtml_sources);
    // The port's own C++ too: the runtime operators and the smoke test that
    // proves a string, a shared pointer and a colour work before a page does.
    collect_cpp(&root.join("port"), &mut litehtml_sources);
    litehtml_sources.sort();

    let mut objects = Vec::new();
    for source in &sources {
        let name = source.to_string_lossy().replace('/', "_").replace('.', "_") + ".o";
        let object = obj.join(name);
        let include = vendor.join("lexbor/source");
        let status = Command::new("gcc")
            .args(["-c", "-O2", "-std=gnu11", "-ffreestanding", "-fno-builtin"])
            .args(["-fno-stack-protector", "-fno-pic", "-mno-red-zone"])
            .args(["-fno-asynchronous-unwind-tables", "-fno-unwind-tables"])
            // Absolute 32-bit addressing is what a small code model assumes, and
            // the archive has to link wherever a program's script puts it, so
            // every reference is a full 64-bit one.
            .args(["-mcmodel=large"])
            .arg("-I").arg(&include)
            .arg("-I").arg(vendor.join("litehtml/src/gumbo"))
            .arg("-I").arg(vendor.join("litehtml/src/gumbo/include"))
            .arg("-I").arg(vendor.join("litehtml/src/gumbo/include/gumbo"))
            .arg("-I").arg(vendor.join("libwebp"))
            .arg("-I").arg(vendor.join("libwebp/src"))
            // The port's own units include mbedTLS's headers when they use it
            // (port/tls.c), so the path is here as well as in the mbedTLS loop -
            // and so is the configuration. Without it the port compiled against
            // mbedTLS's stock config while the library compiled against ours, and
            // a type our config defines was unknown to the unit that needed it.
            .arg("-I").arg(vendor.join("mbedtls/include"))
            .arg(format!("-DMBEDTLS_CONFIG_FILE=\"{}\"", root.join("mbedtls/config.h").display()))
            .arg(source)
            .arg("-o").arg(&object)
            .status()
            .expect("gcc");
        assert!(status.success(), "gcc failed on {}", source.display());
        objects.push(object);
    }

    // litehtml: C++, so its own flags. No exceptions and no RTTI - the two
    // patches in vendor/patches are what make that possible.
    for source in &litehtml_sources {
        let name = "litehtml_".to_string()
            + &source.to_string_lossy().replace('/', "_").replace('.', "_")
            + ".o";
        let object = obj.join(name);
        // No `-ffreestanding` here, and that is deliberate. libstdc++ 13 refuses
        // its own headers in freestanding mode - `bits/requires_hosted.h` is a
        // single `#error` when __STDC_HOSTED__ is 0 - and litehtml includes
        // <cmath>, so the build failed on a machine with a newer libstdc++ than
        // the one it was written on. The C sources keep `-ffreestanding`; these
        // do not, because what freestanding buys a C++ translation unit is
        // nothing and what it costs is its own standard headers. The link is
        // still freestanding: -fno-exceptions, -fno-rtti, no unwinder, no PIC,
        // no red zone, and every libc symbol comes from port/.
        let status = Command::new("g++")
            .args(["-c", "-O2", "-std=c++17", "-fno-builtin"])
            .args(["-fno-exceptions", "-fno-rtti", "-fno-threadsafe-statics"])
            .args(["-fno-stack-protector", "-fno-pic", "-mno-red-zone", "-mcmodel=large"])
            .args(["-fno-asynchronous-unwind-tables", "-fno-unwind-tables"])
            .arg("-I").arg(litehtml.join("include"))
            .arg("-I").arg(litehtml.join("include/litehtml"))
            .arg("-I").arg(litehtml.join("src/gumbo/include"))
            .arg(source)
            .arg("-o").arg(&object)
            .status()
            .expect("g++");
        assert!(status.success(), "g++ failed on {}", source.display());
        objects.push(object);
    }

    // libwebp, decoder only: his site serves WebP and nothing else, so a
    // photograph on the page needs a decoder. BSD-3 (vendor/libwebp/COPYING),
    // pinned at 1.4.0, with the SIMD variants left out of the tree because this
    // build defines none of WEBP_USE_SSE2/NEON/MIPS/MSA: the C paths are what
    // run, and a file that compiles to nothing is a file that is not there.
    let webp = vendor.join("libwebp");
    let mut webp_sources: Vec<PathBuf> = Vec::new();
    collect(&webp.join("src/dec"), &mut webp_sources);
    collect(&webp.join("src/dsp"), &mut webp_sources);
    collect(&webp.join("src/utils"), &mut webp_sources);
    webp_sources.sort();
    for source in &webp_sources {
        let name = "webp_".to_string()
            + &source.to_string_lossy().replace('/', "_").replace('.', "_")
            + ".o";
        let object = obj.join(name);
        let status = Command::new("gcc")
            .args(["-c", "-O2", "-std=gnu11", "-ffreestanding", "-fno-builtin"])
            .args(["-fno-stack-protector", "-fno-pic", "-mno-red-zone"])
            .args(["-fno-asynchronous-unwind-tables", "-fno-unwind-tables"])
            .args(["-mcmodel=large"])
            .arg("-I").arg(&webp)
            .arg("-I").arg(webp.join("src"))
            .arg(source)
            .arg("-o").arg(&object)
            .status()
            .expect("gcc");
        assert!(status.success(), "gcc failed on {}", source.display());
        objects.push(object);
    }

    // mbedTLS: TLS 1.3 and the X.509 parser, Apache-2.0 taken out of the dual
    // grant its LICENSE offers (vendor/mbedtls/TAKEN-UNDER, ADR 0006). The
    // configuration is ours and stays outside the vendored tree
    // (prog/browser/mbedtls/config.h), so updating the tree cannot silently
    // change what gets compiled.
    //
    // Two flags matter more than they look. -U_FORTIFY_SOURCE removes the four
    // __*_chk wrappers that appeared in the symbol list when this was measured on
    // the host: they are the host's headers, not mbedTLS's, and the target has no
    // such thing. -mcmodel=large is what every other unit here uses, because the
    // image is linked wherever a program's script puts it.
    let mbedtls = vendor.join("mbedtls");
    let mbedtls_config = root.join("mbedtls/config.h");
    println!("cargo:rerun-if-changed={}", mbedtls_config.display());
    let mut mbedtls_sources: Vec<PathBuf> = Vec::new();
    collect(&mbedtls.join("library"), &mut mbedtls_sources);
    mbedtls_sources.sort();
    for source in &mbedtls_sources {
        let name = "mbedtls_".to_string()
            + &source.to_string_lossy().replace('/', "_").replace('.', "_")
            + ".o";
        let object = obj.join(name);
        let status = Command::new("gcc")
            .args(["-c", "-O2", "-std=gnu11", "-ffreestanding", "-fno-builtin"])
            .args(["-fno-stack-protector", "-fno-pic", "-mno-red-zone", "-mcmodel=large"])
            .args(["-fno-asynchronous-unwind-tables", "-fno-unwind-tables"])
            .arg("-U_FORTIFY_SOURCE")
            .arg(format!("-DMBEDTLS_CONFIG_FILE=\"{}\"", mbedtls_config.display()))
            .arg("-I").arg(mbedtls.join("include"))
            .arg("-I").arg(mbedtls.join("library"))
            .arg(source)
            .arg("-o").arg(&object)
            .status()
            .expect("gcc");
        assert!(status.success(), "gcc failed on {}", source.display());
        objects.push(object);
    }

    let archive = out.join("liblexbor_bare.a");
    let _ = std::fs::remove_file(&archive);
    let status = Command::new("ar")
        .arg("rcs")
        .arg(&archive)
        .args(&objects)
        .status()
        .expect("ar");
    assert!(status.success(), "ar failed");

    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=lexbor_bare");
    println!("cargo:rerun-if-changed=port");
    println!("cargo:rerun-if-changed={}", webp.join("src").display());
    println!("cargo:rerun-if-changed={}", vendor.join("lexbor/source").display());
}

fn collect(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, into);
        } else if path.extension().map(|e| e == "c").unwrap_or(false) {
            // The WARC reader reads files through stdio, which this program
            // does not have and a browser does not need.
            if path.to_string_lossy().contains("utils/warc.c") {
                continue;
            }
            into.push(path);
        }
    }
}

/// Copies the vendored litehtml into the build directory and applies every
/// patch in `vendor/patches/` to the copy. The copy is what compiles, so the
/// repository's vendored tree is never edited by a build.
fn prepare_litehtml(vendor: &Path, out: &Path) -> PathBuf {
    let from = vendor.join("litehtml");
    let to = out.join("litehtml");

    if to.exists() {
        std::fs::remove_dir_all(&to).unwrap();
    }
    copy_tree(&from, &to);

    let patches = vendor.join("patches");
    let mut names: Vec<PathBuf> = std::fs::read_dir(&patches)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().map(|e| e == "patch").unwrap_or(false))
        .collect();
    names.sort();

    for patch in &names {
        apply_patch(patch, &to);
    }

    to
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

fn collect_cpp(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_cpp(&path, into);
        } else if path.extension().map(|e| e == "cpp").unwrap_or(false) {
            // The charset prescan aborts by throwing, and this program never
            // hands litehtml a byte stream: Lexbor parses and the document is
            // built from its DOM. See vendor/patches/README.md.
            if path.file_name().map(|n| n == "encodings.cpp").unwrap_or(false) {
                continue;
            }
            into.push(path);
        }
    }
}

/// Applies one unified diff to the tree at `root`.
///
/// The patches are the record (vendor/patches/README.md says what each hunk does
/// and why), so this reads them rather than carrying a second copy of the edits
/// in code. It is a diff applier, not `patch`: a build step that needs a tool the
/// runner may not have is a build that fails for the wrong reason, and this one
/// failed that way once already.
fn apply_patch(patch: &Path, root: &Path) {
    let text = std::fs::read_to_string(patch).unwrap();
    let mut file: Option<PathBuf> = None;
    let mut hunks: Vec<(String, String)> = Vec::new();
    let mut before = String::new();
    let mut after = String::new();

    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("+++ ") {
            let name = rest.trim();
            let name = name.strip_prefix("b/").unwrap_or(name);
            file = Some(root.join(name));
        } else if line.starts_with("@@") {
            before.clear();
            after.clear();
        } else if let Some(rest) = line.strip_prefix('-') {
            if !line.starts_with("--- ") {
                before.push_str(rest);
                before.push('\n');
            }
        } else if let Some(rest) = line.strip_prefix('+') {
            after.push_str(rest);
            after.push('\n');
        } else if let Some(rest) = line.strip_prefix(' ') {
            before.push_str(rest);
            before.push('\n');
            after.push_str(rest);
            after.push('\n');
        } else if line.trim().is_empty() && !before.is_empty() {
            // The blank line a diff uses to separate a context line that is
            // itself blank from the header.
            before.push('\n');
            after.push('\n');
        }
    }

    hunks.push((before, after));

    let path = file.unwrap_or_else(|| panic!("{} names no file", patch.display()));
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} could not be read: {}", path.display(), error));
    let (before, after) = &hunks[0];
    let matches = source.matches(before.as_str()).count();
    assert!(
        matches == 1,
        "{} does not match exactly once in {} (found {})",
        patch.display(),
        path.display(),
        matches
    );
    std::fs::write(&path, source.replacen(before.as_str(), after, 1)).unwrap();
}
