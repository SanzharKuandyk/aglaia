//! Procedural self-evaluated training exercises.
//!
//! A practice sheet owns its own isolated `EditorScreen`, sparse-tile `Document`,
//! camera and undo stack. Outside Training (`App::practice == None`) it retains
//! zero bytes. Exiting Training drops the sheet immediately; `Continue on Canvas`
//! moves ownership into `App::editor` with zero pixel copying.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::Instant,
};

use jiff::ZonedDateTime;
use uuid::Uuid;
use xilem::{
    Color,
    kurbo::{Affine, Rect},
    masonry::imaging::{
        Painter,
        record::{Scene, replay_transformed},
    },
};

use crate::{
    app::preferences::Palette,
    document::{Document, MAX_USED_COLORS},
    text::training as copy,
    workspace::{
        MAX_SESSION_THUMBS, RoundMeta, SessionThumb, TrainingSessionRecord, capture_session_thumb,
    },
};

use super::{
    App, Command, Document as AppDoc, EditorScreen, Intent, Location, Overlay, Page, Request,
    SaveMode,
};

pub(crate) mod drills;
pub(crate) mod math3d;
pub(crate) mod session;

pub(crate) use drills::{DrillCategory, DrillColors, DrillKind, DrillState, PaintCtx};
pub(crate) use session::{
    CompareMode, CompareOptions, DRAW_PRESETS_SECS, DrillMode, DrillPhase, DrillSession,
    RefPlacement, RoundAdvance, SPRINT_PRESETS, fresh_seed,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HubTab {
    #[default]
    Drills,
    Sessions,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SidebarTab {
    #[default]
    Drill,
    Session,
}

/// Self-contained owner for all Training Hub & active drill state so `App`
/// stays a thin coordinator instead of accumulating flat `training_*` fields.
#[derive(Default)]
pub(crate) struct TrainingState {
    pub practice: Option<Practice>,
    pub sheet_generation: u64,
    pub category: Option<DrillCategory>,
    pub hub_tab: HubTab,
    /// Metadata-only list of saved training sessions (zero decoded pixels).
    pub sessions: Vec<TrainingSessionRecord>,
    /// Lazy-loaded thumbnails present strictly while viewing `HubTab::Sessions`.
    pub session_thumbs: HashMap<String, BTreeMap<usize, SessionThumb>>,
    pub thumbs_requested: bool,
    pub deleting_id: Option<String>,
}

impl TrainingState {
    pub(crate) fn release_thumbs(&mut self) {
        self.session_thumbs.clear();
        self.session_thumbs.shrink_to_fit();
        self.thumbs_requested = false;
        self.deleting_id = None;
    }

    pub(crate) fn pending_thumb_ids(&mut self) -> Option<Vec<String>> {
        if self.thumbs_requested {
            return None;
        }
        let ids: Vec<String> = self
            .sessions
            .iter()
            .filter(|r| {
                r.entries.iter().any(|e| e.has_thumb) && !self.session_thumbs.contains_key(&r.id)
            })
            .map(|r| r.id.clone())
            .collect();
        self.thumbs_requested = true;
        (!ids.is_empty()).then_some(ids)
    }

    pub(crate) fn remove_session(&mut self, id: &str) {
        self.sessions.retain(|s| s.id != id);
        self.session_thumbs.remove(id);
        if self.deleting_id.as_deref() == Some(id) {
            self.deleting_id = None;
        }
    }
}

pub(crate) const TIMER_TICK_MS: u32 = 250;
const PRACTICE_WIDTH: u32 = 1600;
const PRACTICE_HEIGHT: u32 = 1136;

#[derive(Clone, Debug)]
pub(crate) struct RoundRecord {
    pub seed: u64,
    pub thumb: Option<SessionThumb>,
}

pub(crate) struct Practice {
    pub drill: Arc<DrillState>,
    pub session: DrillSession,
    pub editor: EditorScreen,
    pub value_check: bool,
    pub sidebar_open: bool,
    pub sidebar_tab: SidebarTab,
    pub marks: u32,
    pub name: String,
    pub saved: Option<u64>,
    pub overlay_epoch: u64,
    pub seed_counter: u64,
    pub sheet_dark_pct: Option<u8>,
    pub started_at: Instant,
    pub rounds: Vec<RoundRecord>,
    pub saved_session_id: Option<String>,
}

impl Practice {
    pub(crate) fn new(kind: DrillKind) -> Self {
        let salt = kind.spec().id.bytes().fold(0x9E37_79B9_u64, |acc, b| {
            acc.wrapping_mul(31).wrapping_add(u64::from(b))
        });
        Self::with_seed(kind, fresh_seed(salt))
    }

    pub(crate) fn with_seed(kind: DrillKind, seed: u64) -> Self {
        let spec = kind.spec();
        let doc = Document::new(spec.title.into(), PRACTICE_WIDTH, PRACTICE_HEIGHT)
            .expect("practice preset");
        let mut editor = EditorScreen::new(doc);
        let session = DrillSession::new(
            seed,
            spec.default_mode,
            spec.default_placement,
            spec.default_draw_secs,
            spec.default_sprint,
        );
        let drill = Arc::new(DrillState::new(kind, seed));
        if let Some(swatches) = drill.palette()
            && let Some(&first) = swatches.first()
        {
            editor.session.brush.ink = first;
        }
        Self {
            drill,
            session,
            editor,
            value_check: false,
            sidebar_open: true,
            sidebar_tab: SidebarTab::Drill,
            marks: 0,
            name: spec.title.into(),
            saved: None,
            overlay_epoch: 1,
            seed_counter: 1,
            sheet_dark_pct: None,
            started_at: Instant::now(),
            rounds: vec![RoundRecord { seed, thumb: None }],
            saved_session_id: None,
        }
    }

    pub(crate) fn kind(&self) -> DrillKind {
        self.drill.kind()
    }

    pub(crate) fn spec(&self) -> drills::DrillSpec {
        self.kind().spec()
    }

    pub(crate) fn unsaved(&self) -> bool {
        self.marks > 0 && self.saved != Some(self.editor.session.revision())
    }

    pub(crate) fn bump_overlay(&mut self) {
        self.overlay_epoch = self.overlay_epoch.wrapping_add(1);
    }

    pub(crate) fn edit_drill(&mut self, edit: impl FnOnce(&mut DrillState)) {
        let state = Arc::make_mut(&mut self.drill);
        edit(state);
        state.regenerate(self.session.seed);
        if let Some(swatches) = self.drill.palette()
            && !swatches.contains(&self.editor.session.brush.ink)
            && let Some(&first) = swatches.first()
        {
            self.editor.session.brush.ink = first;
        }
        self.sheet_dark_pct = None;
        self.bump_overlay();
    }

    pub(crate) fn reset_sheet(&mut self) {
        let size = self.editor.canvas.viewport.view_rect().size();
        let doc = Document::new(self.spec().title.into(), PRACTICE_WIDTH, PRACTICE_HEIGHT)
            .expect("practice preset");
        let mut editor = EditorScreen::new(doc);
        editor.session.copy_tool_state_from(&self.editor.session);
        editor.canvas.resize(size);
        self.editor = editor;
        self.saved = None;
        self.sheet_dark_pct = None;
    }

    /// Cheap snapshot (`Arc` refcount bump) for `CanvasView` document-space painting.
    pub(crate) fn canvas_overlay(&self) -> Option<PracticeOverlay> {
        let show_solve_prompt =
            self.session.mode == DrillMode::Solve && !self.session.show_solution();
        let show_on_canvas_ref = self.session.placement == RefPlacement::OnCanvas
            && self.session.mode != DrillMode::Solve
            && self.session.show_reference()
            && !self.session.show_solution();
        let show_ghost_solution =
            self.session.show_solution() && self.session.compare.mode == CompareMode::GhostOverlay;
        // Draw active perspective/construction guides directly on the canvas so
        // Horizon & VPs aid actual drawing instead of living only in a tiny ref box.
        let show_canvas_guides =
            !show_ghost_solution && !show_on_canvas_ref && self.drill.has_canvas_guides();

        if !show_solve_prompt && !show_on_canvas_ref && !show_ghost_solution && !show_canvas_guides
        {
            return None;
        }
        Some(PracticeOverlay {
            drill: Arc::clone(&self.drill),
            show_canvas_guides,
            show_solve_prompt,
            show_on_canvas_ref,
            show_ghost_solution,
            compare: self.session.compare,
        })
    }

    pub(crate) fn capture_current_round_thumb(&mut self) {
        if self.editor.session.document.tile_count() == 0 && self.marks == 0 {
            return;
        }
        let round_idx = usize::from(self.session.round).saturating_sub(1);
        let Some(slot) = self.rounds.get_mut(round_idx) else {
            return;
        };
        slot.thumb = Some(capture_session_thumb(&self.editor.session.document));
    }

    pub(crate) fn session_saved(&self) -> bool {
        self.saved_session_id.is_some()
    }

    pub(crate) fn refresh_value_ratio(&mut self) {
        if self.kind() != DrillKind::Values || !self.session.show_solution() {
            self.sheet_dark_pct = None;
            return;
        }
        self.sheet_dark_pct = Some(measure_dark_pct(&self.editor.session.document));
    }
}

/// Lightweight document-space overlay painted inside `CanvasView` using
/// `replay_transformed` so pan, zoom, rotation and mirror stay locked to strokes.
#[derive(Clone)]
pub(crate) struct PracticeOverlay {
    drill: Arc<DrillState>,
    show_canvas_guides: bool,
    show_solve_prompt: bool,
    show_on_canvas_ref: bool,
    show_ghost_solution: bool,
    compare: CompareOptions,
}

impl PracticeOverlay {
    pub(crate) fn paint(
        &self,
        painter: &mut Painter<'_, Scene>,
        page: Rect,
        transform: Affine,
        zoom: f64,
        palette: Palette,
    ) {
        let mut local = Scene::new();
        {
            let mut p = Painter::new(&mut local);
            let ctx = PaintCtx {
                rect: page,
                stroke_width: (1.5 / zoom.max(0.05)).clamp(0.4, 3.2),
                colors: DrillColors {
                    fg: Color::from_rgb8(241, 244, 246),
                    accent: palette.accent,
                    surface: Color::WHITE,
                    hairline: palette.hairline,
                },
                on_paper: true,
            };
            if self.show_canvas_guides {
                self.drill.paint_canvas_guides(&mut p, ctx);
            }
            if self.show_solve_prompt {
                self.drill.paint_solve_prompt(&mut p, ctx);
            } else if self.show_on_canvas_ref {
                self.drill.paint_reference(&mut p, ctx, 0.42);
            }
            if self.show_ghost_solution {
                self.drill.paint_solution(&mut p, ctx, self.compare);
            }
        }
        painter.push_fill_clip_transformed(page, transform);
        replay_transformed(&local, painter.sink_mut(), transform);
        painter.pop_clip();
    }
}

/// Estimate percentage of dark painted pixels inside the Values drill's
/// centered square frame. Computed only on explicit `Compare`, never per stroke.
fn measure_dark_pct(doc: &Document) -> u8 {
    let frame = drills::values::inner_frame(doc.frame_rect());
    let x0 = frame.x0.floor().max(f64::from(doc.frame.x)) as i32;
    let y0 = frame.y0.floor().max(f64::from(doc.frame.y)) as i32;
    let x1 = frame
        .x1
        .ceil()
        .min(f64::from(doc.frame.x) + f64::from(doc.width)) as i32;
    let y1 = frame
        .y1
        .ceil()
        .min(f64::from(doc.frame.y) + f64::from(doc.height)) as i32;
    if x1 <= x0 || y1 <= y0 {
        return 0;
    }
    let mut dark = 0u64;
    let mut sampled = 0u64;
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let [r, g, b, _] = doc.sample(x, y);
            if luminance(r, g, b) < 92 {
                dark += 1;
            }
            sampled += 1;
            x += 2;
        }
        y += 2;
    }
    if sampled == 0 {
        return 0;
    }
    ((dark * 100 + sampled / 2) / sampled).min(100) as u8
}

