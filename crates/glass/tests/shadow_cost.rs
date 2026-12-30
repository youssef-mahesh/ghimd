//! What a shadow's paint actually spends its time on, at one fixed size.
//!
//! Every case below uses the same surface, the same window rectangle and the
//! same mask geometry, so the only thing that changes between them is what the
//! paint is asked to do: walk the mask, blend the pixels the mask marks, or
//! write the same number of pixels with no shadow at all. A comparison across
//! different sizes or different shapes would measure the workload and not the
//! operation, which is the mistake this file exists to avoid.

use gfx::blend::Color;
use gfx::shape::Shape;
use gfx::surface::{Channel, PixelFormat, Rect, Surface};
use glass::glass::{shadow_size, Shadow};
use std::time::Instant;

const SURFACE: usize = 800;
const WINDOW: Rect = Rect { x: 200, y: 200, w: 400, h: 300 };
const ROUNDS: usize = 200;

fn format() -> PixelFormat {
    PixelFormat {
        red: Channel::new(0, 8),
        green: Channel::new(8, 8),
        blue: Channel::new(16, 8),
        bytes_per_pixel: 4,
    }
}

fn leak_u32(n: usize) -> &'static mut [u32] {
    Box::leak(vec![0u32; n].into_boxed_slice())
}

fn leak_u8(n: usize) -> &'static mut [u8] {
    Box::leak(vec![0u8; n].into_boxed_slice())
}

fn surface() -> (&'static mut [u32], Surface) {
    let pixels = leak_u32(SURFACE * SURFACE);
    let surface = Surface::from_buffer(pixels.as_mut_ptr(), SURFACE, SURFACE, format());
    for y in 0..SURFACE as i32 {
        for x in 0..SURFACE as i32 {
            surface.write(x, y, Color::rgb(40, 44, 60));
        }
    }
    (pixels, surface)
}

fn shadow(alpha_filled: bool) -> Shadow {
    let (sw, sh) = shadow_size(WINDOW.w, WINDOW.h);
    let alpha = leak_u8(sw * sh * 16);
    if alpha_filled {
        // A real shadow marks the pixels it darkens. All zero would make the
        // full-paint case identical to the traversal case, which is the one
        // thing a comparison must not do.
        for (index, value) in alpha.iter_mut().enumerate() {
            let row = index / (sw * 16);
            let column = index % (sw * 16);
            let edge = row.min(sh * 16 - 1 - row).min(column).min(sw * 16 - 1 - column);
            *value = (edge.min(40) * 255 / 40) as u8;
        }
    }
    let mut shadow = Shadow::new(leak_u8(sw * sh), sw, sh, WINDOW).with_alpha(alpha);
    shadow.build(&Shape::rounded(WINDOW, 26));
    shadow
}

/// The median of `ROUNDS` timings in nanoseconds, so one scheduler hiccup
/// cannot stand in for the cost.
fn median(mut samples: Vec<u64>) -> u64 {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

#[test]
fn a_shadow_costs_what_its_blends_cost_and_not_what_its_walk_costs() {
    let (_pixels, screen) = surface();

    // 1. The walk: a mask that marks nothing. The loop runs, the lookups
    //    happen, and not one pixel is written.
    let mut empty = shadow(true);
    empty.set_alpha(0);
    let work = empty.paint(&screen, screen.bounds());
    let examined = work.examined as f64;
    assert!(examined > 0.0, "the traversal case examined nothing");
    assert_eq!(work.blended, 0, "a zero mask blended something");
    let mut samples = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let started = Instant::now();
        empty.paint(&screen, screen.bounds());
        samples.push(started.elapsed().as_nanos() as u64);
    }
    let walk_ns = median(samples);

    // 2. The walk and the blends: a real shadow.
    let full = shadow(true);
    let work = full.paint(&screen, screen.bounds());
    let blended = work.blended as f64;
    assert!(blended > 0.0, "a real shadow blended nothing");
    let mut samples = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let started = Instant::now();
        full.paint(&screen, screen.bounds());
        samples.push(started.elapsed().as_nanos() as u64);
    }
    let paint_ns = median(samples);

    // 3. The baseline: writing as many pixels as the shadow blends, with no
    //    mask and no shadow - the cheapest thing the content path does to a
    //    pixel, at the same size and on the same surface.
    let count = blended as usize;
    let mut samples = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let started = Instant::now();
        let mut written = 0usize;
        let mut y = 0i32;
        while written < count {
            let mut x = 0i32;
            while x < SURFACE as i32 && written < count {
                screen.write(x, y, Color::rgb(40, 44, 60));
                written += 1;
                x += 1;
            }
            y += 1;
        }
        samples.push(started.elapsed().as_nanos() as u64);
    }
    let fill_ns = median(samples);

    println!(
        "shadow cost, host, {}x{} surface, window {}x{}, {} rounds, median:",
        SURFACE, SURFACE, WINDOW.w, WINDOW.h, ROUNDS
    );
    println!(
        "  walk only      {:>9} ns total, {:>6.2} ns a pixel examined ({:.0} pixels)",
        walk_ns,
        walk_ns as f64 / examined,
        examined
    );
    println!(
        "  walk + blend   {:>9} ns total, {:>6.2} ns a pixel blended ({:.0} blended, {:.0} examined)",
        paint_ns,
        paint_ns as f64 / blended,
        blended,
        examined
    );
    println!(
        "  fill baseline  {:>9} ns total, {:>6.2} ns a pixel written ({:.0} pixels)",
        fill_ns,
        fill_ns as f64 / count as f64,
        count as f64
    );
    println!(
        "  blend costs {:.2} ns a pixel more than a plain write, and the walk is {:.0}% of the paint",
        (paint_ns as f64 - walk_ns as f64) / blended - fill_ns as f64 / count as f64,
        100.0 * walk_ns as f64 / paint_ns as f64
    );
}
