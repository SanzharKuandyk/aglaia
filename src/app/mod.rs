use std::{
    collections::{BTreeMap, HashMap},
    io::Error,
    iter,
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicU64, Ordering},
    },
    time::Instant,
};

use xilem::{
    AppState, WindowId, WindowView,
    core::fork,
    tokio::{spawn, task::spawn_blocking},
    view::worker,
    window,
    winit::dpi::LogicalSize,
};

use crate::{
    brush::{Brush, Recipe, Shelf},
    config::{Command, EditorConfig, Keymap},
    document::{Document, MAX_USED_COLORS},
    editor::Tool,
    workspace::{self, Catalog, Location, Reply, Request, SaveMode},
};

mod activity;
mod collection;
mod commands;
mod components;
mod destinations;
mod files;
mod input;
mod layout;
mod layouts;
mod modes;
mod preferences;
mod quick_keys;
mod reference;
mod root;
mod screens;
mod state;
mod tablet;
#[cfg(test)]
mod tests;
mod timelapse;
mod training;
mod updates;
mod widgets;

pub(crate) use root::{AppEvents, AppRoot};

use activity::Activity;
use collection::Collection;
use components::NewDocumentForm;
pub(crate) use layout::theme;
use layout::{CookbookState, FrameForm};
use layouts::{LayoutDraft, Layouts};
use preferences::DisplaySettings;
use quick_keys::QuickKeys;
use reference::Reference;
use root::AppRootView;
use screens::EditorScreen;
use state::{
    BrushUi, ColorDrag, ColorState, DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, DocumentIo,
    HexEditTarget, LayerUi, LibraryForm as Library, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
    ShortcutState, ViewportMetrics,
};
use tablet::{PenInput, TouchMode};
use training::Practice;
use updates::UpdateState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Intent {
    New,
    Preset(u32, u32),
    Open,
    LoadNamed,
    LoadDisk,
    Close,
    InstallUpdate,
    Overwrite,
    PromotePractice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Settings,
    Home,
    Training,
    Canvas,
}

#[derive(Default)]
enum Overlay {
    #[default]
    None,
    New,
    Reference,
    Resize,
    Tablet,
    Studio(Brush),
    ReviewPractice,
    SavePractice,
    PracticeRef,
    Timeline,
    ClearRecording,
    Timelapse(Box<timelapse::Preview>),
    Colors,
    Rename,
    LayerMenu,
    Layouts(LayoutDraft),
    Library,
    Project(Option<Location>),
    RemoveProject(Option<Location>),
    Export,
    Keys(QuickKeys),
    Cookbook(CookbookState),
    Confirm(Intent),
}

#[repr(u8)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum FrameScope {
    #[default]
    Full = 0,
    CanvasOnly = 1,
    DirtyChrome = 2,
}

pub struct App {
    display: DisplaySettings,
    activity: Activity,
    running: bool,
    window: WindowId,
    practice: Option<Practice>,
    training_category: Option<training::DrillCategory>,
    training_hub_tab: training::HubTab,
    /// Metadata-only list of saved training sessions (zero decoded pixels).
    training_sessions: Vec<workspace::TrainingSessionRecord>,
    /// Lazy-loaded thumbnails present strictly while viewing `HubTab::Sessions`.
    training_session_thumbs: HashMap<String, BTreeMap<usize, workspace::SessionThumb>>,
    training_thumbs_requested: bool,
    training_deleting_id: Option<String>,
    editor: EditorScreen,
    config: EditorConfig,
    page: Page,
    previous_page: Page,
    form: NewDocumentForm,
    frame: FrameForm,
    overlay: Overlay,
    notice: String,
    collection: Collection,
    layouts: Layouts,
    pen: PenInput,
    reference: Reference,
    viewport: ViewportMetrics,
    color: ColorState,
    brushes: BrushUi,
    shortcuts: ShortcutState,
    io: DocumentIo,
    layer_ui: LayerUi,
    focus_regained: Option<Instant>,
    pub(super) hint: Option<widgets::hint::ActiveHint>,
    updates: UpdateState,
    frame_scope: AtomicU8,
    chrome_epoch: AtomicU64,
}

