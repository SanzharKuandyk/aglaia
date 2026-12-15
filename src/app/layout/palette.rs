//! Resolve theme colors while constructing a view tree. Views own the resolved
//! colors so a later paint or a second window never depends on the active scope.
use std::cell::Cell;

use xilem::Color;

use crate::app::preferences::{Palette, Scheme};

thread_local! {
    static CURRENT: Cell<Palette> = const { Cell::new(Scheme::Slate.palette()) };
}

pub(super) fn build<T>(scheme: Scheme, view: impl FnOnce() -> T) -> T {
    struct Restore(Palette);

    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.set(self.0);
        }
    }

    let _restore = Restore(CURRENT.replace(scheme.palette()));
    view()
}

pub(in crate::app) fn recessed_bg() -> Color {
    CURRENT.get().recessed
}

pub(in crate::app) fn base_bg() -> Color {
    CURRENT.get().base
}

pub(in crate::app) fn accent() -> Color {
    CURRENT.get().accent
}

pub(in crate::app) fn panel_bg() -> Color {
    CURRENT.get().panel
}

pub(in crate::app) fn floating_bg() -> Color {
    CURRENT.get().panel.with_alpha(0.92)
}

pub(in crate::app) fn bar_bg() -> Color {
    CURRENT.get().bar
}

pub(in crate::app) fn raised_bg() -> Color {
    CURRENT.get().raised
}

pub(in crate::app) fn hairline() -> Color {
    CURRENT.get().hairline
}

pub(in crate::app) fn selected_bg() -> Color {
    CURRENT.get().selected
}
