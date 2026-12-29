//! The map of the file: what each part of it has, the results of the search, and the part on screen,
//! which is also the scrollbar.

use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::Class;
use rust_i18n::t;

use crate::theme::metrics::{MAP_INSET, MAP_MARK_HEIGHT, MAP_THUMB_MIN, MAP_WIDTH, RADIUS_SM};
use crate::theme::{BytePalette, PaletteExt};

use super::grid::follow_place;
use super::root::{AppView, Drag};

/// How strong each kind of byte is in the map.
fn strength(class: Class) -> f32 {
    match class {
        Class::Filler => 0.25,
        Class::Text => 0.4,
        Class::Other | Class::Control => 0.75,
    }
}

impl AppView {
    /// The top and the height of the part on screen, in pixels. `None` when all of it is.
    fn thumb(&self) -> Option<(f32, f32)> {
        let (_, layout) = self.geometry()?;
        let last = layout.last_top();
        if last <= 0.0 {
            return None;
        }
        let height = f32::from(self.map_area.get().size.height);
        let share = (layout.visible / layout.rows() as f64) as f32;
        let thumb = (height * share).max(MAP_THUMB_MIN).min(height);
        let place = (self.document()?.top / last) as f32;
        Some(((height - thumb) * place, thumb))
    }

    pub(super) fn drag_map(&mut self, place: Point<Pixels>, taken: f32, cx: &mut Context<Self>) {
        let (Some((_, layout)), Some((_, thumb))) = (self.geometry(), self.thumb()) else {
            return;
        };
        let area = self.map_area.get();
        let room = f32::from(area.size.height) - thumb;
        if room <= 0.0 {
            return;
        }
        let share = f64::from((f32::from(place.y - area.top()) - taken) / room);
        if let Some(document) = self.document_mut() {
            document.top = layout.clamp(share * layout.last_top());
        }
        cx.notify();
    }

    fn press_map(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some((top, thumb)) = self.thumb() else {
            return;
        };
        let y = f32::from(event.position.y - self.map_area.get().top());
        let taken = match (top..top + thumb).contains(&y) {
            true => y - top,
            // Out of it, the part under the pointer comes to the screen.
            false => thumb / 2.0,
        };
        self.drag = Some(Drag::Map(taken));
        self.drag_map(event.position, taken, cx);
    }

    /// The top and the height of what is not saved, in a map `height` pixels high.
    fn change_places(&self, height: f32) -> Vec<(f32, f32)> {
        let marked = self.settings.mark_changes;
        let Some(document) = self.document().filter(|_| marked) else {
            return Vec::new();
        };
        let Some(buffer) = document.buffer().filter(|buffer| buffer.edits.is_dirty()) else {
            return Vec::new();
        };
        let share = document.len() as f64 / f64::from(height.max(1.0));
        let mut places: Vec<(f32, f32)> = Vec::new();
        for pixel in 0..height as u32 {
            let at = |pixel: u32| (f64::from(pixel) * share) as u64;
            // In a small file several pixels are the same byte.
            let range = at(pixel)..at(pixel + 1).max(at(pixel) + 1);
            if buffer.edits.has_changed(range) {
                let top = pixel as f32;
                match places.last_mut() {
                    Some((start, height)) if *start + *height == top => *height += 1.0,
                    _ => places.push((top, 1.0)),
                }
            }
        }
        places
    }

    pub(super) fn render_map(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let colors = palette.bytes(self.settings.color_theme);
        let shown = self.settings.show_map;
        let bands = match self.document_mut() {
            Some(document) if shown => document.bands(),
            _ => [].into(),
        };
        let height = f32::from(self.map_area.get().size.height);
        let marks = self.hit_places(height);
        let changes = self.change_places(height);
        let dragged = matches!(self.drag, Some(Drag::Map(_)));
        let (hover, pressed, changed) = (palette.hover, palette.pressed, palette.success);
        let thumb = self.thumb().map(|(top, thumb)| {
            div()
                .id("map-thumb")
                .absolute()
                .left_0()
                .right_0()
                .top(px(top))
                .h(px(thumb))
                .rounded(px(RADIUS_SM))
                .border_1()
                .border_color(match dragged {
                    true => palette.accent,
                    false => palette.fg_muted,
                })
                .bg(if dragged { pressed } else { hover })
                .hover(move |style| style.border_color(palette.fg).bg(pressed))
        });
        let tip = t!("map.tooltip").into_owned();
        div()
            .id("map")
            .relative()
            .flex_none()
            .w(px(MAP_WIDTH))
            .border_l_1()
            .border_color(cx.palette().border)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event, _, cx| this.press_map(event, cx)),
            )
            .on_scroll(cx.listener(|this, event, _, cx| this.turn_wheel(event, cx)))
            .when(shown, |map| {
                map.tooltip(move |window, cx| tooltip::Tooltip::new(tip.clone()).build(window, cx))
            })
            .child(follow_place(&self.map_area, cx))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| {
                        let total: usize = bands.iter().map(|(_, count)| count).sum();
                        let part = bounds.size.height / total.max(1) as f32;
                        let inside = bounds.left() + px(MAP_INSET)..bounds.right() - px(MAP_INSET);
                        let mut done = 0;
                        for (class, count) in bands.iter() {
                            let top = bounds.top() + part * done as f32;
                            done += count;
                            let band = Bounds::from_corners(
                                point(inside.start, top),
                                point(inside.end, bounds.top() + part * done as f32),
                            );
                            let color = colors.of(*class).opacity(strength(*class));
                            window.paint_quad(fill(band, color));
                        }
                        for (top, height) in &changes {
                            let mark = Bounds::new(
                                point(bounds.left(), bounds.top() + px(*top)),
                                size(bounds.size.width, px(height.max(MAP_MARK_HEIGHT))),
                            );
                            window.paint_quad(fill(mark, changed));
                        }
                        for mark in &marks {
                            let top = bounds.top() + px(*mark);
                            let mark = Bounds::new(
                                point(bounds.left(), top),
                                size(bounds.size.width, px(MAP_MARK_HEIGHT)),
                            );
                            window.paint_quad(fill(mark, colors.current_hit));
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(thumb)
    }
}
