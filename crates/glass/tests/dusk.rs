//! The dusk, measured on the host: the three numbers it was drawn to.
//!
//! A scene behind glass has one job - to have structure at the scale the blur
//! keeps and the refraction bends. A flat ramp has none, and a bend over a flat
//! field is invisible at any magnitude, which is what the desktop proved when a
//! 60 px walk came out byte-identical to a 6 px one.

use gfx::surface::{Channel, PixelFormat, Surface};
use glass::backdrop;

fn format() -> PixelFormat {
    PixelFormat {
        red: Channel::new(0, 8),
        green: Channel::new(8, 8),
        blue: Channel::new(16, 8),
        bytes_per_pixel: 4,
    }
}

fn luma(colour: gfx::blend::Color) -> f32 {
    0.2126 * colour.r as f32 + 0.7152 * colour.g as f32 + 0.0722 * colour.b as f32
}

#[test]
fn the_dusk_lands_on_the_numbers_it_was_drawn_to() {
    let (width, height) = (1280usize, 800usize);
    let mut pixels = vec![0u32; width * height];
    let screen = Surface::from_buffer(pixels.as_mut_ptr(), width, height, format());
    backdrop::paint_dusk(&screen, screen.bounds());

    let mut sum = 0.0f64;
    let mut peak = 0.0f32;
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let value = luma(screen.read(x, y));
            sum += value as f64;
            if value > peak {
                peak = value;
            }
        }
    }
    let mean = (sum / (width * height) as f64) as f32;

    // The local range: every 20 px block's mean, against the frame's mean.
    let mut low = 0.0f32;
    let mut high = 0.0f32;
    let mut y = 0;
    while y + 20 <= height as i32 {
        let mut x = 0;
        while x + 20 <= width as i32 {
            let mut block = 0.0f32;
            for dy in 0..20 {
                for dx in 0..20 {
                    block += luma(screen.read(x + dx, y + dy));
                }
            }
            let block = block / 400.0 - mean;
            if block < low {
                low = block;
            }
            if block > high {
                high = block;
            }
            x += 20;
        }
        y += 20;
    }

    // The bake, exactly as it lands in the backplate, so a change to the
    // generator can be proved identical rather than argued identical.
    {
        let mut bytes = Vec::with_capacity(width * height * 3);
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let c = screen.read(x, y);
                bytes.push(c.r);
                bytes.push(c.g);
                bytes.push(c.b);
            }
        }
        std::fs::write("/tmp/scene_bake.rgb", &bytes).unwrap();
    }

    let start = std::time::Instant::now();
    for _ in 0..5 {
        backdrop::paint_dusk(&screen, screen.bounds());
    }
    println!("bake {:.2} ms each", start.elapsed().as_secs_f64() / 5.0 * 1e3);
    println!("mean {mean:.1} peak {peak:.1} local {low:.1} to {high:.1}");
    assert!((mean - 19.7).abs() < 3.0, "mean {mean}");
    assert!((peak - 74.0).abs() < 8.0, "peak {peak}");
    assert!(high - low > 8.0, "local range {} to {low} to {high}", high - low);
}
