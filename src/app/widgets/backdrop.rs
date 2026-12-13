//! A modal keeps its originating page mounted. Disable the entire background
//! subtree while covered so keyboard focus cannot activate a hidden control.

use xilem::{
    Pod, ViewCtx, WidgetView,
    core::{MessageCtx, MessageResult, Mut, View, ViewMarker},
};

use crate::app::App;

pub struct Backdrop<V> {
    pub page: V,
    pub covered: bool,
}

impl<V> ViewMarker for Backdrop<V> {}

impl<V: WidgetView<App>> View<App, (), ViewCtx> for Backdrop<V> {
    type Element = Pod<V::Widget>;
    type ViewState = V::ViewState;

    fn build(&self, ctx: &mut ViewCtx, app: &mut App) -> (Self::Element, Self::ViewState) {
        let (mut page, state) = self.page.build(ctx, app);
        page.new_widget.options.disabled = self.covered;
        (page, state)
    }

    fn rebuild(
        &self,
        prev: &Self,
        state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut page: Mut<'_, Self::Element>,
        app: &mut App,
    ) {
        if self.covered != prev.covered {
            page.ctx.set_disabled(self.covered);
        }
        self.page.rebuild(&prev.page, state, ctx, page, app);
    }

    fn teardown(
        &self,
        state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        page: Mut<'_, Self::Element>,
    ) {
        self.page.teardown(state, ctx, page);
    }

    fn message(
        &self,
        state: &mut Self::ViewState,
        msg: &mut MessageCtx,
        page: Mut<'_, Self::Element>,
        app: &mut App,
    ) -> MessageResult<()> {
        self.page.message(state, msg, page, app)
    }
}
