//! The system layer against the host's C library.
//!
//! The shapes are different on purpose - a `Layout` in, a `NonNull` out, `None`
//! for failure - so what is compared here is behaviour, not signatures: the same
//! sequence of requests answered the same way. That is the part a program coming
//! from Linux would notice if it were wrong.

use core::alloc::Layout;
use ghimd_std::heap::Heap;
use std::ptr::NonNull;

/// A page source for the host: real memory, handed out in one piece, so the
/// allocator under test is the same code the system runs.
fn host_pages(bytes: usize) -> Option<*mut u8> {
    // A source with a limit, like any real machine: past it, the honest answer
    // is null, and that is the case the tests below need.
    if bytes > 1024 * 1024 {
        return None;
    }
    let mut block = vec![0u8; bytes].into_boxed_slice();
    let pointer = block.as_mut_ptr();
    std::mem::forget(block);
    Some(pointer)
}

/// A source that refuses everything: out of memory must be `None`, not a crash.
fn no_pages(_bytes: usize) -> Option<*mut u8> {
    None
}

extern "C" {
    fn malloc(size: usize) -> *mut std::ffi::c_void;
    fn free(pointer: *mut std::ffi::c_void);
    fn realloc(pointer: *mut std::ffi::c_void, size: usize) -> *mut std::ffi::c_void;
}

#[test]
fn a_zero_size_request_is_a_pointer_that_can_be_given_back() {
    // The C library's answer: malloc(0) is a unique pointer that can be freed.
    let host_a = unsafe { malloc(0) };
    let host_b = unsafe { malloc(0) };
    println!("glibc malloc(0) {:?} {:?}", host_a, host_b);
    assert!(!host_a.is_null() && !host_b.is_null() && host_a != host_b);
    unsafe {
        free(host_a);
        free(host_b);
        free(std::ptr::null_mut());
    }

    let mut heap = Heap::new(host_pages);
    let empty = Layout::new::<()>();
    let a = heap.allocate(empty).expect("a zero-size block");
    let b = heap.allocate(empty).expect("a second zero-size block");
    assert_ne!(a, b, "two zero-size blocks must be different pointers");
    unsafe {
        heap.deallocate(a, empty);
        heap.deallocate(b, empty);
    }
    assert_eq!(heap.live(), 0, "every byte handed out is back");
}

#[test]
fn growing_keeps_the_bytes() {
    let mut heap = Heap::new(host_pages);
    let small = Layout::from_size_align(32, 8).unwrap();
    let large = Layout::from_size_align(4096, 8).unwrap();
    let block = heap.allocate(small).expect("32 bytes");
    unsafe {
        for index in 0..32 {
            *block.as_ptr().add(index) = index as u8;
        }
        let bigger = heap.grow(block, small, large).expect("a grown block");
        for index in 0..32 {
            assert_eq!(*bigger.as_ptr().add(index), index as u8, "byte {}", index);
        }
        let smaller = heap.shrink(bigger, large, small).expect("a shrunk block");
        for index in 0..32 {
            assert_eq!(*smaller.as_ptr().add(index), index as u8, "byte {}", index);
        }
        heap.deallocate(smaller, small);
    }
    assert_eq!(heap.live(), 0);
}

#[test]
fn the_host_and_ours_agree_about_growing() {
    // The same grow through glibc: what it keeps, we keep.
    unsafe {
        let block = malloc(32) as *mut u8;
        assert!(!block.is_null());
        for index in 0..32 {
            *block.add(index) = index as u8;
        }
        let bigger = realloc(block as *mut std::ffi::c_void, 4096) as *mut u8;
        assert!(!bigger.is_null());
        for index in 0..32 {
            assert_eq!(*bigger.add(index), index as u8);
        }
        free(bigger as *mut std::ffi::c_void);
    }
}

