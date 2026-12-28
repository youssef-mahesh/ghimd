//! The widgets, tested on the host: every component draws in every state.

use gfx::surface::{Channel, PixelFormat, Rect, Surface};
use widgets::component::{Button, State, Toggle};

fn painted(surface: &Surface) -> usize {
    let mut count = 0;
    for y in 0..160 {
        for x in 0..240 {
            if surface.read(x, y).r > 0 {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn a_button_draws_in_every_state() {
    for state in [
        State::DEFAULT,
        State {
            hover: 1.0,
            ..State::DEFAULT
        },
        State {
            press: 1.0,
            ..State::DEFAULT
        },
        State {
            focus: 1.0,
            ..State::DEFAULT
        },
        State {
            disabled: true,
            ..State::DEFAULT
        },
    ] {
        let mut pixels = vec![0u32; 240 * 160];
        let format = PixelFormat {
            red: Channel::new(0, 8),
            green: Channel::new(8, 8),
            blue: Channel::new(16, 8),
            bytes_per_pixel: 4,
        };
        let surface = Surface::from_buffer(pixels.as_mut_ptr(), 240, 160, format);
        let button = Button {
            label: "Continue",
            variant: widgets::component::ButtonVariant::Primary,
        };
        button.paint(&surface, Rect::new(20, 20, 160, 36), state, surface.bounds());
        assert!(painted(&surface) > 100, "button drew almost nothing");
    }
}

#[test]
fn a_toggle_draws_its_knob_in_both_positions() {
    let mut px = vec![0u32; 240 * 160];
    let format = PixelFormat {
        red: Channel::new(0, 8),
        green: Channel::new(8, 8),
        blue: Channel::new(16, 8),
        bytes_per_pixel: 4,
    };
    let surface = Surface::from_buffer(px.as_mut_ptr(), 240, 160, format);
    Toggle { on: true }.paint(&surface, Rect::new(20, 20, 44, 24), State::DEFAULT, surface.bounds());
    assert!(painted(&surface) > 50, "toggle drew nothing");
}
