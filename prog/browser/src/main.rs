//! The browser, as a program: an HTML page goes in, a tree comes out.
//!
//! This is the first thing stage 7 needs to be true before anything is drawn:
//! Lexbor - vendored at a commit, built freestanding with the host's gcc, given
//! Ghimd's own allocator - parses a real page and produces a DOM that can be
//! walked. The page is embedded in the image rather than fetched, because the
//! network is a separate problem and a parser proven against a string is
//! proven; the tree is printed to the serial log, because a number nobody can
//! read is not evidence.
//!
//! The allocator is the region the loader granted this program, reached
//! through the machine page - the same one the desktop uses, for the same
//! reason: a program does not own memory, it is given some.

#![no_std]
#![no_main]

use core::arch::asm;
use core::sync::atomic::{AtomicUsize, Ordering};

/// DEBUG_WRITE, number 60: pointer in rdi, length in rsi.
fn debug_write(text: &[u8]) {
    unsafe {
        asm!(
            "syscall",
            inout("rax") 60u64 => _,
            inout("rdi") text.as_ptr() as u64 => _,
            inout("rsi") text.len() as u64 => _,
            inout("rdx") 0u64 => _,
            out("rcx") _,
            out("r11") _,
            out("r8") _,
            out("r9") _,
            out("r10") _,
        );
    }
}

/// The C and C++ side prints through this, so a line from the port and a line
/// from Rust arrive in the log the same way.
#[no_mangle]
pub extern "C" fn ghimd_say(text: *const u8, length: usize) {
    // SAFETY: the caller hands a pointer to its own bytes and their length.
    debug_write(unsafe { core::slice::from_raw_parts(text, length) });
}

fn say(text: &str) {
    debug_write(text.as_bytes());
}

fn say_number(value: usize) {
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    let mut value = value;
    if value == 0 {
        debug_write(b"0");
        return;
    }
    while value > 0 {
        at -= 1;
        digits[at] = b'0' + (value % 10) as u8;
        value /= 10;
    }
    debug_write(&digits[at..]);
}

/// The region the loader granted this program, with a bump allocator over it.
/// Lexbor's port calls these two functions; nothing else in the program
/// allocates.
static mut ARENA_BASE: usize = 0;
static ARENA_BYTES: usize = 8 * 1024 * 1024;
static ARENA_USED: AtomicUsize = AtomicUsize::new(0);

/// The bump pointer, 16-byte aligned, or null when the region is full.
///
/// # Safety
/// Called from C through Lexbor's memory port, after `_start` has set the base.
#[no_mangle]
pub unsafe extern "C" fn ghimd_alloc(size: usize) -> *mut u8 {
    let start = ARENA_USED.load(Ordering::Relaxed);
    let aligned = (start + 15) & !15;
    let end = match aligned.checked_add(size) {
        Some(end) => end,
        None => return core::ptr::null_mut(),
    };
    if end > ARENA_BYTES {
        return core::ptr::null_mut();
    }
    ARENA_USED.store(end, Ordering::Relaxed);
    (ARENA_BASE + aligned) as *mut u8
}

/// How much of the region the parse used. Printed, because the first thing a
/// parser on a machine with 8 MiB says is whether it fits.
#[no_mangle]
pub extern "C" fn ghimd_used() -> usize {
    ARENA_USED.load(Ordering::Relaxed)
}

type Document = *mut core::ffi::c_void;
type Out = extern "C" fn(*const u8, usize);

extern "C" {
    fn ghimd_parse_html(html: *const u8, length: usize) -> Document;
    fn ghimd_dump_dom(root: *mut core::ffi::c_void, out: Out, count: *mut usize);
    /// The document's node, reached through Lexbor's own header in the port.
    fn ghimd_document_root(document: Document) -> *mut core::ffi::c_void;
    /// C++ on the target: a string, a shared pointer and a litehtml colour.
    fn ghimd_cxx_smoke();

}

/// One line of the dump, assembled before it is written.
///
/// The walk hands over a piece at a time - an indent, a node type, a tag, a
/// quote - and each write to the kernel's log arrives with its own prefix, so a
/// dump written piece by piece reads as one fragment per line and no tree at
/// all. The line is built here and written at its newline.
const LINE_BYTES: usize = 192;
static mut LINE: [u8; LINE_BYTES] = [0; LINE_BYTES];
static mut LINE_AT: usize = 0;

/// What the C walk calls for every piece of text it prints.
extern "C" fn emit(text: *const u8, length: usize) {
    // SAFETY: the walk hands back a pointer into its own storage and a length,
    // and this only reads those bytes; the line buffer is this program's own.
    let bytes = unsafe { core::slice::from_raw_parts(text, length) };
    for byte in bytes {
        unsafe {
            if *byte == b'\n' || LINE_AT == LINE_BYTES {
                debug_write(&LINE[..LINE_AT]);
                LINE_AT = 0;
                if *byte == b'\n' {
                    continue;
                }
            }
            LINE[LINE_AT] = *byte;
            LINE_AT += 1;
        }
    }
}

/// A page with the things a parser has to get right: a doctype, an implied
/// <html>/<head>/<body>, an unclosed <p>, an entity, a table, and an attribute
/// with a quoted value. If any of that comes out wrong, the dump says so.
const PAGE: &[u8] = b"<!DOCTYPE html>
<html lang=\"ar\"><head><title>Ghimd</title><meta charset=\"utf-8\"></head>
<body><h1 class=\"title\">Ghimd &amp; Lubb</h1>
<p>first<p>second
<table><tr><td>1<td>2</table>
<ul><li>one<li>two</ul>
</body></html>";

/// The counters page: the loader publishes the arena's address here.
fn arena_base() -> usize {
    const PAGE_AT: usize = 0x0000_0000_7000_0000;
    // SAFETY: the loader maps the machine page read-only before entering this
    // image, and a volatile read is how a value another agent writes is read.
    unsafe { core::ptr::read_volatile((PAGE_AT + abi::machine::ARENA * 8) as *const u64) as usize }
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    unsafe {
        ARENA_BASE = arena_base();
    }
    say("browser: arena at ");
    say_number(unsafe { ARENA_BASE });
    say(", ");
    say_number(ARENA_BYTES);
    say(" bytes\n");

    let document = unsafe { ghimd_parse_html(PAGE.as_ptr(), PAGE.len()) };
    if document.is_null() {
        say("browser: DEFECT, the parser returned no document\n");
        exit();
    }

    let root = unsafe { ghimd_document_root(document) };
    let mut count = 0usize;
    say("browser: the tree\n");
    unsafe { ghimd_dump_dom(root, emit, &mut count) };
    say("browser: nodes ");
    say_number(count);
    say(", bytes ");
    say_number(ghimd_used());
    say("\n");
    unsafe { ghimd_cxx_smoke() };
    say("browser: the parse is up\n");
    exit()
}

fn exit() -> ! {
    unsafe {
        asm!("syscall", in("rax") 0u64, in("rdi") 1u64, out("rcx") _, out("r11") _);
        asm!("ud2", options(noreturn));
    }
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    say("browser: DEFECT, panic\n");
    exit()
}
