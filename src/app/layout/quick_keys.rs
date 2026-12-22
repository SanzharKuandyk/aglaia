//! One palette runs commands and picks macro steps. The recording view
//! replaces the list so a focused row cannot consume the next key.
use xilem::{
    masonry::properties::{AutoHideScrollBar, LineBreaking},
    view::text_input,
};

use crate::{
    app::quick_keys::{MacroDraft, QuickKeys as Palette, Recording},
    config::{Binding, Group, MAX_CHORDS, MAX_STEPS},
};

use super::*;

const ROW_HEIGHT: f64 = 38.;
const ROW_GAP: f64 = 3.;

pub(super) fn content(app: &App, state: &Palette) -> Box<AnyWidgetView<App>> {
    let width = (app.viewport.width - 32.).clamp(488., 760.);
    if let Some(recording) = &state.capture {
        modal(width, Dim::MaxContent, capture(app, recording)).boxed()
    } else if let Some(draft) = &state.draft
        && !state.picking
    {
        modal(width, Dim::MaxContent, editor(app, draft)).boxed()
    } else {
        modal(width, Dim::MaxContent, browser(app, state)).boxed()
    }
}

fn back(app: &mut App) {
    app.edit_keys(|s| {
        s.back();
    });
}

fn note(app: &App, hint: &str) -> impl WidgetView<App> + use<> {
    let idle = app.notice.is_empty();
    label(if idle { hint } else { &app.notice }.to_owned())
        .text_size(12.)
        .color(if idle { MUTED } else { accent() })
        .line_break_mode(LineBreaking::Clip)
}

fn keycap(name: &str, modifier: bool) -> impl WidgetView<App> + use<> {
    sized_box(
        label(name.to_owned())
            .text_size(12.)
            .color(if modifier { MUTED } else { accent() }),
    )
    .padding(Padding::from_vh(3.px(), 7.px()))
    .background_color(if modifier { RAISED } else { selected_bg() })
    .border(
        if modifier {
            Color::from_rgb8(63, 68, 77)
        } else {
            accent().with_alpha(0.35)
        },
        1.px(),
    )
    .corner_radius(5.px())
}

fn caps(sequence: &str, limit: usize) -> impl WidgetView<App> + use<> {
    let mut parts: Vec<Box<AnyWidgetView<App>>> = Vec::new();
    if sequence.is_empty() {
        parts.push(label("Assign").text_size(12.).color(MUTED).boxed());
    }
    for (i, chord) in sequence.split_whitespace().enumerate() {
        if i > 0 {
            parts.push(label("→").text_size(13.).color(MUTED).boxed());
        }
        if i == limit {
            parts.push(
                label(format!("+{}", sequence.split_whitespace().count() - i))
                    .text_size(12.)
                    .color(accent())
                    .boxed(),
            );
            break;
        }
        let mut key = chord;
        for modifier in ["Ctrl", "Alt", "Shift"] {
            if let Some(rest) = key.strip_prefix(modifier).and_then(|s| s.strip_prefix('+')) {
                parts.push(keycap(modifier, true).boxed());
                parts.push(label("+").text_size(11.).color(MUTED).boxed());
                key = rest;
            }
        }
        parts.push(keycap(key, false).boxed());
    }
    flex_row(parts).gap(4.px())
}

fn row(b: &Binding, selected: bool, picking: bool, narrow: bool) -> impl WidgetView<App> + use<> {
    let cmd = b.command;
    let icon = match cmd {
        Reference | ToggleReference => Icon::Reference,
        Lasso => Icon::Lasso,
        Eraser => Icon::Eraser,
        Tablet => Icon::Pressure,
        Brush => Icon::Brush,
        Select | Rectangle => Icon::Select,
        Fill | FillSource => Icon::Fill,
        MarkReference => Icon::Flag,
        Object | PickLayer => Icon::Object,
        Picker | HoldPick => Icon::Picker,
        Swap => Icon::Swap,
        Hand | HoldPan => Icon::Hand,
        Rotate | HoldRotate => Icon::Rotate,
        Undo => Icon::Undo,
        Redo => Icon::Redo,
        Save => Icon::Save,
        History => Icon::History,
        QuickActions => Icon::Grid,
        Cookbook => Icon::Book,
        Palette => Icon::Palette,
        _ => match cmd.group() {
            Group::Tools => Icon::Edit,
            Group::Brushes => Icon::Brush,
            Group::Layers => Icon::Layers,
            Group::View => Icon::Panel,
            Group::Macros => Icon::Grid,
            _ => Icon::Settings,
        },
    };
    let name = button(
        flex_row((
            sized_box(icons::symbol(icon, "Category", selected)).dims(15.px()),
            label(b.label.clone())
                .text_size(13.)
                .color(if selected { accent() } else { FG })
                .line_break_mode(LineBreaking::Clip)
                .flex(1.),
        ))
        .gap(10.px()),
        move |a: &mut App| a.run_key(cmd),
    )
    .padding(Padding::from_vh(3.px(), 10.px()))
    .height(34.px())
    .background_color(Color::TRANSPARENT)
    .border_width(0.px())
    .corner_radius(5.px());
    // A simple four-key sequence is narrower than two modifier-heavy chords.
    // Keep complete chords together and show any overflow in the recorder.
    let mut space: usize = if narrow { 195 } else { 375 };
    let limit = b
        .chord
        .split_whitespace()
        .take_while(|chord| {
            let width = chord.len() * 7 + chord.matches('+').count() * 26 + 34;
            if width > space {
                return false;
            }
            space -= width;
            true
        })
        .count()
        .max(1);
    flex_row((
        name.flex(1.),
        matches!(cmd, Macro(_)).then(|| control("Edit", false, move |a| a.open_macro(Some(cmd)))),
        if picking {
            control("Add", false, move |a| a.run_key(cmd)).boxed()
        } else if cmd == QuickKeys {
            caps(&b.chord, limit).boxed()
        } else {
            button(caps(&b.chord, limit), move |a: &mut App| a.capture(cmd))
                .height(34.px())
                .padding(Padding::from_vh(2.px(), 6.px()))
                .background_color(Color::TRANSPARENT)
                .border_width(0.px())
                .corner_radius(5.px())
                .boxed()
        },
    ))
    .height(ROW_HEIGHT.px())
    .gap(4.px())
    .padding(Padding::from_vh(2.px(), 4.px()))
    .background_color(if selected {
        selected_bg().with_alpha(0.65)
    } else {
        BASE
    })
    .corner_radius(6.px())
}

