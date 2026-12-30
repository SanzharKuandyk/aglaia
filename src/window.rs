//! Masonry consumes Ctrl+V for its text clipboard before widgets see a key.
//! Keep that behavior inside text inputs. Elsewhere use the named Paste key
//! so the normal shortcut resolver sees modifiers, repeats and remappings.
//! Also route unhandled root text events to `AppRoot` so app-wide shortcuts
//! and focus-loss notifications still arrive when no widget holds focus.

use masonry_winit::app::{
    AppDriver, DriverCtx, MasonryState, MasonryUserEvent, WindowId as MasonryWindowId,
};
use xilem::masonry::app::RenderRoot;
use xilem::masonry::core::{
    ErasedAction, PointerEvent, TextEvent, WidgetId,
    keyboard::{Key as MasonryKey, NamedKey as MasonryNamedKey},
    pointer::{PointerInfo, PointerType},
};
use xilem::masonry::widgets::Passthrough;
use xilem::winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, StartCause, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow},
    keyboard::{Key, ModifiersState, NamedKey},
    window::WindowId,
};

use crate::app::{AppEvents, AppRoot};

struct RootDriver<D> {
    inner: D,
    remapped_tab: bool,
}

impl<D: AppDriver> AppDriver for RootDriver<D> {
    fn on_action(
        &mut self,
        window_id: MasonryWindowId,
        ctx: &mut DriverCtx<'_>,
        widget_id: WidgetId,
        action: ErasedAction,
    ) {
        self.inner.on_action(window_id, ctx, widget_id, action);
    }

    fn on_async_action(
        &mut self,
        window_id: MasonryWindowId,
        ctx: &mut DriverCtx<'_>,
        action: ErasedAction,
    ) {
        self.inner.on_async_action(window_id, ctx, action);
    }

    fn on_root_text_event(
        &mut self,
        window_id: MasonryWindowId,
        ctx: &mut DriverCtx<'_>,
        mut event: TextEvent,
    ) {
        if self.remapped_tab {
            self.remapped_tab = false;
            if let TextEvent::Keyboard(key) = &mut event {
                key.key = MasonryKey::Named(MasonryNamedKey::Tab);
            }
        }
        let Some(action) = AppEvents::from_text_event(&event) else {
            return;
        };
        let Some(id) = app_root_id(ctx.render_root(window_id)) else {
            return;
        };
        self.inner.on_action(window_id, ctx, id, Box::new(action));
    }

    fn on_start(&mut self, state: &mut MasonryState) {
        self.inner.on_start(state);
    }

    fn on_close_requested(&mut self, window_id: MasonryWindowId, ctx: &mut DriverCtx<'_>) {
        self.inner.on_close_requested(window_id, ctx);
    }
}

fn app_root_id(root: &RenderRoot) -> Option<WidgetId> {
    let top = root.get_subwindow_root(0);
    if top.downcast::<AppRoot>().is_some() {
        return Some(top.id());
    }
    let passthrough = top.downcast::<Passthrough>()?;
    let inner_id = passthrough.inner().inner_id();
    root.get_widget(inner_id)?
        .downcast::<AppRoot>()
        .map(|_| inner_id)
}

fn app_root_canvas_keys(root: &RenderRoot) -> bool {
    app_root_id(root)
        .and_then(|id| root.get_widget(id))
        .and_then(|widget| widget.downcast::<AppRoot>())
        .is_some_and(|widget| widget.inner().canvas_keys())
}

pub struct WindowHandler<D> {
    pub masonry: MasonryState,
    driver: RootDriver<D>,
    pub modifiers: ModifiersState,
    window_focused: bool,
    active_touches: Vec<u64>,
}

impl<D> WindowHandler<D> {
    pub fn new(masonry: MasonryState, driver: D) -> Self {
        Self {
            masonry,
            driver: RootDriver {
                inner: driver,
                remapped_tab: false,
            },
            modifiers: ModifiersState::default(),
            window_focused: true,
            active_touches: Vec::new(),
        }
    }

