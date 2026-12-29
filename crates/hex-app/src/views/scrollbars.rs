//! The horizontal scroll of the bytes, which are painted and not laid out.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::scroll::{Scrollbar, ScrollbarHandle, ScrollbarMode};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::theme::Palette;

/// How far something painted is moved to the left, its width and the place it is seen in.
#[derive(Clone, Default)]
pub(super) struct Across {
    left: Rc<Cell<f32>>,
    width: Rc<Cell<f32>>,
    place: Rc<Cell<Bounds<Pixels>>>,
}

impl Across {
    /// Tells the place and the width of what is painted. What was out stays inside.
    pub fn fit(&self, place: Bounds<Pixels>, width: f32) {
        self.place.set(place);
        self.width.set(width);
        self.set_left(self.left());
    }

    pub fn left(&self) -> f32 {
        self.left.get()
    }

    pub fn set_left(&self, left: f32) {
        self.left.set(left.clamp(0.0, self.most()));
    }

    fn most(&self) -> f32 {
        (self.width.get() - f32::from(self.place.get().size.width)).max(0.0)
    }

    pub fn overflows(&self) -> bool {
        self.most() > 0.5
    }

    /// Moves so what is between two places shows.
    pub fn reveal(&self, from: f32, to: f32) {
        let seen = f32::from(self.place.get().size.width);
        self.set_left(self.left().max(to - seen).min(from));
    }
}

impl ScrollbarHandle for Across {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.place.get()
    }

    fn offset(&self) -> Point<Pixels> {
        point(px(-self.left()), px(0.0))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        self.set_left(-f32::from(offset.x));
    }

    fn content_size(&self) -> Size<Pixels> {
        size(px(self.width.get()), self.place.get().size.height)
    }
}

/// The scrollbar at the bottom of the bytes, while they do not fit.
pub(super) fn across_scrollbar(handle: &Across, palette: &Palette) -> Option<Div> {
    let track = palette.overlay.opacity(0.0);
    handle.overflows().then(|| {
        div().absolute().inset_0().child(
            Scrollbar::horizontal(handle)
                .id("across")
                .mode(ScrollbarMode::Always)
                .styles(move |styles| {
                    styles
                        .track(|style| style.bg(track).border_color(track))
                        .track_hover(|style| style.bg(track).border_color(track))
                        .track_active(|style| style.bg(track).border_color(track))
                }),
        )
    })
}