fn browser(app: &App, state: &Palette) -> impl WidgetView<App> + use<> {
    let count = state.matches(&app.shortcuts.map).count();
    let per = Palette::rows(app.viewport.short);
    let picking = state.picking;
    let narrow = app.viewport.narrow;
    let mut rows: Vec<Box<AnyWidgetView<App>>> = state
        .matches(&app.shortcuts.map)
        .enumerate()
        .map(|(i, b)| row(b, i == state.selected, picking, narrow).boxed())
        .collect();
    if rows.is_empty() {
        let empty = if state.group == Group::Macros && state.query.is_empty() {
            "Create a macro to run several commands in order."
        } else {
            "No matching commands"
        };
        rows.push(
            sized_box(label(empty).text_size(13.).color(MUTED))
                .height(ROW_HEIGHT.px())
                .boxed(),
        );
    }
    let tabs = Group::TABS
        .into_iter()
        .filter(|(g, _)| !picking || !matches!(g, Group::Other | Group::Macros))
        .map(|(group, name)| tab_filter(name, group, state.group))
        .collect::<Vec<_>>();
    let query = if state.query.is_empty() {
        "Type a command or shortcut…".into()
    } else {
        state.query.clone()
    };
    flex_col((
        flex_row((
            label(if picking { "Add command" } else { "Quick keys" })
                .text_size(19.)
                .color(FG),
            FlexSpacer::Flex(1.),
            (!picking).then(|| control("+  Macro", false, |a| a.open_macro(None))),
            control(if picking { "Back" } else { "Close" }, false, move |a| {
                if picking { back(a) } else { cancel(a) }
            }),
        ))
        .gap(8.px()),
        flex_row((
            sized_box(icons::symbol(Icon::Keyboard, "Search shortcuts", false)).dims(16.px()),
            label(query)
                .text_size(13.)
                .color(if state.query.is_empty() { MUTED } else { FG })
                .line_break_mode(LineBreaking::Clip)
                .flex(1.),
            (!state.query.is_empty())
                .then(|| control("Clear", false, |a| a.edit_keys(|s| s.filter(s.group)))),
            label(count.to_string()).text_size(12.).color(MUTED),
        ))
        .height(38.px())
        .gap(9.px())
        .padding(Padding::from_vh(3.px(), 10.px()))
        .background_color(BASE)
        .corner_radius(7.px()),
        flex_row(tabs).gap(3.px()),
        sized_box(
            portal(
                flex_col(rows)
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .gap(ROW_GAP.px())
                    .padding(Padding {
                        left: 0.px(),
                        right: SCROLLBAR_GUTTER.px(),
                        top: 0.px(),
                        bottom: 0.px(),
                    }),
            )
            .constrain_horizontal(true)
            .prop(AutoHideScrollBar(true)),
        )
        .height((per as f64 * (ROW_HEIGHT + ROW_GAP) - ROW_GAP).px()),
        flex_row((note(
            app,
            if picking {
                "Enter adds a step"
            } else if narrow {
                "Enter runs   ·   F2 rebinds"
            } else {
                "↑ ↓   Navigate      Enter   Run      F2   Change shortcut"
            },
        )
        .flex(1.),))
        .gap(9.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(10.px())
}

fn tab_filter(name: &'static str, group: Group, selected: Group) -> impl WidgetView<App> {
    button(
        label(name)
            .text_size(12.)
            .color(if selected == group { accent() } else { MUTED }),
        move |a: &mut App| a.edit_keys(|s| s.filter(group)),
    )
    .padding(Padding::from_vh(4.px(), 7.px()))
    .height(28.px())
    .background_color(if selected == group {
        selected_bg()
    } else {
        panel_bg()
    })
    .border_width(0.px())
    .corner_radius(5.px())
}

fn capture(app: &App, recording: &Recording) -> impl WidgetView<App> + use<> {
    let b = app.shortcuts.map.binding(recording.command);
    let default = b.default;
    let recorded = recording
        .keys
        .iter()
        .enumerate()
        .map(|(i, key)| {
            flex_row((
                label(format!("{}", i + 1)).text_size(12.).color(MUTED),
                caps(key, 1),
            ))
            .gap(12.px())
        })
        .collect::<Vec<_>>();
    flex_col((
        label(format!("Shortcut   /   {}", b.label))
            .text_size(18.)
            .color(FG)
            .line_break_mode(LineBreaking::Clip),
        label(if b.chord.is_empty() {
            "Unassigned".to_owned()
        } else {
            format!("Current     {}", b.chord.replace(' ', "  →  "))
        })
        .text_size(12.)
        .color(MUTED)
        .line_break_mode(LineBreaking::Clip),
        label(format!(
            "Press up to {MAX_CHORDS} keys in order. Hold modifiers together."
        ))
        .text_size(13.)
        .color(FG),
        flex_col((
            recorded,
            (recording.keys.len() < MAX_CHORDS)
                .then(|| label("Waiting for key…").text_size(13.).color(accent())),
        ))
        .gap(9.px())
        .padding(14.px())
        .background_color(BASE)
        .corner_radius(8.px()),
        note(app, "Enter applies    ·    Esc cancels"),
        flex_row((
            control("Undo key", false, |a| {
                a.edit_keys(|s| {
                    if let Some(r) = &mut s.capture {
                        r.keys.pop();
                    }
                })
            }),
            control("Unbind", false, |a| a.assign_keys(Some(String::new()))),
            (!default.is_empty()).then(|| {
                control("Default", false, move |a| {
                    a.assign_keys(Some(default.into()))
                })
            }),
            FlexSpacer::Flex(1.),
            control("Cancel", false, back),
            control("Apply", true, |a| a.assign_keys(None)),
        ))
        .gap(6.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(12.px())
}

fn editor(app: &App, draft: &MacroDraft) -> impl WidgetView<App> + use<> {
    let steps = draft
        .steps
        .iter()
        .enumerate()
        .map(|(i, &cmd)| {
            flex_row((
                label(format!("{:02}", i + 1))
                    .text_size(12.)
                    .color(accent()),
                label(app.shortcuts.map.binding(cmd).label.clone())
                    .text_size(13.)
                    .color(FG)
                    .line_break_mode(LineBreaking::Clip)
                    .flex(1.),
                (i > 0).then(|| {
                    icon(Icon::Up, "Earlier", false, move |a| {
                        a.edit_macro(|d| d.steps.swap(i, i - 1))
                    })
                }),
                (i + 1 < draft.steps.len()).then(|| {
                    icon(Icon::Down, "Later", false, move |a| {
                        a.edit_macro(|d| d.steps.swap(i, i + 1))
                    })
                }),
                icon(Icon::Bin, "Remove step", false, move |a| {
                    a.edit_macro(|d| {
                        d.steps.remove(i);
                    })
                }),
            ))
            .gap(8.px())
            .height(33.px())
            .padding(Padding::from_vh(3.px(), 9.px()))
            .background_color(BASE)
            .corner_radius(6.px())
        })
        .collect::<Vec<_>>();
    flex_col((
        flex_row((
            label(if draft.editing.is_some() {
                "Edit macro"
            } else {
                "New macro"
            })
            .text_size(19.)
            .color(FG),
            FlexSpacer::Flex(1.),
            label(format!("{} / {MAX_STEPS} steps", steps.len()))
                .text_size(12.)
                .color(MUTED),
        )),
        text_input(draft.name.clone(), |a: &mut App, name| {
            a.edit_macro(|d| d.name = name)
        })
        .placeholder("Macro name"),
        steps,
        (draft.steps.len() < MAX_STEPS).then(|| {
            control("+  Add command", false, |a| {
                a.edit_keys(|s| {
                    s.picking = true;
                    s.filter(Group::All);
                })
            })
        }),
        note(
            app,
            if draft.deleting {
                "Delete this macro and its shortcut?"
            } else {
                "Steps run in order. Each canvas edit keeps its own undo."
            },
        ),
        flex_row((
            (draft.editing.is_some() && !draft.deleting)
                .then(|| control("Delete", false, |a| a.edit_macro(|d| d.deleting = true))),
            FlexSpacer::Flex(1.),
            control("Cancel", false, back),
            control(
                if draft.deleting {
                    "Confirm delete"
                } else if draft.editing.is_some() {
                    "Save"
                } else {
                    "Save & bind"
                },
                true,
                App::save_macro,
            ),
        ))
        .gap(7.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(8.px())
}
