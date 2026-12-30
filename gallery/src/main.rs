//! The gallery: the kit and the desktop, rendered on the build machine.
//!
//! Booting the kernel to look at a corner radius is far too slow to design
//! with, so the same code runs here, on the host, against a plain memory
//! buffer, and writes what it drew to PNG. What you see is exactly what the
//! kernel draws: same shapes, same tokens, same atlas, same blending, same
//! desktop code.
//!
//! It writes one PNG per component, each showing the five states side by side,
//! plus the whole desktop as the kernel would draw it.
//!
//!     cargo gallery

mod png;

use kit::text::FaceOf;
use kit::blend::Blend;
use kit::blend::Color;
use kit::component::{
    Button, Card, Field, ListRow, RailItem, Slider, State, Titlebar, Toggle, WindowFrame,
};
use desktop::compositor::{Compositor, Cursor, Damage};
use desktop::{Desktop, Layout, PANEL_COUNT};
use kit::glass::{self, Glass, GlassBuffers};
use kit::icons::Icon;
use kit::refraction::Bevel;
use kit::service::Mock;
use kit::shape::Shape;
use kit::surface::{Channel, PixelFormat, Rect, Surface};
use kit::text::{self, Style};
use kit::tokens::{color, radius, space, typography};

fn format() -> PixelFormat {
    PixelFormat {
        red: Channel::new(0, 8),
        green: Channel::new(8, 8),
        blue: Channel::new(16, 8),
        bytes_per_pixel: 4,
    }
}

/// A surface over a heap buffer that lives as long as the process. The gallery
/// is a one-shot program, so leaking is the simplest honest thing to do.
fn buffer(pixels: usize) -> &'static mut [u32] {
    Box::leak(vec![0u32; pixels].into_boxed_slice())
}

fn surface(width: usize, height: usize) -> Surface {
    let pixels = buffer(width * height);
    Surface::from_buffer(pixels.as_mut_ptr(), width, height, format())
}

fn image_from(surface: &Surface) -> png::Image {
    let mut image = png::Image::new(surface.width, surface.height);
    for y in 0..surface.height {
        for x in 0..surface.width {
            let color = surface.read(x as i32, y as i32);
            image.set(x, y, color.r, color.g, color.b);
        }
    }
    image
}

fn background(surface: &Surface) {
    for y in 0..surface.height as i32 {
        let t = (y * 255 / surface.height as i32) as u8;
        let row = color::INK_TOP.lerp(color::INK_BOTTOM, t);
        for x in 0..surface.width as i32 {
            surface.write(x, y, row);
        }
    }
}

fn main() {
    std::fs::create_dir_all("gallery").expect("gallery directory");

    type_specimen();
    components();
    icons();
    desktop();

    println!("done: gallery/");
}

// ---------------------------------------------------------------------------
// The type specimen.
// ---------------------------------------------------------------------------

