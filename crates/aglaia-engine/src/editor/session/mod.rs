use xilem::kurbo::Point;

use crate::{
    brush::{Brush, Quality, Sample, StrokeFilter, Tip},
    config::{EditorConfig, TOOL_DIAMETER},
    document::{Document, Frame, LayerId, MAX_SIDE, Resolution, WORLD_LIMIT},
};

use super::{Selection, Tool};

mod draft;
mod finish;
mod history;
mod images;
mod layers;
mod liquify;
mod oklab;
#[cfg(test)]
mod packet_tests;
mod paths;
mod picking;
mod prefs;
mod region;
mod stroke;
mod transform;

use draft::ActiveDraft;
pub use finish::{CurveParams, FinishDraft, FinishMode, GradientParams, GradientPreset, HsvParams};
use history::{Change, History};
pub use history::{RecordingState, Replay};
pub use images::RasterJob;
pub use liquify::{
    LIQUIFY_DIAMETER_MAX, LIQUIFY_DIAMETER_MIN, LIQUIFY_STRENGTH_MAX, LIQUIFY_STRENGTH_MIN,
    LiquifyDraft, LiquifyMode, LiquifyScope,
};
pub use prefs::{
    FinishPrefs, LIQUIFY_DEFAULT_DIAMETER, LIQUIFY_DEFAULT_STRENGTH, LiquifyPrefs, ToolPrefs,
    encode_tools_file, restore_tools_file,
};
pub use region::{FillJob, FillMode, FillOptions, FillResult, LassoFillMode, Sampling};
use stroke::{CoveragePool, Stroke};
pub use transform::{FloatingSelection, TransformMode};

pub struct Session {
    ellipse_error_px: f64,
    pub document: Document,
    pub tool: Tool,
    pub fill_sampling: Sampling,
    pub fill_options: FillOptions,
    pub tool_prefs: ToolPrefs,
    pub brush: Brush,
    pub secondary_ink: [u8; 4],
    default_eraser_px: u32,
    pub eraser_override_px: Option<u32>,
    active: LayerId,
    selected_path: Option<usize>,
    stroke: Option<Stroke>,
    coverage_pool: CoveragePool,
    draft: Option<ActiveDraft>,
    filter: StrokeFilter,
    view_scale: f64,
    history: History,
    next_id: u32,
    pub selection: Option<Selection>,
}

impl Session {
    pub fn new(document: Document) -> Self {
        let top = document.layers.last().expect("a document has a layer");
        let active = top.id;
        let tool = if top.image().is_some() {
            Tool::Object
        } else {
            Tool::Brush
        };
        let next_id = document.layers.iter().map(|l| l.id.0).max().unwrap_or(0) + 1;
        Self {
            document,
            active,
            selected_path: None,
            tool,
            fill_sampling: Sampling::Current,
            fill_options: FillOptions::default(),
            tool_prefs: ToolPrefs::default(),
            brush: Brush::default(),
            secondary_ink: [255; 4],
            default_eraser_px: EditorConfig::default().eraser_diameter_px,
            eraser_override_px: None,
            stroke: None,
            coverage_pool: CoveragePool::default(),
            draft: None,
            filter: StrokeFilter::default(),
            view_scale: 1.,
            history: History::default(),
            ellipse_error_px: EditorConfig::default().ellipse_error_px,
            next_id,
            selection: None,
        }
    }

    /// Carry persistent brush, fill, eraser and draft-mode settings onto a new
    /// document or Training sheet without resetting the artist's tool setup.
    pub fn copy_tool_state_from(&mut self, other: &Self) {
        self.brush = other.brush;
        self.secondary_ink = other.secondary_ink;
        self.eraser_override_px = other.eraser_override_px;
        self.fill_sampling = other.fill_sampling;
        self.fill_options = other.fill_options;
        self.tool_prefs = other.tool_prefs;
        if let Some(draft) = &other.draft {
            draft.sync_prefs(&mut self.tool_prefs);
        }
    }

