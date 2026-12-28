//! The rasteriser, tested on the host against a buffer of its own.

use gfx::blend::{Blend, Color};
use gfx::draw::Draw;
use gfx::shape::Shape;
use gfx::surface::{Channel, PixelFormat, Rect, Surface};

fn format() -> PixelFormat {
    PixelFormat {
        red: Channel::new(0, 8),
        green: Channel::new(8, 8),
        blue: Channel::new(16, 8),
        bytes_per_pixel: 4,
    }
}

fn surface(pixels: &mut Vec<u32>) -> Surface {
    pixels.resize(64 * 64, 0);
    Surface::from_buffer(pixels.as_mut_ptr(), 64, 64, format())
}

#[test]
fn filling_a_rectangle_sets_the_pixels_it_covers() {
    let mut pixels = Vec::new();
    let surface = surface(&mut pixels);
    let white = Color::rgb(255, 255, 255);
    surface.fill_rect(Rect::new(8, 8, 16, 16), white);
    assert_eq!(surface.read(8, 8).r, 255);
    assert_eq!(surface.read(23, 23).r, 255);
    assert_eq!(surface.read(7, 8).r, 0);
    assert_eq!(surface.read(24, 24).r, 0);
}

#[test]
fn a_filled_shape_covers_its_centre_and_not_its_corners() {
    let mut pixels = Vec::new();
    let surface = surface(&mut pixels);
    let white = Color::rgb(255, 255, 255);
    Shape::rounded(Rect::new(8, 8, 40, 40), 12).fill(&surface, white, surface.bounds());
    assert_eq!(surface.read(28, 28).r, 255, "centre not filled");
    assert_eq!(surface.read(9, 9).r, 0, "corner filled past the radius");
}

#[test]
fn half_alpha_lands_between_the_two_colours() {
    let below = Color::rgb(0, 0, 0);
    let over = Color::rgba(255, 255, 255, 128);
    let mixed = over.over(below);
    assert!(mixed.r > 100 && mixed.r < 200, "mixed to {}", mixed.r);
    assert_eq!(mixed.r, mixed.g);
    assert_eq!(mixed.g, mixed.b);
}

/// The span that skips the interior must not change a single pixel: every
/// pixel the walk visits has to carry exactly the coverage the distance field
/// gives it, interior included.
#[test]
fn walking_a_shape_agrees_with_the_distance_field_everywhere() {
    let shapes = [
        Shape::squircle(Rect::new(4, 4, 56, 40), 12),
        Shape::Pill {
            rect: Rect::new(4, 20, 56, 24),
        },
        Shape::Circle {
            center_x: 32,
            center_y: 32,
            radius: 20,
        },
    ];
    for (index, shape) in shapes.into_iter().enumerate() {
        let clip = Rect::new(0, 0, 64, 64);
        let mut visited = vec![[0u32; 64]; 64];
        shape.walk(clip, |x, y, coverage| {
            visited[y as usize][x as usize] = coverage;
        });
        // The walk paints the shape's own bounds; a pixel outside them can
        // still have partial coverage from the distance field, and never has.
        let area = shape.bounds().intersect(clip);
        for y in 0..64 {
            for x in 0..64 {
                let inside = x >= area.x && x < area.right() && y >= area.y && y < area.bottom();
                let expected = if inside { shape.coverage(x, y) } else { 0 };
                assert_eq!(
                    visited[y as usize][x as usize], expected,
                    "pixel ({x}, {y}) differs for shape {index}"
                );
            }
        }
    }
}