fn luminance(r: u8, g: u8, b: u8) -> u16 {
    (u16::from(r) * 77 + u16::from(g) * 150 + u16::from(b) * 29) >> 8
}

impl App {
    pub(super) fn is_practicing(&self) -> bool {
        self.page == Page::Training && self.training.practice.is_some()
    }

    pub(super) fn is_drawing_surface(&self) -> bool {
        self.page == Page::Canvas || self.is_practicing()
    }

    pub(super) fn active_editor(&self) -> &EditorScreen {
        if self.page == Page::Training
            && let Some(sheet) = &self.training.practice
        {
            return &sheet.editor;
        }
        &self.editor
    }

    pub(super) fn active_value_check(&self) -> bool {
        if self.page == Page::Training
            && let Some(sheet) = &self.training.practice
        {
            return sheet.value_check;
        }
        self.layer_ui.value_check
    }

    pub(super) fn drawing_editor(&mut self) -> &mut EditorScreen {
        if self.page == Page::Training
            && let Some(sheet) = &mut self.training.practice
        {
            return &mut sheet.editor;
        }
        &mut self.editor
    }

    pub(crate) fn start_drill(&mut self, kind: DrillKind) {
        if self.training.practice.is_some() {
            return;
        }
        self.start_practice_instance(Practice::new(kind));
    }