    pub fn configure(&mut self, config: EditorConfig) {
        self.history.configure(config.history);
        self.ellipse_error_px = config.ellipse_error_px;
        self.default_eraser_px = config.eraser_diameter_px;
    }

    pub fn tool_diameter(&self) -> u32 {
        if self.tool == Tool::Eraser {
            self.eraser_override_px.unwrap_or(self.default_eraser_px)
        } else {
            self.brush.diameter
        }
    }

    pub fn set_tool_diameter(&mut self, diameter: u32) {
        let diameter = diameter.clamp(*TOOL_DIAMETER.start(), *TOOL_DIAMETER.end());
        if self.tool == Tool::Eraser {
            // A vector hit deletes the whole path. It has no editable pixel size.
            if !self.current_layer().is_vector() {
                self.eraser_override_px = (diameter != self.default_eraser_px).then_some(diameter);
            }
        } else {
            self.brush.diameter = diameter;
        }
    }

    pub fn step_tool_diameter(&mut self, increase: bool) {
        // Keep fine 2 px steps up to 32 px for lineart, then scale proportionally
        // so large paintbrushes and airbrushes resize responsively with [ / ].
        let current = self.tool_diameter();
        let step: i32 = if increase {
            match current {
                ..=31 => 2,
                32..=71 => 4,
                72..=159 => 8,
                _ => 16,
            }
        } else {
            match current {
                ..=34 => -2,
                35..=76 => -4,
                77..=168 => -8,
                _ => -16,
            }
        };
        self.set_tool_diameter(current.saturating_add_signed(step));
    }

    pub fn default_tool_diameter(&self, recipe: &Brush) -> u32 {
        if self.tool == Tool::Eraser {
            self.default_eraser_px
        } else {
            recipe.diameter
        }
    }

    pub fn active(&self) -> LayerId {
        self.active
    }

    pub fn revision(&self) -> u64 {
        self.history.revision()
    }

    pub fn drawing(&self) -> bool {
        self.stroke.is_some()
    }

    pub fn has_draft(&self) -> bool {
        self.draft.is_some()
    }

    pub fn has_unsaved_draft(&self) -> bool {
        self.draft.as_ref().is_some_and(ActiveDraft::is_modified)
    }

    pub fn cancel_drafts(&mut self) {
        if let Some(draft) = self.draft.take() {
            draft.sync_prefs(&mut self.tool_prefs);
            draft.cancel(&mut self.document, &mut self.active, &mut self.selection);
        }
    }

