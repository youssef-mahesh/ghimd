//! The string and memory functions of the C library.
//!
//! These are the functions a C program calls without thinking about them, and
//! the reason they are worth writing rather than stubbing is that their edge
//! cases are where C programs break: `memcpy` with overlapping regions is
//! undefined and `memmove` is the one that is not; `strncpy` pads with zeroes
//! and does not terminate when the source is longer than the count; `strcmp`
//! compares as unsigned bytes, not as characters.
//!
//! Sources: ISO/IEC 9899 section 7.21 (string handling) and 7.24 (string and
//! memory utilities) for each contract, and the host's own libc as the oracle in
//! the tests: the same call, the same bytes back.
//!
//! The C symbol names are not exported yet, on purpose. Nothing links against
//! this as a C library today, and a test binary that defines `strlen` of its own
//! is a test binary where the host's own code may call ours - which measures the
//! wrong thing. The exports go on when the first C program links this, and that
//! is one attribute per function, added in the commit that proves a C program
//! can call them.

use core::ptr;

/// `memcpy`. The regions must not overlap; `memmove` is the one for that.
///
/// # Safety
/// Both pointers must be valid for `count` bytes and must not overlap.
pub unsafe extern "C" fn memcpy(destination: *mut u8, source: *const u8, count: usize) -> *mut u8 {
    // A byte loop is what a small implementation does; the compiler recognises
    // this shape and emits the wide moves, and the test compares it with the
    // host's on the same bytes.
    let mut index = 0;
    while index < count {
        ptr::write(destination.add(index), ptr::read(source.add(index)));
        index += 1;
    }
    destination
}

/// `memmove`: like `memcpy`, but the regions may overlap.
///
/// # Safety
/// Both pointers must be valid for `count` bytes.
pub unsafe extern "C" fn memmove(destination: *mut u8, source: *const u8, count: usize) -> *mut u8 {
    if (destination as usize) < (source as usize) {
        let mut index = 0;
        while index < count {
            ptr::write(destination.add(index), ptr::read(source.add(index)));
            index += 1;
        }
    } else if destination as usize > source as usize {
        // Backwards, so a copy that walks forward over itself cannot smear the
        // bytes it has not read yet.
        let mut index = count;
        while index > 0 {
            index -= 1;
            ptr::write(destination.add(index), ptr::read(source.add(index)));
        }
    }
    destination
}

/// `memset`.
///
/// # Safety
/// The pointer must be valid for `count` bytes.
pub unsafe extern "C" fn memset(destination: *mut u8, value: i32, count: usize) -> *mut u8 {
    let byte = value as u8;
    let mut index = 0;
    while index < count {
        ptr::write(destination.add(index), byte);
        index += 1;
    }
    destination
}

/// `memcmp`: the difference of the first unequal pair, as unsigned bytes.
///
/// # Safety
/// Both pointers must be valid for `count` bytes.
pub unsafe extern "C" fn memcmp(first: *const u8, second: *const u8, count: usize) -> i32 {
    let mut index = 0;
    while index < count {
        let a = ptr::read(first.add(index));
        let b = ptr::read(second.add(index));
        if a != b {
            return a as i32 - b as i32;
        }
        index += 1;
    }
    0
}

/// `strlen`: the bytes before the terminating zero.
///
/// # Safety
/// The pointer must name a zero-terminated string.
pub unsafe extern "C" fn strlen(text: *const u8) -> usize {
    let mut length = 0;
    while ptr::read(text.add(length)) != 0 {
        length += 1;
    }
    length
}

/// `strcmp`: the difference of the first unequal pair as unsigned bytes.
///
/// # Safety
/// Both pointers must name zero-terminated strings.
pub unsafe extern "C" fn strcmp(first: *const u8, second: *const u8) -> i32 {
    let mut index = 0;
    loop {
        let a = ptr::read(first.add(index));
        let b = ptr::read(second.add(index));
        if a != b || a == 0 {
            return a as i32 - b as i32;
        }
        index += 1;
    }
}

