//! The heap: `malloc`, `calloc`, `realloc` and `free` over pages the caller
//! supplies.
//!
//! A block is a size word, then padding to sixteen bytes, then the payload:
//!
//! ```text
//! +--------+--------+-----------------------+
//! | size   | pad    | payload ...           |
//! +--------+--------+-----------------------+
//!   8 bytes  8 bytes  size bytes, 16-aligned
//! ```
//!
//! The low bit of the size word is the free flag, because every block size is a
//! multiple of sixteen and so the low four bits are always zero.
//!
//! Free blocks live in one list kept in address order, which is what makes
//! coalescing cheap: a block can only merge with the free block immediately
//! before it and the one immediately after it, and in an address-ordered list
//! those are the list neighbours. Without coalescing, an alloc/free loop of the
//! kind a renderer runs fragments a heap into uselessness within seconds; with
//! it, the same loop settles into a steady state.
//!
//! Sources: the semantics are C's (ISO/IEC 9899 7.20.3), and the choices where C
//! leaves room are glibc's, because a program written against Linux and a
//! program written here should not disagree about what happened. The
//! address-ordered free list with boundary coalescing is the scheme Knuth
//! describes (The Art of Computer Programming, volume 1, section 2.5, "The
//! boundary tag system"), which is also what most small C libraries do.

use core::ptr;

/// Every payload starts on a sixteen-byte boundary: it is what the x86-64 ABI
/// wants for a `long double` or a SIMD value inside a struct, and it is what
/// glibc returns.
pub const ALIGN: usize = 16;

/// The size word and the padding that keeps the payload aligned.
const HEADER: usize = 16;
/// A block too small to hold a header and a payload is not a block.
const MIN_BLOCK: usize = HEADER + ALIGN;
/// How much the heap asks for when it has to grow.
const CHUNK: usize = 64 * 1024;

/// Where the heap gets memory: one call, at least `bytes`, sixteen-byte aligned.
/// `None` when the source cannot supply that much.
pub type PageSource = fn(usize) -> Option<*mut u8>;

/// A heap. One per process: the pages behind it belong to the process that
/// asked for them, so a program that corrupts its own heap corrupts nothing but
/// itself.
pub struct Heap {
    source: PageSource,
    /// The first free block, in address order.
    free: *mut u8,
    /// What the source has given us, and what of it is handed out. Counters,
    /// not policy: they are what a test can assert about growth.
    mapped: usize,
    live: usize,
}

fn size_of(block: *const u8) -> usize {
    // SAFETY: every block starts with its size word.
    unsafe { (ptr::read_unaligned(block as *const usize)) & !0xf }
}

fn is_free(block: *const u8) -> bool {
    // SAFETY: as above.
    unsafe { ptr::read_unaligned(block as *const usize) & 1 == 1 }
}

fn set_size(block: *mut u8, size: usize, free: bool) {
    let word = size | if free { 1 } else { 0 };
    // SAFETY: as above.
    unsafe { ptr::write_unaligned(block as *mut usize, word) }
}

fn next_free(block: *const u8) -> *mut u8 {
    // SAFETY: a free block keeps the list pointers in the start of its payload.
    unsafe { ptr::read_unaligned(block.add(HEADER) as *const *mut u8) }
}

fn set_next_free(block: *mut u8, next: *mut u8) {
    // SAFETY: as above.
    unsafe { ptr::write_unaligned(block.add(HEADER) as *mut *mut u8, next) }
}

/// The payload size a request needs, in bytes of block.
fn block_for(size: usize) -> usize {
    let wanted = size.max(1);
    let rounded = (wanted + ALIGN - 1) & !(ALIGN - 1);
    (HEADER + rounded).max(MIN_BLOCK)
}

impl Heap {
    /// A heap over a page source, empty until the first allocation.
    pub const fn new(source: PageSource) -> Heap {
        Heap {
            source,
            free: ptr::null_mut(),
            mapped: 0,
            live: 0,
        }
    }

    pub fn mapped(&self) -> usize {
        self.mapped
    }

    pub fn live(&self) -> usize {
        self.live
    }

    /// Puts a run of memory on the free list, merging it with any free block it
    /// touches. Used for fresh pages and for a block that has just been freed.
    fn insert(&mut self, block: *mut u8) {
        let size = size_of(block);
        set_size(block, size, true);
        // Address order: walk to the last block below this one.
        let mut previous: *mut u8 = ptr::null_mut();
        let mut current = self.free;
        while !current.is_null() && current < block {
            previous = current;
            current = next_free(current);
        }
        // Merge with the block before, when it ends exactly where this begins.
        let mut start = block;
        if !previous.is_null() && unsafe { previous.add(size_of(previous)) } == block {
            let merged = size_of(previous) + size;
            set_size(previous, merged, true);
            start = previous;
        } else {
            set_next_free(block, current);
            if previous.is_null() {
                self.free = block;
            } else {
                set_next_free(previous, block);
            }
        }
        // Merge with the block after, when this one ends exactly where it begins.
        let after = next_free(start);
        if !after.is_null() && unsafe { start.add(size_of(start)) } == after {
            set_size(start, size_of(start) + size_of(after), true);
            set_next_free(start, next_free(after));
        }
    }

