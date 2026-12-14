use std::path::PathBuf;

use xilem::{
    WidgetView,
    kurbo::{Affine, Point, Size, Vec2},
    masonry::{
        core::CursorIcon,
        imaging::Painter,
        layout::{AsUnit, UnitPoint},
        properties::types::CrossAxisAlignment,
    },
    peniko::{ImageBrush, ImageData},
    style::Style,
    view::{
        FlexExt, FlexSpacer, canvas, flex_col, flex_row, label, resize_observer, sized_box,
        text_input, zstack,
    },
};

use crate::{
    config::Command,
    workspace::{Purpose, Request},
};

use super::{
    App, Overlay, Page,
    layout::{BASE, FG, MUTED, RAISED, accent, cancel, control, dialog, panel_bg},
    widgets::{PointerAreaAction, PointerAreaView},
};

const MIN_CARD: Size = Size::new(248., 204.);
const DEFAULT_CARD: Size = Size::new(290., 304.);
const MARGIN: f64 = 8.;
const DRAG_THRESHOLD: f64 = 4.;

#[derive(Default)]
pub(super) struct Reference {
    pub(super) path: String,
    pub(super) image: Option<ImageData>,
    pub(super) visible: bool,
    pinned: bool,
    position: Option<Point>,
    dimensions: Option<Size>,
    panel_drag: Option<PanelDrag>,
    size: Size,
    offset: Vec2,
    zoom: f64,
    drag: Option<Drag>,
}

#[derive(Clone, Copy)]
struct PanelDrag {
    start: Point,
    origin: Point,
    size: Size,
}

struct Drag {
    start: Point,
    last: Point,
    moved: bool,
}

impl Reference {
    pub(super) fn install(&mut self, image: ImageData) {
        self.panel_drag = None;
        self.image = Some(image);
        self.visible = true;
        self.fit();
    }

    fn fit(&mut self) {
        self.offset = Vec2::ZERO;
        self.zoom = 1.;
        self.drag = None;
    }

    fn transform(&self, image: &ImageData, size: Size) -> Affine {
        let width = f64::from(image.width);
        let height = f64::from(image.height);
        let scale = (size.width / width).min(size.height / height) * self.zoom;
        Affine::translate(size.to_rect().center().to_vec2() + self.offset)
            * Affine::scale(scale)
            * Affine::translate(Vec2::new(-width / 2., -height / 2.))
    }

    fn sample(&self, point: Point) -> Option<[u8; 4]> {
        if self.size.area() <= 0. || !self.size.to_rect().contains(point) {
            return None;
        }
        let image = self.image.as_ref()?;
        let pixel = self.transform(image, self.size).inverse() * point;
        if pixel.x < 0.
            || pixel.y < 0.
            || pixel.x >= f64::from(image.width)
            || pixel.y >= f64::from(image.height)
        {
            return None;
        }
        let index = (pixel.y as usize * image.width as usize + pixel.x as usize) * 4;
        let rgba: [u8; 4] = image.data.data().get(index..index + 4)?.try_into().ok()?;
        // An invisible pixel has no visible color to sample.
        (rgba[3] > 0).then_some([rgba[0], rgba[1], rgba[2], 255])
    }

    fn pan_to(&mut self, point: Point) {
        if let Some(drag) = &mut self.drag {
            drag.moved |= drag.start.distance(point) >= DRAG_THRESHOLD;
            if drag.moved {
                self.offset += point - drag.last;
                drag.last = point;
            }
        }
    }

    fn zoom_at(&mut self, anchor: Point, factor: f64) {
        let zoom = (self.zoom * factor).clamp(1., 32.);
        let center = self.size.to_rect().center();
        let local = anchor - center;
        self.offset = local - (local - self.offset) * (zoom / self.zoom);
        self.zoom = zoom;
    }
}

fn interactive(app: &App) -> bool {
    app.page == Page::Canvas
        && app.reference.visible
        && matches!(app.overlay, Overlay::None)
        && !app.editor.busy()
        && !app.document_pending()
}

