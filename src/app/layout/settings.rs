//! Live display preferences. Uses elevated cards on a recessed page backdrop
//! for clear visual hierarchy and returns to whichever page opened Settings.
use xilem::masonry::properties::AutoHideScrollBar;

use crate::{
    app::{
        preferences::{CursorStyle, Preferences, Scheme, Startup, Surround},
        updates::UpdateState,
    },
    workspace::updates,
};

use super::*;

fn theme_card(scheme: Scheme, selected: bool) -> impl WidgetView<App> {
    let colors = scheme.palette();
    // Mini workspace preview showing top bar, recessed canvas, and accent dock.
    let preview = flex_col((
        sized_box(label(""))
            .height(6.px())
            .background_color(colors.raised)
            .corner_radius(2.px()),
        flex_row((
            sized_box(label(""))
                .dims((10.px(), 26.px()))
                .background_color(colors.selected)
                .corner_radius(3.px()),
            sized_box(label(""))
                .height(26.px())
                .background_color(colors.recessed)
                .border(colors.hairline, 1.px())
                .corner_radius(3.px())
                .flex(1.),
            sized_box(label(""))
                .dims((22.px(), 26.px()))
                .background_color(colors.accent)
                .corner_radius(3.px()),
        ))
        .gap(4.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(4.px());

    let footer = flex_row((
        sized_box(label(""))
            .dims(10.px())
            .corner_radius(5.px())
            .background_color(colors.accent),
        label(scheme.name())
            .text_size(13.)
            .color(if selected { colors.accent } else { FG }),
        FlexSpacer::Flex(1.),
        selected.then(|| label("✓").text_size(12.).color(colors.accent)),
    ))
    .gap(6.px());

    button(
        flex_col((preview, footer))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(8.px()),
        move |app: &mut App| app.set_display(|p| p.scheme = scheme),
    )
    .height(88.px())
    .padding(10.px())
    .corner_radius(9.px())
    .background_color(if selected {
        colors.selected
    } else {
        colors.panel
    })
    .border(
        if selected {
            colors.accent
        } else {
            colors.hairline
        },
        if selected { 1.5.px() } else { 1.px() },
    )
}

fn segment(
    text: &'static str,
    selected: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        label(text)
            .text_size(12.)
            .color(if selected { BASE } else { MUTED })
            .line_break_mode(LineBreaking::Clip),
        click,
    )
    .height(26.px())
    .padding(Padding::from_vh(3.px(), 9.px()))
    .background_color(if selected {
        accent()
    } else {
        Color::TRANSPARENT
    })
    .border_width(0.px())
    .corner_radius(5.px())
}

fn tray(content: impl WidgetView<App>) -> impl WidgetView<App> {
    sized_box(content)
        .padding(3.px())
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(7.px())
}

fn setting_row(
    title: &'static str,
    detail: &'static str,
    control_view: impl WidgetView<App>,
) -> impl WidgetView<App> {
    flex_row((
        flex_col((
            label(title).text_size(13.).color(FG),
            label(detail).text_size(11.5).color(MUTED),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(2.px())
        .flex(1.),
        control_view,
    ))
    .gap(12.px())
}

fn toggle(on: bool, update: fn(&mut Preferences, bool)) -> impl WidgetView<App> {
    tray(
        flex_row(
            [("Off", false), ("On", true)]
                .into_iter()
                .map(|(text, value)| {
                    sized_box(segment(text, on == value, move |a| {
                        a.set_display(|p| update(p, value))
                    }))
                    .width(50.px())
                })
                .collect::<Vec<_>>(),
        )
        .gap(2.px()),
    )
}

fn tool_link(
    glyph: Icon,
    title: &'static str,
    detail: &'static str,
    command: Command,
) -> impl WidgetView<App> {
    button(
        flex_row((
            sized_box(icons::tinted(glyph, title, accent()))
                .dims(30.px())
                .padding(6.px())
                .background_color(selected_bg())
                .corner_radius(7.px()),
            flex_col((
                label(title).text_size(13.).color(FG),
                label(detail)
                    .text_size(11.5)
                    .color(MUTED)
                    .line_break_mode(LineBreaking::Clip),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(2.px())
            .flex(1.),
            label("Open ›").text_size(12.).color(MUTED),
        ))
        .gap(10.px()),
        move |a: &mut App| a.dispatch(command),
    )
    .height(54.px())
    .padding(Padding::from_vh(8.px(), 10.px()))
    .background_color(recessed_bg())
    .border(hairline(), 1.px())
    .corner_radius(8.px())
}

fn section_card(
    title: &'static str,
    subtitle: &'static str,
    body: impl WidgetView<App>,
) -> impl WidgetView<App> {
    flex_col((
        flex_col((
            label(title).text_size(15.5).color(FG),
            label(subtitle).text_size(11.5).color(MUTED),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(2.px()),
        sized_box(label(""))
            .height(1.px())
            .background_color(hairline()),
        body,
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(12.px())
    .padding(16.px())
    .background_color(panel_bg())
    .border(hairline(), 1.px())
    .corner_radius(10.px())
    .box_shadow(floating_shadow())
}

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let prefs = app.display.current;
    let back_target = match app.previous_page {
        Page::Home => "← Back to Home",
        Page::Training => "← Back to Training",
        Page::Cookbook => "← Back to Cookbook",
        Page::Canvas | Page::Settings => "← Back",
    };

    let themes = Scheme::ALL
        .into_iter()
        .map(|scheme| theme_card(scheme, prefs.scheme == scheme).flex(1.))
        .collect::<Vec<_>>();

    let surround = tray(
        flex_row(
            Surround::ALL
                .into_iter()
                .map(|shade| {
                    sized_box(segment(shade.name(), prefs.surround == shade, move |a| {
                        a.set_display(|p| p.surround = shade)
                    }))
                    .width(52.px())
                })
                .collect::<Vec<_>>(),
        )
        .gap(2.px()),
    );

    let outline = tray(
        flex_row(
            [("Black", false), ("White", true)]
                .into_iter()
                .map(|(text, light)| {
                    sized_box(segment(text, prefs.light_selection == light, move |a| {
                        a.set_display(|p| p.light_selection = light)
                    }))
                    .width(54.px())
                })
                .collect::<Vec<_>>(),
        )
        .gap(2.px()),
    );

    let cursor_mode = tray(
        flex_row(
            [
                (
                    "Shape",
                    prefs.show_ring && prefs.cursor_style == CursorStyle::Shape,
                    true,
                    CursorStyle::Shape,
                ),
                (
                    "Circle",
                    prefs.show_ring && prefs.cursor_style == CursorStyle::Circle,
                    true,
                    CursorStyle::Circle,
                ),
                ("Cross", !prefs.show_ring, false, prefs.cursor_style),
            ]
            .into_iter()
            .map(|(text, selected, ring, style)| {
                sized_box(segment(text, selected, move |a| {
                    a.set_display(|p| {
                        p.show_ring = ring;
                        p.cursor_style = style;
                    })
                }))
                .width(54.px())
            })
            .collect::<Vec<_>>(),
        )
        .gap(2.px()),
    );

    let canvas_card = section_card(
        "Canvas & viewport",
        "Visual framing and subtle workspace guides.",
        flex_col((
            setting_row(
                "Canvas surround",
                "Backdrop shade behind the page",
                surround,
            ),
            setting_row(
                "Selection outline",
                "Contrast color for marquee and lasso",
                outline,
            ),
            setting_row(
                "Brush cursor",
                "Show real tip shape, simple circle or crosshair",
                cursor_mode,
            ),
            setting_row(
                "Center dot",
                "Show a precision pinpoint inside the brush outline",
                toggle(prefs.cursor_dot, |p, on| p.cursor_dot = on),
            ),
            setting_row(
                "Canvas status bar",
                "Zoom, rotation and shortcut bar below",
                toggle(prefs.show_footer, |p, on| p.show_footer = on),
            ),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(12.px()),
    );

    let startup = tray(
        flex_row(
            [
                ("Home", Startup::Home),
                ("Recent work", Startup::Recent),
                ("New canvas", Startup::Canvas),
            ]
            .into_iter()
            .map(|(name, mode)| {
                segment(name, prefs.startup == mode, move |a| {
                    a.set_display(|p| p.startup = mode)
                })
                .flex(1.)
            })
            .collect::<Vec<_>>(),
        )
        .gap(3.px()),
    );

    let tools_card = section_card(
        "Startup & input",
        "Where Aglaia opens and how your pen, keys and dock behave.",
        flex_col((
            flex_col((
                label("On startup").text_size(12.5).color(FG),
                startup,
                label("Recent work skips hidden and private projects.")
                    .text_size(11.5)
                    .color(MUTED),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(6.px()),
            sized_box(label(""))
                .height(1.px())
                .background_color(hairline().with_alpha(0.6)),
            flex_col((
                tool_link(
                    Icon::Pressure,
                    "Pen & touch",
                    "Interactive pressure curves, named profiles & touch",
                    Tablet,
                ),
                tool_link(
                    Icon::Keyboard,
                    "Quick keys",
                    "Search shortcuts and record custom macros",
                    QuickKeys,
                ),
                tool_link(
                    Icon::Panel,
                    "Edit layout",
                    "Dock side, panel order, brush rows & wheel size",
                    Layouts,
                ),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(7.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(12.px()),
    );

    let theme_section = section_card(
        "Appearance",
        "Applies instantly across every panel without changing your artwork.",
        flex_row(themes).gap(10.px()),
    );

    let (update_status, update_detail, update_controls): (String, String, Box<AnyWidgetView<App>>) =
        match &app.updates {
            UpdateState::Idle => (
                format!("Aglaia v{}", updates::current_version()),
                format!(
                    "Checks GitHub Releases ({}) and verifies SHA-256 before installing per-user.",
                    updates::REPO
                ),
                control("Check for updates", false, |a| a.check_updates(false)).boxed(),
            ),
            UpdateState::Checking { .. } => (
                format!("Aglaia v{}", updates::current_version()),
                "Checking GitHub Releases…".into(),
                action("Checking…", raised_bg(), false, true, |_| {}).boxed(),
            ),
            UpdateState::UpToDate => (
                format!("Up to date · v{}", updates::current_version()),
                "You are running the latest published release.".into(),
                control("Check again", false, |a| a.check_updates(false)).boxed(),
            ),
            UpdateState::Available(info) => {
                let size_mb = info.asset_size as f64 / (1024. * 1024.);
                let detail = if info.asset_size > 0 {
                    format!(
                        "Verified installer ({size_mb:.1} MiB) will update your app folder and keep all artwork untouched."
                    )
                } else {
                    "Verified installer will update your app folder and keep all artwork untouched."
                        .into()
                };
                (
                    format!("Update available · v{}", info.version),
                    detail,
                    flex_row((
                        control("Check again", false, |a| a.check_updates(false)),
                        control("Download update", true, App::download_update),
                    ))
                    .gap(8.px())
                    .boxed(),
                )
            }
            UpdateState::Downloading(info) => (
                format!("Downloading v{}…", info.version),
                "Streaming installer and verifying SHA-256 checksum in the background.".into(),
                action("Downloading…", raised_bg(), false, true, |_| {}).boxed(),
            ),
            UpdateState::Ready(staged) => (
                format!("Ready to install · v{}", staged.version),
                "SHA-256 verified. Aglaia will close cleanly, update, and relaunch.".into(),
                control("Install & restart", true, App::request_install_update).boxed(),
            ),
            UpdateState::Failed(error) => (
                format!("Update check failed · v{}", updates::current_version()),
                error.clone(),
                control("Retry", false, |a| a.check_updates(false)).boxed(),
            ),
        };

    let updates_section = section_card(
        "Updates",
        "Per-user Windows installer under %LOCALAPPDATA%\\Programs\\Aglaia. Your drafts and presets stay untouched.",
        flex_row((
            flex_col((
                label(update_status).text_size(13.5).color(FG),
                label(update_detail)
                    .text_size(11.5)
                    .color(MUTED)
                    .line_break_mode(LineBreaking::WordWrap),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(3.px())
            .flex(1.),
            update_controls,
        ))
        .gap(12.px()),
    );

    let columns = if app.viewport.width >= 900. {
        flex_row((tools_card.flex(1.), canvas_card.flex(1.)))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(16.px())
            .boxed()
    } else {
        flex_col((tools_card, canvas_card))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(14.px())
            .boxed()
    };

    let header_bar = flex_row((
        button(
            label(back_target).text_size(12.5).color(FG),
            |a: &mut App| {
                a.page = match a.previous_page {
                    Page::Settings => Page::Canvas,
                    other => other,
                };
            },
        )
        .height(32.px())
        .padding(Padding::from_vh(5.px(), 12.px()))
        .background_color(panel_bg())
        .border(hairline(), 1.px())
        .corner_radius(7.px()),
        label("Settings").text_size(20.).color(FG),
        FlexSpacer::Flex(1.),
        button(
            label("Reset display").text_size(12.).color(MUTED),
            |a: &mut App| {
                a.set_display(|p| {
                    *p = Preferences {
                        startup: p.startup,
                        ..Preferences::default()
                    }
                })
            },
        )
        .height(32.px())
        .padding(Padding::from_vh(5.px(), 11.px()))
        .background_color(panel_bg())
        .border(hairline(), 1.px())
        .corner_radius(7.px()),
    ))
    .gap(10.px());

    let content_width =
        (app.viewport.width - if app.viewport.compact { 32. } else { 64. }).clamp(460., 960.);
    let inner = sized_box(
        flex_col((header_bar, theme_section, columns, updates_section))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(if app.viewport.short { 12.px() } else { 16.px() }),
    )
    .width(content_width.px());

    let centered = flex_row((FlexSpacer::Flex(1.), inner, FlexSpacer::Flex(1.))).padding(
        if app.viewport.compact {
            16.px()
        } else {
            28.px()
        },
    );

    sized_box(
        portal(centered)
            .constrain_horizontal(true)
            .prop(AutoHideScrollBar(true)),
    )
    .background_color(recessed_bg())
}