    pub fn commit_drafts(&mut self) -> Result<(), &'static str> {
        let Some(draft) = self.draft.take() else {
            return Ok(());
        };
        draft.sync_prefs(&mut self.tool_prefs);
        draft.commit(
            &mut self.document,
            &mut self.active,
            &mut self.history,
            &mut self.selection,
        )
    }

    pub fn begin(&mut self, at: Point) -> Result<(), &'static str> {
        self.begin_pressure(at, 1.)
    }

    pub fn begin_pressure(&mut self, at: Point, pressure: f64) -> Result<(), &'static str> {
        self.begin_at_scale(at, pressure, 1.)
    }

    pub fn begin_at_scale(
        &mut self,
        at: Point,
        pressure: f64,
        view_scale: f64,
    ) -> Result<(), &'static str> {
        self.begin_sample(Sample::at(at, pressure), view_scale)
    }

    pub fn begin_sample(&mut self, sample: Sample, view_scale: f64) -> Result<(), &'static str> {
        let at = sample.position;
        if self.drawing() || !self.contains(at) {
            return Ok(());
        }
        if self.has_draft() {
            return Err("Apply or cancel the active adjustment first");
        }
        self.view_scale = view_scale;
        let mut brush = self.brush;
        match self.tool {
            Tool::Picker => {
                self.brush.ink = self
                    .document
                    .sample(at.x.floor() as i32, at.y.floor() as i32);
                self.tool = Tool::Brush;
                return Ok(());
            }
            Tool::Zoom | Tool::Hand | Tool::Rotate | Tool::Select | Tool::Object | Tool::Lasso => {
                return Ok(());
            }
            Tool::Fill => return Ok(()),
            Tool::Line | Tool::Rectangle | Tool::Ellipse => {}
            Tool::Eraser => {
                // Keep pressure, hardness and coverage independent of the paint recipe.
                brush = Brush {
                    diameter: self.tool_diameter(),
                    quality: Quality::Fine,
                    ink: [0; 4],
                    ..Brush::default()
                };
            }
            Tool::Brush => {}
        }
        self.require_editable()?;
        if !self.current_layer().is_raster() {
            return Err("Choose a raster layer to paint pixels");
        }
        if !self.document.is_layer_visible(self.current_layer()) {
            return Err("Show the selected layer before drawing");
        }
        self.filter.reset();
        let pool = std::mem::take(&mut self.coverage_pool);
        self.stroke = Some(
            Stroke::with_pool(
                self.active,
                brush,
                self.document.tile_count(),
                self.selection.clone(),
                pool,
            )
            .with_secondary(self.secondary_ink),
        );
        self.input_sample(sample, false)
    }

    fn contains(&self, p: Point) -> bool {
        self.document.paint_bounds().contains(p)
    }

    pub fn outline_points(
        &self,
        tool: Tool,
        start: Point,
        end: Point,
    ) -> Result<Vec<Point>, &'static str> {
        let bounds = self.document.paint_bounds();
        if !start.is_finite() || !end.is_finite() || !bounds.contains(start) {
            return Err("Start the outline inside the drawing area");
        }
        let end = Point::new(
            end.x.clamp(bounds.x0, bounds.x1 - 0.001),
            end.y.clamp(bounds.y0, bounds.y1 - 0.001),
        );
        tool.outline_points(start, end, self.ellipse_error_px)
    }

    pub fn commit_outline(
        &mut self,
        tool: Tool,
        start: Point,
        end: Point,
    ) -> Result<(), &'static str> {
        if self.has_draft() {
            return Err("Apply or cancel the active adjustment first");
        }
        self.require_editable()?;
        if self.drawing() {
            return Err("Finish the current stroke first");
        }
        if !self.document.is_layer_visible(self.current_layer()) {
            return Err("Show the selected layer before drawing");
        }
        if self.current_layer().image().is_some() {
            return Err("Rasterize the image to paint on it");
        }
        let points = self.outline_points(tool, start, end)?;
        if self.current_layer().is_vector() {
            if self.selection.is_some() {
                return Err("Deselect before drawing a vector path");
            }
            return self.add_path(points);
        }
        let mut brush = self.brush;
        if tool != Tool::Line && brush.tip.directional() {
            // Closed contours need a seamless join, without a pen-up taper.
            brush.tip = Tip::Round;
        }
        let mut stroke = Stroke::new(
            self.active,
            brush,
            self.document.tile_count(),
            self.selection.clone(),
        )
        .with_secondary(self.secondary_ink);
        for position in points {
            let sample = Sample::at(position, 1.);
            if let Err(error) = stroke.paint(&mut self.document, sample) {
                stroke.rollback(&mut self.document, &mut self.active);
                return Err(error);
            }
        }
        if let Some(change) = stroke.finish(&mut self.document) {
            self.history
                .record(tool.outline_label(), change, &self.document);
        }
        Ok(())
    }

    pub fn extend(&mut self, at: Point) -> Result<(), &'static str> {
        self.extend_pressure(at, 1.)
    }

    pub fn extend_pressure(&mut self, at: Point, pressure: f64) -> Result<(), &'static str> {
        self.input(at, pressure, false)
    }

    pub fn input(&mut self, at: Point, pressure: f64, released: bool) -> Result<(), &'static str> {
        self.input_sample(Sample::at(at, pressure), released)
    }

    pub fn input_sample(&mut self, sample: Sample, released: bool) -> Result<(), &'static str> {
        if !self.drawing() {
            return Ok(());
        }
        let sample = self.filter_input(sample, released);
        self.apply_sample(sample, released)
    }

    fn apply_sample(&mut self, sample: Option<Sample>, released: bool) -> Result<(), &'static str> {
        let Some(stroke) = &mut self.stroke else {
            return Ok(());
        };
        let Some(sample) = sample else {
            stroke.disconnect();
            return Ok(());
        };
        if released {
            stroke.prepare_release(sample);
        }
        if let Err(e) = stroke.paint(&mut self.document, sample) {
            self.cancel();
            return Err(e);
        }
        Ok(())
    }

    fn filter_input(&mut self, mut sample: Sample, released: bool) -> Option<Sample> {
        if !self.contains(sample.position) {
            self.filter.reset();
            return None;
        }
        // Normalize screen velocity when zoomed in so zooming in to ink details
        // never makes velocity-tapered brushes shrink.
        if self.view_scale > 1. {
            sample.velocity /= self.view_scale;
        }
        if self.tool == Tool::Brush && self.brush.smoothing > 0 {
            if released {
                if let Some(last) = self.filter.last() {
                    if sample.pressure <= 0.05 {
                        // Stylus lifted cleanly: end smoothly where the stabilized
                        // tip rests instead of snapping a blunt tail to raw release.
                        return Some(Sample {
                            pressure: sample.pressure,
                            ..last
                        });
                    }
                    // Mouse / firm release: pull smoothly toward the release point
                    // without a sudden straight-line jump.
                    sample = self
                        .filter
                        .push(sample, self.brush.smoothing / 2, self.view_scale);
                }
            } else {
                sample = self
                    .filter
                    .push(sample, self.brush.smoothing, self.view_scale);
            }
        }
        Some(sample)
    }

    /// Process each sample in order. The last point is visible before the next event.
    pub fn input_packet(
        &mut self,
        samples: impl Iterator<Item = Sample>,
    ) -> Result<(), &'static str> {
        for sample in samples {
            let filtered = self.filter_input(sample, false);
            self.apply_sample(filtered, false)?;
        }
        Ok(())
    }

    /// Keep pixels on the disposable pressure pad without retaining undo tiles.
    pub fn finish_sample(&mut self) {
        if let Some(stroke) = self.stroke.take() {
            stroke.finish_with_pool(&mut self.document, &mut self.coverage_pool);
        }
    }

    pub fn finish(&mut self) {
        if let Some(stroke) = self.stroke.take()
            && let Some(change) =
                stroke.finish_with_pool(&mut self.document, &mut self.coverage_pool)
        {
            let label = match self.tool {
                Tool::Line | Tool::Rectangle | Tool::Ellipse => self.tool.outline_label(),
                Tool::Eraser => "Erase",
                _ => "Stroke",
            };
            self.history.record(label, change, &self.document);
        }
    }

    pub fn cancel(&mut self) {
        if let Some(stroke) = self.stroke.take() {
            stroke.rollback_with_pool(
                &mut self.document,
                &mut self.active,
                &mut self.coverage_pool,
            );
        }
    }

    pub fn past(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.history.past()
    }

    pub fn future(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.history.future()
    }

    pub fn can_undo(&self) -> bool {
        if let Some(draft) = &self.draft {
            draft.can_undo()
        } else {
            self.history.past().len() > 0
        }
    }

    pub fn can_redo(&self) -> bool {
        if let Some(draft) = &self.draft {
            draft.can_redo()
        } else {
            self.history.future().len() > 0
        }
    }

    pub fn undo(&mut self) {
        if let Some(mut draft) = self.draft.take() {
            draft.undo(&mut self.document);
            draft.sync_prefs(&mut self.tool_prefs);
            self.draft = Some(draft);
            return;
        }
        if !self.drawing() {
            self.selected_path = None;
            self.history
                .undo(&mut self.document, &mut self.active, &mut self.selection)
        }
    }

    pub fn redo(&mut self) {
        if let Some(mut draft) = self.draft.take() {
            draft.redo(&mut self.document);
            draft.sync_prefs(&mut self.tool_prefs);
            self.draft = Some(draft);
            return;
        }
        if !self.drawing() {
            self.selected_path = None;
            self.history
                .redo(&mut self.document, &mut self.active, &mut self.selection)
        }
    }

    /// Replace the active selection and record a non-dirty history entry so
    /// undo/redo steps through selection changes without prompting to save.
    pub fn set_selection(&mut self, label: &'static str, next: Option<Selection>) {
        if self.selection.is_none() && next.is_none() {
            return;
        }
        let prev = std::mem::replace(&mut self.selection, next);
        self.history
            .record(label, Change::Selection(prev), &self.document);
    }

    pub fn select(&mut self, id: LayerId) {
        if self.draft.is_some() {
            let _ = self.commit_drafts();
        }
        if !self.drawing() && self.document.layer(id).is_some() {
            self.selected_path = None;
            self.active = id;
            if self.current_layer().image().is_some() {
                self.tool = Tool::Object;
            }
        }
    }

    fn index(&self) -> usize {
        self.document
            .layers
            .iter()
            .position(|l| l.id == self.active)
            .expect("active layer exists")
    }

    fn apply(&mut self, label: &'static str, mut change: Change) {
        if self.drawing() {
            return;
        }
        let active = self.active;
        change.exchange(&mut self.document, &mut self.active);
        if active != self.active {
            self.selected_path = None
        }
        self.history.record(label, change, &self.document);
    }

    pub fn resize(&mut self, frame: Frame, width: u32, height: u32) -> Result<(), &'static str> {
        self.resize_with_resolution(frame, width, height, self.document.resolution)
    }

    pub fn resize_with_resolution(
        &mut self,
        frame: Frame,
        width: u32,
        height: u32,
        resolution: Resolution,
    ) -> Result<(), &'static str> {
        if !(1..=MAX_SIDE).contains(&width)
            || !(1..=MAX_SIDE).contains(&height)
            || frame.x.unsigned_abs() > (WORLD_LIMIT as u32 - MAX_SIDE)
            || frame.y.unsigned_abs() > (WORLD_LIMIT as u32 - MAX_SIDE)
        {
            return Err("Use 1–8192 pixels and a frame within the drawing area");
        }
        let frame_changed = (frame, width, height)
            != (
                self.document.frame,
                self.document.width,
                self.document.height,
            );
        if frame_changed || resolution != self.document.resolution {
            self.commit_drafts()?;
            if frame_changed {
                self.set_selection("Deselect", None);
            }
            self.apply(
                "Canvas size",
                Change::Frame(frame, width, height, resolution),
            );
        }
        Ok(())
    }

    pub fn snapshot(&mut self) -> Document {
        if self.draft.is_some() {
            let _ = self.commit_drafts();
        }
        self.history.seal();
        self.document.clone()
    }
}

