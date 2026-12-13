use std::sync::Arc;

use xilem::{
    Color, WidgetView,
    core::memoize,
    kurbo::{Affine, BezPath, Point, Rect, Stroke},
    masonry::{
        imaging::Painter,
        layout::{AsUnit, Dim, UnitPoint},
        properties::{BoxShadow, LineBreaking, Padding, types::CrossAxisAlignment},
    },
    peniko::{Blob, ImageAlphaType, ImageBrush, ImageData, ImageFormat},
    style::Style,
    view::{
        FlexExt, FlexSpacer, ZStackExt, button, canvas, flex_col, flex_row, label, portal,
        sized_box, transformed, zstack,
    },
};

use crate::{
    app::{
        layouts::{LayoutSpec, Panel},
        widgets::slide::Slide,
    },
    config::Command::{
        self, AlphaLock, Brushes, Clear, Delete, Dock, Down, Duplicate, LayerMenu, Rename, Studio,
        Up,
    },
    document::Layer,
    editor::Tool,
    render::draw_paths,
};

use super::super::{layer_drag, panel_drag};
use super::{
    App, BASE, BUTTON_EDGE, BUTTON_FACE, FG, Icon, MUTED, Overlay, RAISED, SLIDER_HEIGHT, accent,
    blend, color, floating_shadow, icons, locked, panel_bg, scrub, selected_bg, studio,
};

const INSET: f64 = 6.;
const PANEL_GAP: f64 = 8.;
const CONTROL: f64 = 24.;
const ROW_GAP: f64 = 3.;
const BRUSH_STRIDE: f64 = CONTROL + ROW_GAP;
const BRUSH_CHROME: f64 = CONTROL + 2. * INSET;
const LAYER_ROW: f64 = 27.;
const LAYER_HEADER: f64 = 32.;
const OPACITY_ROW: f64 = SLIDER_HEIGHT;
const LAYER_GAP: f64 = 5.;
const LAYER_CHROME: f64 = LAYER_HEADER + 2. * CONTROL + OPACITY_ROW + 4. * LAYER_GAP + 2. * INSET;

struct DockDimensions {
    brush_rows: usize,
    wheel_height: f64,
}

impl DockDimensions {
    fn fit(spec: LayoutSpec, window_height: f64, content_width: f64) -> Self {
        // The shell reserves space for the navigation and workspace footer.
        const SHELL_CHROME: f64 = 67.;
        const MIN_WINDOW_HEIGHT: f64 = 560.;
        const AUTO_WHEEL_MARGIN: f64 = 24.;
        const AUTO_WHEEL_MAX: f64 = 162.;
        const AUTO_ROWS_MAX: usize = 6;
        let min_rows = usize::from(*LayoutSpec::ROWS.start());
        let min_wheel = f64::from(*LayoutSpec::WHEEL.start());
        let extra_height = (window_height - MIN_WINDOW_HEIGHT).max(0.);
        // Reserve three layer rows in a short window and five at ordinary heights.
        let layer_stride = LAYER_ROW + ROW_GAP;
        let layer_list = if spec.layer_rows == 0 {
            3. * layer_stride - ROW_GAP + (extra_height / 4.).min(2. * layer_stride)
        } else {
            f64::from(spec.layer_rows) * layer_stride - ROW_GAP
        };
        let adjustable = window_height
            - SHELL_CHROME
            - 2. * PANEL_GAP
            - (color::PICKER_CHROME + 2. * INSET)
            - BRUSH_CHROME
            - LAYER_CHROME
            - layer_list;

        let requested_rows = usize::from(spec.brush_rows);
        let (requested_wheel, reserved_rows) = if spec.wheel_px == 0 {
            (
                (104. + extra_height / 4.)
                    .min(AUTO_WHEEL_MAX.min(content_width - AUTO_WHEEL_MARGIN)),
                requested_rows.max(min_rows),
            )
        } else {
            (f64::from(spec.wheel_px), min_rows)
        };
        let wheel_limit = (adjustable - reserved_rows as f64 * BRUSH_STRIDE).max(min_wheel);
        let wheel_height = requested_wheel.min(content_width).min(wheel_limit);
        let row_limit = ((adjustable - wheel_height) / BRUSH_STRIDE).floor() as usize;
        let brush_rows = if requested_rows == 0 {
            AUTO_ROWS_MAX
        } else {
            requested_rows
        }
        .min(row_limit)
        .max(min_rows);
        Self {
            brush_rows,
            wheel_height,
        }
    }
}

