use std::{io::Error, iter};

use xilem::{
    AppState, WindowId, WindowView,
    core::fork,
    masonry::core::keyboard::Code,
    tokio::{sync::mpsc::UnboundedSender, task::spawn_blocking},
    view::worker,
    window,
    winit::dpi::LogicalSize,
};

use crate::{
    brush::{Brush, Recipe, Shelf},
    config::{Command, EditorConfig, Keymap},
    document::{Blend, Document},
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
mod preferences;
mod quick_keys;
mod reference;
mod root;
mod screens;
mod tablet;
#[cfg(test)]
mod tests;
mod timelapse;
mod training;
mod widgets;

use activity::Activity;
use collection::Collection;
use components::NewDocumentForm;
use destinations::Destinations;
pub(crate) use layout::theme;
use layout::{FrameForm, PreviewCache, TestPad};
use layouts::{LayoutDraft, Layouts};
use preferences::DisplaySettings;
use quick_keys::QuickKeys;
use reference::Reference;
use root::AppRootView;
use screens::EditorScreen;
use tablet::{PenInput, TouchMode};
use training::Practice;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Intent {
    New,
    Preset(u32, u32),
    Open,
    LoadNamed,
    LoadDisk,
    Close,
    Overwrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Settings,
    Home,
    Training,
    Canvas,
}

struct Library {
    folder: String,
    name: String,
    private: bool,
    template: bool,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            folder: "Sketches".into(),
            name: String::new(),
            private: true,
            template: false,
        }
    }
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
    Confirm(Intent),
}

#[derive(Clone, Copy)]
enum ColorDrag {
    Hue,
    Tone,
}

#[derive(Default)]
pub(super) struct LayerUi {
    pub blend_open: bool,
    pub blend_preview: Option<Blend>,
    pub brushes_open: bool,
    pub value_check: bool,
}

impl LayerUi {
    pub fn close_blend(&mut self) {
        self.blend_open = false;
        self.blend_preview = None;
    }
}