#[cfg(test)]
#[test]
fn wide_eraser_has_a_smooth_symmetric_edge_across_tiles() {
    let mut session = Session::new(Document::new("Edge".into(), 320, 256).unwrap());
    let line = |session: &mut Session, y| {
        session.begin((32.5, y).into()).unwrap();
        session.extend((288.5, y).into()).unwrap();
        session.finish();
    };
    session.brush.diameter = 48;
    line(&mut session, 64.5);
    line(&mut session, 192.5);
    session.tool = Tool::Eraser;
    session.set_tool_diameter(128);
    line(&mut session, 128.5);
    let alpha = |x, y| session.current_layer().pixel(x, y).unwrap_or_default()[3];
    for x in 33..288 {
        // Pixel centers on the radius should lose half their coverage,
        // within 0.16 px of scalloping at the maximum dab spacing.
        assert!(
            (126..=169).contains(&alpha(x, 64)),
            "column {x}, alpha {}",
            alpha(x, 64)
        );
        assert_eq!(alpha(x, 64), alpha(x, 192));
        assert_eq!(alpha(x, 65), 0);
        assert_eq!(alpha(x, 63), 255);
    }
    session.undo();
    assert_eq!(
        session.current_layer().pixel(128, 64),
        Some(session.brush.ink)
    );
}

