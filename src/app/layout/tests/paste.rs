use std::sync::Arc;

use xilem::{
    dpi::PhysicalSize,
    kurbo::{Point, Rect},
    masonry::{
        app::RenderRoot,
        core::{
            TextEvent,
            keyboard::{Code, Key, KeyboardEvent, Modifiers, NamedKey},
        },
    },
    peniko::{Blob, ImageAlphaType, ImageData, ImageFormat},
    tokio::{runtime::Builder, sync::mpsc::unbounded_channel},
};

use crate::{
    app::App,
    editor::Tool,
    workspace::{Reply, Request},
};

use super::{drag, inspect, mount};

pub(super) fn image() -> ImageData {
    let mut pixels = vec![];
    for y in 0..300 {
        for x in 0..400 {
            pixels.extend_from_slice(&if x < 200 && y < 150 {
                [35, 98, 146, 255]
            } else {
                [124, 158, 212, 180]
            });
        }
    }
    ImageData {
        width: 400,
        height: 300,
        data: Blob::new(Arc::new(pixels)),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
    }
}

fn paste(root: &mut RenderRoot, reference: bool) {
    let mut key = KeyboardEvent::key_down(Key::Named(NamedKey::Paste), Code::KeyV);
    key.modifiers = Modifiers::CONTROL;
    if reference {
        key.modifiers |= Modifiers::SHIFT;
    }
    root.handle_text_event(TextEvent::Keyboard(key));
}

fn locate(root: &RenderRoot, text: &str) -> Point {
    let mut controls = vec![];
    inspect(
        root.get_subwindow_root(0),
        Rect::new(0., 0., 1280., 800.),
        &mut controls,
    );
    controls
        .iter()
        .find(|(label, _)| label == text)
        .unwrap_or_else(|| panic!("missing {text}"))
        .1
        .center()
}

#[test]
fn paste_commands_route_to_separate_destinations_and_drag_in_window_coordinates() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (tx, mut rx) = unbounded_channel();
    app.io.jobs = Some(tx);
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1920, 1200), 1.5, runtime);
    pump(&mut root, &mut app, true);
    paste(&mut root, false);
    pump(&mut root, &mut app, true);
    assert!(matches!(rx.try_recv(), Ok(Request::PasteLayer)));
    app.receive(Reply::Pasted(Ok(image())));
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.tool(), Tool::Object);
    assert_eq!(app.editor.session.document.layers.len(), 2);
    let revision = app.editor.session.revision();
    paste(&mut root, true);
    pump(&mut root, &mut app, true);
    assert!(matches!(rx.try_recv(), Ok(Request::PasteReference)));
    app.receive(Reply::Reference(Ok(image())));
    pump(&mut root, &mut app, true);
    let physical = |p: Point| (p.to_vec2() * 1.5).to_point();
    let title = locate(&root, "⠿  Reference");
    drag(&mut root, physical(title), physical(title + (100., 60.)));
    pump(&mut root, &mut app, true);
    let moved = locate(&root, "⠿  Reference");
    assert!(
        moved.distance(title + (100., 60.)) < 1.5,
        "{title:?} -> {moved:?}"
    );
    let grip = locate(&root, "◢");
    drag(&mut root, physical(grip), physical(grip + (50., 40.)));
    pump(&mut root, &mut app, true);
    assert!(locate(&root, "◢").distance(grip + (50., 40.)) < 1.5);
    let pin = physical(locate(&root, "Pin"));
    drag(&mut root, pin, pin);
    pump(&mut root, &mut app, true);
    locate(&root, "Unpin");
    assert_eq!(app.editor.session.revision(), revision);
    assert_eq!(app.editor.session.document.layers.len(), 2);
}
