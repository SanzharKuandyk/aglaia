use xilem::tokio::sync::mpsc::unbounded_channel;

use crate::{config::Command, workspace::Reply};

use super::*;

#[test]
fn loading_during_layout_preview_keeps_draft_and_enables_saving() {
    let mut app = App::new();
    app.open_layouts();
    app.edit_layout(|draft| draft.spec.width = 218);
    app.receive(Reply::LayoutsLoaded(Err(ErrorKind::NotFound.into())));
    assert_eq!(app.layout_spec().width, 218);
    assert!(app.layouts.writable);
}

#[test]
fn preview_is_reversible_and_commit_is_separate_from_document_io() {
    let mut app = App::new();
    let (jobs, mut requests) = unbounded_channel();
    app.io.jobs = Some(jobs);
    app.receive(Reply::LayoutsLoaded(Err(ErrorKind::NotFound.into())));
    let original = app.layout_spec();
    app.dispatch(Command::Layouts);
    app.edit_layout(|draft| {
        draft.spec.left = true;
        draft.move_to(0);
    });
    assert_eq!(app.layout_spec().order[0], Panel::Brushes);
    app.overlay = Overlay::None;
    assert_eq!(app.layout_spec(), original);
    assert!(requests.try_recv().is_err());

    app.dispatch(Command::Layouts);
    app.edit_layout(|draft| {
        draft.spec.width = 218;
        draft.spec.brush_rows = 7;
        draft.spec.layer_rows = 6;
        draft.spec.wheel_px = 112;
        draft.move_to(0);
        draft.name = "Inking".into();
    });
    let expected = app.layout_spec();
    app.apply_layout();
    let Request::WriteLayouts(data) = requests.try_recv().unwrap() else {
        panic!()
    };
    assert_eq!(app.layout_spec(), expected);
    let mut restarted = App::new();
    restarted.io.pending = Some(Command::Save);
    restarted.receive(Reply::LayoutsLoaded(Ok(data)));
    assert_eq!(restarted.io.pending, Some(Command::Save));
    assert_eq!(restarted.layout_spec(), expected);
    assert!(!app.dirty());
    app.io.pending = Some(Command::Save);
    app.receive(Reply::LayoutsWritten(Ok(())));
    assert_eq!(app.io.pending, Some(Command::Save));
    assert_eq!(app.layouts.pending, 0);
    app.preview_layout(0);
    app.apply_layout();
    assert_eq!(app.layout_spec(), original);
    app.preview_layout(1);
    app.apply_layout();
    assert_eq!(app.layout_spec(), expected);
}