#[cfg(test)]
mod outline_tests {
    use xilem::kurbo::Rect;

    use crate::document::Blend;

    use super::*;

    #[test]
    fn rectangle_is_hollow_clipped_and_undoable() {
        let mut session = Session::new(Document::new("Study".into(), 50, 50).unwrap());
        session.brush.diameter = 3;
        session.selection = Some(Rect::new(0., 0., 20., 50.).into());
        session
            .commit_outline(Tool::Rectangle, (7.5, 10.5).into(), (35.5, 32.5).into())
            .unwrap();
        assert_eq!(session.past().collect::<Vec<_>>(), ["Rectangle"]);
        assert_eq!(
            session.current_layer().pixel(10, 10),
            Some(session.brush.ink)
        );
        assert_eq!(session.current_layer().pixel(10, 20), Some([0; 4]));
        assert_eq!(session.current_layer().pixel(28, 10), Some([0; 4]));
        session.undo();
        assert_eq!(session.document.tile_count(), 0);
    }

    #[test]
    fn ellipse_commits_one_closed_vector_path_and_rejects_invalid_geometry() {
        let mut session = Session::new(Document::new("Study".into(), 90, 70).unwrap());
        session.create_layer(true, Blend::Normal).unwrap();
        let start = (10., 20.).into();
        let end = (75., 60.).into();
        let points = session.outline_points(Tool::Ellipse, start, end).unwrap();
        assert_eq!(points.first(), points.last());
        assert!(points.len() > 12);
        assert!(session.commit_outline(Tool::Ellipse, start, start).is_err());
        session.document.frame.infinite = true;
        assert!(
            session
                .commit_outline(Tool::Ellipse, start, (40_000., 60.).into())
                .is_err()
        );
        session.commit_outline(Tool::Ellipse, start, end).unwrap();
        assert_eq!(session.current_layer().paths()[0].points, points);
        session.undo();
        assert!(session.current_layer().paths().is_empty());
    }