fn type_specimen() {
    let width = 1000usize;
    let height = 620usize;
    let surface = surface(width, height);
    background(&surface);
    let clip = surface.bounds();
    let mut y = space::XXL;

    let styles: [(Style, &str, &str); 6] = [
        (Style::Sans22, "HEADING", "The quick brown fox jumps over the lazy dog"),
        (Style::Sans17, "TITLE", "The quick brown fox jumps over the lazy dog"),
        (Style::Sans15, "BODY", "The quick brown fox jumps over the lazy dog"),
        (Style::Sans12, "CAPTION", "The quick brown fox jumps over the lazy dog"),
        (Style::Mono13, "NUMERIC", "0123456789  frame 4.71 ms  60 fps"),
        (Style::Mono11, "MICRO", "SYSTEM  \u{00b7}  PERFORMANCE  \u{00b7}  INPUT"),
    ];

    for (style, label, sample) in styles {
        text::draw(
            &surface,
            space::XXL,
            y + Style::Mono11.ascent(),
            label,
            Style::Mono11,
            color::TEXT_TERTIARY,
            clip,
        );
        text::draw(
            &surface,
            space::XXL,
            y + style.ascent() + style.line_height(),
            sample,
            style,
            color::TEXT_PRIMARY,
            clip,
        );
        y += style.line_height() + space::XL + style.line_height() / 2;
    }

    y += space::LG;
    text::draw(
        &surface,
        space::XXL,
        y + Style::Sans22.ascent(),
        "Kerning: AVATAR To Wave Yo LT",
        Style::Sans22,
        color::TEXT_PRIMARY,
        clip,
    );
    y += Style::Sans22.line_height() + space::MD;
    text::draw(
        &surface,
        space::XXL,
        y + Style::Sans15.ascent(),
        "AVATAR To Wave Yo LT  \u{2014}  same pairs at 15 px",
        Style::Sans15,
        color::TEXT_SECONDARY,
        clip,
    );

    y += space::XXXL;
    let squircle = Rect::new(space::XXL, y, 200, 110);
    let round = Rect::new(space::XXL + 232, y, 200, 110);
    Shape::squircle(squircle, radius::XL).fill(&surface, color::RAISED, clip);
    Shape::squircle(squircle, radius::XL).stroke(&surface, 1, color::HAIRLINE_STRONG, clip);
    Shape::rounded(round, radius::XL).fill(&surface, color::RAISED, clip);
    Shape::rounded(round, radius::XL).stroke(&surface, 1, color::HAIRLINE_STRONG, clip);
    text::draw(
        &surface,
        squircle.x,
        squircle.bottom() + space::MD,
        "squircle (n = 4)",
        Style::Mono11,
        color::TEXT_TERTIARY,
        clip,
    );
    text::draw(
        &surface,
        round.x,
        round.bottom() + space::MD,
        "circular corner",
        Style::Mono11,
        color::TEXT_TERTIARY,
        clip,
    );

    image_from(&surface)
        .save("gallery/type.png")
        .expect("write type.png");
}

// ---------------------------------------------------------------------------
// Every component, in every state.
// ---------------------------------------------------------------------------

fn components() {
    let primary = Button::primary("Continue");
    sheet("button", "Button, primary", (primary.width(), Button::HEIGHT), |surface, rect, state, clip| {
        Button::primary("Continue").paint(surface, rect, state, clip)
    });

    let secondary = Button::secondary("Power off");
    sheet("button-secondary", "Button, secondary", (secondary.width(), Button::HEIGHT), |surface, rect, state, clip| {
        Button::secondary("Power off").paint(surface, rect, state, clip)
    });

    sheet("toggle", "Toggle", (Toggle::WIDTH, Toggle::HEIGHT), |surface, rect, state, clip| {
        Toggle { on: true }.paint(surface, rect, state, clip)
    });

    sheet("slider", "Slider", (240, Slider::HEIGHT), |surface, rect, state, clip| {
        Slider { value: 168 }.paint(surface, rect, state, clip)
    });

    sheet("field", "Field", (260, Field::HEIGHT), |surface, rect, state, clip| {
        Field {
            text: "grid",
            placeholder: "Type a command",
            caret_on: true,
        }
        .paint(surface, rect, state, clip)
    });

    sheet("card", "Card", (220, 96), |surface, rect, state, clip| {
        Card.paint(surface, rect, state, clip)
    });

    sheet("list-row", "ListRow", (320, ListRow::HEIGHT), |surface, rect, state, clip| {
        ListRow {
            title: "Input",
            detail: "PS/2",
            icon: Some(Icon::Input),
            selected: false,
        }
        .paint(surface, rect, state, clip)
    });

    sheet("rail-item", "RailItem", (44, 44), |surface, rect, state, clip| {
        RailItem {
            icon: Icon::Performance,
            selected: true,
        }
        .paint(surface, rect, state, clip)
    });

    sheet("titlebar", "Titlebar", (320, 44), |surface, rect, state, clip| {
        let _ = state;
        Titlebar {
            title: "Overview",
            detail: "what this machine is doing",
        }
        .paint(surface, rect, clip);
    });

    sheet("window-frame", "WindowFrame", (340, 150), |surface, rect, state, clip| {
        Card.paint(surface, rect, State::DEFAULT, clip);
        WindowFrame {
            title: "Settings",
            detail: "and the one thing that changes them",
        }
        .paint(surface, rect, state, clip);
    });
}

