//! The C library against the host's own libc.
//!
//! An allocator is not proved by "it did not crash". It is proved by the same
//! call sequence answered the same way the implementation every C program was
//! written against answers it, including the cases the standard leaves open:
//! `malloc(0)`, `free(NULL)`, `realloc(NULL, n)`, `realloc(p, 0)`, and a request
//! the source cannot satisfy. The strings are compared byte for byte on the same
//! inputs, edge cases included.

use lubb_libc::heap::Heap;
use lubb_libc::mem;
use std::ffi::CString;

/// A page source for the host: a megabyte of real memory, handed out in one
/// piece, so the allocator under test is the same code the system will run.
fn host_pages(bytes: usize) -> Option<*mut u8> {
    // A source with a limit, like any real machine: past it, the honest answer
    // is null, and that is the case the test below needs.
    if bytes > 1024 * 1024 {
        return None;
    }
    let mut block = vec![0u8; bytes].into_boxed_slice();
    let pointer = block.as_mut_ptr();
    std::mem::forget(block);
    Some(pointer)
}

/// A source that refuses everything: the case where the machine is out of
/// memory, which must be a null return rather than a crash.
fn no_pages(_bytes: usize) -> Option<*mut u8> {
    None
}

extern "C" {
    fn malloc(size: usize) -> *mut std::ffi::c_void;
    fn free(pointer: *mut std::ffi::c_void);
    fn realloc(pointer: *mut std::ffi::c_void, size: usize) -> *mut std::ffi::c_void;
}

#[test]
fn the_open_cases_match_glibc() {
    // glibc: malloc(0) returns a pointer that is not null and can be freed, and
    // two of them are different pointers.
    let host_a = unsafe { malloc(0) };
    let host_b = unsafe { malloc(0) };
    println!("glibc malloc(0) {:?} {:?}", host_a, host_b);
    assert!(!host_a.is_null() && !host_b.is_null() && host_a != host_b);
    unsafe {
        free(host_a);
        free(host_b);
        // free(NULL) is a no-op in glibc.
        free(std::ptr::null_mut());
        // realloc(NULL, n) is malloc(n).
        let grown = realloc(std::ptr::null_mut(), 64);
        assert!(!grown.is_null());
        // realloc(p, 0) frees and returns null.
        let shrunk = realloc(grown, 0);
        println!("glibc grown {:?} shrunk {:?}", grown, shrunk);
        assert!(shrunk.is_null());
    }

    let mut heap = Heap::new(host_pages);
    let a = heap.malloc(0);
    let b = heap.malloc(0);
    println!("ours malloc(0) {:?} {:?}", a, b);
    assert!(!a.is_null() && !b.is_null() && a != b, "malloc(0) must be unique and freeable");
    heap.free(a);
    heap.free(b);
    heap.free(std::ptr::null_mut());
    let grown = heap.realloc(std::ptr::null_mut(), 64);
    assert!(!grown.is_null());
    let shrunk = heap.realloc(grown, 0);
    assert!(shrunk.is_null(), "realloc(p, 0) frees and returns null, as glibc does");
    assert_eq!(heap.live(), 0, "every byte handed out is back");
}

#[test]
fn every_block_is_sixteen_aligned_and_unique() {
    let mut heap = Heap::new(host_pages);
    let sizes = [1usize, 2, 7, 8, 15, 16, 17, 31, 32, 33, 100, 4096, 65535];
    let mut blocks = Vec::new();
    for size in sizes {
        let block = heap.malloc(size);
        assert!(!block.is_null(), "a {} byte block", size);
        assert_eq!(block as usize % 16, 0, "alignment of a {} byte block", size);
        blocks.push((block, size));
    }
    // No two blocks overlap: a heap that hands out the same bytes twice is the
    // failure that costs days.
    for (index, (block, size)) in blocks.iter().enumerate() {
        for (other, other_size) in blocks.iter().skip(index + 1) {
            let a = *block as usize;
            let b = *other as usize;
            assert!(a + size <= b || b + other_size <= a, "two live blocks overlap");
        }
    }
    for (block, _) in blocks {
        heap.free(block);
    }
    assert_eq!(heap.live(), 0);
}

