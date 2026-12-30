//! The system layer a program links: its heap today, its files, clock and output
//! as they are built.
//!
//! This is Rust, not a C library in Rust's clothes. There are no C symbol names
//! here and no glibc signatures: memory is described by layouts and slices,
//! failures by `Option` and `Result`, and the idioms are the language's own. The
//! C library is not the model - it is the reference the tests compare against,
//! because a program that came from Linux and a program written here should not
//! disagree about what a heap does.
//!
//! The string functions that a C library carries are absent on purpose. `str`
//! and the slice methods already are those functions, and a system written in
//! Rust that re-implements `strcmp` over raw pointers would be carrying a C
//! library's shape for no reason but habit. What is here is the part Rust does
//! not give a program: a heap over the kernel's pages, and the syscalls under it.

#![cfg_attr(not(test), no_std)]

pub mod fs;
pub mod heap;
pub mod io;
// The system heap and its global allocator exist only in the system: a host
// test that linked them would be a host test whose own allocations went to
// syscall 37, which is not a syscall on the host.
#[cfg(all(not(test), target_os = "none"))]
pub mod system;