/// `strncmp`: `strcmp` over at most `count` bytes.
///
/// # Safety
/// Both pointers must name zero-terminated strings, or be valid for `count`
/// bytes.
pub unsafe extern "C" fn strncmp(first: *const u8, second: *const u8, count: usize) -> i32 {
    let mut index = 0;
    while index < count {
        let a = ptr::read(first.add(index));
        let b = ptr::read(second.add(index));
        if a != b || a == 0 {
            return a as i32 - b as i32;
        }
        index += 1;
    }
    0
}

/// `strcpy`, including the terminating zero.
///
/// # Safety
/// The destination must hold the source and its terminator, and they must not
/// overlap.
pub unsafe extern "C" fn strcpy(destination: *mut u8, source: *const u8) -> *mut u8 {
    let mut index = 0;
    loop {
        let byte = ptr::read(source.add(index));
        ptr::write(destination.add(index), byte);
        if byte == 0 {
            return destination;
        }
        index += 1;
    }
}

/// `strncpy`: exactly `count` bytes are written, zero-padded, and the result is
/// not terminated when the source is at least `count` bytes long. That is the
/// contract, and it is the reason `strncpy` is the function that fills a buffer
/// without a terminator.
///
/// # Safety
/// The destination must be valid for `count` bytes.
pub unsafe extern "C" fn strncpy(destination: *mut u8, source: *const u8, count: usize) -> *mut u8 {
    let mut index = 0;
    while index < count {
        let byte = ptr::read(source.add(index));
        ptr::write(destination.add(index), byte);
        if byte == 0 {
            // Pad the rest with zeroes.
            index += 1;
            while index < count {
                ptr::write(destination.add(index), 0);
                index += 1;
            }
            return destination;
        }
        index += 1;
    }
    destination
}

/// `strcat`: the source appended at the destination's terminator.
///
/// # Safety
/// The destination must hold both strings and they must not overlap.
pub unsafe extern "C" fn strcat(destination: *mut u8, source: *const u8) -> *mut u8 {
    let mut at = strlen(destination);
    let mut index = 0;
    loop {
        let byte = ptr::read(source.add(index));
        ptr::write(destination.add(at), byte);
        if byte == 0 {
            return destination;
        }
        at += 1;
        index += 1;
    }
}

/// `strchr`: the first `byte`, or the terminator when `byte` is zero.
///
/// # Safety
/// The pointer must name a zero-terminated string.
pub unsafe extern "C" fn strchr(text: *const u8, byte: i32) -> *mut u8 {
    let wanted = byte as u8;
    let mut index = 0;
    loop {
        let found = ptr::read(text.add(index));
        if found == wanted {
            return text.add(index) as *mut u8;
        }
        if found == 0 {
            return ptr::null_mut();
        }
        index += 1;
    }
}

/// `strchrnul`: like `strchr`, but the terminator's address when the byte is
/// not there, which is what a parser wants.
///
/// # Safety
/// The pointer must name a zero-terminated string.
pub unsafe extern "C" fn strchrnul(text: *const u8, byte: i32) -> *mut u8 {
    let wanted = byte as u8;
    let mut index = 0;
    loop {
        let found = ptr::read(text.add(index));
        if found == wanted || found == 0 {
            return text.add(index) as *mut u8;
        }
        index += 1;
    }
}

/// `strrchr`: the last `byte`.
///
/// # Safety
/// The pointer must name a zero-terminated string.
pub unsafe extern "C" fn strrchr(text: *const u8, byte: i32) -> *mut u8 {
    let wanted = byte as u8;
    let mut last = ptr::null_mut();
    let mut index = 0;
    loop {
        let found = ptr::read(text.add(index));
        if found == wanted {
            last = text.add(index) as *mut u8;
        }
        if found == 0 {
            return last;
        }
        index += 1;
    }
}

