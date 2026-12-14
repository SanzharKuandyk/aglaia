//! Masonry consumes Ctrl+V for its text clipboard before widgets see a key.
//! Keep that behavior inside text inputs. Elsewhere use the named Paste key
//! so the normal shortcut resolver sees modifiers, repeats and remappings.
//! Also hide the OS crosshair while hovering the canvas with an active brush
//! or eraser circle so the artist sees only the true-size stroke ring.

use masonry_winit::app::{AppDriver, MasonryState, MasonryUserEvent};
use xilem::masonry::core::{Widget, WidgetRef};
use xilem::winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, StartCause, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{Key, ModifiersState, NamedKey},
    window::WindowId,
};

use crate::app::PointerArea;

pub struct WindowHandler<D> {
    pub masonry: MasonryState,
    pub driver: D,
    pub modifiers: ModifiersState,
    focused: bool,
    cursor_in_window: bool,
    cursor_hidden: bool,
}

impl<D> WindowHandler<D> {
    pub fn new(masonry: MasonryState, driver: D) -> Self {
        Self {
            masonry,
            driver,
            modifiers: ModifiersState::default(),
            focused: true,
            cursor_in_window: false,
            cursor_hidden: false,
        }
    }

    fn sync_cursor_visibility(&mut self) {
        let should_hide = self.focused
            && self.cursor_in_window
            && self.masonry.roots().any(|root| {
                let captured = root
                    .pointer_capture_target()
                    .and_then(|id| root.get_widget(id))
                    .and_then(|w| w.downcast::<PointerArea>())
                    .is_some_and(|area| area.inner().hides_system_cursor());
                captured || hovered_hides_cursor(root.get_subwindow_root(0))
            });
        self.set_cursor_hidden(should_hide);
    }

    #[cfg(windows)]
    fn set_cursor_hidden(&mut self, hide: bool) {
        if self.cursor_hidden == hide {
            return;
        }
        // SAFETY: ShowCursor updates the thread-local cursor display counter on
        // the UI thread. Guarded by `self.cursor_hidden` so show/hide stay paired.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::ShowCursor(i32::from(!hide));
        }
        self.cursor_hidden = hide;
    }

    #[cfg(not(windows))]
    fn set_cursor_hidden(&mut self, hide: bool) {
        self.cursor_hidden = hide;
    }
}

impl<D> Drop for WindowHandler<D> {
    fn drop(&mut self) {
        self.set_cursor_hidden(false);
    }
}

/// Walk only the active hovered branch (O(tree depth)) to see whether the
/// deepest hovered widget is a canvas `PointerArea` rendering a brush circle.
fn hovered_hides_cursor(widget: WidgetRef<'_, dyn Widget>) -> bool {
    if !widget.ctx().has_hovered() {
        return false;
    }
    if let Some(area) = widget.downcast::<PointerArea>() {
        return area.inner().hides_system_cursor();
    }
    widget.children().into_iter().any(hovered_hides_cursor)
}

impl<D: AppDriver> ApplicationHandler<MasonryUserEvent> for WindowHandler<D> {
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, mut event: WindowEvent) {
        match &mut event {
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::Focused(focused) => {
                self.focused = *focused;
                if !*focused {
                    self.modifiers = ModifiersState::empty();
                    self.cursor_in_window = false;
                    self.set_cursor_hidden(false);
                }
            }
            WindowEvent::CursorEntered { .. }
            | WindowEvent::CursorMoved { .. }
            | WindowEvent::Touch(_)
            | WindowEvent::MouseInput { .. } => {
                self.cursor_in_window = true;
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor_in_window = false;
                self.set_cursor_hidden(false);
            }
            WindowEvent::KeyboardInput {
                event: key,
                is_synthetic: false,
                ..
            } if key.state == ElementState::Pressed
                && self.modifiers.control_key()
                && matches!(&key.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("v")) =>
            {
                let text_focus = self.masonry.roots().any(|root| {
                    root.focused_widget()
                        .and_then(|id| root.get_widget(id))
                        .is_some_and(|widget| widget.inner().accepts_text_input())
                });
                if !text_focus {
                    key.logical_key = Key::Named(NamedKey::Paste);
                    key.text = None;
                }
            }
            _ => {}
        }
        self.masonry
            .handle_window_event(el, id, event, &mut self.driver);
        self.sync_cursor_visibility();
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.masonry.handle_resumed(el, &mut self.driver);
    }

    fn suspended(&mut self, el: &ActiveEventLoop) {
        self.set_cursor_hidden(false);
        self.masonry.handle_suspended(el);
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: MasonryUserEvent) {
        self.masonry.handle_user_event(el, event, &mut self.driver);
        self.sync_cursor_visibility();
    }

    fn device_event(&mut self, el: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.masonry
            .handle_device_event(el, id, event, &mut self.driver);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.masonry.handle_about_to_wait(el);
    }

    fn new_events(&mut self, el: &ActiveEventLoop, cause: StartCause) {
        self.masonry.handle_new_events(el, cause);
    }

    fn exiting(&mut self, el: &ActiveEventLoop) {
        self.set_cursor_hidden(false);
        self.masonry.handle_exiting(el);
    }

    fn memory_warning(&mut self, el: &ActiveEventLoop) {
        self.masonry.handle_memory_warning(el);
    }
}