fn pointer(app: &mut App, event: PointerAreaAction) {
    if !interactive(app) {
        return;
    }
    let reference = &mut app.reference;
    match event {
        PointerAreaAction::PanPressed { point } => {
            // A middle click navigates without sampling a new drawing color.
            reference.drag = Some(Drag {
                start: point,
                last: point,
                moved: true,
            });
        }
        PointerAreaAction::Pressed { point, .. }
        | PointerAreaAction::TouchPressed { point, .. } => {
            reference.drag = Some(Drag {
                start: point,
                last: point,
                moved: false,
            });
        }
        PointerAreaAction::Moved { point, .. } => reference.pan_to(point),
        PointerAreaAction::Released { point, .. } => {
            reference.pan_to(point);
            if reference.drag.take().is_some_and(|drag| !drag.moved)
                && let Some(ink) = reference.sample(point)
            {
                app.editor.session.brush.ink = ink;
            }
        }
        PointerAreaAction::Navigate {
            anchor,
            factor,
            delta,
            ..
        } => {
            reference.zoom_at(anchor, factor);
            reference.offset += delta
        }
        PointerAreaAction::SampleInk { .. } | PointerAreaAction::EraserPressed { .. } => {}
        PointerAreaAction::Cancelled => reference.drag = None,
        PointerAreaAction::Zoom { anchor, factor } => reference.zoom_at(anchor, factor),
    }
}

fn geometry(app: &App) -> (Size, Point, Size) {
    let view = app.editor.canvas.viewport.view_rect().size();
    let available = Size::new(
        (view.width - 2. * MARGIN).max(MIN_CARD.width),
        (view.height - 2. * MARGIN).max(MIN_CARD.height),
    );
    let size = app
        .reference
        .dimensions
        .unwrap_or(if app.viewport.compact {
            MIN_CARD
        } else {
            DEFAULT_CARD
        })
        .clamp(MIN_CARD, available);
    let free = available.to_vec2() - size.to_vec2();
    let origin = app
        .reference
        .position
        .unwrap_or_else(|| Point::new(if app.layout_spec().left { free.x } else { 0. }, 0.));
    let origin = Point::new(origin.x.clamp(0., free.x), origin.y.clamp(0., free.y));
    (available, origin, size)
}

pub(super) fn bounds(app: &App) -> (Size, UnitPoint) {
    let (available, origin, size) = geometry(app);
    let free = available.to_vec2() - size.to_vec2();
    let alignment = UnitPoint::new(origin.x / free.x.max(1.), origin.y / free.y.max(1.));
    (
        Size::new(size.width + 2. * MARGIN, size.height + 2. * MARGIN),
        alignment,
    )
}

fn panel_pointer(app: &mut App, event: PointerAreaAction, resize: bool) {
    if !interactive(app) || app.reference.pinned {
        return;
    }
    let (available, origin, size) = geometry(app);
    let panel = &mut app.reference;
    match event {
        PointerAreaAction::Pressed { point, .. }
        | PointerAreaAction::TouchPressed { point, .. } => {
            panel.panel_drag = Some(PanelDrag {
                start: point,
                origin,
                size,
            });
        }
        PointerAreaAction::Moved { point, .. } | PointerAreaAction::Released { point, .. } => {
            let Some(drag) = panel.panel_drag else {
                return;
            };
            let delta = point - drag.start;
            if resize {
                panel.position = Some(drag.origin);
                let max = Size::new(
                    available.width - drag.origin.x,
                    available.height - drag.origin.y,
                );
                panel.dimensions = Some(
                    Size::new(drag.size.width + delta.x, drag.size.height + delta.y)
                        .clamp(MIN_CARD, max),
                );
            } else {
                let next = drag.origin + delta;
                panel.position = Some(Point::new(
                    next.x.clamp(0., available.width - size.width),
                    next.y.clamp(0., available.height - size.height),
                ));
            }
            if matches!(event, PointerAreaAction::Released { .. }) {
                panel.panel_drag = None;
            }
        }
        PointerAreaAction::Cancelled => {
            if let Some(drag) = panel.panel_drag.take() {
                panel.position = Some(drag.origin);
                panel.dimensions = Some(drag.size);
            }
        }
        _ => {}
    }
}