/// One PNG: every icon in the set, in every state.
fn icons() {
    const SET: [Icon; 10] = [
        Icon::Overview,
        Icon::Performance,
        Icon::Input,
        Icon::Settings,
        Icon::Power,
        Icon::Folder,
        Icon::File,
        Icon::Search,
        Icon::Chevron,
        Icon::StatusDot,
    ];
    const NAMES: [&str; 10] = [
        "overview",
        "performance",
        "input",
        "settings",
        "power",
        "folder",
        "file",
        "search",
        "chevron",
        "status dot",
    ];

    let padding = space::XXL;
    let gap = space::LG;
    let cell = 72;
    let width = padding * 2 + 5 * cell + 4 * gap + 120;
    let height = padding * 2 + SET.len() as i32 * cell;
    let surface = surface(width as usize, height as usize);
    background(&surface);
    let clip = surface.bounds();

    for (row, icon) in SET.iter().enumerate() {
        let y = padding + row as i32 * cell;
        text::draw(
            &surface,
            padding,
            y + cell / 2 + Style::Mono11.ascent() / 2,
            NAMES[row],
            Style::Mono11,
            color::TEXT_SECONDARY,
            clip,
        );
        for (column, state) in State::GALLERY.iter().enumerate() {
            let x = padding + 120 + column as i32 * (cell + gap);
            let tile = Rect::new(x + 8, y + 8, cell - 16, cell - 16);
            // The tile the icon sits on, as the rail draws it, so the states
            // are visible rather than implied.
            if column > 0 {
                Shape::squircle(tile, radius::MD).fill(&surface, color::RAISED, clip);
            }
            let icon_color = if state.disabled {
                color::TEXT_DISABLED
            } else if column == 3 {
                color::TEXT_PRIMARY
            } else if column == 0 {
                color::TEXT_SECONDARY
            } else {
                color::TEXT_PRIMARY
            };
            icon.paint(&surface, tile.inset(space::SM), icon_color, column == 2 || column == 3, clip);
            if column == 0 {
                text::draw_centered(
                    &surface,
                    tile.x + tile.w / 2,
                    y + cell - 2,
                    State::NAMES[column],
                    Style::Mono11,
                    color::TEXT_TERTIARY,
                    clip,
                );
            }
        }
    }

    image_from(&surface)
        .save("gallery/icons.png")
        .expect("write icons.png");
}

/// One PNG: the five states of one component, side by side, each labelled.
fn sheet(
    name: &str,
    title: &str,
    natural: (i32, i32),
    paint: impl Fn(&Surface, Rect, State, Rect),
) {
    let padding = space::XXL;
    let gap = space::LG;
    let header = 44;
    let label_height = 24;
    let cell_width = natural.0.max(80) + 2 * space::XL;
    let cell_height = natural.1 + 2 * space::XL;
    let width = padding * 2 + 5 * cell_width + 4 * gap;
    let height = header + padding + cell_height + label_height + padding;

    let surface = surface(width as usize, height as usize);
    background(&surface);
    let clip = surface.bounds();

    text::draw(
        &surface,
        padding,
        header + typography::TITLE.ascent(),
        title,
        typography::TITLE,
        color::TEXT_PRIMARY,
        clip,
    );

    for (index, state) in State::GALLERY.iter().enumerate() {
        let x = padding + index as i32 * (cell_width + gap);
        let cell = Rect::new(x, header + padding, cell_width, cell_height);

        // The cell: the same surface the components sit on in the desktop.
        Shape::squircle(cell.inset(-space::SM), radius::MD).fill(&surface, color::RAISED, clip);

        // The component at its natural size, centred in the cell.
        let rect = Rect::new(
            cell.x + (cell.w - natural.0) / 2,
            cell.y + (cell.h - natural.1) / 2,
            natural.0,
            natural.1,
        );
        paint(&surface, rect, *state, clip);

        text::draw_centered(
            &surface,
            cell.x + cell.w / 2,
            cell.bottom() + space::MD + typography::MICRO.ascent(),
            State::NAMES[index],
            typography::MICRO,
            color::TEXT_TERTIARY,
            clip,
        );
    }

    image_from(&surface)
        .save(&format!("gallery/{}.png", name))
        .expect("write component png");
}