    pub(crate) fn start_drill_with_seed(&mut self, kind: DrillKind, seed: u64) {
        if self.training.practice.is_some() {
            return;
        }
        self.start_practice_instance(Practice::with_seed(kind, seed));
    }

    pub(crate) fn release_training_thumbs(&mut self) {
        self.training.release_thumbs();
    }

    pub(crate) fn request_training_thumbs(&mut self) {
        if let Some(ids) = self.training.pending_thumb_ids()
            && let Some(jobs) = &self.io.jobs
        {
            let _ = jobs.send(Request::LoadTrainingSessionThumbs(ids));
        }
    }

    fn start_practice_instance(&mut self, mut practice: Practice) {
        self.training.release_thumbs();
        // Start with the artist's actual editor tools & sizes so Training feels
        // identical to the main canvas; keep the drill's locked swatch ink if any.
        practice
            .editor
            .session
            .copy_tool_state_from(&self.editor.session);
        if let Some(swatches) = practice.drill.palette()
            && let Some(&first) = swatches.first()
        {
            practice.editor.session.brush.ink = first;
        }
        practice.editor.session.secondary_ink = self.color.secondary;
        practice.editor.session.configure(self.config);
        let size = self
            .training
            .practice
            .as_ref()
            .map(|p| p.editor.canvas.viewport.view_rect().size())
            .filter(|s| s.width > 0. && s.height > 0.)
            .unwrap_or_else(|| self.editor.canvas.viewport.view_rect().size());
        if size.width > 0. && size.height > 0. {
            practice.editor.canvas.resize(size);
        }
        self.training.sheet_generation = self.training.sheet_generation.wrapping_add(1);
        self.training.practice = Some(practice);
        self.notice.clear();
        self.mark_chrome_dirty();
    }

