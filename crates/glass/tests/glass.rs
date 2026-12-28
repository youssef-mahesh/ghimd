//! The glass, tested on the host: a panel changes what is behind it.

use gfx::surface::{Channel, PixelFormat, Rect, Surface};
use gfx::blend::Color;
use gfx::draw::Draw;
use gfx::shape::Shape;
use glass::glass::{Glass, GlassBuffers};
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
            scratch: leak_u32(lw * lh),
            backdrop: leak_u32(bw * bh),
            layer: leak_u32(yw * yh),
            shadow: Box::leak(vec![0u8; sw * sh].into_boxed_slice()),
        },
        panel,
    );
    let shape = Shape::rounded(panel, 16);
    glass_panel.rebuild(&screen, &shape, Color::rgba(20, 20, 20, 200), &Bevel::DEFAULT);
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