    #[test]
    fn g_pen_does_not_bulge_on_stop_or_shrink_when_zoomed_in() {
        use crate::brush::{Shelf, Stylus};

        let shelf = Shelf::default();
        let g_pen = shelf
            .entries()
            .iter()
            .find(|r| r.name == "G-Pen")
            .expect("G-Pen preset")
            .brush;
        assert_eq!(g_pen.velocity_taper, 0);

        let measure_width = |zoom: f64, brush: Brush| {
            let mut s = Session::new(Document::new("Zoom".into(), 200, 100).unwrap());
            s.brush = brush;
            s.begin_sample(
                Sample::with_stylus(
                    Point::new(20., 50.),
                    0.75,
                    Stylus {
                        velocity: 1.5 * zoom,
                        ..Stylus::default()
                    },
                ),
                zoom,
            )
            .unwrap();
            for i in 1..=20 {
                let speed = if i >= 16 { 0.0 } else { 1.5 * zoom };
                s.input_sample(
                    Sample::with_stylus(
                        Point::new(20. + f64::from(i) * 6., 50.),
                        0.75,
                        Stylus {
                            velocity: speed,
                            ..Stylus::default()
                        },
                    ),
                    false,
                )
                .unwrap();
            }
            s.finish();
            let col = |x: i32| {
                (0..100)
                    .filter(|&y| s.current_layer().pixel(x, y).is_some_and(|p| p[3] > 128))
                    .count()
            };
            (col(70), col(130))
        };

        // G-Pen stays identical when moving vs stopping and at 1x vs 4x zoom.
        let (move_1x, stop_1x) = measure_width(1., g_pen);
        let (move_4x, stop_4x) = measure_width(4., g_pen);
        assert_eq!(move_1x, stop_1x);
        assert_eq!(move_1x, move_4x);
        assert_eq!(stop_1x, stop_4x);

        // Velocity-tapered brushes normalize screen velocity at high zoom so
        // zooming in 4x does not shrink them relative to 1x zoom.
        let tapered = Brush {
            diameter: 24,
            velocity_taper: 80,
            smoothing: 0,
            ..g_pen
        };
        let (taper_1x, _) = measure_width(1., tapered);
        let (taper_4x, _) = measure_width(4., tapered);
        assert_eq!(taper_1x, taper_4x);
    }
}