    pub(crate) fn restart_sprint(&mut self) {
        let Some(prev) = self.training.practice.as_ref() else {
            return;
        };
        let kind = prev.kind();
        let mode = prev.session.mode;
        let study_secs = prev.session.study_secs;
        let draw_secs = prev.session.draw_secs;
        let sprint_total = prev.session.sprint_total;
        let placement = prev.session.placement;
        let preferred_compare = prev.session.preferred_compare;
        let compare_opacity = prev.session.compare.opacity;
        let compare_construction = prev.session.compare.show_construction;
        let value_check = prev.value_check;
        let sidebar_open = prev.sidebar_open;
        let sidebar_tab = prev.sidebar_tab;
        let mut drill = prev.drill.as_ref().clone();
        let mut next = Practice::new(kind);
        // Preserve the user's chosen drill-specific settings on the fresh seed,
        // while always starting round 1 cleanly with Compare hidden and the fresh timer.
        drill.regenerate(next.session.seed);
        next.drill = Arc::new(drill);
        next.session.mode = mode;
        next.session.study_secs = study_secs;
        next.session.draw_secs = draw_secs;
        next.session.sprint_total = sprint_total;
        next.session.placement = placement;
        next.session.preferred_compare = preferred_compare;
        next.session.compare = CompareOptions {
            mode: CompareMode::Hidden,
            opacity: compare_opacity,
            show_construction: compare_construction,
        };
        next.session.reset_timer();
        next.value_check = value_check;
        next.sidebar_open = sidebar_open;
        next.sidebar_tab = sidebar_tab;
        next.editor
            .session
            .copy_tool_state_from(&prev.editor.session);
        next.editor.session.configure(self.config);
        let size = prev.editor.canvas.viewport.view_rect().size();
        if size.width > 0. && size.height > 0. {
            next.editor.canvas.resize(size);
        }
        self.training.sheet_generation = self.training.sheet_generation.wrapping_add(1);
        self.training.practice = Some(next);
        self.overlay = Overlay::None;
        self.notice.clear();
        self.mark_chrome_dirty();
    }