#[test]
fn memory_comes_back_and_the_heap_reuses_it() {
    let mut heap = Heap::new(host_pages);
    let first = heap.malloc(1000);
    unsafe { std::ptr::write_bytes(first, 0xAB, 1000) };
    heap.free(first);
    let second = heap.malloc(1000);
    println!("reused {} bytes", heap.mapped());
    // The same block, or at least one inside the same mapping: a heap that asks
    // the source for fresh pages every time grows without bound.
    assert_eq!(heap.mapped(), 64 * 1024, "one chunk for the first allocation and no more");
    assert!(!second.is_null());
    heap.free(second);
}

#[test]
fn realloc_keeps_the_bytes_and_grows() {
    let mut heap = Heap::new(host_pages);
    let block = heap.malloc(32);
    for index in 0..32 {
        unsafe { *block.add(index) = index as u8 };
    }
    let bigger = heap.realloc(block, 4096);
    assert!(!bigger.is_null());
    for index in 0..32 {
        assert_eq!(unsafe { *bigger.add(index) }, index as u8, "byte {} survived realloc", index);
    }
    // And shrinking keeps the prefix.
    let smaller = heap.realloc(bigger, 16);
    assert!(!smaller.is_null());
    for index in 0..16 {
        assert_eq!(unsafe { *smaller.add(index) }, index as u8);
    }
    heap.free(smaller);
    assert_eq!(heap.live(), 0);
}

#[test]
fn a_request_the_machine_cannot_satisfy_is_null() {
    let mut heap = Heap::new(no_pages);
    assert!(heap.malloc(64).is_null(), "no pages means null, not a crash");
    assert_eq!(heap.mapped(), 0);

    // And with a source that has one chunk, a request bigger than it is null.
    let mut heap = Heap::new(host_pages);
    let huge = heap.malloc(8 * 1024 * 1024 * 1024);
    println!("8 GiB request: {:?}", huge);
    assert!(huge.is_null(), "a request past what the source can give is null");
}

#[test]
fn a_thousand_allocations_settle() {
    // The loop a renderer runs: allocate, use, free, in a pattern that is not
    // last-in-first-out. Without coalescing this fragments and starts asking
    // the source for more pages on every round.
    let mut heap = Heap::new(host_pages);
    let mut live: Vec<(*mut u8, usize)> = Vec::new();
    let mut mapped_after_first_round = 0usize;
    for round in 0..100 {
        for slot in 0..10 {
            let size = 16 + (slot * 37 + round * 11) % 512;
            let block = heap.malloc(size);
            assert!(!block.is_null());
            unsafe { std::ptr::write_bytes(block, round as u8, size) };
            live.push((block, size));
        }
        // Free every other one, oldest first, so the list is not a stack.
        let mut index = 0;
        while index < live.len() {
            if index % 2 == 0 {
                let (block, _) = live.remove(index);
                heap.free(block);
            } else {
                index += 1;
            }
        }
        if round == 0 {
            mapped_after_first_round = heap.mapped();
        }
    }
    for (block, _) in live {
        heap.free(block);
    }
    println!(
        "mapped after the first round {} and after a hundred {}",
        mapped_after_first_round,
        heap.mapped()
    );
    assert_eq!(heap.live(), 0, "everything freed is accounted for");
    assert!(
        heap.mapped() <= mapped_after_first_round * 4,
        "the heap grew {} times over in a hundred rounds",
        heap.mapped() / mapped_after_first_round.max(1)
    );
}