pub(super) fn card(app: &App) -> impl WidgetView<App> + use<> {
    let image = resize_observer(
        |a: &mut App, size| a.reference.size = size,
        zstack((
            canvas(|a: &mut App, _, scene, size| {
                let mut painter = Painter::new(scene);
                painter.fill_rect(size.to_rect(), BASE);
                if let Some(image) = &a.reference.image {
                    painter.push_fill_clip(size.to_rect());
                    painter.draw_image(
                        &ImageBrush::new(image.clone()),
                        a.reference.transform(image, size),
                    );
                    painter.pop_clip();
                }
            })
            .alt_text("Reference image. Click to sample a color, drag to pan, scroll to zoom."),
            PointerAreaView::new(pointer).wheel_zoom(),
        )),
    );

    let pinned = app.reference.pinned;
    let (_, _, size) = geometry(app);
    let header = flex_row((
        sized_box(zstack((
            label(if pinned {
                "Reference"
            } else {
                "⠿  Reference"
            })
            .text_size(14.)
            .color(FG),
            (!pinned).then(|| {
                PointerAreaView::new(|a: &mut App, e| panel_pointer(a, e, false))
                    .window_drag(CursorIcon::Move)
            }),
        )))
        .height(32.px())
        .flex(1.),
        control(if pinned { "Unpin" } else { "Pin" }, pinned, |a| {
            if interactive(a) {
                a.reference.pinned = !a.reference.pinned;
                a.reference.panel_drag = None;
            }
        }),
    ))
    .gap(6.px());
    sized_box(
        flex_col((
            header,
            sized_box(image).flex(1.),
            flex_row((
                control("Fit", false, |a| {
                    if interactive(a) {
                        a.reference.fit();
                    }
                }),
                FlexSpacer::Flex(1.),
                control("Change", false, |a| a.dispatch(Command::Reference)),
                control("Hide", false, |a| a.dispatch(Command::ToggleReference)),
                (!pinned).then(|| {
                    sized_box(zstack((
                        label("◢").text_size(14.).color(MUTED),
                        PointerAreaView::new(|a: &mut App, e| panel_pointer(a, e, true))
                            .window_drag(CursorIcon::SeResize),
                    )))
                    .dims((24.px(), 30.px()))
                }),
            ))
            .gap(4.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(7.px()),
    )
    .dims((size.width.px(), size.height.px()))
    .padding(9.px())
    .border(RAISED, 1.px())
    .corner_radius(9.px())
    .background_color(panel_bg())
}

fn dialog_ready(app: &App) -> bool {
    matches!(app.overlay, Overlay::Reference) && app.io.pending.is_none()
}

fn pin(app: &mut App) {
    if !dialog_ready(app) {
        return;
    }
    let path = PathBuf::from(app.reference.path.trim().trim_matches('"'));
    if !path.is_absolute() {
        app.notice = "Enter the full path to a PNG file".into();
        return;
    }
    app.notice.clear();
    app.submit(Request::Reference(path));
}

pub(super) fn dialog_view(app: &App) -> impl WidgetView<App> + use<> {
    let loading = app.io.pending.is_some();
    let notice = if loading {
        "Reading reference…".to_owned()
    } else {
        app.notice.clone()
    };
    dialog(
        flex_col((
            label("Reference image").text_size(19.).color(FG),
            label("This PC   ·   PNG file location")
                .text_size(13.)
                .color(MUTED),
            flex_row((
                text_input(app.reference.path.clone(), |a: &mut App, value| {
                    if dialog_ready(a) {
                        a.reference.path = value;
                    }
                })
                .disabled(loading)
                .flex(1.),
                control("Browse…", false, |a| a.browse(Purpose::ReferencePng)),
            ))
            .gap(6.px()),
            label(notice).text_size(13.).color(accent()),
            flex_row((
                control("Cancel", false, |a| {
                    if dialog_ready(a) {
                        cancel(a);
                    }
                }),
                app.reference.image.is_some().then(|| {
                    control("Remove", false, |a| {
                        if dialog_ready(a) {
                            a.reference = Reference::default();
                            cancel(a);
                        }
                    })
                }),
                FlexSpacer::Flex(1.),
                control("Paste image", false, |a| {
                    if dialog_ready(a) {
                        a.submit(Request::PasteReference);
                    }
                }),
                control("Open PNG", true, pin),
            ))
            .gap(6.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(8.px()),
    )
}