    pub(crate) fn save_training_session(&mut self) {
        let Some(p) = &mut self.training.practice else {
            return;
        };
        if p.saved_session_id.is_some() {
            return;
        }
        p.capture_current_round_thumb();
        let rounds = p.session.completed_rounds.max(p.session.round);
        let mode = match p.session.mode {
            DrillMode::Copy => "copy",
            DrillMode::Flash => "memory",
            DrillMode::Solve => "solve",
        };
        let mut entries = Vec::new();
        let mut thumbs_to_write = Vec::new();
        for (idx, r) in p.rounds.iter().take(MAX_SESSION_THUMBS).enumerate() {
            let has_thumb = r.thumb.is_some();
            entries.push(RoundMeta {
                seed: r.seed,
                has_thumb,
            });
            if let Some(t) = &r.thumb {
                thumbs_to_write.push((idx, t.clone()));
            }
        }
        let id = Uuid::new_v4().to_string();
        let record = TrainingSessionRecord {
            id: id.clone(),
            date: ZonedDateTime::now().date().to_string(),
            drill_id: p.spec().id.to_owned(),
            mode: mode.to_owned(),
            rounds,
            marks: p.marks,
            duration_secs: p.started_at.elapsed().as_secs().min(u64::from(u32::MAX)) as u32,
            entries,
        };
        p.saved_session_id = Some(id);
        self.training.sessions.insert(0, record.clone());
        // Don't retain decoded thumbs in RAM while still inside a drill; the
        // Sessions tab loads them lazily on demand.
        self.training.thumbs_requested = false;
        if let Some(jobs) = &self.io.jobs {
            let _ = jobs.send(Request::SaveTrainingSession(record, thumbs_to_write));
        }
        self.notice = copy::NOTICE_SESSION_SAVED.into();
        self.mark_chrome_dirty();
    }

    pub(crate) fn close_practice_to_hub(&mut self) {
        if let Some(practice) = self.training.practice.take() {
            // Carry brush/tool adjustments made during practice back to the main canvas,
            // preserving the main canvas's ink color if the drill used a locked swatch palette.
            let canvas_ink = self.editor.session.brush.ink;
            self.editor
                .session
                .copy_tool_state_from(&practice.editor.session);
            if practice.drill.palette().is_some() {
                self.editor.session.brush.ink = canvas_ink;
            }
        }
        self.training.sheet_generation = self.training.sheet_generation.wrapping_add(1);
        self.flush_activity(false);
        if self.training.hub_tab == HubTab::Sessions {
            self.training.thumbs_requested = false;
            self.request_training_thumbs();
        }
        self.mark_chrome_dirty();
    }

    pub(crate) fn delete_training_session(&mut self, id: &str) {
        if let Some(jobs) = &self.io.jobs {
            let _ = jobs.send(Request::DeleteTrainingSession(id.to_owned()));
        } else {
            self.training.remove_session(id);
        }
        self.mark_chrome_dirty();
    }

