use std::sync::Arc;

use xilem::{
    Color, WidgetView,
    core::memoize,
    kurbo::{Affine, BezPath, Point, Rect, Stroke},
    masonry::{
        imaging::Painter,
        layout::{AsUnit, Dim, UnitPoint},
        properties::{
            AutoHideScrollBar, BoxShadow, LineBreaking, Padding, types::CrossAxisAlignment,
        },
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
        self, AlphaLock, Brushes, Clear, Delete, Dock, Down, Duplicate, LayerMenu, NewFolder,
        Rename, Studio, Up,
    },
    document::{Blend, Layer},
    editor::Tool,
    render::draw_paths,
};

use super::super::{layer_drag, panel_drag};
use super::{
    App, FG, Icon, MUTED, Overlay, SLIDER_HEIGHT, STAR_GOLD, accent, bar_bg, blend, color,
    floating_shadow, hairline, hinted, icons, locked, panel_bg, scrub, selected_bg, studio,
};

const INSET: f64 = 6.;
const PANEL_GAP: f64 = 1.;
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
        // The shell reserves space for the navigation, hairlines and workspace footer.
        const SHELL_CHROME: f64 = 73.;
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
    let doc = &app.active_editor().session.document;
    let key = (
        app.io.generation,
        app.is_practicing(),
        (doc.frame_rect(), layer.content_epoch),
        layer.id,
        layer.name.clone(),
    );
    memoize(key, |(_, _, _, id, name)| {
        let id = *id;
        canvas(move |a: &mut App, _, scene, size| {
            let mut painter = Painter::new(scene);
            painter.push_fill_clip(size.to_rect());
            // Subtle checkerboard backdrop distinguishes white paint from transparency.
            let cell = 4.;
            let light = Color::from_rgb8(216, 220, 226);
            let dark = Color::from_rgb8(184, 190, 199);
            painter.fill_rect(size.to_rect(), light);
            let cols = (size.width / cell).ceil() as usize;
            let rows = (size.height / cell).ceil() as usize;
            for r in 0..rows {
                for c in 0..cols {
                    if (r + c) % 2 == 1 {
                        painter.fill_rect(
                            Rect::from_origin_size(
                                (c as f64 * cell, r as f64 * cell),
                                (cell, cell),
                            ),
                            dark,
                        );
                    }
                }
            }
            let doc = &a.active_editor().session.document;
            let Some(layer) = doc.layer(id) else {
                painter.pop_clip();
                return;
            };
            if layer.is_vector() {
                let scale = (size.width / doc.width as f64).min(size.height / doc.height as f64);
                let transform = Affine::translate(size.to_rect().center().to_vec2())
                    * Affine::scale(scale)
                    * Affine::translate(-doc.frame_rect().center().to_vec2());
                draw_paths(&mut painter, layer, transform, doc.frame_rect());
                painter.pop_clip();
                return;
            }
            if layer.tile_count() == 0 {
                painter.pop_clip();
                return;
            }
            let (w, h) = (72, 48);
            let scale = (doc.width as f64 / w as f64).max(doc.height as f64 / h as f64);
            let placed = layer
                .image()
                .map(|image| (image, image.transform().inverse()));
            let mut pixels = Vec::with_capacity((w * h * 4) as usize);
            // 2x2 premultiplied supersampling keeps fine lineart legible in tiny thumbnails.
            const OFFSETS: [(f64, f64); 4] =
                [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
            for y in 0..h {
                for x in 0..w {
                    let mut sum = [0u32; 4];
                    for (ox, oy) in OFFSETS {
                        let u = (x as f64 + ox - w as f64 / 2.) * scale + doc.width as f64 / 2.;
                        let v = (y as f64 + oy - h as f64 / 2.) * scale + doc.height as f64 / 2.;
                        if u >= 0. && v >= 0. && u < doc.width as f64 && v < doc.height as f64 {
                            let (dx, dy) = (doc.frame.x + u as i32, doc.frame.y + v as i32);
                            let sample = if let Some((image, inverse)) = placed {
                                image.sample(inverse * Point::new(dx as f64 + 0.5, dy as f64 + 0.5))
                            } else {
                                layer.pixel(dx, dy).unwrap_or_default()
                            };
                            let alpha = u32::from(sample[3]);
                            for c in 0..3 {
                                sum[c] += u32::from(sample[c]) * alpha;
                            }
                            sum[3] += alpha;
                        }
                    }
                    let weight = sum[3];
                    let alpha = (weight + 2) / 4;
                    if alpha == 0 {
                        pixels.extend_from_slice(&[0; 4]);
                    } else {
                        for value in &sum[..3] {
                            pixels.push(((value + weight / 2) / weight) as u8);
                        }
                        pixels.push(alpha as u8);
                    }
                }
            }
            let img = ImageBrush::new(ImageData {
                data: Blob::new(Arc::new(pixels)),
                width: w,
                height: h,
                format: ImageFormat::Rgba8,
                alpha_type: ImageAlphaType::Alpha,
            });
            painter.draw_image(
                &img,
                Affine::scale_non_uniform(size.width / w as f64, size.height / h as f64),
            );
            painter.pop_clip();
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

pub(super) fn dock_icon(
    glyph: Icon,
    name: &'static str,
    on: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    sized_box(
        button(
            sized_box(icons::symbol(glyph, name, on)).dims(16.px()),
            click,
        )
        .dims(CONTROL.px())
        .padding(4.px())
        .corner_radius(6.px())
        .border_width(0.px()),
    )
    .background_color(if on {
        selected_bg()
    } else {
        Color::TRANSPARENT
    })
    .corner_radius(6.px())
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
    let shelf = &app.brushes.shelf;
    let indices = shelf.dock_entries();
    let categories = studio::CATEGORIES;
    let category = shelf.dock_category();
    let starred_view = shelf.dock_starred();
    let current = categories
        .iter()
        .position(|(_, c)| *c == category)
        .unwrap_or(0);
    let caption = if starred_view {
        "Starred"
    } else {
        category.map_or("Quick", |_| categories[current].0)
    };
    let step = move |glyph, name, index: usize| {
        dock_icon(glyph, name, false, move |a| {
            if !locked(a) {
                a.brushes.shelf.browse(categories[index].1);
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
                    .color(if starred_view { accent() } else { FG })
                    .line_break_mode(LineBreaking::Clip),
                sized_box(icons::tinted(
                    Icon::ChevronDown,
                    "Open brush library",
                    MUTED,
                ))
                .dims(13.px()),
                FlexSpacer::Flex(1.),
            ))
            .gap(5.px()),
            move |a: &mut App| {
                if !locked(a) {
                    a.dispatch(Brushes);
                    if a.layer_ui.brushes_open {
                        if starred_view {
                            a.brushes.shelf.filter_starred();
                        } else {
                            a.brushes.shelf.filter(category);
                        }
                    }
                }
            },
        )
        .height(CONTROL.px())
        .padding(0.px())
        .border_width(0.px())
        .corner_radius(6.px())
        .flex(1.),
        step(
            Icon::ChevronRight,
            "Next brush category",
            (current + 1) % categories.len(),
        ),
        hinted(
            dock_icon(
                if starred_view {
                    Icon::StarFilled
                } else {
                    Icon::Star
                },
                "Starred brushes",
                starred_view,
                |a| {
                    if !locked(a) {
                        a.brushes.shelf.toggle_dock_starred();
                    }
                },
            ),
            "Starred brushes",
            "Show your favorite starred brushes",
        ),
    ))
    .gap(4.px());
    let empty = indices.is_empty();
    let entries = indices
        .into_iter()
        .map(|index| {
            let recipe = &shelf.entries()[index];
            let current = index == shelf.active;
            let selected = current && app.active_editor().tool() != Tool::Eraser;
            let starred = shelf.is_starred(index);
            let settings = if current {
                app.active_editor().session.brush
            } else {
                shelf.saved_brush(index)
            };
            let ink = if selected { accent() } else { FG };
            let tip_title = recipe.name.clone();
            let tip_detail = recipe.description();
            hinted(
                sized_box(
                    button(
                        flex_row((
                            sized_box(studio::named_preview(settings, recipe.name.clone()))
                                .dims((44.px(), 18.px())),
                            label(recipe.name.clone())
                                .text_size(11.5)
                                .color(ink)
                                .line_break_mode(LineBreaking::Clip)
                                .flex(1.),
                            starred.then(|| {
                                sized_box(icons::tinted(Icon::StarFilled, "Starred", STAR_GOLD))
                                    .dims(11.px())
                            }),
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
                    .padding(Padding::from_vh(3.px(), 7.px()))
                    .corner_radius(6.px())
                    .border_width(0.px()),
                )
                .corner_radius(6.px())
                .background_color(if selected {
                    selected_bg()
                } else {
                    Color::TRANSPARENT
                }),
                tip_title,
                tip_detail,
            )
        })
        .collect::<Vec<_>>();
    let list = portal(
        flex_col((
            entries,
            empty.then(|| {
                if starred_view {
                    label("Star brushes in the library to pin them here.")
                        .text_size(11.)
                        .color(MUTED)
                        .line_break_mode(LineBreaking::WordWrap)
                        .padding(Padding::from_vh(4.px(), 4.px()))
                        .boxed()
                } else {
                    layer_action("+ Create brush", false, Studio).boxed()
                }
            }),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(ROW_GAP.px()),
    )
    .constrain_horizontal(true)
    .prop(AutoHideScrollBar(true))
    .flex(1.);
    flex_col((header, list))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(ROW_GAP.px())
        .height((BRUSH_CHROME + rows as f64 * BRUSH_STRIDE).px())
        .padding(INSET.px())
        .background_color(panel_bg())
}

fn layer_badge(layer: &Layer) -> Option<String> {
    let blend = layer.blend.short_label();
    match (!blend.is_empty(), layer.opacity < 100) {
        (true, true) => Some(format!("{blend} {}", layer.opacity)),
        (true, false) => Some(blend.into()),
        (false, true) => Some(format!("{}%", layer.opacity)),
        (false, false) => None,
    }
}

fn row_contents(
    app: &App,
    layer: &Layer,
    selected: bool,
    clipped: bool,
    effective_visible: bool,
) -> impl WidgetView<App> + use<> {
    let doc = &app.active_editor().session.document;
    let bound_dot = layer.color_set.and_then(|id| doc.color_set(id)).map(|set| {
        let color = set
            .colors
            .first()
            .map_or_else(accent, |&[r, g, b]| Color::from_rgb8(r, g, b));
        sized_box(label(""))
            .dims(8.px())
            .background_color(color)
            .border(hairline(), 1.px())
            .corner_radius(4.px())
    });
    if layer.is_folder() {
        let count = doc.folder_child_count(layer.id);
        return flex_row((
            sized_box(icons::tinted(
                Icon::Folder,
                "Folder",
                if selected {
                    accent()
                } else if layer.visible {
                    FG
                } else {
                    MUTED
                },
            ))
            .dims(15.px()),
            label(layer.name.clone())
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
            bound_dot,
            (count > 0).then(|| {
                label(count.to_string()).text_size(10.5).color(if selected {
                    accent()
                } else {
                    MUTED
                })
            }),
            layer.locked.then(lock_mark),
            sized_box(icons::tinted(Icon::Grip, "Drag folder", MUTED)).dims(13.px()),
        ))
        .gap(5.px())
        .boxed();
    }
    let vector = if layer.is_vector() { "◇ " } else { "" };
    let badge = layer_badge(layer);
    flex_row((
        clipped.then(|| {
            sized_box(label(""))
                .dims((3.px(), 16.px()))
                .background_color(if selected {
                    accent()
                } else {
                    MUTED.with_alpha(0.6)
                })
                .corner_radius(2.px())
        }),
        sized_box(thumbnail(app, layer))
            .dims((30.px(), 20.px()))
            .border(hairline(), 1.px())
            .corner_radius(4.px()),
        label(format!("{vector}{}", layer.name))
            .text_size(12.)
            .color(if selected {
                accent()
            } else if effective_visible {
                FG
            } else {
                MUTED.with_alpha(0.65)
            })
            .line_break_mode(LineBreaking::Clip)
            .flex(1.),
        bound_dot,
        badge.map(|text| {
            label(text)
                .text_size(10.5)
                .color(if layer.blend != Blend::Normal {
                    accent().with_alpha(0.85)
                } else {
                    MUTED
                })
        }),
        layer
            .fill_reference
            .then(|| sized_box(icons::symbol(Icon::Flag, "Fill reference", true)).dims(13.px())),
        layer.locked.then(lock_mark),
        sized_box(icons::tinted(Icon::Grip, "Drag layer", MUTED)).dims(13.px()),
    ))
    .gap(5.px())
    .boxed()
}

fn layers(app: &App) -> impl WidgetView<App> + use<> {
    let s = &app.active_editor().session;
    let is_locked = locked(app);

    let rows = s
        .document
        .layers
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(index, layer)| {
            // Hide child rows while their owning folder is collapsed.
            if let Some(parent_id) = layer.parent
                && s.document
                    .layer(parent_id)
                    .is_some_and(Layer::folder_collapsed)
            {
                return None;
            }
            let id = layer.id;
            let (offset, lifted) = layer_drag::offset(app, index, LAYER_ROW + ROW_GAP);
            let selected = s.active() == id || lifted;
            let effective_visible = s.document.is_layer_visible(layer);
            let indented = layer.parent.is_some();
            let (glyph, name) = if layer.visible {
                (Icon::Visible, "Hide layer")
            } else {
                (Icon::Hidden, "Show layer")
            };
            let surface = if selected {
                selected_bg()
            } else {
                Color::TRANSPARENT
            };
            let fold_toggle = layer.is_folder().then(|| {
                let chevron = if layer.folder_collapsed() {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                };
                let tip = if layer.folder_collapsed() {
                    "Expand folder"
                } else {
                    "Collapse folder"
                };
                button(
                    sized_box(icons::tinted(chevron, tip, MUTED)).dims(12.px()),
                    move |a: &mut App| {
                        if !locked(a) {
                            a.drawing_editor().session.toggle_folder_collapsed(id);
                        }
                    },
                )
                .dims((16.px(), CONTROL.px()))
                .padding(2.px())
                .background_color(Color::TRANSPARENT)
                .border_width(0.px())
                .corner_radius(4.px())
            });
            let indent_guide = indented.then(|| {
                flex_row((
                    FlexSpacer::Fixed(8.px()),
                    sized_box(label(""))
                        .dims((2.px(), 16.px()))
                        .background_color(hairline().with_alpha(0.75))
                        .corner_radius(1.px()),
                ))
                .gap(0.px())
            });
            let row = flex_row((
                dock_icon(glyph, name, false, move |a| {
                    if !locked(a) {
                        a.drawing_editor().session.toggle(id)
                    }
                }),
                fold_toggle,
                indent_guide,
                zstack((
                    button(
                        row_contents(
                            app,
                            layer,
                            selected,
                            s.document.is_clipped(index),
                            effective_visible,
                        ),
                        move |a: &mut App| {
                            if !locked(a) {
                                a.drawing_editor().session.select(id);
                            }
                        },
                    )
                    .disabled(is_locked)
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
            .border(if lifted { accent() } else { Color::TRANSPARENT }, 1.px())
            .box_shadow(if lifted {
                floating_shadow()
            } else {
                BoxShadow::default()
            });
            Some(Slide(row, offset))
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
            sized_box(row_contents(
                app,
                layer,
                true,
                s.document.is_clipped(index),
                s.document.is_layer_visible(layer),
            ))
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

    // Reserve space for the three actions even with a two-digit layer count.
    let show_count = app.layout_spec().width >= 196;
    let header = flex_row((
        dock_icon(
            Icon::Layers,
            if app.viewport.layers_only {
                "Show colors and brushes"
            } else {
                "Show layers only"
            },
            app.viewport.layers_only,
            |app| {
                if !locked(app) {
                    app.viewport.layers_only = !app.viewport.layers_only;
                }
            },
        ),
        label("Layers").text_size(13.).color(FG),
        show_count.then(|| {
            label(s.document.layers.len().to_string())
                .text_size(11.)
                .color(accent())
        }),
        FlexSpacer::Flex(1.),
        hinted(
            dock_icon(Icon::Copy, "Duplicate layer", false, |a| {
                a.dispatch(Duplicate)
            }),
            "Duplicate layer",
            "Ctrl+J",
        ),
        hinted(
            dock_icon(Icon::Add, "New layer", false, |a| a.dispatch(LayerMenu)),
            "New layer",
            ", T · Raster, vector, shadow or light",
        ),
        hinted(
            dock_icon(Icon::Bin, "Delete layer", false, |a| a.dispatch(Delete)),
            "Delete layer",
            "Delete",
        ),
    ))
    .gap(if show_count { 5.px() } else { ROW_GAP.px() })
    .height(LAYER_HEADER.px())
    .padding(Padding::from_vh(2.px(), 4.px()))
    .corner_radius(6.px())
    .background_color(bar_bg());
    let layer = s.current_layer();
    flex_col((
        header,
        blend::controls(app),
        sized_box(
            scrub("Opacity", layer.opacity as u32, 0..=100, "%", |a, v| {
                if !locked(a) {
                    a.drawing_editor().session.layer_opacity(v as u8);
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
        .prop(AutoHideScrollBar(true))
        .flex(1.),
        flex_row((
            hinted(
                dock_icon(Icon::Up, "Move layer up", false, |a| a.dispatch(Up)),
                "Move layer up",
                "Ctrl+]",
            ),
            hinted(
                dock_icon(Icon::Down, "Move layer down", false, |a| a.dispatch(Down)),
                "Move layer down",
                "Ctrl+[",
            ),
            (app.layout_spec().width >= 204).then(|| {
                hinted(
                    dock_icon(Icon::Folder, "New folder", false, |a| a.dispatch(NewFolder)),
                    "New folder",
                    "Ctrl+G · Group layers with shared visibility",
                )
            }),
            hinted(
                dock_icon(Icon::Edit, "Rename layer", false, |a| a.dispatch(Rename)),
                "Rename layer",
                ", N",
            ),
            (layer.image().is_none() && !layer.is_folder()).then(|| {
                hinted(
                    dock_icon(Icon::Clear, "Clear pixels", false, |a| a.dispatch(Clear)),
                    "Clear pixels",
                    "Backspace",
                )
            }),
            layer.is_raster().then(|| {
                hinted(
                    dock_icon(
                        Icon::Alpha,
                        "Lock transparent pixels",
                        layer.alpha_locked,
                        |a| a.dispatch(AlphaLock),
                    ),
                    "Alpha lock",
                    ", D · Paint only inside existing pixels",
                )
            }),
            FlexSpacer::Flex(1.),
            {
                let left = app.layout_spec().left;
                hinted(
                    dock_icon(
                        if left { Icon::SideRight } else { Icon::Side },
                        "Switch panel side",
                        false,
                        |a| a.dispatch(Dock),
                    ),
                    "Switch panel side",
                    if left {
                        ", L · Move dock to right side"
                    } else {
                        ", L · Move dock to left side"
                    },
                )
            },
        ))
        .height(CONTROL.px())
        .gap(ROW_GAP.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(LAYER_GAP.px())
    .padding(INSET.px())
    .background_color(panel_bg())
}

pub(in crate::app::layout) fn inspector(app: &App, width: f64) -> impl WidgetView<App> + use<> {
    let spec = app.layout_spec();
    let selection = app.layout_selection();
    let content_width = width - 2. * INSET;
    let dimensions = DockDimensions::fit(spec, app.viewport.height, content_width);
    let sections = spec.order.map(|panel| {
        let view = match panel {
            Panel::Color => {
                if app.viewport.layers_only && selection.is_none() {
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
                .boxed()
            }
            Panel::Brushes => {
                if app.viewport.layers_only && selection.is_none() {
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
    let stack = sized_box(
        flex_col(sections)
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(PANEL_GAP.px())
            .background_color(hairline()),
    )
    .dims(Dim::Stretch);
    let inner_edge = sized_box(label(""))
        .dims((1.px(), Dim::Stretch))
        .background_color(hairline())
        .alignment(if spec.left {
            UnitPoint::RIGHT
        } else {
            UnitPoint::LEFT
        });
    zstack((stack, inner_edge))
}
