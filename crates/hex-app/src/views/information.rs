//! The information of the file: its checksums and how often each byte appears.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::{Class, Encoding};
use hex_file::{Report, Running, report};
use rust_i18n::t;
use telaio_app::number::format_decimal;
use telaio_ui::components::{
    IconButton, ModalPlacement, ProgressBar, framed_dialog, modal_body, modal_header_with_icon,
};

use crate::state::format;
use crate::state::launch::short;
use crate::state::locale::plural;
use crate::theme::metrics::{
    CHART_HEIGHT, INFORMATION_LABEL_WIDTH, INFORMATION_ROW_HEIGHT, INFORMATION_WIDTH,
};
use crate::theme::{BytePalette, PaletteExt};

use super::opening::reason;
use super::root::AppView;

/// How often the progress shows.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);
/// The shortest bar of a byte that is there.
const MIN_BAR: f32 = 2.0;

pub(super) struct Information {
    path: String,
    len: u64,
    encoding: Encoding,
    running: Running,
    report: Option<Result<Arc<Report>, String>>,
    /// The byte under the pointer in the chart.
    byte: Option<u8>,
    _tasks: [Task<()>; 2],
}

impl AppView {
    pub(super) fn open_information(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.document() else {
            return;
        };
        let Some(source) = document.source().cloned() else {
            return;
        };
        if window.has_active_dialog(cx) {
            return;
        }
        let running = Running::default();
        let progress = running.0.clone();
        let (path, len, encoding) = (
            short(&document.path, self.home.as_deref()),
            document.len(),
            document.encoding,
        );
        let read = cx.background_spawn(async move { report(&source, &progress) });
        let done = cx.spawn(async move |this, cx| {
            let report = read.await;
            let _ = this.update(cx, |view, cx| {
                if let Some(information) = &mut view.information {
                    information.report = match report {
                        Ok(report) => report.map(|report| Ok(Arc::new(report))),
                        Err(error) => {
                            log::warn!("a file cannot be read: {error}");
                            Some(Err(reason(&error)))
                        }
                    };
                    cx.notify();
                }
            });
        });
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PROGRESS_EVERY).await;
                let going = this.update(cx, |view, cx| {
                    let information = view.information.as_ref();
                    let going = information.is_some_and(|open| open.report.is_none());
                    if going {
                        cx.notify();
                    }
                    going
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        });
        self.information = Some(Information {
            path,
            len,
            encoding,
            running,
            report: None,
            byte: None,
            _tasks: [done, tick],
        });
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, window, _| {
            let (content, closed) = (view.clone(), view.clone());
            // Closing it stops the reading.
            let dialog = dialog.on_close(move |_, _, cx| {
                closed.update(cx, |view, _| view.information = None);
            });
            framed_dialog(
                dialog,
                INFORMATION_WIDTH,
                None,
                ModalPlacement::DEFAULT,
                window,
                move |_, cx| content.update(cx, |view, cx| view.render_information(cx)),
            )
        });
    }

    fn render_information(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let Some(information) = &self.information else {
            return div().into_any_element();
        };
        let line = || div().h(px(1.0)).my(px(8.0)).bg(palette.border);
        let body = v_flex()
            .child(self.information_row(t!("information.file"), &information.path, false, cx))
            .child(self.information_row(
                t!("information.size"),
                &plural("size.bytes", information.len as usize),
                false,
                cx,
            ))
            .child(line());
        let body = match &information.report {
            None => {
                let share = information.running.0.done() as f64 / information.len.max(1) as f64;
                body.child(
                    v_flex()
                        .py(px(12.0))
                        .gap(px(10.0))
                        .child(div().text_color(palette.fg_muted).child(
                            t!("information.reading", share = format::percent(share)).into_owned(),
                        ))
                        .child(ProgressBar::new(share as f32)),
                )
            }
            Some(Err(why)) => body.child(
                h_flex()
                    .py(px(12.0))
                    .gap(px(10.0))
                    .child(
                        Icon::new(IconName::TriangleAlert)
                            .with_size(px(15.0))
                            .text_color(palette.danger),
                    )
                    .child(why.clone()),
            ),
            Some(Ok(report)) => body
                .child(self.information_row("CRC-32", &report.crc32, true, cx))
                .child(self.information_row("MD5", &report.md5, true, cx))
                .child(self.information_row("SHA-1", &report.sha1, true, cx))
                .child(self.information_row("SHA-256", &report.sha256, true, cx))
                .child(line())
                .child(self.render_histogram(report, information, cx)),
        };
        v_flex()
            .child(modal_header_with_icon(
                IconName::Info,
                palette.fg_muted,
                t!("information.title"),
                cx,
            ))
            .child(modal_body().child(body))
            .into_any_element()
    }

    fn information_row(
        &self,
        label: impl Into<SharedString>,
        value: &str,
        copies: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = label.into();
        let text = value.to_string();
        h_flex()
            .min_h(px(INFORMATION_ROW_HEIGHT))
            .gap(px(12.0))
            .child(
                div()
                    .flex_none()
                    .w(px(INFORMATION_LABEL_WIDTH))
                    .text_color(cx.palette().fg_muted)
                    .child(label.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(px(12.5))
                    .child(text.clone()),
            )
            .when(copies, |row| {
                row.child(
                    IconButton::new(SharedString::from(format!("copy-{label}")), IconName::Copy)
                        .tooltip(t!("information.copy", name = label.as_ref()))
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.put_in_clipboard(text.clone(), window, cx)
                        })),
                )
            })
            .into_any_element()
    }

    fn render_histogram(
        &self,
        report: &Arc<Report>,
        information: &Information,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let colors = palette.bytes(self.settings.color_theme);
        let histogram = &report.histogram;
        let name = |byte: u8| {
            let mut text = String::new();
            hex_core::copy::push_hex(&mut text, byte, self.settings.uppercase);
            text
        };
        let detail = match (information.byte, histogram.most_common()) {
            (Some(byte), _) => format!(
                "{}: {}",
                name(byte),
                plural("information.times", histogram.0[usize::from(byte)] as usize)
            ),
            (None, Some((byte, share))) => t!(
                "information.scale",
                byte = name(byte),
                share = format::percent(share)
            )
            .into_owned(),
            (None, None) => String::new(),
        };
        let bars = histogram.bars();
        let (bar, lit, hovered) = (palette.fg_muted, palette.fg, information.byte);
        let chart = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let width = bounds.size.width / bars.len() as f32;
                for (byte, share) in bars.iter().enumerate() {
                    if *share <= 0.0 {
                        continue;
                    }
                    let height = (bounds.size.height * *share).max(px(MIN_BAR));
                    let left = bounds.left() + width * byte as f32;
                    let place = Bounds::new(
                        point(left, bounds.bottom() - height),
                        size(width * 0.75, height),
                    );
                    let on = hovered.is_some_and(|hovered| usize::from(hovered) == byte);
                    window.paint_quad(fill(place, if on { lit } else { bar }));
                }
            },
        )
        .size_full();
        let weak = cx.weak_entity();
        let pointer = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let byte = bounds.contains(&event.position).then(|| {
                        let share = (event.position.x - bounds.left()) / bounds.size.width;
                        (share * 256.0).clamp(0.0, 255.0) as u8
                    });
                    let _ = weak.update(cx, |view, cx| {
                        if let Some(information) = &mut view.information
                            && information.byte != byte
                        {
                            information.byte = byte;
                            cx.notify();
                        }
                    });
                });
            },
        )
        .absolute()
        .size_full();
        let shares = histogram.shares(information.encoding);
        let legend = Class::ALL.into_iter().zip(shares).map(|(class, share)| {
            let label = match class {
                Class::Filler => t!("class.filler"),
                Class::Text => t!("class.text"),
                Class::Other => t!("class.symbols"),
                Class::Control => t!("class.control"),
            };
            h_flex()
                .gap(px(7.0))
                .child(div().size(px(8.0)).rounded(px(2.0)).bg(colors.of(class)))
                .child(label.into_owned())
                .child(
                    div()
                        .text_color(palette.fg_muted)
                        .child(format::percent(share)),
                )
        });
        let axis = ["00", "40", "80", "C0"].map(|mark| div().w(relative(0.25)).child(mark));
        v_flex()
            .child(
                h_flex()
                    .gap(px(10.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t!("information.frequency").into_owned()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(palette.fg_muted)
                            .child(detail),
                    )
                    .child(
                        t!(
                            "information.entropy",
                            bits = format_decimal(histogram.entropy(), 2)
                        )
                        .into_owned(),
                    ),
            )
            .child(
                div()
                    .relative()
                    .mt(px(10.0))
                    .h(px(CHART_HEIGHT))
                    .child(chart)
                    .child(pointer),
            )
            .child(
                h_flex()
                    .relative()
                    .mt(px(4.0))
                    .pt(px(4.0))
                    .border_t_1()
                    .border_color(palette.border)
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(px(11.0))
                    .text_color(palette.fg_muted)
                    .children(axis)
                    .child(div().absolute().right_0().child("FF")),
            )
            .child(
                h_flex()
                    .mt(px(12.0))
                    .flex_wrap()
                    .gap(px(16.0))
                    .text_size(px(12.0))
                    .children(legend),
            )
    }
}