    pub(crate) fn reroll_practice(&mut self) {
        let Some(p) = &mut self.training.practice else {
            return;
        };
        if p.editor.busy() {
            return;
        }
        p.seed_counter = p.seed_counter.wrapping_add(1);
        let seed = fresh_seed(p.session.seed ^ p.seed_counter);
        p.session.reroll(seed);
        let round_idx = usize::from(p.session.round).saturating_sub(1);
        if let Some(slot) = p.rounds.get_mut(round_idx) {
            slot.seed = seed;
        }
        Arc::make_mut(&mut p.drill).regenerate(seed);
        p.sheet_dark_pct = None;
        p.bump_overlay();
        self.mark_chrome_dirty();
    }

    pub(crate) fn toggle_practice_compare(&mut self) {
        let Some(p) = &mut self.training.practice else {
            return;
        };
        if p.editor.busy() {
            return;
        }
        p.session.toggle_compare();
        p.refresh_value_ratio();
        p.bump_overlay();
        self.mark_chrome_dirty();
    }

    pub(crate) fn advance_practice(&mut self) {
        let Some(p) = &mut self.training.practice else {
            return;
        };
        if p.editor.busy() {
            return;
        }
        self.notice.clear();
        match p.session.advance() {
            RoundAdvance::PhaseChanged => {
                p.bump_overlay();
            }
            RoundAdvance::NextRound => {
                p.capture_current_round_thumb();
                p.seed_counter = p.seed_counter.wrapping_add(1);
                let seed = fresh_seed(p.session.seed ^ p.seed_counter);
                p.session.reroll(seed);
                if p.rounds.len() < MAX_SESSION_THUMBS {
                    p.rounds.push(RoundRecord { seed, thumb: None });
                }
                Arc::make_mut(&mut p.drill).regenerate(seed);
                p.reset_sheet();
                p.editor.session.configure(self.config);
                p.saved_session_id = None;
                p.bump_overlay();
                self.training.sheet_generation = self.training.sheet_generation.wrapping_add(1);
            }
            RoundAdvance::SprintComplete => {
                p.capture_current_round_thumb();
                self.overlay = Overlay::ReviewPractice;
                self.flush_activity(false);
            }
        }
        self.mark_chrome_dirty();
    }

    pub(crate) fn clear_practice_sheet(&mut self) {
        let Some(p) = &mut self.training.practice else {
            return;
        };
        if p.editor.busy() {
            return;
        }
        // Keep Clear undoable via Ctrl+Z instead of destroying undo history.
        p.editor.session.clear_pixels();
        p.sheet_dark_pct = None;
        self.notice = copy::NOTICE_CLEARED.into();
        self.mark_chrome_dirty();
    }

    pub(crate) fn tick_practice(&mut self) {
        if self.page != Page::Training || !matches!(self.overlay, Overlay::None) {
            return;
        }
        let Some(p) = &mut self.training.practice else {
            return;
        };
        let prev_phase = p.session.phase;
        if p.session.tick_ms(TIMER_TICK_MS) {
            // Only rebuild the canvas scene when phase actually changes (e.g. Study->Draw or Draw->Compare).
            let phase_kind_changed =
                std::mem::discriminant(&prev_phase) != std::mem::discriminant(&p.session.phase);
            if phase_kind_changed {
                p.refresh_value_ratio();
                p.bump_overlay();
            }
            self.mark_chrome_dirty();
        }
    }

    pub(crate) fn request_promote_practice(&mut self) {
        if self.training.practice.is_none() || self.drawing_editor().busy() {
            return;
        }
        self.request(Intent::PromotePractice);
    }