pub struct App {
    display: DisplaySettings,
    activity: Activity,
    running: bool,
    window: WindowId,
    practice: Option<Practice>,
    editor: EditorScreen,
    config: EditorConfig,
    page: Page,
    form: NewDocumentForm,
    frame: FrameForm,
    keys: Keymap,
    overlay: Overlay,
    focus_mode: bool,
    compact: bool,
    narrow: bool,
    roomy: bool,
    short: bool,
    show_inspector: bool,
    notice: String,
    jobs: Option<UnboundedSender<Request>>,
    pending: Option<Command>,
    saved_revision: Option<u64>,
    target: Option<Location>,
    library: Library,
    collection: Collection,
    home_preview: bool,
    private_origin: bool,
    picking_layer: bool,
    layer_drag: Option<layout::LayerDrag>,
    layer_ui: LayerUi,
    pub(super) hint: Option<widgets::hint::ActiveHint>,
    panel_heights: [f64; 3],
    layers_only: bool,
    layouts: Layouts,
    window_width: f64,
    window_height: f64,
    prefix: String,
    key_writes: usize,
    key_file_ready: bool,
    keys_loading: bool,
    shelf: Shelf,
    saved_tools: Option<String>,
    brush_name: String,
    previews: PreviewCache,
    test_pad: TestPad,
    pen: PenInput,
    destinations: Destinations,
    export_path: String,
    transparent: bool,
    layer_name: String,
    held_key: Option<Code>,
    reference: Reference,
    palette: [[u8; 3]; 7],
    store_swatch: bool,
    secondary: [u8; 4],
    color_drag: Option<ColorDrag>,
    last_hue: f64,
    last_saturation: f64,
    brush_write: bool,
    document_generation: u64,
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
            editor,
            config: EditorConfig::default(),
            page: Page::Canvas,
            display: DisplaySettings::default(),
            frame: Default::default(),
            form: NewDocumentForm {
                name: "Untitled".into(),
                width: "1600".into(),
                height: "1000".into(),
            },
            keys: Keymap::default(),
            overlay: Overlay::None,
            focus_mode: false,
            compact: false,
            narrow: false,
            roomy: true,
            short: false,
            show_inspector: true,
            notice: String::new(),
            jobs: None,
            pending: None,
            saved_revision: Some(0),
            target: None,
            library: Library::default(),
            collection: Collection::default(),
            home_preview: false,
            private_origin: false,
            picking_layer: false,
            layer_drag: None,
            layer_ui: LayerUi::default(),
            hint: None,
            panel_heights: [0.; 3],
            layers_only: false,
            layouts: Layouts::default(),
            window_width: 1280.,
            window_height: 800.,
            prefix: String::new(),
            key_writes: 0,
            key_file_ready: false,
            keys_loading: false,
            shelf,
            saved_tools: None,
            brush_name: String::new(),
            previews: Default::default(),
            test_pad: Default::default(),
            pen: Default::default(),
            destinations: Destinations::default(),
            export_path: String::new(),
            transparent: false,
            layer_name: String::new(),
            held_key: None,
            reference: Default::default(),
            palette: layout::PALETTE,
            store_swatch: false,
            secondary: [255; 4],
            color_drag: None,
            last_hue: 0.,
            last_saturation: 0.,
            brush_write: false,
            document_generation: 0,
        }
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
                    let catalog = spawn_blocking(Catalog::load)
                        .await
                        .unwrap_or_else(|_| Err(Error::other("Cannot load Home library")));
                    let _ = proxy.message(Reply::CatalogLoaded(catalog));
                    while let Some(request) = rx.recv().await {
                        let result = spawn_blocking(move || Request::run(request))
                            .await
                            .unwrap_or_else(|e| Reply::Failed(e.to_string()));
                        let _ = proxy.message(result);
                    }
                },
                |s: &mut App, sender| {
                    s.keys_loading = true;
                    s.jobs = Some(sender);
                },
                App::receive,
            ),
        );
        iter::once(
            window(app.window, "Insomnia", AppRootView(view, App::event)).with_options(|o| {
                o.with_initial_inner_size(LogicalSize::new(1280., 800.))
                    .with_min_inner_size(LogicalSize::new(520., 560.))
                    .on_close(|app: &mut App| {
                        app.drawing_editor().cancel();
                        app.request(Intent::Close);
                    })
            }),
        )
    }

    fn canvas_keys(&self) -> bool {
        matches!(self.overlay, Overlay::Keys(_))
            || (matches!(self.page, Page::Canvas | Page::Training)
                && matches!(self.overlay, Overlay::None))
    }

    fn is_private(&self) -> bool {
        self.target.as_ref().is_some_and(Location::private) || self.private_origin
    }

    fn dirty(&self) -> bool {
        Some(self.editor.session.revision()) != self.saved_revision
    }

    fn select_brush(&mut self, index: usize) {
        self.shelf.choose(index, &mut self.editor.session.brush);
        if self.layer_ui.brushes_open {
            self.shelf.browse(Some(self.shelf.active().category));
        }
        self.editor.session.tool = Tool::Brush;
        self.overlay = Overlay::None;
        self.notice.clear();
    }

    fn create_brush(&mut self, brush: Brush) {
        if !self.shelf.loaded || self.brush_write {
            self.notice = "Brush library unavailable or busy".into();
            return;
        }
        match Recipe::new(&self.brush_name, brush).and_then(|r| self.shelf.add(r)) {
            Ok(index) => {
                self.select_brush(index);
                self.brush_write = self
                    .jobs
                    .as_ref()
                    .is_some_and(|tx| tx.send(Request::WriteBrushes(self.shelf.encode())).is_ok());
                if !self.brush_write {
                    self.notice = "Brush available this session only".into()
                }
            }
            Err(msg) => self.notice = msg.into(),
        }
    }

    fn store_keys(&mut self) {
        if !self.key_file_ready {
            self.notice = "Shortcut file unavailable. Changes apply this session only.".into();
        } else if self
            .jobs
            .as_ref()
            .is_some_and(|tx| tx.send(Request::WriteKeys(self.keys.encode())).is_ok())
        {
            self.key_writes += 1;
        } else {
            self.notice = "Could not save shortcuts".into()
        }
    }
}