/// `strstr`: the first occurrence of `needle`, or null. An empty needle is the
/// haystack, as the standard says.
///
/// # Safety
/// Both pointers must name zero-terminated strings.
pub unsafe extern "C" fn strstr(haystack: *const u8, needle: *const u8) -> *mut u8 {
    let length = strlen(needle);
    if length == 0 {
        return haystack as *mut u8;
    }
    let mut index = 0;
    loop {
        let at = ptr::read(haystack.add(index));
        if at == 0 {
            return ptr::null_mut();
        }
        if at == ptr::read(needle) && strncmp(haystack.add(index), needle, length) == 0 {
            return haystack.add(index) as *mut u8;
        }
        index += 1;
    }
}

/// `strspn`: how many bytes at the start are all in `accept`.
///
/// # Safety
/// Both pointers must name zero-terminated strings.
pub unsafe extern "C" fn strspn(text: *const u8, accept: *const u8) -> usize {
    let mut index = 0;
    loop {
        let byte = ptr::read(text.add(index));
        if byte == 0 || strchr(accept, byte as i32).is_null() {
            return index;
        }
        index += 1;
    }
}

/// `strcspn`: how many bytes at the start are all outside `reject`.
///
/// # Safety
/// Both pointers must name zero-terminated strings.
pub unsafe extern "C" fn strcspn(text: *const u8, reject: *const u8) -> usize {
    let mut index = 0;
    loop {
        let byte = ptr::read(text.add(index));
        if byte == 0 || !strchr(reject, byte as i32).is_null() {
            return index;
        }
        index += 1;
    }
}

/// `strpbrk`: the first byte of `text` that is in `accept`.
///
/// # Safety
/// Both pointers must name zero-terminated strings.
pub unsafe extern "C" fn strpbrk(text: *const u8, accept: *const u8) -> *mut u8 {
    let mut index = 0;
    loop {
        let byte = ptr::read(text.add(index));
        if byte == 0 {
            return ptr::null_mut();
        }
        if !strchr(accept, byte as i32).is_null() {
            return text.add(index) as *mut u8;
        }
        index += 1;
    }
}

/// The lower-case form of an ASCII byte, and the byte itself otherwise. The
/// comparison functions are defined on the ASCII letters only, which is what
/// glibc does in the C locale.
fn lower(byte: u8) -> u8 {
    if byte >= b'A' && byte <= b'Z' {
        byte + 32
    } else {
        byte
    }
}

/// `strcasecmp`: `strcmp` with ASCII case folded.
///
/// # Safety
/// Both pointers must name zero-terminated strings.
pub unsafe extern "C" fn strcasecmp(first: *const u8, second: *const u8) -> i32 {
    let mut index = 0;
    loop {
        let a = lower(ptr::read(first.add(index)));
        let b = lower(ptr::read(second.add(index)));
        if a != b || a == 0 {
            return a as i32 - b as i32;
        }
        index += 1;
    }
}

/// `strncasecmp`: `strcasecmp` over at most `count` bytes.
///
/// # Safety
/// Both pointers must be valid for `count` bytes.
pub unsafe extern "C" fn strncasecmp(first: *const u8, second: *const u8, count: usize) -> i32 {
    let mut index = 0;
    while index < count {
        let a = lower(ptr::read(first.add(index)));
        let b = lower(ptr::read(second.add(index)));
        if a != b || a == 0 {
            return a as i32 - b as i32;
        }
        index += 1;
    }
    0
}

/// `strcasestr`: `strstr` with ASCII case folded.
///
/// # Safety
/// Both pointers must name zero-terminated strings.
pub unsafe extern "C" fn strcasestr(haystack: *const u8, needle: *const u8) -> *mut u8 {
    let length = strlen(needle);
    if length == 0 {
        return haystack as *mut u8;
    }
    let mut index = 0;
    loop {
        if ptr::read(haystack.add(index)) == 0 {
            return ptr::null_mut();
        }
        if strncasecmp(haystack.add(index), needle, length) == 0 {
            return haystack.add(index) as *mut u8;
        }
        index += 1;
    }
}