    /// Takes a block off the free list.
    fn remove(&mut self, block: *mut u8) {
        let mut previous: *mut u8 = ptr::null_mut();
        let mut current = self.free;
        while !current.is_null() && current != block {
            previous = current;
            current = next_free(current);
        }
        if current.is_null() {
            return;
        }
        let next = next_free(current);
        if previous.is_null() {
            self.free = next;
        } else {
            set_next_free(previous, next);
        }
    }

    /// A block of at least `want` bytes, taken from the free list or from fresh
    /// pages. Null when the source cannot supply the pages.
    fn take(&mut self, want: usize) -> *mut u8 {
        let mut previous: *mut u8 = ptr::null_mut();
        let mut current = self.free;
        while !current.is_null() {
            if size_of(current) >= want {
                break;
            }
            previous = current;
            current = next_free(current);
        }
        if current.is_null() {
            // Nothing fits: ask for pages, put them on the list, try once more.
            let bytes = want.max(CHUNK);
            let fresh = match (self.source)(bytes) {
                Some(fresh) => fresh,
                None => return ptr::null_mut(),
            };
            if fresh as usize % ALIGN != 0 {
                // A source that hands back a misaligned block would put every
                // payload after it off its boundary, so it is refused rather
                // than quietly used.
                return ptr::null_mut();
            }
            self.mapped += bytes;
            // SAFETY: the source promised `bytes` we own.
            unsafe { ptr::write_bytes(fresh, 0, 1) };
            set_size(fresh, bytes, true);
            set_next_free(fresh, ptr::null_mut());
            let was_empty = self.free.is_null();
            if was_empty {
                self.free = fresh;
            } else {
                // Insert without merging into the block we just left: insert
                // handles both cases, and it must not be called with a block
                // already on the list.
                self.insert(fresh);
            }
            return self.take(want);
        }
        // Split when the remainder could still hold a block of its own.
        let size = size_of(current);
        let rest = size - want;
        if rest >= MIN_BLOCK {
            let tail = unsafe { current.add(want) };
            set_size(tail, rest, true);
            set_next_free(tail, next_free(current));
            set_size(current, want, false);
            if previous.is_null() {
                self.free = tail;
            } else {
                set_next_free(previous, tail);
            }
        } else {
            self.remove(current);
            set_size(current, size, false);
        }
        self.live += size_of(current) - HEADER;
        unsafe { current.add(HEADER) }
    }

    /// `malloc`. A request of zero bytes returns a pointer that can be freed,
    /// which is what glibc does and what a program that does `malloc(0)` and
    /// then `free` expects.
    pub fn malloc(&mut self, size: usize) -> *mut u8 {
        self.take(block_for(size))
    }

    /// `calloc`: the product, checked, then zeroed.
    pub fn calloc(&mut self, count: usize, size: usize) -> *mut u8 {
        let total = match count.checked_mul(size) {
            Some(total) => total,
            None => return ptr::null_mut(),
        };
        let block = self.malloc(total);
        if !block.is_null() {
            // SAFETY: the block holds at least `total` bytes, and the allocator
            // hands out zeroed memory, but a caller is entitled to it even if a
            // future allocator stops doing that.
            unsafe { ptr::write_bytes(block, 0, total) };
        }
        block
    }

    /// `realloc`. Null with a size is a malloc; a size of zero frees and returns
    /// null, which is glibc's behaviour and the one a C program is written
    /// against.
    pub fn realloc(&mut self, block: *mut u8, size: usize) -> *mut u8 {
        if block.is_null() {
            return self.malloc(size);
        }
        if size == 0 {
            self.free(block);
            return ptr::null_mut();
        }
        let base = unsafe { block.sub(HEADER) };
        let capacity = size_of(base) - HEADER;
        if capacity >= size {
            // It fits. Give the tail back when it is worth a block of its own.
            let want = block_for(size);
            let rest = size_of(base) - want;
            if rest >= MIN_BLOCK {
                let tail = unsafe { base.add(want) };
                set_size(base, want, false);
                set_size(tail, rest, false);
                self.insert(tail);
                self.live -= rest;
            }
            return block;
        }
        let fresh = self.malloc(size);
        if fresh.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: both blocks are ours, and the copy is bounded by the smaller.
        unsafe { ptr::copy_nonoverlapping(block, fresh, capacity) };
        self.free(block);
        fresh
    }

    /// `free`. Null is a no-op, and a double free is a defect rather than
    /// something to survive silently: it is reported, because a heap that
    /// accepts it is a heap that hides the bug that will corrupt memory later.
    pub fn free(&mut self, block: *mut u8) {
        if block.is_null() {
            return;
        }
        let base = unsafe { block.sub(HEADER) };
        if is_free(base) {
            panic!("libc: free of a block that was already free");
        }
        self.live -= size_of(base) - HEADER;
        self.insert(base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_sixteen_aligned() {
        assert_eq!(MIN_BLOCK % ALIGN, 0);
        assert_eq!(HEADER % ALIGN, 0);
    }
}