/// Small, bounded samples of the raw layer. Repaint on committed changes,
/// including a replacement document that happens to have the same revision.
fn thumbnail(app: &App, layer: &Layer) -> impl WidgetView<App> + use<> {
    let key = (
        app.document_generation,
        (
            app.editor.session.document.frame_rect(),
            layer.content_epoch,
        ),
        layer.id,
        layer.name.clone(),
    );
    memoize(key, |(_, _, id, name)| {
        let id = *id;
        canvas(move |a: &mut App, _, scene, size| {
            let doc = &a.editor.session.document;
            let Some(layer) = doc.layer(id) else { return };
            if layer.is_vector() {
                let scale = (size.width / doc.width as f64).min(size.height / doc.height as f64);
                let transform = Affine::translate(size.to_rect().center().to_vec2())
                    * Affine::scale(scale)
                    * Affine::translate(-doc.frame_rect().center().to_vec2());
                let mut painter = Painter::new(scene);
                painter.push_fill_clip(size.to_rect());
                draw_paths(&mut painter, layer, transform, doc.frame_rect());
                painter.pop_clip();
                return;
            }
            if layer.tile_count() == 0 {
                return;
            }
            let (w, h) = (72, 48);
            let scale = (doc.width as f64 / w as f64).max(doc.height as f64 / h as f64);
            let placed = layer
                .image()
                .map(|image| (image, image.transform().inverse()));
            let mut pixels = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    let u = (x as f64 + 0.5 - w as f64 / 2.) * scale + doc.width as f64 / 2.;
                    let v = (y as f64 + 0.5 - h as f64 / 2.) * scale + doc.height as f64 / 2.;
                    let color =
                        if u >= 0. && v >= 0. && u < doc.width as f64 && v < doc.height as f64 {
                            let (x, y) = (doc.frame.x + u as i32, doc.frame.y + v as i32);
                            if let Some((image, inverse)) = placed {
                                image.sample(inverse * Point::new(x as f64 + 0.5, y as f64 + 0.5))
                            } else {
                                layer.pixel(x, y).unwrap_or_default()
                            }
                        } else {
                            [0; 4]
                        };
                    pixels.extend_from_slice(&color)
                }
            }
            let img = ImageBrush::new(ImageData {
                data: Blob::new(Arc::new(pixels)),
                width: w,
                height: h,
                format: ImageFormat::Rgba8,
                alpha_type: ImageAlphaType::Alpha,
            });
            Painter::new(scene).draw_image(
                &img,
                Affine::scale_non_uniform(size.width / w as f64, size.height / h as f64),
            );
        })
        .alt_text(name.clone())
    })
}

fn lock_mark() -> impl WidgetView<App> {
    sized_box(
        canvas(|_: &mut App, _, scene, _| {
            let mut shackle = BezPath::new();
            shackle.move_to((4., 6.));
            shackle.line_to((4., 4.));
            shackle.curve_to((4., 0.5), (10., 0.5), (10., 4.));
            shackle.line_to((10., 6.));
            let mut painter = Painter::new(scene);
            let stroke = Stroke::new(1.3);
            painter.stroke(&shackle, &stroke, MUTED).draw();
            painter
                .stroke(
                    Rect::new(2., 6., 12., 13.).to_rounded_rect(1.5),
                    &stroke,
                    MUTED,
                )
                .draw();
        })
        .alt_text("Locked layer"),
    )
    .dims(14.px())
}

fn dock_icon(
    glyph: Icon,
    name: &'static str,
    on: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    let raised = matches!(
        glyph,
        Icon::Copy | Icon::Add | Icon::Bin | Icon::ChevronLeft | Icon::ChevronRight
    );
    let fill = if on {
        selected_bg()
    } else if raised {
        BUTTON_FACE
    } else {
        panel_bg()
    };
    button(
        sized_box(icons::symbol(glyph, name, on)).dims(16.px()),
        click,
    )
    .background_color(fill)
    .dims(CONTROL.px())
    .padding(3.px())
    .corner_radius(6.px())
    .border(if raised { BUTTON_EDGE } else { fill }, 1.px())
}

