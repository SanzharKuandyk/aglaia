use xilem::{kurbo::Point, view::text_input};

use crate::document::{Document, Frame, Resolution};

use super::*;

#[derive(Default)]
pub(in crate::app) struct FrameForm {
    width: String,
    height: String,
    dpi: String,
    infinite: bool,
    center_view: bool,
}

impl FrameForm {
    pub(in crate::app) fn from_doc(doc: &Document) -> Self {
        Self {
            width: doc.width.to_string(),
            height: doc.height.to_string(),
            dpi: doc.resolution.ppi().to_string(),
            infinite: doc.frame.infinite,
            center_view: false,
        }
    }

    fn apply(&self, app: &mut App) -> Result<(), &'static str> {
        let w = self
            .width
            .trim()
            .parse::<u32>()
            .map_err(|_| "Enter a width in pixels")?;
        let h = self
            .height
            .trim()
            .parse::<u32>()
            .map_err(|_| "Enter a height in pixels")?;
        let resolution = Resolution::parse(&self.dpi)?;
        let c = &mut app.editor.canvas;
        let Point { x, y } = if self.center_view {
            c.document_point(c.viewport.view_rect().center())
        } else {
            c.page.center()
        };
        let frame = Frame {
            x: (x - w as f64 / 2.).round() as i32,
            y: (y - h as f64 / 2.).round() as i32,
            infinite: self.infinite,
        };
        let doc = &app.editor.session.document;
        let changed_frame = (frame, w, h) != (doc.frame, doc.width, doc.height);
        app.editor
            .session
            .resize_with_resolution(frame, w, h, resolution)?;
        if changed_frame {
            c.page = app.editor.session.document.frame_rect();
            c.fit();
        }
        Ok(())
    }
}

fn preset(label: &'static str, w: u32, h: u32) -> impl WidgetView<App> {
    control(label, false, move |a| {
        a.frame.width = w.to_string();
        a.frame.height = h.to_string();
    })
}

pub(super) fn dialog_view(app: &App) -> impl WidgetView<App> + use<> {
    let f = &app.frame;
    dialog(
        flex_col((
            label("Canvas & export frame").text_size(19.).color(FG),
            flex_row((
                control("Page", !f.infinite, |a| a.frame.infinite = false).flex(1.),
                control("Infinite", f.infinite, |a| a.frame.infinite = true).flex(1.),
            ))
            .gap(6.px()),
            flex_row((
                preset("Portrait", 1600, 2000).flex(1.),
                preset("Square", 1600, 1600).flex(1.),
                preset("Landscape", 2000, 1600).flex(1.),
                control("Swap", false, |a| {
                    std::mem::swap(&mut a.frame.width, &mut a.frame.height)
                }),
            ))
            .gap(6.px()),
            flex_row((
                text_input(f.width.clone(), |a: &mut App, v| a.frame.width = v)
                    .placeholder("Width")
                    .flex(1.),
                label("×").text_size(13.).color(MUTED),
                text_input(f.height.clone(), |a: &mut App, v| a.frame.height = v)
                    .placeholder("Height")
                    .flex(1.),
                label("px").text_size(13.).color(MUTED),
            ))
            .gap(8.px()),
            flex_row((
                label("Print DPI").text_size(13.).color(MUTED),
                text_input(f.dpi.clone(), |a: &mut App, v| a.frame.dpi = v).flex(1.),
                [72, 150, 300, 600].map(|dpi| {
                    control(dpi.to_string(), f.dpi == dpi.to_string(), move |a| {
                        a.frame.dpi = dpi.to_string();
                    })
                }),
            ))
            .gap(6.px()),
            label(print_size(f)).text_size(12.).color(MUTED),
            flex_row((
                control("Keep frame center", !f.center_view, |a| {
                    a.frame.center_view = false
                })
                .flex(1.),
                control("Center on view", f.center_view, |a| {
                    a.frame.center_view = true
                })
                .flex(1.),
            ))
            .gap(6.px()),
            label(if f.infinite {
                "Draw beyond the frame. PNG exports only the framed area."
            } else {
                "Resizing hides off-page ink without scaling or deleting it."
            })
            .text_size(13.)
            .color(MUTED),
            label(app.notice.clone()).text_size(12.).color(accent()),
            flex_row((
                control("Cancel", false, cancel),
                FlexSpacer::Flex(1.),
                control("Apply", true, |a| {
                    let form = std::mem::take(&mut a.frame);
                    match form.apply(a) {
                        Ok(()) => cancel(a),
                        Err(msg) => {
                            a.frame = form;
                            a.notice = msg.into()
                        }
                    }
                }),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(11.px()),
    )
}

fn print_size(form: &FrameForm) -> String {
    let size = form
        .width
        .trim()
        .parse::<u32>()
        .ok()
        .zip(form.height.trim().parse::<u32>().ok())
        .zip(Resolution::parse(&form.dpi).ok());
    if let Some(((width, height), dpi)) = size {
        format!(
            "Print {:.2} × {:.2} in · pixel dimensions unchanged by DPI",
            dpi.print_inches(width),
            dpi.print_inches(height)
        )
    } else {
        "DPI sets the print size without changing pixels".into()
    }
}
