//! The shadow on its own: a flat surface, one window, and the profile the
//! falloff makes away from each edge. If the profile steps, the step is in the
//! shadow and not in the compositor that paints it.

use gfx::blend::Color;
use gfx::shape::Shape;
use gfx::surface::{Channel, PixelFormat, Rect, Surface};
use glass::glass::shadow_size;
use glass::glass::Shadow;
use tokens::tokens::shadow as st;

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

/// The darkening, in levels, at a distance out from the window's bottom edge
/// along a column through its middle.
fn profile() -> Vec<i32> {
    let (width, height) = (400usize, 400usize);
    let mut pixels = vec![0u32; width * height];
    let screen = Surface::from_buffer(pixels.as_mut_ptr(), width, height, format());
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            screen.write(x, y, Color::rgb(200, 200, 200));
        }
    }
    let window = Rect::new(100, 100, 200, 120);
    let (sw, sh) = shadow_size(window.w, window.h);
    let mut shadow = Shadow::new(leak_u8(sw * sh), sw, sh, window).with_alpha(leak_u8(sw * sh * 16));
    shadow.build(&Shape::rounded(window, 26));
    shadow.paint(&screen, screen.bounds());

    let mut out = Vec::new();
    for step in 0..80 {
        let y = window.bottom() + step;
        let value = screen.read(200, y).r as i32;
        out.push(200 - value);
    }
    out
}

#[test]
fn the_falloff_away_from_an_edge_never_steps() {
    let values = profile();
    let mut worst = (0i32, 0usize);
    for index in 1..values.len() {
        let step = (values[index] - values[index - 1]).abs();
        if step > worst.0 {
            worst = (step, index);
        }
    }
    assert!(
        worst.0 <= 2,
        "the falloff steps by {} levels at {} px out: {:?}",
        worst.0,
        worst.1,
        &values[..24]
    );
}

/// The darkest a shadow may leave the darkest surface the scene has.
///
/// A shadow multiplies the light that reaches what it falls on, so over the
/// scene's own floor - the backdrop behind a window, (10, 8, 20) - it does go
/// below that floor: measured, (3, 3, 8). What it may never do is reach black.
/// Black is not a shadow, it is a hole, and a scene with no holes in it is the
/// whole point of the material.
const SHADOW_FLOOR: (u8, u8, u8) = (3, 3, 8);

/// The darkest pixel the shadow leaves on a screen filled with `floor`.
fn darkest_over(floor: (u8, u8, u8)) -> (u8, u8, u8) {
    let (width, height) = (700usize, 700usize);
    let mut pixels = vec![0u32; width * height];
    let screen = Surface::from_buffer(pixels.as_mut_ptr(), width, height, format());
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            screen.write(x, y, Color::rgb(floor.0, floor.1, floor.2));
        }
    }
    let window = Rect::new(200, 200, 200, 120);
    let (sw, sh) = shadow_size(window.w, window.h);
    let mut shadow = Shadow::new(leak_u8(sw * sh), sw, sh, window)
        .with_alpha(leak_u8(sw * sh * 16));
    shadow.build(&Shape::rounded(window, 26));
    shadow.paint(&screen, screen.bounds());
    let mut darkest = (255u8, 255u8, 255u8);
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let pixel = screen.read(x, y);
            let value = (pixel.r, pixel.g, pixel.b);
            if value.0 < darkest.0 {
                darkest = value;
            }
        }
    }
    darkest
}

#[test]
fn a_shadow_never_paints_black_over_the_scene() {
    let darkest = darkest_over((10, 8, 20));
    assert_eq!(
        darkest, SHADOW_FLOOR,
        "the shadow took the scene's floor to {:?}; black is not a shadow",
        darkest
    );
    assert!(
        darkest.0 > 0 && darkest.1 > 0 && darkest.2 > 0,
        "the shadow painted a black channel: {:?}",
        darkest
    );
}