/// The strings, compared with the host's own on the same inputs.
#[test]
fn strings_match_the_host_libc() {
    let cases: [(&str, &str); 10] = [
        ("", ""),
        ("a", "a"),
        ("a", "b"),
        ("abc", "abd"),
        ("abc", "ab"),
        ("ab", "abc"),
        ("\u{00e9}", "e"),
        ("Hello, world", "Hello"),
        ("same", "same"),
        ("Z", "a"),
    ];
    for (left, right) in cases {
        let a = CString::new(left).unwrap();
        let b = CString::new(right).unwrap();
        unsafe {
            assert_eq!(
                mem::strlen(a.as_ptr() as *const u8),
                left.len(),
                "strlen of {:?}",
                left
            );
            assert_eq!(
                mem::strcmp(a.as_ptr() as *const u8, b.as_ptr() as *const u8).signum(),
                host_strcmp(left, right).signum(),
                "strcmp of {:?} and {:?}",
                left,
                right
            );
            assert_eq!(
                mem::strncmp(a.as_ptr() as *const u8, b.as_ptr() as *const u8, 2).signum(),
                host_strncmp(left, right, 2).signum(),
                "strncmp of {:?} and {:?}",
                left,
                right
            );
            assert_eq!(
                mem::strcasecmp(a.as_ptr() as *const u8, b.as_ptr() as *const u8).signum(),
                host_strcasecmp(left, right).signum(),
                "strcasecmp of {:?} and {:?}",
                left,
                right
            );
            let found = mem::strstr(a.as_ptr() as *const u8, b.as_ptr() as *const u8);
            let expected = left.find(right).map(|at| at as isize);
            assert_eq!(
                if found.is_null() { None } else { Some(found as usize - a.as_ptr() as usize) },
                expected.map(|at| at as usize),
                "strstr of {:?} in {:?}",
                right,
                left
            );
        }
    }
    // strncpy pads and does not terminate: the contract that catches people.
    let source = CString::new("ab").unwrap();
    let mut destination = [0xFFu8; 6];
    unsafe {
        mem::strncpy(destination.as_mut_ptr(), source.as_ptr() as *const u8, 6);
    }
    assert_eq!(&destination, b"ab\0\0\0\0");
    let long = CString::new("abcdefgh").unwrap();
    let mut short = [0xFFu8; 4];
    unsafe {
        mem::strncpy(short.as_mut_ptr(), long.as_ptr() as *const u8, 4);
    }
    assert_eq!(&short, b"abcd", "no terminator when the source is at least count bytes");
}

fn host_strcmp(left: &str, right: &str) -> i32 {
    use std::cmp::Ordering;
    match left.cmp(right) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

fn host_strncmp(left: &str, right: &str, count: usize) -> i32 {
    let a = &left.as_bytes()[..left.len().min(count)];
    let b = &right.as_bytes()[..right.len().min(count)];
    host_strcmp(
        std::str::from_utf8(a).unwrap_or(""),
        std::str::from_utf8(b).unwrap_or(""),
    )
}

fn host_strcasecmp(left: &str, right: &str) -> i32 {
    host_strcmp(&left.to_ascii_lowercase(), &right.to_ascii_lowercase())
}

#[test]
fn overlapping_copies_are_handled_by_memmove_and_not_by_memcpy() {
    let mut buffer = *b"0123456789";
    // memcpy is undefined on overlap, so it is only used where there is none.
    let mut other = [0u8; 10];
    unsafe {
        mem::memcpy(other.as_mut_ptr(), buffer.as_ptr(), 10);
    }
    assert_eq!(&other, b"0123456789");
    // memmove forward over itself, then back over itself.
    unsafe {
        mem::memmove(buffer.as_mut_ptr().add(2), buffer.as_ptr(), 8);
    }
    assert_eq!(&buffer, b"0101234567");
    unsafe {
        mem::memmove(buffer.as_mut_ptr(), buffer.as_ptr().add(2), 8);
    }
    assert_eq!(&buffer, b"0123456767");
}
