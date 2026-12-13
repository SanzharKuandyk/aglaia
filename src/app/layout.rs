use xilem::masonry::core::DefaultProperties;
use xilem::masonry::imaging::Painter;
use xilem::{
    AnyWidgetView, Color, WidgetView,
    core::lens,
    masonry::{
        layout::{AsUnit, UnitPoint},
        properties::{Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{
        FlexExt, FlexSpacer, ZStackExt, button, flex_col, flex_row, label, portal, resize_observer,
        sized_box, slider, zstack,
    },
};

use crate::{
    config::Command::{self, *},
    editor::Tool,
};

use super::{
    App, Intent, Overlay, Page, QuickKeys as QuickKeysState, components::NewDocumentForm,
    screens::CanvasView,
};

mod activity;
mod color;
mod dialogs;
mod frame;
mod home;
mod icons;
mod library;
mod mixer;
mod studio;
mod tablet;
#[cfg(test)]
mod tests;
mod training;
mod try_brush;
mod workspace;

pub(super) use frame::FrameForm;
use icons::{Icon, icon};
pub(super) use studio::PreviewCache;
pub(super) use try_brush::TestPad;

pub(super) const PANEL: Color = Color::from_rgb8(27, 30, 35);
pub(super) const BASE: Color = Color::from_rgb8(20, 22, 25);
pub(super) const RAISED: Color = Color::from_rgb8(39, 43, 49);
pub(super) const MINT: Color = Color::from_rgb8(129, 231, 194);
const ACTIVE: Color = Color::from_rgb8(33, 59, 53);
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

pub(super) fn control(
    text: impl Into<String>,
    selected: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        label(text.into())
            .text_size(12.5)
            .color(if selected { BASE } else { FG }),
        click,
    )
    .background_color(if selected { MINT } else { RAISED })
    .border_width(0.px())
    .corner_radius(7.px())
    .height(32.px())
    .padding(Padding::from_vh(5.px(), 9.px()))
}

pub fn content(app: &App) -> impl WidgetView<App> + use<> {
    let overlay = match &app.overlay {
        Overlay::None => None,
        Overlay::ReviewPractice => app.practice.as_ref().map(|p| training::review(p).boxed()),
        Overlay::SavePractice => app
            .practice
            .as_ref()
            .map(|p| training::save(app, p).boxed()),
        Overlay::Brushes => Some(studio::grid(app).boxed()),
        Overlay::Tablet => Some(tablet::content(app).boxed()),
        Overlay::Colors => Some(mixer::content(app).boxed()),
        Overlay::Reference => Some(super::reference::dialog_view(app).boxed()),
        Overlay::Timeline => Some(dialogs::timeline(app).boxed()),
        Overlay::Rename => Some(dialogs::rename(app).boxed()),
        Overlay::Resize => Some(frame::dialog_view(app).boxed()),
        Overlay::LayerMenu => Some(dialogs::layers().boxed()),
        Overlay::Studio(brush) => Some(studio::content(app, *brush).boxed()),
        Overlay::Export => Some(library::export(app).boxed()),
        Overlay::Library => Some(library::content(app).boxed()),
        Overlay::New => Some(new_document(app).boxed()),
        Overlay::Keys(keys) => Some(quick_keys(app, keys).boxed()),
        Overlay::Confirm(intent) => Some(confirm(*intent).boxed()),
    };
    let drawing = app.page == Page::Canvas;
    let modal = overlay.is_some();
    let primary = if drawing {
        workspace::content(app).boxed()
    } else if app.page == Page::Training {
        training::content(app).boxed()
    } else if modal {
        sized_box(label(" ")).background_color(BASE).boxed()
    } else {
        home::content(app).boxed()
    };
    let shell = flex_col((
        header(app),
        primary.flex(1.),
        (drawing && !app.focus_mode).then(|| workspace::footer(app)),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(0.px())
    .background_color(BASE);

    let notice = if app.leader {
        "Leader   ,   •   Press the next key or Esc"
    } else if app.pending == Some(Open) {
        "Opening saved draft…"
    } else if app.pending == Some(Reference) {
        "Reading PNG…"
    } else if app.pending == Some(Export) {
        "Exporting PNG…"
    } else if app.pending == Some(Fill) {
        "Filling…"
    } else {
        &app.notice
    };
    let toast = (!modal && !notice.is_empty()).then(|| {
        label(notice.chars().take(60).collect::<String>())
            .text_size(12.5)
            .color(MINT)
            .padding(10.px())
            .background_color(PANEL)
            .corner_radius(8.px())
            .alignment(UnitPoint::new(0.5, 0.88))
    });
    let dim = modal.then(|| {
        xilem::view::canvas(|_: &mut App, _, scene, size| {
            Painter::new(scene).fill_rect(size.to_rect(), Color::from_rgba8(9, 11, 15, 174));
        })
        .alt_text("Dialog backdrop")
    });
    resize_observer(
        |app: &mut App, size| {
            let compact = size.width < 850.;
            if app.compact != compact {
                app.show_inspector = !compact;
            }
            app.compact = compact;
            app.narrow = size.width < 680.;
            app.roomy = size.width >= 1160.;
            app.short = size.height < 680.;
        },
        zstack((shell, toast, dim, overlay)),
    )
}

fn save_state(app: &App) -> &'static str {
    match app.pending {
        Some(Save) => "Saving…",
        _ if app.dirty() => "Unsaved",
        _ if app.target.is_some() => "Saved",
        _ => "New draft",
    }
}

fn tab(text: impl Into<String>, selected: bool, command: Command) -> impl WidgetView<App> {
    button(
        label(text.into())
            .text_size(12.)
            .color(if selected { MINT } else { FG }),
        move |s: &mut App| s.dispatch(command),
    )
    .background_color(if selected { ACTIVE } else { PANEL })
    .corner_radius(6.px())
    .height(27.px())
    .padding(Padding::from_vh(4.px(), 8.px()))
    .border_width(0.px())
}

fn header(app: &App) -> impl WidgetView<App> + use<> {
    let drawing = app.page == Page::Canvas;
    let doc = &app.editor.session.document;
    let title = if app.is_private() {
        "Private canvas".into()
    } else {
        doc.name.chars().take(20).collect::<String>()
    };
    flex_row((
        tab("Home", app.page == Page::Home, Home),
        tab("Canvas", drawing, Canvas),
        (!drawing || !app.narrow).then(|| tab("Training", app.page == Page::Training, Training)),
        (app.page != Page::Training).then(|| tab("Files", false, Library)),
        drawing.then(|| tab("Save", false, Save)),
        FlexSpacer::Flex(1.),
        (drawing && !app.compact).then(|| label(title).text_size(12.5).color(FG)),
        (drawing && app.roomy).then(|| {
            label(format!("  /   {} × {}   ", doc.width, doc.height))
                .text_size(12.)
                .color(MUTED)
        }),
        drawing.then(|| {
            label(save_state(app)).text_size(12.).color(if app.dirty() {
                Color::from_rgb8(231, 184, 132)
            } else {
                MUTED
            })
        }),
        FlexSpacer::Flex(1.),
        (drawing && app.roomy).then(|| tab("Pen", false, Tablet)),
        (drawing && !app.narrow).then(|| tab("Ref", app.reference.visible, ToggleReference)),
        tab(
            if app.compact { "Keys" } else { "Quick keys" },
            false,
            QuickKeys,
        ),
        drawing.then(|| {
            icon(Icon::Focus, "Focus mode", app.focus_mode, |a| {
                a.dispatch(Focus)
            })
        }),
        (drawing && !app.focus_mode).then(|| {
            icon(Icon::Panel, "Dock", app.show_inspector, |a| {
                a.dispatch(Panel)
            })
        }),
    ))
    .gap(4.px())
    .padding(Padding::from_vh(5.px(), 7.px()))
    .background_color(PANEL)
}

pub(super) fn cancel(s: &mut App) {
    s.overlay = Overlay::None;
    s.notice.clear()
}

pub(super) fn dialog(height: f64, view: impl WidgetView<App>) -> impl WidgetView<App> {
    sized_box(view)
        .dims((490.px(), height.px()))
        .padding(24.px())
        .background_color(PANEL)
        .corner_radius(16.px())
        .border(RAISED, 1.px())
}

fn new_document(app: &App) -> impl WidgetView<App> + use<> {
    dialog(
        390.,
        flex_col((
            label("New document").text_size(20.).color(FG),
            lens(NewDocumentForm::content, |app: &mut App| &mut app.form),
            label(app.notice.clone()).text_size(12.5).color(MINT),
            flex_row((
                control("Cancel", false, cancel),
                control("Create", true, App::create),
            ))
            .gap(10.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(14.px()),
    )
}

fn confirm(intent: Intent) -> impl WidgetView<App> {
    let (message, ok) = match intent {
        Intent::Overwrite => ("Replace the existing quick-save draft?", "Replace draft"),
        Intent::LoadNamed => ("Replace unsaved changes with this file?", "Open"),
        Intent::Close => (
            "Discard unsaved canvas and practice changes?",
            "Discard and close",
        ),
        Intent::Preset(..) => (
            "Replace the unsaved drawing with a blank canvas?",
            "Replace drawing",
        ),
        Intent::New => ("Discard changes when creating a new document?", "Continue"),
        Intent::Open => (
            "Replace unsaved changes with the saved draft?",
            "Open draft",
        ),
    };
    dialog(
        160.,
        flex_col((
            label(message).text_size(16.).color(FG),
            flex_row((
                control("Cancel", true, cancel),
                control(ok, false, move |s| s.proceed(intent)),
            ))
            .gap(10.px()),
        ))
        .gap(20.px()),
    )
}

fn quick_keys(app: &App, keys: &QuickKeysState) -> impl WidgetView<App> + use<> {
    let mut rows: Vec<Box<AnyWidgetView<App>>> = Vec::new();
    let count = app.keys.matches(&keys.query).count();
    for (i, b) in app
        .keys
        .matches(&keys.query)
        .enumerate()
        .skip(keys.selected / 6 * 6)
        .take(6)
    {
        let cmd = b.command;
        rows.push(
            flex_row((
                control(b.label, i == keys.selected, move |app| app.run_key(cmd)).flex(1.),
                sized_box(control(
                    b.chord.clone(),
                    keys.capture == Some(cmd),
                    move |app| app.capture(cmd),
                ))
                .width(140.px()),
            ))
            .gap(8.px())
            .boxed(),
        );
    }
    let prompt = if keys.leader {
        "Leader   ,   •   Press the next key".to_owned()
    } else if let Some(cmd) = keys.capture {
        format!("Press a new shortcut for {}", app.keys.binding(cmd).label)
    } else if keys.query.is_empty() {
        "Type to filter commands".to_string()
    } else {
        format!("{}    ·    {count} matches", keys.query)
    };
    dialog(
        460.,
        flex_col((
            flex_row((
                label("Quick keys").text_size(20.).color(FG),
                FlexSpacer::Flex(1.),
                control("Reset", false, |app| {
                    app.keys = Default::default();
                    app.store_keys();
                }),
                control("Esc", false, cancel),
            )),
            label(prompt).text_size(16.).color(MINT),
            rows,
            label(app.notice.clone()).text_size(12.5).color(MINT),
            label("Ctrl J / K   Move      Enter   Run      F2   Rebind      ,   Leader")
                .text_size(12.5)
                .color(MUTED),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}

pub(crate) fn theme() -> DefaultProperties {
    use xilem::masonry::{
        properties::{ThumbColor, ThumbRadius, TrackColor, TrackThickness},
        widgets::Slider,
    };
    let mut theme = xilem::masonry::theme::default_property_set();
    theme.insert::<Slider, _>(TrackThickness(3.px()));
    theme.insert::<Slider, _>(TrackColor {
        active: MINT,
        inactive: Color::from_rgb8(69, 73, 80),
    });
    theme.insert::<Slider, _>(ThumbColor(MINT));
    theme.insert::<Slider, _>(ThumbRadius(5.px()));
    theme
}
