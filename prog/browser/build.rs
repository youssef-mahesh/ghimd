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