#[test]
fn every_block_is_sixteen_aligned_and_no_two_overlap() {
    let mut heap = Heap::new(host_pages);
    let sizes = [1usize, 2, 7, 8, 15, 16, 17, 31, 32, 33, 100, 4096, 65535];
    let mut blocks = Vec::new();
    for size in sizes {
        let layout = Layout::from_size_align(size, 8).unwrap();
        let block = heap.allocate(layout).expect("a block");
        assert_eq!(block.as_ptr() as usize % 16, 0, "alignment of {} bytes", size);
        blocks.push((block, size));
    }
    for (index, (block, size)) in blocks.iter().enumerate() {
        for (other, other_size) in blocks.iter().skip(index + 1) {
            let a = block.as_ptr() as usize;
            let b = other.as_ptr() as usize;
            assert!(a + size <= b || b + other_size <= a, "two live blocks overlap");
        }
    }
    for (block, size) in blocks {
        unsafe { heap.deallocate(block, Layout::from_size_align(size, 8).unwrap()) };
    }
    assert_eq!(heap.live(), 0);
}

#[test]
fn an_alignment_the_heap_cannot_meet_is_refused() {
    let mut heap = Heap::new(host_pages);
    let wide = Layout::from_size_align(64, 64).unwrap();
    assert!(heap.allocate(wide).is_none(), "64-byte alignment is not answered by 16-byte blocks");
}

#[test]
fn memory_comes_back_and_the_heap_reuses_it() {
    let mut heap = Heap::new(host_pages);
    let layout = Layout::from_size_align(1000, 8).unwrap();
    let first = heap.allocate(layout).unwrap();
    unsafe {
        std::ptr::write_bytes(first.as_ptr(), 0xAB, 1000);
        heap.deallocate(first, layout);
    }
    let second = heap.allocate(layout).unwrap();
    assert_eq!(heap.mapped(), 64 * 1024, "one chunk for the first allocation and no more");
    unsafe { heap.deallocate(second, layout) };
}

#[test]
fn a_request_the_machine_cannot_satisfy_is_none() {
    let mut heap = Heap::new(no_pages);
    assert!(heap.allocate(Layout::from_size_align(64, 8).unwrap()).is_none());
    assert_eq!(heap.mapped(), 0);

    let mut heap = Heap::new(host_pages);
    let huge = Layout::from_size_align(8 * 1024 * 1024 * 1024, 8).unwrap();
    assert!(heap.allocate(huge).is_none(), "past what the source can give is None");
}

#[test]
fn a_thousand_allocations_settle() {
    // The loop a renderer runs: allocate, use, give back, not last-in-first-out.
    let mut heap = Heap::new(host_pages);
    let mut live: Vec<(NonNull<u8>, usize)> = Vec::new();
    let mut mapped_after_first_round = 0usize;
    for round in 0..100 {
        for slot in 0..10 {
            let size = 16 + (slot * 37 + round * 11) % 512;
            let layout = Layout::from_size_align(size, 8).unwrap();
            let block = heap.allocate(layout).expect("a block");
            unsafe { std::ptr::write_bytes(block.as_ptr(), round as u8, size) };
            live.push((block, size));
        }
        let mut index = 0;
        while index < live.len() {
            if index % 2 == 0 {
                let (block, size) = live.remove(index);
                unsafe { heap.deallocate(block, Layout::from_size_align(size, 8).unwrap()) };
            } else {
                index += 1;
            }
        }
        if round == 0 {
            mapped_after_first_round = heap.mapped();
        }
    }
    for (block, size) in live {
        unsafe { heap.deallocate(block, Layout::from_size_align(size, 8).unwrap()) };
    }
    println!(
        "mapped after the first round {} and after a hundred {}",
        mapped_after_first_round,
        heap.mapped()
    );
    assert_eq!(heap.live(), 0, "everything given back is accounted for");
    assert!(
        heap.mapped() <= mapped_after_first_round * 4,
        "the heap grew {} times over in a hundred rounds",
        heap.mapped() / mapped_after_first_round.max(1)
    );
}

#[test]
#[should_panic(expected = "given back twice")]
fn giving_a_block_back_twice_is_reported() {
    let mut heap = Heap::new(host_pages);
    let layout = Layout::from_size_align(64, 8).unwrap();
    let block = heap.allocate(layout).unwrap();
    unsafe {
        heap.deallocate(block, layout);
        heap.deallocate(block, layout);
    }
}
