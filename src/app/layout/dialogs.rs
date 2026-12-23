use xilem::masonry::properties::AutoHideScrollBar;

use crate::editor::RecordingState;

use super::*;

pub(super) fn rename(app: &App) -> impl WidgetView<App> + use<> {
    let apply = |a: &mut App| {
        let name = a.layer_ui.rename_text.clone();
        match a.drawing_editor().session.rename(&name) {
            Ok(()) => cancel(a),
            Err(msg) => a.notice = msg.into(),
        }
    };
    dialog(
        flex_col((
            label("Rename layer").text_size(19.).color(FG),
            xilem::view::text_input(app.layer_ui.rename_text.clone(), |a: &mut App, s| {
                a.layer_ui.rename_text = s
            })
            .on_enter(move |a: &mut App, s| {
                a.layer_ui.rename_text = s;
                apply(a);
            })
            .on_cancel(|a: &mut App, _| cancel(a)),
            label(app.notice.clone()).text_size(13.).color(accent()),
            flex_row((
                control("Cancel", false, cancel),
                FlexSpacer::Flex(1.),
                control("Rename", true, apply),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(12.px()),
    )
}

enum TimelineKind {
    Future(usize),
    Current,
    Past(usize),
}

fn timeline_dot(kind: &TimelineKind) -> impl WidgetView<App> + use<> {
    match kind {
        TimelineKind::Current => sized_box(label(""))
            .dims(8.px())
            .corner_radius(4.px())
            .background_color(accent())
            .boxed(),
        TimelineKind::Future(_) => sized_box(label(""))
            .dims(8.px())
            .corner_radius(4.px())
            .border(MUTED.with_alpha(0.6), 1.5.px())
            .boxed(),
        TimelineKind::Past(_) => sized_box(label(""))
            .dims(8.px())
            .corner_radius(4.px())
            .background_color(MUTED.with_alpha(0.45))
            .boxed(),
    }
}

fn timeline_row(
    step_label: String,
    name: &'static str,
    tag: Option<&'static str>,
    kind: TimelineKind,
) -> impl WidgetView<App> + use<> {
    let is_current = matches!(kind, TimelineKind::Current);
    let is_future = matches!(kind, TimelineKind::Future(_));
    let row = flex_row((
        timeline_dot(&kind),
        label(step_label).text_size(11.).color(if is_current {
            accent()
        } else {
            MUTED.with_alpha(if is_future { 0.6 } else { 0.85 })
        }),
        label(name)
            .text_size(12.5)
            .color(if is_current {
                FG
            } else if is_future {
                MUTED.with_alpha(0.7)
            } else {
                FG.with_alpha(0.88)
            })
            .line_break_mode(LineBreaking::Clip)
            .flex(1.),
        tag.map(|text| {
            label(text)
                .text_size(10.5)
                .color(if is_current { accent() } else { MUTED })
                .padding(Padding::from_vh(2.px(), 6.px()))
                .background_color(if is_current {
                    accent().with_alpha(0.14)
                } else {
                    recessed_bg()
                })
                .corner_radius(4.px())
        }),
    ))
    .gap(8.px());

    match kind {
        TimelineKind::Current => sized_box(row)
            .height(34.px())
            .padding(Padding::from_vh(5.px(), 10.px()))
            .background_color(selected_bg())
            .border(accent().with_alpha(0.65), 1.px())
            .corner_radius(7.px())
            .boxed(),
        TimelineKind::Future(steps) => button(row, move |a: &mut App| {
            a.drawing_editor().travel(true, steps);
        })
        .height(31.px())
        .padding(Padding::from_vh(4.px(), 10.px()))
        .background_color(Color::TRANSPARENT)
        .border_width(0.px())
        .corner_radius(6.px())
        .boxed(),
        TimelineKind::Past(steps) => button(row, move |a: &mut App| {
            a.drawing_editor().travel(false, steps);
        })
        .height(31.px())
        .padding(Padding::from_vh(4.px(), 10.px()))
        .background_color(Color::TRANSPARENT)
        .border_width(0.px())
        .corner_radius(6.px())
        .boxed(),
    }
}

fn recording_footer(app: &App) -> impl WidgetView<App> + use<> {
    let session = &app.active_editor().session;
    let edits = session.recorded_edits();
    let state = session.recording_state();
    let dot_color = match state {
        RecordingState::Recording => Color::from_rgb8(235, 102, 92),
        RecordingState::Stopped | RecordingState::Full => accent(),
        RecordingState::Off => MUTED.with_alpha(0.45),
    };
    let summary = match state {
        RecordingState::Off => "Recording off".to_owned(),
        RecordingState::Recording => format!("Recording · {edits} edits"),
        RecordingState::Stopped => format!("Recorded · {edits} edits"),
        RecordingState::Full => format!("Full · {edits} edits"),
    };
    let toggle_label = match state {
        RecordingState::Off => "Record",
        RecordingState::Recording => "Stop",
        _ => "Clear…",
    };
    flex_row((
        sized_box(label(""))
            .dims(8.px())
            .corner_radius(4.px())
            .background_color(dot_color),
        label(summary)
            .text_size(12.)
            .color(if state == RecordingState::Off {
                MUTED
            } else {
                FG
            })
            .line_break_mode(LineBreaking::Clip)
            .flex(1.),
        button(
            label(toggle_label)
                .text_size(11.5)
                .color(if state == RecordingState::Off {
                    BASE
                } else {
                    FG
                }),
            move |a: &mut App| {
                match state {
                    RecordingState::Off => a.drawing_editor().session.start_recording(),
                    RecordingState::Recording => a.drawing_editor().session.stop_recording(),
                    _ => {
                        a.overlay = Overlay::ClearRecording;
                        return;
                    }
                }
                if matches!(a.overlay, Overlay::Timelapse(_)) {
                    a.show_replay();
                }
            },
        )
        .height(26.px())
        .padding(Padding::from_vh(3.px(), 10.px()))
        .background_color(if state == RecordingState::Off {
            accent()
        } else {
            raised_bg()
        })
        .border_width(0.px())
        .corner_radius(6.px()),
        button(
            label("Timelapse").text_size(11.5).color(FG),
            App::show_replay,
        )
        .height(26.px())
        .padding(Padding::from_vh(3.px(), 10.px()))
        .background_color(raised_bg())
        .border(hairline(), 1.px())
        .corner_radius(6.px()),
    ))
    .gap(8.px())
    .padding(Padding::from_vh(8.px(), 10.px()))
    .background_color(recessed_bg())
    .border(hairline(), 1.px())
    .corner_radius(8.px())
}

pub(super) fn timeline(app: &App) -> impl WidgetView<App> + use<> {
    let s = &app.active_editor().session;
    let past: Vec<&'static str> = s.past().collect();
    let future: Vec<&'static str> = s.future().collect();
    let past_count = past.len();
    let future_count = future.len();
    let total = past_count + future_count;

    // Build one unified chronological timeline (newest/redo at top, current
    // highlighted in place, older undo states descending to Original canvas).
    let mut rows = Vec::with_capacity(total + 1);
    for (i, &name) in future.iter().enumerate().rev() {
        let step_num = past_count + i + 1;
        rows.push(timeline_row(
            format!("#{step_num}"),
            name,
            Some("Redo"),
            TimelineKind::Future(i + 1),
        ));
    }

    let current_name = past.first().copied().unwrap_or("Original canvas");
    let current_num = if past_count == 0 {
        "Start".to_owned()
    } else {
        format!("#{past_count}")
    };
    rows.push(timeline_row(
        current_num,
        current_name,
        Some("Now"),
        TimelineKind::Current,
    ));

    // Past[0] is the current state; clicking Past[k] jumps back `k` steps onto it.
    for (k, &name) in past.iter().enumerate().skip(1) {
        let step_num = past_count - k;
        rows.push(timeline_row(
            format!("#{step_num}"),
            name,
            None,
            TimelineKind::Past(k),
        ));
    }
    if past_count > 0 {
        rows.push(timeline_row(
            "Start".to_owned(),
            "Original canvas",
            None,
            TimelineKind::Past(past_count),
        ));
    }

    let count_badge = if total == 0 {
        "No edits".to_owned()
    } else if future_count == 0 {
        format!("{past_count} steps")
    } else {
        format!("{past_count} / {total}")
    };

    let height = (app.viewport.height - 90.).clamp(380., 500.);
    let list = if total == 0 {
        flex_col((
            FlexSpacer::Flex(1.),
            label("No history yet").text_size(14.).color(FG),
            label("Your strokes, fills and layer edits will appear here as a clickable timeline.")
                .text_size(12.)
                .color(MUTED)
                .line_break_mode(LineBreaking::WordWrap),
            FlexSpacer::Flex(1.),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Center)
        .gap(6.px())
        .padding(20.px())
        .boxed()
    } else {
        portal(
            flex_col(rows)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .gap(3.px())
                .padding(Padding {
                    left: 6.px(),
                    top: 6.px(),
                    right: 10.px(),
                    bottom: 6.px(),
                }),
        )
        .constrain_horizontal(true)
        .prop(AutoHideScrollBar(true))
        .boxed()
    };

    modal(
        408.,
        height.px().into(),
        flex_col((
            flex_row((
                sized_box(icons::tinted(Icon::History, "History", accent())).dims(18.px()),
                label("History").text_size(17.).color(FG),
                label(count_badge)
                    .text_size(11.)
                    .color(MUTED)
                    .padding(Padding::from_vh(2.px(), 7.px()))
                    .background_color(recessed_bg())
                    .border(hairline(), 1.px())
                    .corner_radius(5.px()),
                label(save_state(app)).text_size(11.5).color(MUTED),
                FlexSpacer::Flex(1.),
                button(
                    sized_box(icons::tinted(
                        Icon::Undo,
                        "Undo",
                        if past_count > 0 {
                            FG
                        } else {
                            MUTED.with_alpha(0.4)
                        },
                    ))
                    .dims(15.px()),
                    |a: &mut App| {
                        a.drawing_editor().travel(false, 1);
                    },
                )
                .disabled(past_count == 0)
                .dims(28.px())
                .padding(4.px())
                .background_color(raised_bg())
                .border_width(0.px())
                .corner_radius(6.px()),
                button(
                    sized_box(icons::tinted(
                        Icon::Redo,
                        "Redo",
                        if future_count > 0 {
                            FG
                        } else {
                            MUTED.with_alpha(0.4)
                        },
                    ))
                    .dims(15.px()),
                    |a: &mut App| {
                        a.drawing_editor().travel(true, 1);
                    },
                )
                .disabled(future_count == 0)
                .dims(28.px())
                .padding(4.px())
                .background_color(raised_bg())
                .border_width(0.px())
                .corner_radius(6.px()),
                control("Done", false, cancel),
            ))
            .gap(6.px()),
            sized_box(list)
                .background_color(recessed_bg())
                .border(hairline(), 1.px())
                .corner_radius(9.px())
                .flex(1.),
            recording_footer(app),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}

pub(super) fn layers() -> impl WidgetView<App> {
    let options = [
        (NewLayer, "Raster", "Paint, fill and erase pixels"),
        (NewFolder, "Folder", "Group layers with shared visibility"),
        (PasteLayer, "Paste image", "Move, resize and rotate a copy"),
        (VectorLayer, "Vector ink", "Move and restyle smooth paths"),
        (ShadowLayer, "Shadows", "Multiply · 55% opacity"),
        (LightLayer, "Lights", "Screen · 65% opacity"),
    ]
    .into_iter()
    .map(|(command, title, detail)| {
        button(
            flex_row((
                label(title).text_size(14.).color(FG),
                FlexSpacer::Flex(1.),
                label(detail).text_size(12.).color(MUTED),
            )),
            move |a: &mut App| a.run_key(command),
        )
        .height(43.px())
        .padding(10.px())
        .border_width(0.px())
        .background_color(RAISED)
        .corner_radius(7.px())
    })
    .collect::<Vec<_>>();
    dialog(
        flex_col((
            flex_row((
                label("Add layer").text_size(19.).color(FG),
                FlexSpacer::Flex(1.),
                control("Cancel", false, cancel),
            )),
            options,
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}

fn close_detail(app: &App) -> &'static str {
    match (
        app.dirty(),
        app.training.practice.as_ref().is_some_and(|p| p.unsaved()),
    ) {
        (true, true) => "Your canvas edits and unsaved practice sheet will be lost.",
        (false, true) => "Your unsaved practice sheet will be lost.",
        _ => "Edits made since the last canvas save will be lost.",
    }
}

pub(super) fn confirm(app: &App, intent: Intent) -> impl WidgetView<App> + use<> {
    let (title, detail, caption) = match intent {
        Intent::Overwrite => (
            "Replace saved draft?",
            "The existing quick-save draft will be overwritten.",
            "Replace draft",
        ),
        Intent::LoadNamed | Intent::LoadDisk => (
            "Open another file?",
            "Unsaved changes to this canvas will be lost.",
            "Open file",
        ),
        Intent::Close => (
            "Close without saving?",
            close_detail(app),
            "Discard and close",
        ),
        Intent::InstallUpdate => (
            "Install update without saving?",
            close_detail(app),
            "Discard and update",
        ),
        Intent::Preset(..) => (
            "Replace this canvas?",
            "A blank canvas will replace your unsaved drawing.",
            "Replace canvas",
        ),
        Intent::New => (
            "Create a new document?",
            "Creating it will discard unsaved changes to this canvas.",
            "Continue",
        ),
        Intent::Open => (
            "Open saved draft?",
            "Unsaved changes to this canvas will be lost.",
            "Open draft",
        ),
        Intent::PromotePractice => (
            crate::text::training::CONFIRM_PROMOTE_TITLE,
            crate::text::training::CONFIRM_PROMOTE_DETAIL,
            crate::text::training::CONFIRM_PROMOTE_ACTION,
        ),
    };
    let discard = action(
        caption,
        Color::from_rgb8(100, 49, 53),
        false,
        false,
        move |s| s.proceed(intent),
    );
    modal(
        408.,
        Dim::MaxContent,
        flex_col((
            label(title).text_size(17.).color(FG),
            label(detail).text_size(13.).color(MUTED),
            FlexSpacer::Fixed(5.px()),
            flex_row((
                FlexSpacer::Flex(1.),
                control("Cancel", false, cancel),
                discard,
            ))
            .gap(8.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(8.px()),
    )
}
