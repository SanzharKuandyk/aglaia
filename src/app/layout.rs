use std::time::Duration;

use xilem::masonry::core::DefaultProperties;
use xilem::masonry::imaging::Painter;
use xilem::{
    AnyWidgetView, Color, WidgetView,
    core::lens,
    kurbo::Point,
    masonry::{
        layout::{AsUnit, Dim, UnitPoint},
        properties::{BoxShadow, LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{
        FlexExt, FlexSpacer, ZStackExt, button, flex_col, flex_row, label, portal, resize_observer,
        sized_box, transformed, zstack,
    },
};

use crate::{
    app::widgets::{
        PointerAreaAction, PointerAreaView,
        backdrop::Backdrop,
        hint::{ActiveHint, Hint, Passive},
    },
    config::Command::{self, *},
    editor::Tool,
    text::{self, common, header as hdr},
    workspace::Location,
};

use super::{App, Intent, Overlay, Page, components::NewDocumentForm, screens::CanvasView};

mod activity;
mod chrome_memo;
mod color;
mod cookbook;
mod dialogs;
mod frame;
mod home;
mod icons;
mod layer_drag;
mod layouts;
mod library;
mod mixer;
mod palette;
mod panel_drag;
mod playback;
mod quick_keys;
mod scrub;
mod settings;
mod studio;
mod tablet;
#[cfg(test)]
mod tests;
mod training;
mod try_brush;
mod workspace;

use chrome_memo::chrome_memo;
pub(super) use cookbook::CookbookItem;
pub(super) use cookbook::CookbookState;
pub(super) use frame::FrameForm;
use icons::{Icon, icon, tinted};
pub(super) use layer_drag::LayerDrag;
pub(super) use palette::{
    accent, bar_bg, base_bg, floating_bg, hairline, panel_bg, raised_bg, recessed_bg, selected_bg,
};
use scrub::scrub;
pub(super) use studio::PreviewCache;
pub(super) use try_brush::TestPad;

pub(super) const BASE: Color = Color::from_rgb8(20, 22, 25);
pub(super) const DOUBLE_TAP_WINDOW: Duration = Duration::from_millis(420);
pub(super) const SCROLLBAR_GUTTER: f64 = 10.;
pub(super) const STAR_GOLD: Color = Color::from_rgb8(245, 198, 92);
pub(super) const ERROR_RED: Color = Color::from_rgb8(235, 102, 92);
pub(super) const SWATCH_BORDER: Color = Color::from_rgba8(255, 255, 255, 44);

pub(super) fn rule() -> impl WidgetView<App> {
    sized_box(label(""))
        .height(1.px())
        .background_color(hairline().with_alpha(0.75))
}

fn floating_shadow() -> BoxShadow {
    BoxShadow::new(Color::from_rgba8(0, 0, 0, 92), (0., 4.)).blur(9.px())
}

pub(super) const RAISED: Color = Color::from_rgb8(39, 43, 49);
pub(super) const FG: Color = Color::from_rgb8(241, 244, 246);
pub(super) const MUTED: Color = Color::from_rgb8(175, 184, 195);
pub(super) const PALETTE: [[u8; 3]; 7] = [
    [24, 40, 60],
    [244, 102, 70],
    [60, 87, 204],
    [97, 188, 171],
    [250, 182, 80],
    [212, 139, 203],
    [255, 255, 255],
];

pub(super) fn hinted<V: WidgetView<App>>(
    view: V,
    title: impl Into<String>,
    detail: impl Into<String>,
) -> impl WidgetView<App> {
    Hint {
        child: view,
        title: title.into(),
        detail: detail.into(),
    }
}

const TOOLTIP_MARGIN: f64 = 8.;
const TOOLTIP_NARROW_WIDTH: f64 = 200.;
const TOOLTIP_WIDE_WIDTH: f64 = 248.;
const TOOLTIP_WRAP_THRESHOLD: usize = 34;

fn tooltip(app: &App, hint: &ActiveHint) -> (impl WidgetView<App> + use<>, (f64, f64)) {
    let long = hint.detail.len() > TOOLTIP_WRAP_THRESHOLD;
    let max_width = if long {
        TOOLTIP_WIDE_WIDTH
    } else {
        TOOLTIP_NARROW_WIDTH
    };
    let detail_lines = if hint.detail.is_empty() {
        0
    } else {
        hint.detail.len().div_ceil(32).clamp(1, 4)
    };
    let estimated_h = 28. + detail_lines as f64 * 15.;
    let anchor = hint.anchor;
    let (mut x, mut y) = if anchor.x0 < 56. {
        (anchor.x1 + TOOLTIP_MARGIN, anchor.y0)
    } else if anchor.y0 < 76. {
        (anchor.center().x - max_width * 0.5, anchor.y1 + 6.)
    } else if anchor.y1 > app.viewport.height - 84. {
        (
            anchor.center().x - max_width * 0.5,
            anchor.y0 - estimated_h - 6.,
        )
    } else if anchor.x0 > app.viewport.width * 0.55 {
        (anchor.x0 - max_width - TOOLTIP_MARGIN, anchor.y0)
    } else {
        (anchor.x1 + TOOLTIP_MARGIN, anchor.y0)
    };
    x = x.clamp(
        TOOLTIP_MARGIN,
        (app.viewport.width - max_width - TOOLTIP_MARGIN).max(TOOLTIP_MARGIN),
    );
    y = y.clamp(
        TOOLTIP_MARGIN,
        (app.viewport.height - estimated_h - TOOLTIP_MARGIN).max(TOOLTIP_MARGIN),
    );
    let has_detail = !hint.detail.is_empty();
    let card = flex_col((
        label(hint.title.clone())
            .text_size(12.)
            .color(FG)
            .line_break_mode(LineBreaking::WordWrap),
        has_detail.then(|| {
            label(hint.detail.clone())
                .text_size(11.)
                .color(MUTED)
                .line_break_mode(LineBreaking::WordWrap)
        }),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(2.px())
    .padding(Padding::from_vh(6.px(), 9.px()))
    .background_color(raised_bg().with_alpha(0.94))
    .border(hairline(), 1.px())
    .corner_radius(7.px())
    .box_shadow(floating_shadow());
    let width = if long {
        Dim::Fixed(TOOLTIP_WIDE_WIDTH.px())
    } else {
        Dim::MaxContent
    };
    (
        Passive(sized_box(card).dims((width, Dim::MaxContent))),
        (x, y),
    )
}

pub(super) fn control(
    text: impl Into<String>,
    selected: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    action(
        text,
        if selected { accent() } else { raised_bg() },
        selected,
        false,
        click,
    )
}

fn action(
    text: impl Into<String>,
    surface: Color,
    light: bool,
    disabled: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        label(text.into()).text_size(12.5).color(if light {
            BASE
        } else if disabled {
            MUTED
        } else {
            FG
        }),
        click,
    )
    .disabled(disabled)
    .background_color(surface)
    .border_width(0.px())
    .corner_radius(7.px())
    .height(32.px())
    .padding(Padding::from_vh(5.px(), 9.px()))
}

pub fn content(app: &App) -> impl WidgetView<App> + use<> {
    app.take_chrome_epoch();
    palette::build(app.display.current.scheme, || workspace_tree(app))
}

// Keep editor feedback in a reserved status slot. Inserting a toast over
// the canvas changes the hover target and can interrupt the first pen-down.
fn feedback(app: &App) -> String {
    let hint;
    let notice = if !app.shortcuts.prefix.is_empty() {
        let prefix = app.shortcuts.prefix.replace(' ', "  →  ");
        hint = text::fmt(hdr::SHORTCUT_NEXT, &[("prefix", &prefix)]);
        &hint
    } else if app.io.pending == Some(Library) {
        hdr::PENDING_LIBRARY
    } else if app.io.pending == Some(Open) {
        hdr::PENDING_OPEN
    } else if app.io.pending == Some(Reference) {
        hdr::PENDING_REFERENCE
    } else if app.io.pending == Some(PasteLayer) {
        hdr::PENDING_PASTE_LAYER
    } else if app.io.pending == Some(Rasterize) {
        hdr::PENDING_RASTERIZE
    } else if app.io.pending == Some(Export) {
        hdr::PENDING_EXPORT
    } else if app.io.pending == Some(Fill) {
        hdr::PENDING_FILL
    } else {
        &app.notice
    };
    notice.chars().take(60).collect()
}

/// Non-destructive pickers, browsers and simple forms can dismiss on an outside click.
/// Modals that ask for an explicit decision or guard unsaved work (confirmations,
/// destructive deletes, Brush Studio, Tablet calibration, or active shortcut capture) stay open.
fn overlay_click_outside_dismissible(app: &App) -> bool {
    if app.io.pending.is_some() || app.io.destinations.folders.is_some() {
        return false;
    }
    match &app.overlay {
        Overlay::Colors
        | Overlay::Timeline
        | Overlay::LayerMenu
        | Overlay::Timelapse(_)
        | Overlay::Reference
        | Overlay::PracticeRef
        | Overlay::Library
        | Overlay::New
        | Overlay::Resize
        | Overlay::Rename
        | Overlay::Export
        | Overlay::Project(_) => true,
        Overlay::Keys(keys) => keys.capture.is_none() && keys.draft.is_none(),
        Overlay::None
        | Overlay::Layouts(_)
        | Overlay::Confirm(_)
        | Overlay::RemoveProject(_)
        | Overlay::ClearRecording
        | Overlay::ReviewPractice
        | Overlay::SavePractice
        | Overlay::Studio(_)
        | Overlay::Tablet => false,
    }
}

fn workspace_tree(app: &App) -> impl WidgetView<App> + use<> {
    let overlay = match &app.overlay {
        Overlay::Project(_) | Overlay::Library if app.io.pending == Some(Library) => {
            Some(dialog(label(hdr::OPENING_PICKER).text_size(14.).color(FG)).boxed())
        }
        Overlay::Project(_) | Overlay::Library if app.io.destinations.folders.is_some() => Some(
            library::folders(
                app,
                app.io.destinations.folders.as_deref().unwrap_or_default(),
            )
            .boxed(),
        ),
        Overlay::None | Overlay::Layouts(_) => None,
        Overlay::ReviewPractice => app
            .training
            .practice
            .as_ref()
            .map(|p| training::review(p).boxed()),
        Overlay::SavePractice => app
            .training
            .practice
            .as_ref()
            .map(|p| training::save(app, p).boxed()),
        Overlay::PracticeRef => app
            .training
            .practice
            .as_ref()
            .map(|p| training::reference_modal(app, p).boxed()),
        Overlay::Tablet => Some(tablet::content(app).boxed()),
        Overlay::Colors => Some(mixer::content(app).boxed()),
        Overlay::Reference => Some(super::reference::dialog_view(app).boxed()),
        Overlay::ClearRecording => Some(playback::clear_dialog().boxed()),
        Overlay::Timelapse(preview) => Some(playback::dialog_view(app, preview).boxed()),
        Overlay::Timeline => Some(dialogs::timeline(app).boxed()),
        Overlay::Rename => Some(dialogs::rename(app).boxed()),
        Overlay::Resize => Some(frame::dialog_view(app).boxed()),
        Overlay::LayerMenu => Some(dialogs::layers().boxed()),
        Overlay::Studio(brush) => Some(studio::content(app, *brush).boxed()),
        Overlay::Export => Some(library::export(app).boxed()),
        Overlay::RemoveProject(location) => {
            Some(home::remove_dialog(app, location.as_ref()).boxed())
        }
        Overlay::Project(_) => Some(library::project(app).boxed()),
        Overlay::Library => Some(library::content(app).boxed()),
        Overlay::New => Some(new_document(app).boxed()),
        Overlay::Keys(keys) => Some(quick_keys::content(app, keys)),
        Overlay::Confirm(intent) => Some(dialogs::confirm(app, *intent).boxed()),
    };
    let drawing = app.is_drawing_surface();
    let modal = overlay.is_some();
    let editing = app.layout_selection().is_some();
    let primary = if let Overlay::Layouts(draft) = &app.overlay {
        layouts::mode(app, draft).boxed()
    } else if drawing {
        workspace::content(app).boxed()
    } else if app.page == Page::Settings {
        settings::content(app).boxed()
    } else if app.page == Page::Training {
        training::hub(app).boxed()
    } else if app.page == Page::Cookbook {
        cookbook::content(app).boxed()
    } else {
        home::content(app).boxed()
    };
    let epoch = app.chrome_epoch();
    let in_footer =
        drawing && !editing && !app.viewport.focus_mode && app.display.current.show_footer;
    let notice = if modal || in_footer {
        String::new()
    } else {
        feedback(app)
    };
    let page_status = (!drawing && !notice.is_empty()).then(|| {
        flex_row((
            label(notice.clone())
                .text_size(12.)
                .color(MUTED)
                .line_break_mode(LineBreaking::Clip)
                .flex(1.),
            (!app.notice.is_empty()).then(|| control(common::DISMISS, false, |a| a.notice.clear())),
        ))
        .gap(8.px())
        .padding(Padding::from_vh(3.px(), 12.px()))
        .background_color(panel_bg())
    });
    let shell = flex_col((
        (!editing).then(|| chrome_memo(epoch, header)),
        (!editing).then(|| {
            sized_box(label(""))
                .height(1.px())
                .background_color(hairline())
        }),
        primary.flex(1.),
        (drawing && !editing && !app.viewport.focus_mode && app.display.current.show_footer).then(
            || {
                sized_box(label(""))
                    .height(1.px())
                    .background_color(hairline())
            },
        ),
        (drawing && !editing && !app.viewport.focus_mode && app.display.current.show_footer)
            .then(|| chrome_memo(epoch, workspace::footer)),
        page_status,
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(0.px())
    .background_color(base_bg());

    let toast = (drawing && !notice.is_empty()).then(|| {
        Passive(
            label(notice)
                .text_size(12.5)
                .color(accent())
                .padding(10.px())
                .background_color(panel_bg())
                .corner_radius(8.px()),
        )
        .alignment(UnitPoint::new(0.5, 0.88))
    });
    let dismiss_outside = overlay_click_outside_dismissible(app);
    let dim = modal.then(|| {
        let shade = xilem::view::canvas(|_: &mut App, _, scene, size| {
            Painter::new(scene).fill_rect(size.to_rect(), Color::from_rgba8(9, 11, 15, 138));
        })
        .alt_text(hdr::DIALOG_BACKDROP);
        zstack((
            shade,
            dismiss_outside.then(|| {
                PointerAreaView::new(|a: &mut App, action| {
                    if matches!(action, PointerAreaAction::Pressed { .. })
                        && overlay_click_outside_dismissible(a)
                    {
                        cancel(a);
                    }
                })
            }),
        ))
    });
    resize_observer(
        |app: &mut App, size| {
            app.mark_chrome_dirty();
            app.viewport.resize(size);
        },
        zstack((
            Backdrop {
                page: shell,
                covered: modal,
            },
            toast,
            (!modal)
                .then(|| {
                    app.hint.as_ref().map(|h| {
                        let (view, offset) = tooltip(app, h);
                        transformed(view)
                            .translate(offset)
                            .alignment(UnitPoint::TOP_LEFT)
                    })
                })
                .flatten(),
            dim,
            overlay,
        )),
    )
}

fn save_state(app: &App) -> &'static str {
    match app.io.pending {
        Some(Save) => hdr::SAVE_SAVING,
        _ if app.dirty() => hdr::SAVE_UNSAVED,
        _ if !app.viewport.compact && matches!(app.io.target, Some(Location::Disk(_))) => {
            hdr::SAVE_DISK
        }
        _ if !app.viewport.compact && matches!(app.io.target, Some(Location::Named { .. })) => {
            hdr::SAVE_LIBRARY
        }
        _ if app.io.target.is_some() => hdr::SAVE_SHORT,
        _ => hdr::SAVE_NEW_DRAFT,
    }
}

fn tab(text: impl Into<String>, selected: bool, command: Command) -> impl WidgetView<App> {
    button(
        label(text.into())
            .text_size(12.)
            .color(if selected { accent() } else { FG }),
        move |s: &mut App| s.dispatch(command),
    )
    .background_color(if selected { selected_bg() } else { panel_bg() })
    .corner_radius(6.px())
    .height(27.px())
    .padding(Padding::from_vh(4.px(), 8.px()))
    .border_width(0.px())
}

fn header(app: &App) -> impl WidgetView<App> + use<> {
    let canvas_page = app.page == Page::Canvas;
    let drawing = app.is_drawing_surface();
    let doc = &app.editor.session.document;
    let title = if app.is_private() {
        hdr::PRIVATE_CANVAS.into()
    } else {
        doc.name.chars().take(20).collect::<String>()
    };
    let nav_tab = |text: &'static str, selected: bool, command: Command| {
        button(
            label(text)
                .text_size(12.)
                .color(if selected { accent() } else { FG }),
            move |s: &mut App| s.dispatch(command),
        )
        .background_color(if selected {
            selected_bg()
        } else {
            Color::TRANSPARENT
        })
        .corner_radius(5.px())
        .height(23.px())
        .padding(Padding::from_vh(3.px(), 8.px()))
        .border_width(0.px())
    };
    let pages = flex_row((
        nav_tab(hdr::HOME, app.page == Page::Home, Home),
        nav_tab(hdr::CANVAS, canvas_page, Canvas),
        (!canvas_page || !app.viewport.narrow)
            .then(|| nav_tab(hdr::TRAINING, app.page == Page::Training, Training)),
    ))
    .gap(2.px())
    .padding(2.px())
    .background_color(recessed_bg())
    .border(hairline(), 1.px())
    .corner_radius(7.px());
    flex_row((
        pages,
        (app.page != Page::Training).then(|| tab(hdr::FILES, false, Library)),
        drawing.then(|| {
            hinted(
                icon(Icon::Save, hdr::SAVE_TITLE, false, |a| a.dispatch(Save)),
                hdr::SAVE_TITLE,
                hdr::SAVE_DETAIL,
            )
        }),
        FlexSpacer::Flex(1.),
        canvas_page.then(|| {
            flex_row((
                (!app.viewport.compact).then(|| {
                    button(label(title).text_size(12.5).color(FG), |a: &mut App| {
                        a.edit_project(a.io.target.clone())
                    })
                    .height(27.px())
                    .padding(Padding::from_vh(4.px(), 8.px()))
                    .background_color(raised_bg())
                    .corner_radius(6.px())
                    .border(hairline(), 1.px())
                }),
                icon(Icon::Edit, hdr::RENAME_MOVE_PROJECT, false, |a| {
                    a.edit_project(a.io.target.clone())
                }),
            ))
            .gap(3.px())
        }),
        canvas_page.then(|| {
            label(save_state(app)).text_size(12.).color(if app.dirty() {
                Color::from_rgb8(231, 184, 132)
            } else {
                MUTED
            })
        }),
        FlexSpacer::Flex(1.),
        app.updates.header_badge().map(|(text, ready)| {
            button(
                label(text)
                    .text_size(11.5)
                    .color(if ready { BASE } else { accent() })
                    .line_break_mode(LineBreaking::Clip),
                move |a: &mut App| {
                    if ready {
                        a.request_install_update();
                    } else {
                        a.dispatch(Settings);
                    }
                },
            )
            .background_color(if ready { accent() } else { selected_bg() })
            .border(accent().with_alpha(0.55), 1.px())
            .corner_radius(6.px())
            .height(25.px())
            .padding(Padding::from_vh(3.px(), 8.px()))
        }),
        drawing.then(|| tablet::status(app)),
        canvas_page.then(|| {
            if app.viewport.compact {
                icon(Icon::Grid, hdr::EDIT_LAYOUT, false, |a| a.dispatch(Layouts)).boxed()
            } else {
                tab(hdr::LAYOUT, false, Layouts).boxed()
            }
        }),
        drawing.then(|| {
            hinted(
                button(
                    label(hdr::ACTIONS).text_size(12.).color(FG),
                    |a: &mut App| {
                        a.dispatch(QuickActions);
                        let width = a.active_editor().canvas.viewport.view_rect().width();
                        if a.layer_ui.quick_actions_open {
                            let x = if a.layout_spec().left { width } else { 0. };
                            a.layer_ui.quick_actions_at = Some(Point::new(x, 0.));
                        }
                    },
                )
                .background_color(if app.layer_ui.quick_actions_open {
                    selected_bg()
                } else {
                    panel_bg()
                })
                .corner_radius(6.px())
                .height(27.px())
                .padding(Padding::from_vh(4.px(), 8.px()))
                .border_width(0.px()),
                hdr::ACTIONS_TITLE,
                hdr::ACTIONS_DETAIL,
            )
        }),
        (!app.viewport.narrow).then(|| {
            let chord = &app.shortcuts.map.binding(Cookbook).chord;
            let detail = if chord.is_empty() {
                hdr::COOKBOOK_DETAIL.to_owned()
            } else {
                text::fmt(hdr::COOKBOOK_DETAIL_CHORD, &[("chord", chord)])
            };
            hinted(
                icon(
                    Icon::Book,
                    hdr::COOKBOOK_ICON,
                    app.page == Page::Cookbook,
                    |a| a.dispatch(Cookbook),
                ),
                hdr::COOKBOOK,
                detail,
            )
        }),
        hinted(
            icon(Icon::Keyboard, hdr::QUICK_KEYS, false, |a| {
                a.dispatch(QuickKeys)
            }),
            hdr::QUICK_KEYS,
            hdr::QUICK_KEYS_DETAIL,
        ),
        (!drawing || !app.viewport.narrow).then(|| {
            if drawing {
                hinted(
                    icon(Icon::Settings, hdr::SETTINGS, false, |a| {
                        a.dispatch(Settings)
                    }),
                    hdr::SETTINGS,
                    hdr::SETTINGS_DETAIL,
                )
                .boxed()
            } else {
                tab(hdr::SETTINGS, app.page == Page::Settings, Settings).boxed()
            }
        }),
        drawing.then(|| {
            hinted(
                icon(Icon::Focus, hdr::FOCUS_MODE, app.viewport.focus_mode, |a| {
                    a.dispatch(Focus)
                }),
                hdr::FOCUS_MODE,
                hdr::FOCUS_DETAIL,
            )
        }),
        (canvas_page && !app.viewport.focus_mode).then(|| {
            let panel_glyph = if app.layout_spec().left {
                Icon::PanelLeft
            } else {
                Icon::Panel
            };
            hinted(
                icon(panel_glyph, hdr::DOCK, app.viewport.show_inspector, |a| {
                    a.dispatch(Panel)
                }),
                hdr::DOCK,
                hdr::DOCK_DETAIL,
            )
        }),
    ))
    .gap(4.px())
    .padding(Padding::from_vh(5.px(), 7.px()))
    .background_color(panel_bg())
}

pub(super) fn cancel(s: &mut App) {
    s.io.destinations.folders = None;
    s.color.hex_edit = None;
    s.color.hex_error = false;
    s.overlay = Overlay::None;
    s.notice.clear()
}

pub(super) fn dialog(view: impl WidgetView<App>) -> impl WidgetView<App> {
    modal(490., Dim::MaxContent, view)
}

// Fit forms to their rows. Only scrollable or paginated content needs a fixed height.
fn modal(width: f64, height: Dim, view: impl WidgetView<App>) -> impl WidgetView<App> {
    sized_box(view)
        .dims((width.px(), height))
        .padding(20.px())
        .background_color(panel_bg())
        .corner_radius(12.px())
        .border(hairline(), 1.px())
        .box_shadow(floating_shadow())
}

fn new_document(app: &App) -> impl WidgetView<App> + use<> {
    dialog(
        flex_col((
            label(hdr::NEW_DOCUMENT).text_size(20.).color(FG),
            lens(NewDocumentForm::content, |app: &mut App| &mut app.form),
            label(app.notice.clone()).text_size(12.5).color(accent()),
            flex_row((
                control(common::CANCEL, false, cancel),
                control(common::CREATE, true, App::create),
            ))
            .gap(10.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(14.px()),
    )
}

pub(crate) fn theme() -> DefaultProperties {
    use xilem::masonry::{
        core::{PropertyStack, Selector},
        properties::{Background, BorderColor, Collapsible, SelectionColor},
        widgets::{Button, ScrollBar, TextInput},
    };
    let mut theme = xilem::masonry::theme::default_property_set();
    let focus = Selector::new().with_focused(true);
    let accent = BorderColor { color: MUTED };
    let mut buttons = PropertyStack::new();
    // Quiet controls inherit their surface. Feedback overlays it without moving
    // a glyph or changing the bounds of a neighboring hit target.
    buttons.push_layer(Selector::new(), Background::Color(Color::TRANSPARENT));
    buttons.push_layer(
        Selector::new().with_hovered(true),
        Background::Color(FG.with_alpha(0.07)),
    );
    buttons.push_layer(focus.clone(), Background::Color(FG.with_alpha(0.14)));
    buttons.push_layer(
        Selector::new().with_hovered(true),
        BorderColor {
            color: MUTED.with_alpha(0.4),
        },
    );
    buttons.push_layer(focus.clone(), accent);
    buttons.push_layer(
        Selector::new().with_active(true),
        Background::Color(FG.with_alpha(0.2)),
    );
    buttons.push_layer(Selector::new().with_disabled(true), Background::Color(BASE));
    theme.insert_stack::<Button>(buttons);
    let mut fields = PropertyStack::new();
    fields.push_layer(
        Selector::classes(&["#unfocused"]),
        SelectionColor { color: RAISED },
    );
    fields.push_layer(focus, accent);
    fields.push_layer(Selector::new().with_disabled(true), Background::Color(BASE));
    theme.insert_stack::<TextInput>(fields);
    let mut scrollbars = PropertyStack::new();
    scrollbars.push_layer(Selector::new(), Collapsible(true));
    theme.insert_stack::<ScrollBar>(scrollbars);
    theme
}
