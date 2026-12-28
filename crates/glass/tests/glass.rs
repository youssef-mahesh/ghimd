//! The glass, tested on the host: a panel changes what is behind it.

use gfx::surface::{Channel, PixelFormat, Rect, Surface};
use gfx::blend::Color;
use gfx::draw::Draw;
use gfx::shape::Shape;
use glass::glass::{Face, Glass, GlassBuffers};
use glass::refraction::Bevel;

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

#[test]
fn a_panel_blurs_and_tints_what_is_behind_it() {
    let (width, height) = (320usize, 200usize);
    let mut pixels = vec![0u32; width * height];
    let screen = Surface::from_buffer(pixels.as_mut_ptr(), width, height, format());
    // A hard black and white pattern behind the panel: a blur must mix it.
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let color = if (x / 4 + y / 4) % 2 == 0 {
                Color::rgb(255, 255, 255)
            } else {
                Color::rgb(0, 0, 0)
            };
            screen.write(x, y, color);
        }
    }
    let panel = Rect::new(40, 40, 200, 120);
    let (bw, bh) = glass::glass::backdrop_size(panel.w, panel.h);
    let (lw, lh) = glass::glass::blur_size(panel.w, panel.h);
    let (yw, yh) = glass::glass::layer_size(panel.w, panel.h);
    let (sw, sh) = glass::glass::shadow_size(panel.w, panel.h);
    let mut glass_panel = Glass::new(
        format(),
        GlassBuffers {
            blur: leak_u32(lw * lh),
            // Two linear-light intermediates, four u16 channels a pixel: two
            // words a pixel each, and a separable blur cannot read and write
            // the same pixels.
            wide_a: leak_u32(lw * lh * 2),
            wide_b: leak_u32(lw * lh * 2),
            backdrop: leak_u32(bw * bh),
            layer: leak_u32(yw * yh),
            shadow: Box::leak(vec![0u8; sw * sh].into_boxed_slice()),
        },
        panel,
    );
    let shape = Shape::rounded(panel, 16);
    glass_panel.rebuild(&screen, &shape, Color::rgba(20, 20, 20, 200), &Bevel::DEFAULT, (707, 707));
    let before = screen.read(140, 100);
    glass_panel.blit(&screen, panel);
    let after = screen.read(140, 100);
    assert_ne!(
        (before.r, before.g, before.b),
        (after.r, after.g, after.b),
        "the panel left the pixels unchanged"
    );
    assert!(after.r < 200, "the tint did not darken the panel");
}

#[test]
fn the_dark_face_is_the_measured_line() {
    // G3b and the measured row of section 3.2: out = 0.107 + 0.063 * L, in
    // encoded sRGB, on a backdrop of sRGB 20. 0.107 + 0.063 * 20/255 = 0.1119,
    // which is sRGB 28.5. The platform's own over-dark reference reads 28.7
    // there. If this test moves, the face stopped being the measured line.
    let out = Face::DARK.apply(Color::rgb(20, 20, 20));
    assert_eq!(out.r, out.g);
    assert_eq!(out.g, out.b);
    assert!(
        (28..=29).contains(&out.r),
        "a backdrop of sRGB 20 came out at {}",
        out.r
    );
    // The pair is a straight line, so neither end of the backdrop range is 0 or
    // 255 on the way out: black keeps a floor and white is capped by the taper.
    let black = Face::DARK.apply(Color::rgb(0, 0, 0));
    assert!(black.r <= 28, "black came out at {}", black.r);
    let white = Face::DARK.apply(Color::rgb(255, 255, 255));
    assert!(white.r <= 48, "white came out at {}", white.r);
}