// ---------------------------------------------------------------------------
fn desktop_timing() {
    use std::time::Instant;
    let width = Layout::DESIGN_WIDTH as usize;
    let height = Layout::DESIGN_HEIGHT as usize;
    let screen = surface(width, height);
    let layout = Layout::for_screen(width as i32, height as i32);
    let [screen_rail, screen_main, screen_right, screen_bar] = layout.panels();
    let mut panels: [Option<Glass>; PANEL_COUNT] = [None, None, None, None];
    for index in 0..PANEL_COUNT {
        let rect = layout.panels()[index];
        let (bw, bh) = glass::backdrop_size(rect.w, rect.h);
        let (lw, lh) = glass::blur_size(rect.w, rect.h);
        let (yw, yh) = glass::layer_size(rect.w, rect.h);
        let (sw, sh) = glass::shadow_size(rect.w, rect.h);
        panels[index] = Some(Glass::new(
            format(),
            GlassBuffers {
                blur: buffer(lw * lh),
                wide_a: buffer(lw * lh * 2),
                wide_b: buffer(lw * lh * 2),
                backdrop: buffer(bw * bh),
                layer: buffer(yw * yh),
                shadow: Box::leak(vec![0u8; sw * sh].into_boxed_slice()),
            },
            rect,
        ));
    }
    let [rail, main, right, bar] = panels;
    let mut desktop = Desktop::new(layout, [rail.unwrap(), main.unwrap(), right.unwrap(), bar.unwrap()], 0);
    let bounds = screen.bounds();
    let zones: [(&str, kit::surface::Rect); 5] = [
        ("rail", screen_rail),
        ("main", screen_main),
        ("right", screen_right),
        ("bar", screen_bar),
        ("all", bounds),
    ];
    for (name, rect) in zones {
        let t = Instant::now();
        desktop.paint(&screen, rect);
        println!("paint {name:5} {:>8.2} ms  ({} px)", t.elapsed().as_secs_f64() * 1000.0, rect.w * rect.h);
    }
    let _ = bounds;
}

// The desktop, as the kernel draws it.
// ---------------------------------------------------------------------------

