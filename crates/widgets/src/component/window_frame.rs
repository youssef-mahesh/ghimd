//! A window: a titlebar and the space under it.
//!
//! There is no window manager in phase 1 and nothing overlaps, so this is the
//! frame a panel wears rather than something that can be dragged. What it
//! gives the desktop is one place that decides where a panel's title goes and
//! how much room the content has.

use ty::text::FaceOf;
use crate::component::State;
use gfx::Draw;
use gfx::shape::Shape;
use gfx::surface::{Rect, Surface};
use ty::text;
use tokens::tokens::{color, layout, space, typography};

pub struct Titlebar<'a> {
    pub title: &'a str,
    /// The smaller line at the right end, for what the panel is showing.
    pub detail: &'a str,
}

impl<'a> Titlebar<'a> {
    pub fn paint(&self, target: &Surface, rect: Rect, clip: Rect) {
        text::draw(
            target,
            rect.x,
            text::baseline_in(rect, typography::TITLE),
            self.title,
            typography::TITLE,
            color::TEXT_PRIMARY,
            clip,
        );
        if !self.detail.is_empty() {
            text::draw_right(
                target,
                rect.right(),
                text::baseline_in(rect, typography::MICRO),
                self.detail,
                typography::MICRO,
                color::TEXT_TERTIARY,
                clip,
            );
        }
        Shape::RoundedRect {
            rect: Rect::new(rect.x, rect.bottom() - 1, rect.w, 1),
            radius: 0,
        }
        .fill(target, color::HAIRLINE, clip);
    }
}

pub struct WindowFrame<'a> {
    pub title: &'a str,
    pub detail: &'a str,
}

impl<'a> WindowFrame<'a> {
    pub fn titlebar_rect(&self, panel: Rect) -> Rect {
        Rect::new(
            panel.x + layout::PANEL_PADDING,
            panel.y + layout::PANEL_PADDING,
            panel.w - 2 * layout::PANEL_PADDING,
            layout::TITLEBAR_HEIGHT - layout::PANEL_PADDING / 2,
        )
    }

    /// Where the content starts and how much room it has.
    pub fn content_rect(&self, panel: Rect) -> Rect {
        let titlebar = self.titlebar_rect(panel);
        Rect::new(
            panel.x + layout::PANEL_PADDING,
            titlebar.bottom() + space::LG,
            panel.w - 2 * layout::PANEL_PADDING,
            panel.bottom() - layout::PANEL_PADDING - (titlebar.bottom() + space::LG),
        )
    }

    pub fn paint(&self, target: &Surface, panel: Rect, _state: State, clip: Rect) {
        Titlebar {
            title: self.title,
            detail: self.detail,
        }
        .paint(target, self.titlebar_rect(panel), clip);
    }
}