fn layer_action(text: impl Into<String>, active: bool, command: Command) -> impl WidgetView<App> {
    button(
        label(text.into())
            .text_size(12.)
            .color(if active { accent() } else { FG }),
        move |a: &mut App| a.dispatch(command),
    )
    .height(CONTROL.px())
    .padding(Padding::from_vh(3.px(), 5.px()))
    .corner_radius(5.px())
    .background_color(if active { selected_bg() } else { panel_bg() })
    .border_width(0.px())
}

fn shortcuts(app: &App, rows: usize) -> impl WidgetView<App> + use<> {
    let shelf = &app.shelf;
    let (page, pages, indices) = shelf.dock_page(rows);
    let categories = studio::CATEGORIES;
    let category = shelf.dock_category();
    let current = categories
        .iter()
        .position(|(_, c)| *c == category)
        .unwrap_or(0);
    let caption = category.map_or("Quick", |_| categories[current].0);
    let step = move |glyph, name, index: usize| {
        dock_icon(glyph, name, false, move |a| {
            if !locked(a) {
                a.shelf.browse(categories[index].1);
            }
        })
    };
    let header = flex_row((
        step(
            Icon::ChevronLeft,
            "Previous brush category",
            (current + categories.len() - 1) % categories.len(),
        ),
        button(
            flex_row((
                FlexSpacer::Flex(1.),
                label(caption)
                    .text_size(12.)
                    .color(FG)
                    .line_break_mode(LineBreaking::Clip),
                sized_box(icons::tinted(
                    Icon::ChevronDown,
                    "Open brush library",
                    MUTED,
                ))
                .dims(13.px()),
                FlexSpacer::Flex(1.),
            ))
            .gap(2.px()),
            move |a: &mut App| {
                if !locked(a) {
                    a.dispatch(Brushes);
                    if matches!(a.overlay, Overlay::Brushes) {
                        a.shelf.filter(category);
                    }
                }
            },
        )
        .height(CONTROL.px())
        .padding(0.px())
        .background_color(BUTTON_FACE)
        .border(BUTTON_EDGE, 1.px())
        .corner_radius(6.px())
        .flex(1.),
        step(
            Icon::ChevronRight,
            "Next brush category",
            (current + 1) % categories.len(),
        ),
        button(
            label(format!("{}/{}", page + 1, pages))
                .text_size(11.)
                .color(MUTED)
                .line_break_mode(LineBreaking::Clip),
            move |a: &mut App| {
                if !locked(a) {
                    a.shelf.next_dock_page(rows)
                }
            },
        )
        .disabled(pages == 1)
        .dims((44.px(), CONTROL.px()))
        .padding(0.px())
        .background_color(panel_bg())
        .border_width(0.px()),
    ))
    .gap(4.px());
    let empty = indices.is_empty();
    let entries = indices
        .into_iter()
        .map(|index| {
            let recipe = &shelf.entries()[index];
            let current = index == shelf.active;
            let selected = current && app.editor.tool() != Tool::Eraser;
            let settings = if current {
                app.editor.session.brush
            } else {
                shelf.saved_brush(index)
            };
            let ink = if selected { accent() } else { FG };
            button(
                flex_row((
                    sized_box(studio::named_preview(settings, recipe.name.clone()))
                        .dims((44.px(), 18.px())),
                    label(recipe.name.clone())
                        .text_size(11.5)
                        .color(ink)
                        .line_break_mode(LineBreaking::Clip)
                        .flex(1.),
                    label(settings.diameter.to_string())
                        .text_size(11.)
                        .color(if selected { accent() } else { MUTED }),
                ))
                .gap(6.px()),
                move |a: &mut App| {
                    if !locked(a) {
                        a.select_brush(index)
                    }
                },
            )
            .height(CONTROL.px())
            .padding(Padding::from_vh(2.px(), 6.px()))
            .corner_radius(6.px())
            .border(if selected { accent() } else { RAISED }, 1.px())
            .background_color(if selected { selected_bg() } else { RAISED })
        })
        .collect::<Vec<_>>();
    flex_col((
        header,
        entries,
        empty.then(|| layer_action("+ Create brush", false, Studio)),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(ROW_GAP.px())
    .height((BRUSH_CHROME + rows as f64 * BRUSH_STRIDE).px())
    .padding(INSET.px())
    .background_color(panel_bg())
    .corner_radius(6.px())
}

fn row_contents(app: &App, layer: &Layer, selected: bool) -> impl WidgetView<App> + use<> {
    let vector = if layer.is_vector() { "◇ " } else { "" };
    flex_row((
        sized_box(thumbnail(app, layer))
            .dims((30.px(), 20.px()))
            .background_color(MUTED)
            .corner_radius(4.px()),
        label(format!("{vector}{}", layer.name))
            .text_size(12.)
            .color(if selected {
                accent()
            } else if layer.visible {
                FG
            } else {
                MUTED
            })
            .line_break_mode(LineBreaking::Clip)
            .flex(1.),
        layer.locked.then(lock_mark),
        sized_box(icons::tinted(Icon::Grip, "Drag layer", MUTED)).dims(13.px()),
    ))
    .gap(6.px())
}

fn layers(app: &App) -> impl WidgetView<App> + use<> {
    let s = &app.editor.session;
    let is_locked = locked(app);

    let rows = s
        .document
        .layers
        .iter()
        .enumerate()
        .rev()
        .map(|(index, layer)| {
            let id = layer.id;
            let (offset, lifted) = layer_drag::offset(app, index, LAYER_ROW + ROW_GAP);
            let selected = s.active() == id || lifted;
            let (glyph, name) = if layer.visible {
                (Icon::Visible, "Hide layer")
            } else {
                (Icon::Hidden, "Show layer")
            };
            let surface = if selected {
                selected_bg()
            } else {
                Color::from_rgb8(31, 35, 41)
            };
            let row = flex_row((
                dock_icon(glyph, name, false, move |a| {
                    if !locked(a) {
                        a.editor.session.toggle(id)
                    }
                }),
                zstack((
                    button(row_contents(app, layer, selected), move |a: &mut App| {
                        if !locked(a) {
                            a.editor.session.select(id);
                        }
                    })
                    .disabled(is_locked)
                    .background_color(surface)
                    .height((LAYER_ROW - 2.).px())
                    .corner_radius(8.px())
                    .border_width(0.px())
                    .padding(Padding::from_vh(2.px(), 3.px())),
                    layer_drag::handle(id, LAYER_ROW + ROW_GAP),
                ))
                .flex(1.),
            ))
            .gap(4.px())
            .height(LAYER_ROW.px())
            .background_color(surface)
            .corner_radius(6.px())
            .border(
                if lifted {
                    accent()
                } else if selected {
                    accent().with_alpha(0.55)
                } else {
                    surface
                },
                1.px(),
            )
            .box_shadow(if lifted {
                floating_shadow()
            } else {
                BoxShadow::default()
            });
            Slide(row, offset)
        })
        .collect::<Vec<_>>();

    let foreground = layer_drag::foreground(app, LAYER_ROW + ROW_GAP).map(|(index, y)| {
        let layer = &s.document.layers[index];
        let eye = if layer.visible {
            Icon::Visible
        } else {
            Icon::Hidden
        };
        let card = flex_row((
            sized_box(icons::symbol(eye, "Layer visibility", false)).dims(16.px()),
            sized_box(row_contents(app, layer, true))
                .padding(Padding::from_vh(0.px(), 3.px()))
                .flex(1.),
        ))
        .gap(8.px())
        .height(LAYER_ROW.px())
        .padding(Padding::from_vh(1.px(), 4.px()))
        .background_color(selected_bg())
        .corner_radius(6.px())
        .border(accent(), 1.px())
        .box_shadow(floating_shadow());
        transformed(card)
            .translate((0., y))
            .alignment(UnitPoint::TOP)
    });

    let header = flex_row((
        dock_icon(
            Icon::Layers,
            if app.layers_only {
                "Show colors and brushes"
            } else {
                "Show layers only"
            },
            app.layers_only,
            |app| {
                if !locked(app) {
                    app.layers_only = !app.layers_only;
                }
            },
        ),
        label("Layers").text_size(13.).color(FG),
        sized_box(
            label(s.document.layers.len().to_string())
                .text_size(11.)
                .color(accent()),
        )
        .padding(Padding::from_vh(1.px(), 4.px()))
        .background_color(selected_bg())
        .corner_radius(5.px()),
        FlexSpacer::Flex(1.),
        dock_icon(Icon::Copy, "Duplicate layer", false, |a| {
            a.dispatch(Duplicate)
        }),
        dock_icon(Icon::Add, "New layer", false, |a| a.dispatch(LayerMenu)),
        dock_icon(Icon::Bin, "Delete layer", false, |a| a.dispatch(Delete)),
    ))
    .gap(if app.layout_spec().width >= 196 {
        5.px()
    } else {
        ROW_GAP.px()
    })
    .height(LAYER_HEADER.px())
    .padding(Padding::from_vh(2.px(), 4.px()))
    .corner_radius(6.px())
    .background_color(Color::from_rgb8(41, 52, 66));
    let layer = s.current_layer();
    flex_col((
        header,
        blend::controls(app),
        zstack((
            flex_col((
                sized_box(
                    scrub("Opacity", layer.opacity as u32, 0..=100, "%", |a, v| {
                        if !locked(a) {
                            a.editor.session.layer_opacity(v as u8);
                        }
                    })
                    .disabled(is_locked)
                    .height(OPACITY_ROW.px()),
                ),
                portal(zstack((
                    flex_col(rows)
                        .cross_axis_alignment(CrossAxisAlignment::Stretch)
                        .gap(ROW_GAP.px()),
                    foreground,
                )))
                .constrain_horizontal(true)
                .flex(1.),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(LAYER_GAP.px()),
            (app.blend_open && !is_locked).then(|| {
                sized_box(blend::menu(app))
                    .height(Dim::MaxContent)
                    .alignment(UnitPoint::TOP)
            }),
        ))
        .flex(1.),
        flex_row((
            dock_icon(Icon::Up, "Move layer up", false, |a| a.dispatch(Up)),
            dock_icon(Icon::Down, "Move layer down", false, |a| a.dispatch(Down)),
            dock_icon(Icon::Edit, "Rename layer", false, |a| a.dispatch(Rename)),
            layer
                .image()
                .is_none()
                .then(|| dock_icon(Icon::Clear, "Clear pixels", false, |a| a.dispatch(Clear))),
            layer.is_raster().then(|| {
                dock_icon(
                    Icon::Alpha,
                    "Lock transparent pixels",
                    layer.alpha_locked,
                    |a| a.dispatch(AlphaLock),
                )
            }),
            FlexSpacer::Flex(1.),
            dock_icon(Icon::Side, "Switch panel side", false, |a| a.dispatch(Dock)),
        ))
        .height(CONTROL.px())
        .gap(ROW_GAP.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(LAYER_GAP.px())
    .padding(INSET.px())
    .background_color(Color::from_rgb8(23, 27, 32))
    .border(Color::from_rgb8(61, 78, 83), 1.px())
    .corner_radius(8.px())
}

pub(in crate::app::layout) fn inspector(app: &App, width: f64) -> impl WidgetView<App> + use<> {
    let spec = app.layout_spec();
    let selection = app.layout_selection();
    let content_width = width - 2. * INSET;
    let dimensions = DockDimensions::fit(spec, app.window_height, content_width);
    let sections = spec.order.map(|panel| {
        let view = match panel {
            Panel::Color => {
                if app.layers_only && selection.is_none() {
                    return None;
                }
                sized_box(color::picker(
                    app,
                    locked(app),
                    content_width,
                    dimensions.wheel_height,
                ))
                .height((dimensions.wheel_height + color::PICKER_CHROME + 2. * INSET).px())
                .padding(INSET.px())
                .background_color(panel_bg())
                .corner_radius(6.px())
                .boxed()
            }
            Panel::Brushes => {
                if app.layers_only && selection.is_none() {
                    return None;
                }
                shortcuts(app, dimensions.brush_rows).boxed()
            }
            Panel::Layers => layers(app).boxed(),
        };
        let drop_target = if let Overlay::Layouts(draft) = &app.overlay {
            draft.drop_target
        } else {
            None
        };
        let section = panel_drag::preview(view, panel, selection, drop_target, PANEL_GAP);
        Some(if panel == Panel::Layers {
            section.flex(1.)
        } else {
            section.flex(0.)
        })
    });
    flex_col(sections)
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(PANEL_GAP.px())
        .background_color(BASE)
}