fn desktop() {
    // Zone timings: the first frame's cost, split by where it goes.
    if std::env::args().any(|a| a == "--time") {
        desktop_timing();
        return;
    }
    let width = Layout::DESIGN_WIDTH as usize;
    let height = Layout::DESIGN_HEIGHT as usize;

    // The backdrop and the material are values rather than build-time
    // constants, so one binary can render the desktop more than one way and the
    // frames can be put side by side:
    //
    //     cargo gallery -- --backdrop=horizon --material=tight
    //
    // The dunes and the current material stay the defaults, and nothing
    // switches either at boot.
    let name = std::env::args()
        .find_map(|a| a.strip_prefix("--backdrop=").map(str::to_owned))
        .unwrap_or_else(|| "dunes".to_string());
    match name.as_str() {
        "detail" => kit::backdrop::set_backdrop(kit::backdrop::Backdrop::Detail),
        "horizon" => kit::backdrop::set_backdrop(kit::backdrop::Backdrop::Horizon),
        _ => kit::backdrop::set_backdrop(kit::backdrop::Backdrop::Dunes),
    }
    // The default is the material the desktop ships: mid4, chosen by eye on the
    // full frame because that is where text behind a panel reads as bands
    // rather than as words. The other three are here for comparison.
    let material = std::env::args()
        .find_map(|a| a.strip_prefix("--material=").map(str::to_owned))
        .unwrap_or_else(|| "mid4".to_string());
    match material.as_str() {
        "current" => glass::set_material(glass::Material::Current),
        "mid3" => glass::set_material(glass::Material::Mid3),
        "tight" => glass::set_material(glass::Material::Tight),
        _ => glass::set_material(glass::Material::Mid4),
    }
    // The rim's width, so the same frame can be rendered with a 3 px rim and a
    // 1 px one and the two compared:
    //
    //     cargo gallery -- --text --rim=1
    if let Some(width) = std::env::args().find_map(|a| a.strip_prefix("--rim=").map(str::to_owned)) {
        if let Ok(width) = width.parse::<i64>() {
            glass::set_rim_width(width);
        }
    }
    let stem = format!(
        "{}-{}{}",
        name,
        material,
        if std::env::args().any(|a| a == "--text") {
            "-text"
        } else {
            ""
        }
    );

    let screen = surface(width, height);
    let layout = Layout::for_screen(width as i32, height as i32);

    // The glass, one per zone.
    let mut panels: [Option<Glass>; PANEL_COUNT] = [None, None, None, None];
    for index in 0..PANEL_COUNT {
        let rect = layout.panels()[index];
        let (backdrop_width, backdrop_height) = glass::backdrop_size(rect.w, rect.h);
        let (blur_width, blur_height) = glass::blur_size(rect.w, rect.h);
        let (layer_width, layer_height) = glass::layer_size(rect.w, rect.h);
        let (shadow_width, shadow_height) = glass::shadow_size(rect.w, rect.h);
        panels[index] = Some(Glass::new(
            format(),
            GlassBuffers {
                blur: buffer(blur_width * blur_height),
                wide_a: buffer(blur_width * blur_height * 2),
                wide_b: buffer(blur_width * blur_height * 2),
                backdrop: buffer(backdrop_width * backdrop_height),
                layer: buffer(layer_width * layer_height),
                shadow: Box::leak(vec![0u8; shadow_width * shadow_height].into_boxed_slice()),
            },
            rect,
        ));
    }
    let [rail, main, right, bar] = panels;
    let mut desktop = Desktop::new(
        layout,
        [rail.unwrap(), main.unwrap(), right.unwrap(), bar.unwrap()],
        0,
    );
    // The theme is a file, not code: the gallery reads one from the host and
    // the whole kit draws with it. The kernel will do the same the day it can
    // read a file, and nothing below this line changes.
    if let Ok(text) = std::fs::read_to_string("theme/dark.theme") {
        desktop.theme = kit::theme::Theme::parse(&text);
        println!("theme: theme/dark.theme");
    }

    // The services, all mocks: the gallery has no hardware.
    let mut input = Mock::new();
    let mut clock = Mock::new();
    clock.millis = 4_120;
    let storage = Mock::new();
    let network = Mock::new();
    let display = Mock::new();
    let mut power = Mock::new();
    input.pointer.x = 470;
    input.pointer.y = 336;
    input.millis = 4_120;

    // The backplate: the background, the lights and the shadows.
    let backplate = surface(width, height);
    let mut compositor = Compositor::new(backplate, surface(width, height));
    compositor.build_background(&screen, &desktop.scene());

    // A body of text behind the panels, for the material comparison:
    //
    //     cargo gallery -- --text --material=tight
    //
    // The scene has almost no detail at the scale a frost keeps - its own
    // nine-pixel detail is 10.8 levels and it spans 72 levels of red minus
    // blue - so a change in the frost is absorbed by it. Text is the opposite,
    // a stroke every few pixels, and it is what the glass will actually sit
    // over on a real desktop. It starts at x=40, outside the main panel's left
    // edge at x=112, so the same words are sharp on one side of the edge and
    // seen through the glass on the other.
    if std::env::args().any(|a| a == "--text") {
        let lines = [
            "the quick brown fox jumps over the lazy dog 0123456789",
            "sphinx of black quartz judge my vow 0123456789 abcdefgh",
            "pack my box with five dozen liquor jugs 0123456789",
            "how vexingly quick daft zebras jump 0123456789 abcdef",
            "the five boxing wizards jump quickly 0123456789 abcdef",
            "jackdaws love my big sphinx of quartz 0123456789 abcd",
            "bright vixens jump dozy fowl quack 0123456789 abcdefg",
            "waltz bad nymph for quick jigs vex 0123456789 abcdefgh",
            "the quick brown fox jumps over the lazy dog 0123456789",
        ];
        let mut y = 548;
        for line in lines {
            // Through the compositor's own handle: the backplate was moved
            // into it, and drawing through a second Surface over the same
            // pointer would be two handles on one buffer for no gain.
            text::draw(
                compositor.backdrop(),
                40,
                y,
                line,
                Style::Mono13,
                color::TEXT_PRIMARY,
                compositor.backdrop().bounds(),
            );
            y += 17;
        }
    }

    // The glass is built from the background, not from the screen: the panels
    // blur what is behind them, and what is behind them is the backplate.
    for index in 0..PANEL_COUNT {
        let backdrop = compositor.backdrop();
        desktop.glass[index].rebuild(
            backdrop,
            &desktop.panel_shape(index),
            desktop.panel_tint(index),
            &Bevel::current(),
            desktop.light_direction(index),
        );
    }
    {
        let layers = desktop.layers();
        compositor.paint_shadows(&layers);
    }

    // A few frames, so the springs and the arrival animation are where they
    // would be after a second of running.
    let mut damage = Damage::new();
    let mut now = 4_120;
    for frame in 0..90u64 {
        input.millis = now;
        desktop.update(&mut input, &clock, &storage, &network, &display, &mut power, &mut damage);
        desktop.stats.frame_ms = 4.71;
        desktop.stats.interval_ms = 16.67;
        desktop.stats.damaged = 3;
        desktop.stats.damage_area = 41_000;
        desktop.stats.frames = frame;
        desktop.stats.boot_ms = Some(1_842);
        desktop.stats.firmware_ms = Some(1_420);
        desktop.stats.bootloader_ms = Some(180);
        desktop.stats.kernel_ms = Some(242);
        desktop.stats.push(4.0 + (frame % 7) as f32 * 0.21);
        now += 16;
    }
    input.pointer.buttons = 0;
    compositor.set_cursor(Cursor {
        x: input.pointer.x,
        y: input.pointer.y,
        visible: true,
    });
    damage.add_all();
    {
        let layers = desktop.layers();
        compositor.present(&screen, &mut damage, &layers, &mut |surface, region| {
            desktop.paint(surface, region)
        }, &mut |surface, region| {
            desktop.paint_overlay(surface, region)
        });
    }

    image_from(&screen)
        .save(&format!("gallery/desktop-{}.png", stem))
        .expect("write desktop png");
    println!("desktop: gallery/desktop-{}.png", stem);
    let _ = Color::BLACK;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frame's update call, held to its argument list.
    ///
    /// `Desktop::update` takes the five services, the power service and the
    /// damage accumulator, in that order. The gallery once passed six arguments
    /// after the network service was added, so `&mut damage` landed in the power
    /// slot and the seventh was missing. Nothing noticed: this crate was
    /// `test = false`, so `cargo test` never built it, and the boot job builds
    /// the program rather than the gallery. The test is here so that the same
    /// change fails in a job that runs on every push, and it asserts on the
    /// result rather than only on the call: the first update replaces every
    /// panel's placeholder line with the service's own, so it has to damage
    /// something.
    #[test]
    fn the_update_call_takes_every_service_and_damages_what_changed() {
        let width = 1280usize;
        let height = 800usize;
        let layout = Layout::for_screen(width as i32, height as i32);

        let mut panels: [Option<Glass>; PANEL_COUNT] = [None, None, None, None];
        for index in 0..PANEL_COUNT {
            let rect = layout.panels()[index];
            let (backdrop_width, backdrop_height) = glass::backdrop_size(rect.w, rect.h);
            let (blur_width, blur_height) = glass::blur_size(rect.w, rect.h);
            let (layer_width, layer_height) = glass::layer_size(rect.w, rect.h);
            let (shadow_width, shadow_height) = glass::shadow_size(rect.w, rect.h);
            panels[index] = Some(Glass::new(
                format(),
                GlassBuffers {
                    blur: buffer(blur_width * blur_height),
                    wide_a: buffer(blur_width * blur_height * 2),
                    wide_b: buffer(blur_width * blur_height * 2),
                    backdrop: buffer(backdrop_width * backdrop_height),
                    layer: buffer(layer_width * layer_height),
                    shadow: Box::leak(
                        vec![0u8; shadow_width * shadow_height].into_boxed_slice(),
                    ),
                },
                rect,
            ));
        }
        let [rail, main, right, bar] = panels;
        let mut desktop = Desktop::new(
            layout,
            [rail.unwrap(), main.unwrap(), right.unwrap(), bar.unwrap()],
            0,
        );

        let mut input = Mock::new();
        let mut clock = Mock::new();
        clock.millis = 4_120;
        let storage = Mock::new();
        let network = Mock::new();
        let display = Mock::new();
        let mut power = Mock::new();
        let mut damage = Damage::new();

        desktop.update(
            &mut input,
            &clock,
            &storage,
            &network,
            &display,
            &mut power,
            &mut damage,
        );

        assert!(
            damage.count() > 0,
            "the first update puts the services' own words in the panels, so it must damage something"
        );
    }
}
