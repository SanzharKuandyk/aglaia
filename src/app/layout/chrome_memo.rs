//! Freeze workspace chrome subtrees when `key` is unchanged so live canvas
//! strokes only rebuild and repaint the drawing surface.

use xilem::{
    Pod, ViewCtx, WidgetView,
    core::{MessageCtx, MessageResult, Mut, View, ViewMarker},
};

use super::{App, palette};

pub(super) struct ChromeMemo<K, F> {
    key: K,
    build: F,
}

pub(super) struct ChromeMemoState<K, V: WidgetView<App>> {
    key: K,
    view: V,
    child: V::ViewState,
    dirty: bool,
}

pub(super) fn chrome_memo<K, F, V>(key: K, build: F) -> ChromeMemo<K, F>
where
    K: Copy + PartialEq + Send + Sync + 'static,
    F: Fn(&App) -> V + Send + Sync + 'static,
    V: WidgetView<App>,
{
    ChromeMemo { key, build }
}

impl<K, F> ViewMarker for ChromeMemo<K, F> {}

impl<K, F, V> View<App, (), ViewCtx> for ChromeMemo<K, F>
where
    K: Copy + PartialEq + Send + Sync + 'static,
    F: Fn(&App) -> V + Send + Sync + 'static,
    V: WidgetView<App>,
{
    type Element = Pod<V::Widget>;
    type ViewState = ChromeMemoState<K, V>;

    fn build(&self, ctx: &mut ViewCtx, app: &mut App) -> (Self::Element, Self::ViewState) {
        let view = palette::build(app.display.current.scheme, || (self.build)(app));
        let (element, child) = view.build(ctx, app);
        (
            element,
            ChromeMemoState {
                key: self.key,
                view,
                child,
                dirty: false,
            },
        )
    }

    fn rebuild(
        &self,
        _prev: &Self,
        state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        element: Mut<'_, Self::Element>,
        app: &mut App,
    ) {
        if self.key == state.key {
            if std::mem::take(&mut state.dirty) {
                palette::build(app.display.current.scheme, || {
                    state
                        .view
                        .rebuild(&state.view, &mut state.child, ctx, element, app);
                });
            }
            return;
        }
        state.dirty = false;
        let next = palette::build(app.display.current.scheme, || (self.build)(app));
        next.rebuild(&state.view, &mut state.child, ctx, element, app);
        state.view = next;
        state.key = self.key;
    }

    fn teardown(
        &self,
        state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        element: Mut<'_, Self::Element>,
    ) {
        state.view.teardown(&mut state.child, ctx, element);
    }

    fn message(
        &self,
        state: &mut Self::ViewState,
        msg: &mut MessageCtx,
        element: Mut<'_, Self::Element>,
        app: &mut App,
    ) -> MessageResult<()> {
        let result = state.view.message(&mut state.child, msg, element, app);
        if matches!(result, MessageResult::RequestRebuild) {
            state.dirty = true;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use xilem::kurbo::{Point, Size};

    use crate::app::{App, widgets::PointerAreaAction};

    #[test]
    fn live_stroke_motion_freezes_chrome_epoch_until_release() {
        let mut app = App::new();
        app.editor.canvas.resize(Size::new(800., 600.));
        let start = Point::new(400., 300.);

        // Initial run advances chrome_epoch once.
        let _ = App::run(&mut app).next();
        let idle_epoch = app.chrome_epoch();

        // Pen-down changes busy/locked state, so chrome must rebuild.
        app.pointer(PointerAreaAction::Pressed {
            point: start,
            pressure: 1.,
        });
        let _ = App::run(&mut app).next();
        let drawing_epoch = app.chrome_epoch();
        assert_ne!(drawing_epoch, idle_epoch);

        // Consecutive live stroke motion packets must keep chrome frozen.
        for step in 1..=5 {
            assert!(
                app.paint_motion(&[PointerAreaAction::Moved {
                    point: start + (f64::from(step) * 12., 0.),
                    pressure: 0.8,
                }
                .into()])
            );
            let _ = App::run(&mut app).next();
            assert_eq!(app.chrome_epoch(), drawing_epoch);
        }

        // If another state change happens in the same tick as paint_motion, chrome still rebuilds.
        app.mark_chrome_dirty();
        assert!(
            app.paint_motion(&[PointerAreaAction::Moved {
                point: start + (72., 0.),
                pressure: 0.8,
            }
            .into()])
        );
        let _ = App::run(&mut app).next();
        let dirty_epoch = app.chrome_epoch();
        assert_ne!(dirty_epoch, drawing_epoch);

        // Pen-up finishes the stroke and refreshes undo/thumbnail chrome.
        app.pointer(PointerAreaAction::Released {
            point: start + (80., 0.),
            pressure: 0.,
        });
        let _ = App::run(&mut app).next();
        assert_ne!(app.chrome_epoch(), dirty_epoch);
    }
}
