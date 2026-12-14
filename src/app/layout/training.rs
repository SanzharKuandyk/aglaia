use xilem::view::text_input;

use crate::{
    app::training::{LESSONS, Practice},
    brush::Brush as BrushSettings,
};

use super::*;

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    if let Some(p) = &app.practice {
        return exercise(app, p).boxed();
    }
    let compact = app.viewport.compact;
    let cards = LESSONS
        .iter()
        .map(|lesson| {
            let preview = studio::preview(BrushSettings::default().preset(lesson.tip));
            let card = flex_col((
                (!compact).then(|| {
                    sized_box(preview)
                        .height(116.px())
                        .background_color(RAISED)
                        .corner_radius(8.px())
                }),
                label(lesson.title).text_size(16.).color(FG),
                label(lesson.summary).text_size(12.).color(MUTED),
                control("Start lesson", true, move |a| {
                    if a.practice.is_none() {
                        let mut practice = Practice::new(lesson);
                        practice.editor.session.configure(a.config);
                        practice.editor.session.eraser_override_px =
                            a.editor.session.eraser_override_px;
                        a.practice = Some(practice);
                        a.notice.clear();
                    }
                }),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(10.px())
            .padding(14.px())
            .background_color(panel_bg())
            .corner_radius(12.px());
            card.flex(1.)
        })
        .collect::<Vec<_>>();
    let lessons = if compact {
        flex_col(cards)
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(8.px())
            .boxed()
    } else {
        flex_row(cards).gap(16.px()).boxed()
    };
    let hub = flex_col((
        label("Training").text_size(24.).color(FG),
        label("Pick a lesson. Practice on a temporary sheet.")
            .text_size(14.)
            .color(MUTED),
        lessons.flex(1.),
        label("Marks count even if you discard the sheet.")
            .text_size(13.)
            .color(MUTED),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(14.px());
    zstack(sized_box(hub).dims(if compact {
        (450.px(), 488.px())
    } else {
        (818.px(), 364.px())
    }))
    .boxed()
}

fn exercise(app: &App, p: &Practice) -> impl WidgetView<App> + use<> {
    let tool = p.editor.tool();
    let task = p.task;
    let heading = flex_row((
        (!app.viewport.compact).then(|| label(p.lesson.title).text_size(15.).color(FG)),
        label(format!("{} / {}", task + 1, p.lesson.tasks.len()))
            .text_size(13.)
            .color(accent()),
        label(p.lesson.tasks[task]).text_size(13.).color(FG),
        FlexSpacer::Flex(1.),
    ))
    .gap(12.px());
    let tools = flex_row((
        tab("Brush", tool == Tool::Brush, Brush),
        tab("Eraser", tool == Tool::Eraser, Eraser),
        tab("−", false, Smaller),
        label(format!("{} px", p.editor.session.tool_diameter()))
            .text_size(12.)
            .color(FG),
        tab("+", false, Larger),
        tab("Undo", false, Undo),
        tab("Redo", false, Redo),
        tab("Fit", false, Fit),
    ))
    .gap(4.px());
    let bar = if app.viewport.roomy {
        flex_row((heading.flex(1.), tools)).boxed()
    } else {
        flex_col((heading, tools))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .boxed()
    };
    flex_col((
        bar.padding(9.px()).background_color(RAISED),
        CanvasView::content(
            &p.editor,
            app.pen.settings.touch,
            app.display.current,
            None,
            None,
            false,
            app.brushes.size_preview,
        )
        .flex(1.),
        flex_row((
            (!app.viewport.compact)
                .then(|| label("Temporary sheet").text_size(13.).color(accent())),
            label(format!("{} marks", p.marks))
                .text_size(12.)
                .color(MUTED),
            FlexSpacer::Flex(1.),
            control("End session", false, |a| {
                if !a.drawing_editor().busy() {
                    a.overlay = Overlay::ReviewPractice
                }
            }),
            control("Save copy", false, |a| a.dispatch(Save)),
            control(
                if p.on_last_task() {
                    "Finish"
                } else {
                    "Next task"
                },
                true,
                App::next_task,
            ),
        ))
        .gap(8.px())
        .padding(12.px())
        .background_color(panel_bg()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(0.px())
}

pub(super) fn review(p: &Practice) -> impl WidgetView<App> + use<> {
    let complete = p.on_last_task() && p.marks > p.task_start;
    dialog(
        flex_col((
            label(if complete {
                "Session complete"
            } else {
                "End practice?"
            })
            .text_size(20.)
            .color(FG),
            label(format!("{}    /    {} marks", p.lesson.title, p.marks))
                .text_size(14.)
                .color(accent()),
            label("Your activity counts even if you discard this sheet.")
                .text_size(13.)
                .color(FG),
            label("Your open canvas is untouched.")
                .text_size(13.)
                .color(MUTED),
            FlexSpacer::Flex(1.),
            flex_row((
                control("Back", false, cancel),
                FlexSpacer::Flex(1.),
                control("Save copy", p.unsaved(), |a| {
                    a.overlay = Overlay::SavePractice
                }),
                control(
                    if p.unsaved() { "Discard sheet" } else { "Done" },
                    false,
                    |a| {
                        if a.io.pending != Some(Training) {
                            a.practice = None;
                            a.flush_activity(false);
                            cancel(a)
                        }
                    },
                ),
            ))
            .gap(8.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(14.px()),
    )
}

pub(super) fn save(app: &App, p: &Practice) -> impl WidgetView<App> + use<> {
    dialog(
        flex_col((
            label("Save a practice copy").text_size(20.).color(FG),
            label("Private folder    /    Training")
                .text_size(14.)
                .color(accent()),
            text_input(p.name.clone(), |a: &mut App, name| {
                if let Some(p) = &mut a.practice {
                    p.name = name
                }
            }),
            label(if app.io.pending == Some(Training) {
                "Saving…".into()
            } else if app.notice.is_empty() {
                "Creates a new project and keeps your current canvas open.".into()
            } else {
                app.notice.chars().take(55).collect::<String>()
            })
            .text_size(13.)
            .color(MUTED),
            FlexSpacer::Flex(1.),
            flex_row((
                control("Cancel", false, cancel),
                FlexSpacer::Flex(1.),
                control("Save copy", true, App::save_practice),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(12.px()),
    )
}