    /// Move the active practice sheet directly into `App::editor` with zero pixel copying.
    pub(super) fn promote_practice_to_canvas(&mut self) {
        let Some(mut practice) = self.training.practice.take() else {
            return;
        };
        let size = self.editor.canvas.viewport.view_rect().size();
        practice.editor.cancel();
        practice.editor.canvas.resize(size);
        let has_marks = practice.marks > 0;
        let revision = practice.editor.session.revision();
        let saved_rev = practice.saved;

        self.reference = Default::default();
        self.layer_ui.close_blend();
        self.layer_ui.close_quick_actions();
        self.layer_ui.brushes_open = false;
        self.layer_ui.last_click = None;
        self.layer_ui.value_check = practice.value_check;
        self.color.hex_edit = None;
        self.color.hex_error = false;
        self.color.prune_swatch = false;
        self.color.new_set_name.clear();
        self.io.generation += 1;

        self.editor = practice.editor;
        self.color.used_colors = self
            .editor
            .session
            .document
            .extract_project_colors(MAX_USED_COLORS);
        self.color.active_set = self
            .editor
            .session
            .document
            .color_sets
            .first()
            .map(|set| set.id);
        self.io.target = None;
        self.io.private_origin = false;
        self.io.home_preview = false;
        self.io.saved_revision = if !has_marks || saved_rev == Some(revision) {
            Some(revision)
        } else {
            None
        };
        self.page = Page::Canvas;
        self.overlay = Overlay::None;
        self.notice = copy::NOTICE_PROMOTED.into();
        self.flush_activity(false);
        self.mark_chrome_dirty();
    }

