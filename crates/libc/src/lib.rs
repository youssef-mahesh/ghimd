//! The C library a foreign program links: the heap, and the string and memory
//! functions.
//!
//! This is one crate on purpose. The browser is a C program that calls a C
//! library; the allocator it allocates from and the strings it compares are the
//! same library, and splitting them now would only mean joining them later.
//!
//! Nothing here talks to the kernel directly. The heap asks a page source for
//! memory, and which source it is - a mapping syscall in the system, a plain
//! allocation in a host test - is the caller's decision. That is what makes the
//! same code testable against the host's own libc, which is the only check that
//! means anything for an allocator: the same call sequence, the same answers.
//!
//! Sources: the semantics are C's (ISO/IEC 9899, the string and memory
//! functions, and `malloc`, `calloc`, `realloc` and `free`), and where C leaves
//! a case to the implementation - `malloc(0)`, `realloc(p, 0)`, `free(NULL)` -
//! the behaviour chosen is the one glibc has, because a program written on Linux
//! and a program written here should not disagree about what happened.

#![cfg_attr(not(test), no_std)]

pub mod heap;
pub mod mem;
#[cfg(not(test))]
pub mod system;