impl AppState for App {
    fn keep_running(&self) -> bool {
        self.running
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn launch() -> Self {
        let mut app = Self::new();
        app.page = Page::Home;
        app.activity.enter_home();
        app.collection.starting = true;
        app
    }

    pub fn new() -> Self {
        let doc = Document::new("Untitled".into(), 1600, 1000).expect("valid preset");
        let shelf = Shelf::default();
        let mut editor = EditorScreen::new(doc);
        editor.session.brush = shelf.active().brush;
        Self {
            activity: Default::default(),
            running: true,
            window: WindowId::next(),
            practice: None,
            training_category: None,
            training_hub_tab: training::HubTab::Drills,
            training_sessions: Vec::new(),
            training_session_thumbs: HashMap::new(),
            training_thumbs_requested: false,
            training_deleting_id: None,
            editor,
            config: EditorConfig::default(),
            page: Page::Canvas,
            previous_page: Page::Canvas,
            display: DisplaySettings::default(),
            frame: Default::default(),
            form: NewDocumentForm::default(),
            overlay: Overlay::None,
            notice: String::new(),
            collection: Collection::default(),
            layouts: Layouts::default(),
            pen: Default::default(),
            reference: Default::default(),
            viewport: ViewportMetrics::default(),
            color: ColorState::default(),
            brushes: BrushUi::new(shelf),
            shortcuts: ShortcutState::default(),
            io: DocumentIo::default(),
            layer_ui: LayerUi::default(),
            focus_regained: None,
            hint: None,
            updates: UpdateState::Idle,
            frame_scope: AtomicU8::new(FrameScope::Full as u8),
            chrome_epoch: AtomicU64::new(0),
        }
    }

    pub(super) fn mark_chrome_dirty(&self) {
        self.frame_scope
            .store(FrameScope::DirtyChrome as u8, Ordering::Relaxed);
    }

    pub(super) fn mark_canvas_only(&self) {
        let _ = self.frame_scope.compare_exchange(
            FrameScope::Full as u8,
            FrameScope::CanvasOnly as u8,
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
    }

    pub(super) fn take_chrome_epoch(&self) -> u64 {
        let scope = self
            .frame_scope
            .swap(FrameScope::Full as u8, Ordering::Relaxed);
        if scope != FrameScope::CanvasOnly as u8 {
            self.chrome_epoch
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_add(1)
        } else {
            self.chrome_epoch.load(Ordering::Relaxed)
        }
    }

    pub(super) fn chrome_epoch(&self) -> u64 {
        self.chrome_epoch.load(Ordering::Relaxed)
    }

    pub fn run(app: &mut App) -> impl Iterator<Item = WindowView<App>> + use<> {
        let view = fork(
            layout::content(app),
            worker(
                |proxy, mut rx| async move {
                    let display = spawn_blocking(workspace::load_display)
                        .await
                        .unwrap_or_else(|_| Err(Error::other("Cannot load display settings")));
                    let _ = proxy.message(Reply::DisplayLoaded(display));
                    if let Ok(settings) = spawn_blocking(workspace::load_editor_settings).await {
                        let _ = proxy.message(Reply::EditorSettings(settings));
                    }
                    let layouts = spawn_blocking(workspace::load_layouts)
                        .await
                        .unwrap_or_else(|_| Err(Error::other("Cannot load layouts")));
                    let _ = proxy.message(Reply::LayoutsLoaded(layouts));
                    let keys = spawn_blocking(workspace::load_keys)
                        .await
                        .unwrap_or_else(|_| Err(Error::other("Cannot load shortcuts")));
                    let _ = proxy.message(Reply::KeysLoaded(keys));
                    if let Ok(Ok(text)) = spawn_blocking(workspace::load_tablet).await {
                        let _ = proxy.message(Reply::TabletLoaded(text));
                    }
                    let brushes = spawn_blocking(workspace::load_brushes)
                        .await
                        .unwrap_or_else(|_| Err(Error::other("Cannot load brushes")));
                    let _ = proxy.message(Reply::BrushesLoaded(brushes));
                    let tools = spawn_blocking(workspace::load_tools)
                        .await
                        .unwrap_or_else(|_| Err(Error::other("Cannot load tool settings")));
                    let _ = proxy.message(Reply::ToolsLoaded(tools));
                    let activity = spawn_blocking(workspace::load_activity)
                        .await
                        .unwrap_or_else(|_| Err(Error::other("Could not load activity")));
                    let _ = proxy.message(Reply::ActivityLoaded(activity));
                    let sessions = spawn_blocking(workspace::load_training_sessions)
                        .await
                        .unwrap_or_else(|_| Err(Error::other("Could not load training sessions")));
                    let _ = proxy.message(Reply::TrainingSessionsLoaded(sessions));
                    let catalog = spawn_blocking(Catalog::load)
                        .await
                        .unwrap_or_else(|_| Err(Error::other("Cannot load Home library")));
                    let _ = proxy.message(Reply::CatalogLoaded(catalog));
                    let proxy = Arc::new(proxy);
                    #[cfg(not(test))]
                    {
                        let update_proxy = Arc::clone(&proxy);
                        spawn(async move {
                            let _ = spawn_blocking(workspace::updates::cleanup_staged).await;
                            let result = spawn_blocking(workspace::updates::check_latest)
                                .await
                                .unwrap_or_else(|e| Err(e.to_string()));
                            let _ = update_proxy.message(Reply::UpdateChecked {
                                silent: true,
                                result,
                            });
                        });
                    }
                    while let Some(request) = rx.recv().await {
                        if Request::runs_concurrently(&request) {
                            let proxy = Arc::clone(&proxy);
                            spawn(async move {
                                let result = spawn_blocking(move || Request::run(request))
                                    .await
                                    .unwrap_or_else(|e| Reply::Failed(e.to_string()));
                                let _ = proxy.message(result);
                            });
                        } else {
                            let result = spawn_blocking(move || Request::run(request))
                                .await
                                .unwrap_or_else(|e| Reply::Failed(e.to_string()));
                            let _ = proxy.message(result);
                        }
                    }
                },
                |s: &mut App, sender| {
                    s.shortcuts.loading = true;
                    s.io.jobs = Some(sender);
                },
                App::receive,
            ),
        );
        iter::once(
            window(app.window, "Aglaia", AppRootView(view, App::event)).with_options(|o| {
                o.with_initial_inner_size(LogicalSize::new(
                    DEFAULT_WINDOW_WIDTH,
                    DEFAULT_WINDOW_HEIGHT,
                ))
                .with_min_inner_size(LogicalSize::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT))
                .on_close(|app: &mut App| {
                    app.drawing_editor().cancel();
                    app.request(Intent::Close);
                })
            }),
        )
    }

    fn canvas_keys(&self) -> bool {
        if self.color.hex_edit.is_some() {
            return false;
        }
        matches!(self.overlay, Overlay::Keys(_))
            || (matches!(self.page, Page::Canvas | Page::Training)
                && matches!(self.overlay, Overlay::None))
    }

    fn is_private(&self) -> bool {
        self.io.target.as_ref().is_some_and(Location::private) || self.io.private_origin
    }

    fn dirty(&self) -> bool {
        Some(self.editor.session.revision()) != self.io.saved_revision
    }

    /// Record a color recently painted or sampled in the active project.
    pub(super) fn record_used_color(&mut self, [r, g, b]: [u8; 3]) {
        self.color.used_colors.retain(|c| *c != [r, g, b]);
        self.color.used_colors.insert(0, [r, g, b]);
        self.color.used_colors.truncate(MAX_USED_COLORS);
    }

    /// Resolve which project Color Set should be focused in the Color Mixer or Color Sheet:
    /// 1) the manually selected set (if still present), 2) the active layer/folder's bound set,
    /// 3) the first set in the document.
    pub(super) fn focused_color_set(&self) -> Option<crate::document::ColorSetId> {
        let doc = &self.editor.session.document;
        if let Some(id) = self.color.active_set
            && doc.color_set(id).is_some()
        {
            return Some(id);
        }
        if let Some((set, _)) = doc.effective_color_set(self.editor.session.active()) {
            return Some(set.id);
        }
        doc.color_sets.first().map(|set| set.id)
    }

    fn select_brush(&mut self, index: usize) {
        self.brushes
            .shelf
            .choose(index, &mut self.editor.session.brush);
        if self.layer_ui.brushes_open {
            let category = self.brushes.shelf.active().category;
            self.brushes.shelf.browse(Some(category));
        }
        self.editor.session.tool = Tool::Brush;
        self.overlay = Overlay::None;
        self.notice.clear();
    }

    fn create_brush(&mut self, brush: Brush) {
        if !self.brushes.shelf.loaded || self.brushes.writing {
            self.notice = "Brush library unavailable or busy".into();
            return;
        }
        match Recipe::new(&self.brushes.name, brush).and_then(|r| self.brushes.shelf.add(r)) {
            Ok(index) => {
                self.select_brush(index);
                self.brushes.writing = self.io.jobs.as_ref().is_some_and(|tx| {
                    tx.send(Request::WriteBrushes(self.brushes.shelf.encode()))
                        .is_ok()
                });
                if !self.brushes.writing {
                    self.notice = "Brush available this session only".into()
                }
            }
            Err(msg) => self.notice = msg.into(),
        }
    }

    fn store_keys(&mut self) {
        if !self.shortcuts.file_ready {
            self.notice = "Shortcut file unavailable. Changes apply this session only.".into();
        } else if self.io.jobs.as_ref().is_some_and(|tx| {
            tx.send(Request::WriteKeys(self.shortcuts.map.encode()))
                .is_ok()
        }) {
            self.shortcuts.writes += 1;
        } else {
            self.notice = "Could not save shortcuts".into()
        }
    }
}