    pub(super) fn save_practice(&mut self) {
        if self.io.pending.is_some() {
            return;
        }
        let Some(sheet) = &mut self.training.practice else {
            return;
        };
        let location = match Location::named("Training", &sheet.name, true, false) {
            Ok(l) => l,
            Err(e) => {
                self.notice = e.into();
                return;
            }
        };
        let mut doc: AppDoc = sheet.editor.session.snapshot();
        doc.name = sheet.name.trim().into();
        let revision = sheet.editor.session.revision();
        self.submit(Request::Save {
            location,
            doc,
            revision,
            mode: SaveMode::Create,
        });
        if self.io.pending == Some(Command::Save) {
            self.io.pending = Some(Command::Training);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drill_starts_generates_and_advances() {
        let mut ids = std::collections::BTreeSet::new();
        for kind in DrillKind::ALL {
            assert!(ids.insert(kind.spec().id), "duplicate drill id");
            let mut p = Practice::with_seed(kind, 12345);
            assert_eq!(p.kind(), kind);
            assert!(!p.unsaved());
            p.session.toggle_compare();
            assert!(p.session.show_solution());
            p.session.toggle_compare();
            assert!(!p.session.show_solution());
            let _ = p.canvas_overlay();
        }
    }

    #[test]
    fn promoting_practice_moves_sheet_and_drops_training_state() {
        let mut app = App::new();
        app.dispatch(Command::Training);
        app.start_drill(DrillKind::Boxes);
        assert!(app.training.practice.is_some());
        {
            let p = app.training.practice.as_mut().unwrap();
            p.marks = 2;
            p.editor.session.document.name = "Hero Cube".into();
        }
        app.request_promote_practice();
        assert_eq!(app.page, Page::Canvas);
        assert!(app.training.practice.is_none());
        assert_eq!(app.editor.session.document.name, "Hero Cube");
        assert!(app.io.target.is_none());
        assert!(app.dirty());
    }

    #[test]
    fn promoting_protects_dirty_canvas_with_confirm_overlay() {
        let mut app = App::new();
        app.dispatch(Command::NewLayer);
        assert!(app.dirty());
        app.dispatch(Command::Training);
        app.start_drill(DrillKind::HeadLandmarks);
        app.request_promote_practice();
        assert!(matches!(
            app.overlay,
            Overlay::Confirm(Intent::PromotePractice)
        ));
        assert!(app.training.practice.is_some());
        app.proceed(Intent::PromotePractice);
        assert!(app.training.practice.is_none());
        assert_eq!(app.page, Page::Canvas);
    }

    #[test]
    fn saving_and_deleting_training_session_records_history() {
        let mut app = App::new();
        app.dispatch(Command::Training);
        app.start_drill_with_seed(DrillKind::Boxes, 0xAABB_CCDD);
        app.training.practice.as_mut().unwrap().marks = 5;
        app.save_training_session();
        assert_eq!(app.training.sessions.len(), 1);
        let saved = &app.training.sessions[0];
        assert_eq!(saved.drill_id, "boxes");
        assert_eq!(saved.marks, 5);
        assert_eq!(saved.entries.len(), 1);
        assert_eq!(saved.entries[0].seed, 0xAABB_CCDD);
        assert!(app.training.practice.as_ref().unwrap().session_saved());

        let id = saved.id.clone();
        app.delete_training_session(&id);
        assert!(app.training.sessions.is_empty());
    }

    #[test]
    fn restart_sprint_preserves_drill_settings_and_clear_is_undoable() {
        use drills::boxes::{BoxPreset, Perspective};
        let mut app = App::new();
        app.dispatch(Command::Training);
        app.start_drill_with_seed(DrillKind::Boxes, 7);
        {
            let p = app.training.practice.as_mut().unwrap();
            p.edit_drill(|d| {
                if let DrillState::Boxes { settings, .. } = d {
                    settings.preset = BoxPreset::TorsoPair;
                    settings.perspective = Perspective::Dramatic;
                }
            });
            p.value_check = true;
            p.sidebar_tab = SidebarTab::Session;
            let _ = p
                .editor
                .session
                .create_layer(false, crate::document::Blend::Normal);
        }
        let rev_before_clear = app
            .training
            .practice
            .as_ref()
            .unwrap()
            .editor
            .session
            .revision();
        app.clear_practice_sheet();
        // Undo history stays intact after Clear.
        assert!(
            app.training
                .practice
                .as_ref()
                .unwrap()
                .editor
                .session
                .revision()
                >= rev_before_clear
        );
        assert!(
            app.training
                .practice
                .as_ref()
                .unwrap()
                .editor
                .session
                .past()
                .len()
                > 0
        );

        app.restart_sprint();
        let p = app.training.practice.as_ref().unwrap();
        assert!(p.value_check);
        assert_eq!(p.sidebar_tab, SidebarTab::Session);
        let DrillState::Boxes { settings, .. } = p.drill.as_ref() else {
            panic!("expected boxes drill");
        };
        assert_eq!(settings.preset, BoxPreset::TorsoPair);
        assert_eq!(settings.perspective, Perspective::Dramatic);
    }

    #[test]
    fn failed_session_save_rolls_back_local_state() {
        let mut app = App::new();
        app.dispatch(Command::Training);
        app.start_drill_with_seed(DrillKind::Boxes, 9);
        app.save_training_session();
        let id = app.training.sessions[0].id.clone();
        app.receive(crate::workspace::Reply::TrainingSessionSaved {
            id,
            result: Err(std::io::Error::other("disk full")),
        });
        assert!(app.training.sessions.is_empty());
        assert!(!app.training.practice.as_ref().unwrap().session_saved());
    }

    #[test]
    fn memory_mode_arms_timer_without_auto_starting_and_peek_dismisses() {
        let mut p = Practice::with_seed(DrillKind::Boxes, 77);
        assert_eq!(p.session.draw_secs, 0);
        // Boxes horizon guide renders on canvas by default.
        assert!(p.canvas_overlay().is_some_and(|o| o.show_canvas_guides));

        // Switching to Memory arms Study timer without auto-starting or forcing draw_secs.
        p.session.set_mode(DrillMode::Flash);
        assert_eq!(p.session.draw_secs, 0);
        assert!(p.session.is_armed());
        assert!(!p.session.is_ticking());
        p.session.skip_study();
        assert!(!p.session.show_reference());

        // Peeking reveals the reference and can be dismissed cleanly.
        p.session.peek = true;
        assert!(p.session.is_peeking());
        assert!(p.session.show_reference());
        assert!(p.session.dismiss_peek());
        assert!(!p.session.is_peeking());
        assert!(!p.session.show_reference());

        p.session.set_mode(DrillMode::Copy);
        assert_eq!(p.session.draw_secs, 0);
    }
}
