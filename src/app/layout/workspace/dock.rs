use std::sync::Arc;

use xilem::{
    core::memoize,
    kurbo::{Affine, BezPath, Rect, Stroke},
    masonry::{imaging::Painter, properties::LineBreaking},
    peniko::{Blob, ImageAlphaType, ImageBrush, ImageData, ImageFormat},
    view::canvas,
};

use crate::{document::Layer, render::draw_paths};

use super::*;

/// Small, bounded samples of the raw layer. Repaint on committed changes,
/// including a replacement document that happens to have the same revision.
fn thumbnail(app: &App, layer: &Layer) -> impl WidgetView<App> + use<> {
    let key = (
        app.document_generation,
        app.editor.session.revision(),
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
            let mut pixels = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    let u = (x as f64 + 0.5 - w as f64 / 2.) * scale + doc.width as f64 / 2.;
                    let v = (y as f64 + 0.5 - h as f64 / 2.) * scale + doc.height as f64 / 2.;
                    let color =
                        if u >= 0. && v >= 0. && u < doc.width as f64 && v < doc.height as f64 {
                            layer
                                .pixel(doc.frame.x + u as i32, doc.frame.y + v as i32)
                                .unwrap_or_default()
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

fn display_name(name: &str, limit: usize) -> String {
    if name.chars().count() <= limit {
        return name.to_owned();
    }
    let word = name.split_whitespace().next_back().unwrap_or_default();
    let suffix = if word != name && (1..=5).contains(&word.chars().count()) {
        format!(" {word}")
    } else {
        let tail = name.chars().rev().take(4).collect::<Vec<_>>();
        tail.into_iter().rev().collect()
    };
    let prefix = name
        .chars()
        .take(limit - suffix.chars().count() - 1)
        .collect::<String>();
    format!("{}…{suffix}", prefix.trim_end())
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

const INSET: f64 = 6.;
const SECTION_GAP: f64 = 4.;
const CONTROL: f64 = 24.;
const ROW_GAP: f64 = 2.;
const LAYER_ROW: f64 = 28.;

fn dock_icon(
    glyph: Icon,
    name: &'static str,
    on: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    icons::icon_button(glyph, name, on, CONTROL, click)
}

fn layer_action(text: impl Into<String>, active: bool, command: Command) -> impl WidgetView<App> {
    button(
        label(text.into())
            .text_size(12.)
            .color(if active { MINT } else { FG }),
        move |a: &mut App| a.dispatch(command),
    )
    .height(CONTROL.px())
    .padding(Padding::from_vh(3.px(), 5.px()))
    .corner_radius(5.px())
    .background_color(if active { ACTIVE } else { PANEL })
    .border_width(0.px())
}

fn shortcuts(app: &App) -> impl WidgetView<App> + use<> {
    let shelf = &app.shelf;
    let rows = if app.short { 2 } else { 3 };
    let (page, pages, indices) = shelf.dock_page(rows);
    let categories = studio::CATEGORIES;
    let current = categories
        .iter()
        .position(|(_, c)| *c == shelf.dock_category())
        .unwrap_or(0);
    let category = if current == 0 {
        "Quick"
    } else {
        categories[current].0
    };
    let step = move |caption, index: usize| {
        button(
            label(caption).text_size(17.).color(FG),
            move |a: &mut App| {
                if !locked(a) {
                    a.shelf.browse(categories[index].1);
                }
            },
        )
        .dims(CONTROL.px())
        .padding(0.px())
        .background_color(RAISED)
        .border_width(0.px())
        .corner_radius(5.px())
    };
    let header = flex_row((
        step("‹", (current + categories.len() - 1) % categories.len()),
        label(category).text_size(12.).color(FG).flex(1.),
        step("›", (current + 1) % categories.len()),
        button(
            label(format!("{}/{}", page + 1, pages))
                .text_size(11.5)
                .color(MUTED),
            move |a: &mut App| {
                if !locked(a) {
                    a.shelf.next_dock_page(rows)
                }
            },
        )
        .disabled(pages == 1)
        .dims((34.px(), CONTROL.px()))
        .padding(0.px())
        .background_color(PANEL)
        .border_width(0.px()),
        dock_icon(Icon::Grid, "Brush library", false, |a| a.dispatch(Brushes)),
    ))
    .gap(ROW_GAP.px());
    let empty = indices.is_empty();
    let entries = indices
        .into_iter()
        .map(|index| {
            let recipe = &shelf.entries()[index];
            let selected = index == shelf.active;
            let settings = if selected {
                app.editor.session.brush
            } else {
                shelf.saved_brush(index)
            };
            let ink = if selected { MINT } else { FG };
            button(
                flex_row((
                    sized_box(studio::named_preview(settings, recipe.name.clone()))
                        .dims((44.px(), 18.px())),
                    label(display_name(&recipe.name, 12))
                        .text_size(11.5)
                        .color(ink)
                        .line_break_mode(LineBreaking::Clip)
                        .flex(1.),
                    label(settings.diameter.to_string())
                        .text_size(11.)
                        .color(if selected { MINT } else { MUTED }),
                ))
                .gap(4.px()),
                move |a: &mut App| {
                    if !locked(a) {
                        a.select_brush(index)
                    }
                },
            )
            .height(CONTROL.px())
            .padding(Padding::from_vh(2.px(), 5.px()))
            .corner_radius(6.px())
            .border(if selected { MINT } else { RAISED }, 1.px())
            .background_color(if selected { ACTIVE } else { RAISED })
        })
        .collect::<Vec<_>>();
    flex_col((
        header,
        entries,
        empty.then(|| layer_action("+ Create brush", false, Studio)),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(ROW_GAP.px())
    .height((CONTROL + rows as f64 * (CONTROL + ROW_GAP)).px())
}

pub(super) fn inspector(app: &App, width: f64) -> impl WidgetView<App> + use<> {
    let content_width = width - 2. * INSET;
    let s = &app.editor.session;
    let locked = locked(app);
    let rows = s
        .document
        .layers
        .iter()
        .rev()
        .map(|layer| {
            let id = layer.id;
            let selected = s.active() == id;
            let name_limit = if layer.locked { 10 } else { 13 };
            let vector = if layer.is_vector() { "◇ " } else { "" };
            let caption = display_name(&layer.name, name_limit - vector.chars().count());
            let (glyph, name) = if layer.visible {
                (Icon::Visible, "Hide layer")
            } else {
                (Icon::Hidden, "Show layer")
            };
            let surface = if selected {
                ACTIVE
            } else {
                Color::from_rgb8(31, 35, 41)
            };
            flex_row((
                dock_icon(glyph, name, false, move |a| {
                    if !locked {
                        a.editor.session.toggle(id)
                    }
                }),
                button(
                    flex_row((
                        sized_box(thumbnail(app, layer))
                            .dims((30.px(), 20.px()))
                            .background_color(MUTED)
                            .corner_radius(4.px()),
                        label(format!("{vector}{caption}"))
                            .text_size(12.)
                            .color(if selected {
                                MINT
                            } else if layer.visible {
                                FG
                            } else {
                                MUTED
                            })
                            .line_break_mode(LineBreaking::Clip)
                            .flex(1.),
                        layer.locked.then(lock_mark),
                    ))
                    .gap(4.px()),
                    move |a: &mut App| a.editor.session.select(id),
                )
                .disabled(locked)
                .background_color(surface)
                .height(LAYER_ROW.px())
                .corner_radius(8.px())
                .border_width(0.px())
                .padding(3.px())
                .flex(1.),
            ))
            .gap(ROW_GAP.px())
            .background_color(surface)
            .corner_radius(6.px())
            .border(
                if selected {
                    Color::from_rgb8(55, 99, 84)
                } else {
                    surface
                },
                1.px(),
            )
        })
        .collect::<Vec<_>>();

    let tools = (!app.layers_only).then(|| {
        flex_col((
            color::picker(app, locked, content_width),
            divider(),
            shortcuts(app),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(SECTION_GAP.px())
        .padding(INSET.px())
        .background_color(PANEL)
    });
    let header = flex_row((
        label(format!("Layers  {}", s.document.layers.len()))
            .text_size(12.5)
            .color(FG),
        FlexSpacer::Flex(1.),
        dock_icon(
            Icon::Layers,
            if app.layers_only {
                "Show colors and brushes"
            } else {
                "Show layers only"
            },
            app.layers_only,
            |app| app.layers_only = !app.layers_only,
        ),
        dock_icon(Icon::Copy, "Duplicate layer", false, |a| {
            a.dispatch(Duplicate)
        }),
        dock_icon(Icon::Add, "New layer", false, |a| a.dispatch(LayerMenu)),
        dock_icon(Icon::Bin, "Delete layer", false, |a| a.dispatch(Delete)),
    ))
    .gap(ROW_GAP.px())
    .padding(Padding::from_vh(3.px(), INSET.px()))
    .background_color(Color::from_rgb8(42, 48, 55));
    let layer = s.current_layer();
    let layers = flex_col((
        flex_row((
            label(if layer.is_vector() {
                "Vector"
            } else {
                "Raster"
            })
            .text_size(12.)
            .color(MUTED),
            FlexSpacer::Flex(1.),
            layer_action(
                if layer.locked { "Unlock" } else { "Lock" },
                layer.locked,
                LockLayer,
            ),
            layer_action(format!("{:?}  ›", layer.blend), false, CycleBlend),
        ))
        .gap(ROW_GAP.px()),
        parameter(
            "Opacity",
            layer.opacity as u32,
            0..=100,
            "%",
            |a, v| a.editor.session.layer_opacity(v as u8),
            locked,
        ),
        portal(
            flex_col(rows)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .gap(ROW_GAP.px()),
        )
        .constrain_horizontal(true)
        .flex(1.),
        flex_row((
            dock_icon(Icon::Up, "Move layer up", false, |a| a.dispatch(Up)),
            dock_icon(Icon::Down, "Move layer down", false, |a| a.dispatch(Down)),
            dock_icon(Icon::Edit, "Rename layer", false, |a| a.dispatch(Rename)),
            dock_icon(Icon::Clear, "Clear pixels", false, |a| a.dispatch(Clear)),
            (!layer.is_vector()).then(|| {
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
        .gap(ROW_GAP.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(SECTION_GAP.px())
    .padding(INSET.px())
    .background_color(Color::from_rgb8(20, 23, 27));
    flex_col((tools, header, layers.flex(1.)))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(0.px())
}
