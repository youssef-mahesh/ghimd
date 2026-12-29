//! The buffers, built on the host, where a defect can be told from a machine.
//!
//! The program that draws the desktop gets its memory from a bump allocator
//! over a region the loader mapped. That allocator is copied here word for
//! word, and `buffers` is the same function the program calls. The fourth
//! panel came back from it with a null `blur` pointer and the right length on
//! the machine, and changed its wrong value when unrelated code changed - the
//! signature of undefined behaviour. This test is where that can be pinned
//! down: the host build either reproduces it or it does not, and under Miri a
//! stacked-borrows violation is a line number rather than a wrong number.

use core::cell::Cell;

use scene::Arena;

/// The program's allocator, copied: a bump over a run of memory, its cursor
/// behind a `Cell` so a slice can be handed out without a `&mut` borrow of the
/// whole run.
struct Bump {
    base: usize,
    len: usize,
    used: Cell<usize>,
}

impl Bump {
    /// A run of `bytes`, leaked so the slices outlive the call the way the
    /// loader's region outlives the program's.
    fn new(bytes: usize) -> Self {
        let mut words: Vec<u32> = vec![0; bytes / 4];
        let base = words.as_mut_ptr() as usize;
        core::mem::forget(words);
        Bump {
            base,
            len: bytes,
            used: Cell::new(0),
        }
    }

    fn used(&self) -> usize {
        self.used.get()
    }
}

impl Arena for Bump {
    fn bytes(&self, len: usize, align: usize) -> Option<&'static mut [u8]> {
        let used = self.used.get();
        let start = (used + align - 1) & !(align - 1);
        let end = start.checked_add(len)?;
        if end > self.len {
            return None;
        }
        self.used.set(end);
        // SAFETY: inside the leaked run, and the bump only moves up, so no two
        // slices overlap.
        Some(unsafe { core::slice::from_raw_parts_mut((self.base + start) as *mut u8, len) })
    }

    fn words(&self, len: usize) -> Option<&'static mut [u32]> {
        let bytes = self.bytes(len.checked_mul(4)?, 4)?;
        // SAFETY: four-byte aligned and a multiple of four long.
        Some(unsafe { core::slice::from_raw_parts_mut(bytes.as_mut_ptr() as *mut u32, len) })
    }
}

/// Every slice of every panel is inside the run, non-empty, and none of them
/// overlaps another. This is the assertion the fourth panel failed on the
/// machine.
#[test]
fn every_panel_buffer_is_inside_the_run_and_none_overlap() {
    let arena = Bump::new(40 << 20);
    let buffers = scene::buffers(&arena).expect("the buffers fit");

    let mut spans: Vec<(usize, usize)> = Vec::new();
    let panels = [
        buffers.rail,
        buffers.main_panel,
        buffers.right_panel,
        buffers.bar,
    ];
    for (index, panel) in panels.iter().enumerate() {
        let slices: [(&str, usize, usize); 5] = [
            ("blur", panel.blur.as_ptr() as usize, panel.blur.len() * 4),
            ("wide_a", panel.wide_a.as_ptr() as usize, panel.wide_a.len() * 4),
            ("wide_b", panel.wide_b.as_ptr() as usize, panel.wide_b.len() * 4),
            (
                "backdrop",
                panel.backdrop.as_ptr() as usize,
                panel.backdrop.len() * 4,
            ),
            ("layer", panel.layer.as_ptr() as usize, panel.layer.len() * 4),
        ];
        for (name, start, bytes) in slices {
            assert!(bytes > 0, "panel {index}: {name} is empty");
            assert!(
                start >= arena.base,
                "panel {index}: {name} starts before the run: {start:#x} < {:#x}",
                arena.base
            );
            assert!(
                start + bytes <= arena.base + arena.len,
                "panel {index}: {name} runs past the end of the run"
            );
            spans.push((start, start + bytes));
        }
    }
    spans.sort();
    for pair in spans.windows(2) {
        assert!(
            pair[0].1 <= pair[1].0,
            "two buffers overlap: {:#x}..{:#x} and {:#x}..{:#x}",
            pair[0].0,
            pair[0].1,
            pair[1].0,
            pair[1].1
        );
    }
    assert!(
        arena.used() <= arena.len,
        "the bump went past the end of the run"
    );
}

/// The fourth panel on its own, which is the case that failed: the same call
/// that is sound in isolation on the machine.
#[test]
fn the_bar_panel_asked_for_on_its_own_is_sound() {
    let arena = Bump::new(40 << 20);
    let bar = scene::panel(&arena, scene::BAR_RECT).expect("the bar's buffers fit");
    assert!(!bar.blur.is_empty());
    assert!(bar.blur.as_ptr() as usize >= arena.base);
    assert!(!bar.wide_a.is_empty());
    assert!(bar.wide_a.as_ptr() as usize >= arena.base);
    assert_eq!(bar.wide_a.len(), bar.blur.len() * 2);
    assert_eq!(bar.wide_b.len(), bar.blur.len() * 2);
}