    /// Windows does not deliver `WM_*BUTTONUP` or `WM_POINTERUP` if a drag
    /// releases outside the window without Win32 `SetCapture`, leaving
    /// Masonry's pointer capture (and Move/resize cursors) stuck until focus
    /// changes. Cancel stale pointer capture whenever no mouse button or
    /// touch/pen contact is physically active.
    fn release_stale_capture(&mut self) {
        if !self.active_touches.is_empty() || any_mouse_button_held() {
            return;
        }
        let cancel = PointerEvent::Cancel(PointerInfo {
            pointer_id: None,
            persistent_device_id: None,
            pointer_type: PointerType::default(),
        });
        for root in self.masonry.roots() {
            if root.pointer_capture_target().is_some() {
                root.handle_pointer_event(cancel.clone());
            }
        }
    }
}

#[cfg(windows)]
fn clear_os_cursor() {
    use windows_sys::Win32::UI::WindowsAndMessaging::SetCursor;
    // SAFETY: Passing NULL to SetCursor clears the current thread's hardware
    // cursor without touching ShowCursor's global reference count. Needed on
    // Windows because winit 0.30 ignores set_cursor_visible(false) when
    // CursorFlags::IN_WINDOW is unset (e.g. stylus WM_POINTERUPDATE after a
    // focus switch), which otherwise leaves the previous Move/Grab icon stuck.
    unsafe {
        SetCursor(0);
    }
}

#[cfg(not(windows))]
fn clear_os_cursor() {}

#[cfg(windows)]
fn any_mouse_button_held() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    };
    // SAFETY: GetAsyncKeyState is a pure synchronous query with no pointers or
    // side effects; the high bit indicates the button is currently pressed.
    unsafe {
        (GetAsyncKeyState(i32::from(VK_LBUTTON)) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(i32::from(VK_RBUTTON)) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(i32::from(VK_MBUTTON)) as u16 & 0x8000) != 0
    }
}

#[cfg(not(windows))]
fn any_mouse_button_held() -> bool {
    true
}

impl<D: AppDriver> ApplicationHandler<MasonryUserEvent> for WindowHandler<D> {
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, mut event: WindowEvent) {
        self.driver.remapped_tab = false;
        let sync_hidden_cursor = matches!(
            event,
            WindowEvent::Touch(_)
                | WindowEvent::Focused(true)
                | WindowEvent::CursorEntered { .. }
                | WindowEvent::KeyboardInput { .. }
                | WindowEvent::MouseInput { .. }
        );
        match &mut event {
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::Focused(false) => {
                self.window_focused = false;
                self.modifiers = ModifiersState::empty();
                self.active_touches.clear();
            }
            WindowEvent::Focused(true) => {
                self.window_focused = true;
                self.release_stale_capture();
            }
            WindowEvent::Touch(touch) => match touch.phase {
                TouchPhase::Started => {
                    if !self.active_touches.contains(&touch.id) {
                        self.active_touches.push(touch.id);
                    }
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    self.active_touches.retain(|&id| id != touch.id);
                }
                TouchPhase::Moved => {}
            },
            WindowEvent::CursorEntered { .. } | WindowEvent::CursorMoved { .. } => {
                self.release_stale_capture();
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
            WindowEvent::KeyboardInput {
                event: key,
                is_synthetic: false,
                ..
            } if key.state == ElementState::Pressed
                && key.logical_key == Key::Named(NamedKey::Tab) =>
            {
                // Masonry intercepts unhandled Tab for focus traversal before
                // emitting UnhandledTextEvent. Keep Tab available for canvas
                // shortcuts when no widget is focused.
                let steal_tab = self
                    .masonry
                    .roots()
                    .any(|root| root.focused_widget().is_none() && app_root_canvas_keys(root));
                if steal_tab {
                    key.logical_key = Key::Named(NamedKey::F24);
                    key.text = None;
                    self.driver.remapped_tab = true;
                }
            }
            _ => {}
        }
        self.masonry
            .handle_window_event(el, id, event, &mut self.driver);
        if self.window_focused
            && sync_hidden_cursor
            && self
                .masonry
                .roots()
                .any(|root| root.cursor_icon().is_none())
        {
            clear_os_cursor();
        }
        self.driver.remapped_tab = false;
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
        let wakeup = self.masonry.next_timer_wakeup();
        el.set_control_flow(wakeup.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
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
