//! What a window's glass rebuild costs on the host, so the emulator's share of
//! a drag frame can be separated from ours.

use gfx::blend::Color;
use gfx::shape::Shape;
use gfx::surface::{Channel, PixelFormat, Rect, Surface};
use glass::glass::{Glass, GlassBuffers};
use glass::refraction::Bevel;
use std::time::Instant;

fn format() -> PixelFormat {
    PixelFormat { red: Channel::new(0, 8), green: Channel::new(8, 8), blue: Channel::new(16, 8), bytes_per_pixel: 4 }
}

fn leak(n: usize) -> &'static mut [u32] {
    Box::leak(vec![0u32; n].into_boxed_slice())
}

#[test]
fn a_window_rebuild_costs() {
    let (w, h) = (1280usize, 800usize);
    let mut screen_pixels = vec![0u32; w * h];
    let screen = Surface::from_buffer(screen_pixels.as_mut_ptr(), w, h, format());
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            screen.write(x, y, Color::rgb((x % 200) as u8, (y % 150) as u8, 40));
        }
    }
    let panel = Rect::new(430, 300, 420, 280);
    let (bw, bh) = glass::glass::backdrop_size(panel.w, panel.h);
    let (lw, lh) = glass::glass::blur_size(panel.w, panel.h);
    let (yw, yh) = glass::glass::layer_size(panel.w, panel.h);
    let (sw, sh) = glass::glass::shadow_size(panel.w, panel.h);
    let mut glass = Glass::new(
        format(),
        GlassBuffers {
            blur: leak(lw * lh),
            wide_a: leak(lw * lh * 2),
            wide_b: leak(lw * lh * 2),
            backdrop: leak(bw * bh),
            layer: leak(yw * yh),
            shadow: Box::leak(vec![0u8; sw * sh].into_boxed_slice()),
        },
        panel,
    );
    let shape = Shape::rounded(panel, 26);
    let rounds = 20;
    let start = Instant::now();
    for _ in 0..rounds {
        glass.invalidate();
        glass.rebuild(&screen, &shape, Color::rgba(20, 20, 20, 200), &Bevel::DEFAULT, (707, 707));
    }
    let each = start.elapsed().as_secs_f64() / rounds as f64;
    println!("420x280 window rebuild: {:.3} ms each ({:.1} ns/px)", each * 1e3, each * 1e9 / (panel.w * panel.h) as f64);

    // The stages that are public, so the rebuild can be read rather than
    // guessed at: a shadow, a bevel band, a rim, and a bare fill.
    let mut shadow = glass::glass::Shadow::new(
        Box::leak(vec![0u8; sw * sh].into_boxed_slice()),
        sw,
        sh,
        panel,
    );
    let start = Instant::now();
    for _ in 0..rounds {
        shadow.build(&shape);
    }
    println!("  shadow build:  {:.3} ms", start.elapsed().as_secs_f64() / rounds as f64 * 1e3);

    let layer = Surface::from_buffer(leak(yw * yh).as_mut_ptr(), yw, yh, format()).with_origin(panel.x, panel.y);
    let start = Instant::now();
    for _ in 0..rounds {
        glass::refraction::paint(&layer, &screen, (0, 0), 1, &shape, Color::rgba(20, 20, 20, 200), &Bevel::DEFAULT, layer.bounds());
    }
    println!("  bevel band:    {:.3} ms", start.elapsed().as_secs_f64() / rounds as f64 * 1e3);

    let start = Instant::now();
    for _ in 0..rounds {
        shape.rim(&layer, (0.7, 0.7), 1.0, Shape::RIM_WIDTH, layer.bounds());
    }
    println!("  rim:           {:.3} ms", start.elapsed().as_secs_f64() / rounds as f64 * 1e3);

    let start = Instant::now();
    for _ in 0..rounds {
        shape.fill_with(layer.bounds(), |_x, _y, _coverage| {});
    }
    println!("  bare fill:     {:.3} ms", start.elapsed().as_secs_f64() / rounds as f64 * 1e3);
}
