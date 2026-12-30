//! A shadow rendered once and remembered, pixel for pixel.
//!
//! Every change to how a shadow is painted has to leave the picture alone. A
//! timing cannot show that and a screenshot is a judgement; this is the check
//! that says yes or no: the same window, the same mask, the same surface, and
//! every pixel compared against what the shadow looked like before the change.

use gfx::blend::Color;
use gfx::shape::Shape;
use gfx::surface::{Channel, PixelFormat, Rect, Surface};
use glass::glass::{shadow_size, Shadow};

const SURFACE: usize = 320;

fn format() -> PixelFormat {
    PixelFormat {
        red: Channel::new(0, 8),
        green: Channel::new(8, 8),
        blue: Channel::new(16, 8),
        bytes_per_pixel: 4,
    }
}

fn leak_u8(n: usize) -> &'static mut [u8] {
    Box::leak(vec![0u8; n].into_boxed_slice())
}

/// Fills the surface with a known gradient and paints one shadow over it, so a
/// change in either the shadow or the blend under it shows up.
fn render() -> Vec<u32> {
    let mut pixels = vec![0u32; SURFACE * SURFACE];
    let surface = Surface::from_buffer(pixels.as_mut_ptr(), SURFACE, SURFACE, format());
    for y in 0..SURFACE as i32 {
        for x in 0..SURFACE as i32 {
            // A gradient, not a flat colour: a flat backdrop hides an error
            // that only shows against some values.
            surface.write(
                x,
                y,
                Color::rgb((x * 255 / SURFACE as i32) as u8, 90, (y * 255 / SURFACE as i32) as u8),
            );
        }
    }
    let window = Rect::new(80, 70, 160, 110);
    let (sw, sh) = shadow_size(window.w, window.h);
    let mut shadow = Shadow::new(leak_u8(sw * sh), sw, sh, window).with_alpha(leak_u8(sw * sh * 16));
    shadow.build(&Shape::rounded(window, 24));
    shadow.paint(&surface, surface.bounds());
    pixels
}

fn hash(pixels: &[u32]) -> u64 {
    // fnv-1a, the same hash the program image uses: short, and good enough to
    // tell two pictures apart.
    let mut value: u64 = 0xcbf29ce484222325;
    for pixel in pixels {
        for byte in pixel.to_le_bytes() {
            value ^= byte as u64;
            value = value.wrapping_mul(0x100000001b3);
        }
    }
    value
}

#[test]
fn the_shadow_looks_exactly_as_it_did() {
    let pixels = render();
    let hash = hash(&pixels);
    println!("shadow reference hash {hash:#018x}");
    // The reference, recorded from the build before the blend was changed. A
    // mismatch is a pixel that moved, and the test says so instead of leaving
    // it to a screenshot.
    assert_eq!(
        hash, REFERENCE,
        "the shadow's pixels changed: {hash:#018x} against {REFERENCE:#018x}"
    );
}

const REFERENCE: u64 = 0xd69aedec3088150c;
