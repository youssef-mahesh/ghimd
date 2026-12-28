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
fn the_face_is_the_backdrop_under_a_twelve_percent_tint() {
    // This replaces a test that asserted the opposite, and the replacement is
    // the point. Until tonight the face was an opaque fill of one base colour
    // whose hue never moved with the backdrop, because the rule was "one base
    // colour, luminance only": five surfaces that each took their hue from
    // their own backdrop read as five substances.
    //
    // Apple's dark glass is a twelve percent tint over the blurred backdrop,
    // which is a different rule. At that alpha the surface is mostly what is
    // behind it, so its hue necessarily follows the backdrop. The two rules
    // cannot both hold; this test pins the arithmetic of the new one so a later
    // change cannot drift it in silence. Whether the rule itself is right is
    // the user's call, not a test's.
    let dark = Face::DARK.apply(Color::rgb(20, 20, 20));
    let bright = Face::DARK.apply(Color::rgb(90, 90, 90));
    assert!(bright.r > dark.r, "a brighter backdrop did not brighten the face");

    // Twelve percent tint: a seventy level step in the backdrop moves the face
    // by sixty-two levels, which is the other eighty-eight percent.
    let step = bright.r as i32 - dark.r as i32;
    assert!(
        (step - 62).abs() <= 1,
        "the tint is not twelve percent: a seventy level backdrop step moved the face {step}"
    );

    // The tint is still ours rather than the backdrop's: at a black backdrop
    // the warm ordering of the base survives, and the face does not fall to
    // zero, because twelve percent of the base is still there.
    let black = Face::DARK.apply(Color::rgb(0, 0, 0));
    let white = Face::DARK.apply(Color::rgb(255, 255, 255));
    assert!(black.r >= black.g && black.g >= black.b, "the warm base left the face");
    assert!(black.r > 0 && white.r < 255, "the face ran to zero or to white");
}

