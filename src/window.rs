//! Masonry consumes Ctrl+V for its text clipboard before widgets see a key.
//! Keep that behavior inside text inputs. Elsewhere use the named Paste key
//! so the normal shortcut resolver sees modifiers, repeats and remappings.

use masonry_winit::app::{AppDriver, MasonryState, MasonryUserEvent};
use xilem::winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, StartCause, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{Key, ModifiersState, NamedKey},
    window::WindowId,
};

pub struct WindowHandler<D> {
    pub masonry: MasonryState,
    pub driver: D,
    pub modifiers: ModifiersState,
}

impl<D> WindowHandler<D> {
    pub fn new(masonry: MasonryState, driver: D) -> Self {
        Self {
            masonry,
            driver,
            modifiers: ModifiersState::default(),
        }
    }
}

impl<D: AppDriver> ApplicationHandler<MasonryUserEvent> for WindowHandler<D> {
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, mut event: WindowEvent) {
        match &mut event {
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::Focused(false) => self.modifiers = ModifiersState::empty(),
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
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.masonry.handle_resumed(el, &mut self.driver);
    }

    fn suspended(&mut self, el: &ActiveEventLoop) {
        self.masonry.handle_suspended(el);
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: MasonryUserEvent) {
        self.masonry.handle_user_event(el, event, &mut self.driver);
    }

    fn device_event(&mut self, el: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.masonry
            .handle_device_event(el, id, event, &mut self.driver);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.masonry.handle_about_to_wait(el);
    }

    fn new_events(&mut self, el: &ActiveEventLoop, cause: StartCause) {
        self.masonry.handle_new_events(el, cause, &mut self.driver);
    }

    fn exiting(&mut self, el: &ActiveEventLoop) {
        self.masonry.handle_exiting(el);
    }

    fn memory_warning(&mut self, el: &ActiveEventLoop) {
        self.masonry.handle_memory_warning(el);
    }
}
