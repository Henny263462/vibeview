mod bar;
mod canvas;
mod cards;
mod cover;
mod eyes;
mod fill;
mod find;
mod image;
mod keep;
mod lay;
mod leafs;
mod maker;
mod mark;
mod mouse;
mod note;
mod paint;
pub mod paper;
mod pen;
mod pens;
mod pick;
pub mod put;
mod quill;
mod run;
mod save;
mod seal;
mod send;
mod send_card;
mod sent;
mod sheet;
mod show;
mod signs;
mod strokes;
mod touch;
mod undo;
mod veil;

pub use lay::{Fit, REAL};
pub use mouse::Drag;
pub use paint::NIGHT;

use crate::press::{Made, Press};
use crate::shelf::{Shelf, shelf};
use gpui::{App, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels, Point, SharedString, Subscription, Task, Window};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use vibeview_core::doc::Opened;
use vibeview_core::model::{Shape, Stroke};
use vibeview_core::text::Text;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    Point,
    Hand,
    Pen,
    Rub,
    Lasso,
    Form(Shape),
    Text,
    Place,
    Veil,
    Seal,
    Spot,
}

pub enum Said {
    Menu(Point<Pixels>),
    Zoom(Point<Pixels>),
    Run(&'static str),
    Edit(Point<Pixels>),
    Choose(Point<Pixels>, usize, Box<vibeview_core::doc::Field>),
    Field(Point<Pixels>, usize, Box<vibeview_core::doc::Field>),
    Open(PathBuf, Option<String>),
    Problem(String),
    Note(String),
    Ready,
    Turned,
}

pub enum State {
    Loading,
    Password(bool),
    Broken(String),
    Ready,
}

pub type Leaves = Vec<Arc<Vec<Arc<Stroke>>>>;

pub struct View {
    pub shelf: Entity<Shelf>,
    pub path: PathBuf,
    pub state: State,
    pub focus: FocusHandle,
    pub area: Bounds<Pixels>,
    pub at: [f32; 2],
    pub zoom: f32,
    pub tool: Tool,
    pub drag: Option<Drag>,
    pub strokes: Leaves,
    pub paper: Arc<paper::Paper>,
    pub find: Option<find::Find>,
    lay: lay::Lay,
    fit: Option<Fit>,
    start: Option<(usize, f32)>,
    trail: Vec<[f32; 2]>,
    texts: HashMap<usize, Arc<Text>>,
    file: keep::File,
    work: paper::Work,
    pub busy: Option<(SharedString, f32)>,
    stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    night: bool,
    typing: Option<note::Typing>,
    filling: Option<fill::Filling>,
    placing: Option<put::Placing>,
    rescuing: Option<Task<()>>,
    pub leafs: BTreeSet<usize>,
    veils: Vec<(usize, vibeview_core::ink::Frame)>,
    sheet: Option<sheet::Sheet>,
    proofs: Vec<seal::Proof>,
    signs: Vec<signs::Sign>,
    mix: Option<[f32; 3]>,
    send: Option<Box<send::Sending>>,
    past: undo::Past,
    picked: pick::Picked,
    chosen: Option<mark::Chosen>,
    pop: Option<bar::Pop>,
    aimed: Option<bar::Field>,
    secret: Option<bar::Field>,
    shown: show::Shown,
    inks: strokes::Inks,
    touch: touch::Touch,
    mouse: Point<Pixels>,
    inside: bool,
    press: Option<(Press, Task<()>)>,
    holding: Option<Task<()>>,
    opening: Option<Task<()>>,
    _watch: Subscription,
}

impl EventEmitter<Said> for View {}

impl Focusable for View {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl View {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let shelf = shelf(cx);
        let start = shelf.read(cx).saved.recent.iter().find(|recent| recent.path == path).map(|recent| (recent.page, recent.down));
        let night = shelf.read(cx).saved.night;
        let watch = cx.observe(&shelf, |view, shelf, cx| {
            let night = shelf.read(cx).saved.night;
            if view.night != night {
                view.night = night;
                view.repaint(cx);
            }
            cx.notify();
        });
        let mut view = Self {
            shelf,
            path,
            state: State::Loading,
            focus: cx.focus_handle(),
            area: Bounds::default(),
            at: [0.; 2],
            zoom: 1.,
            tool: Tool::Point,
            drag: None,
            strokes: Vec::new(),
            paper: Arc::default(),
            find: None,
            lay: lay::Lay::default(),
            fit: Some(Fit::Wide),
            start,
            trail: Vec::new(),
            texts: HashMap::new(),
            file: keep::File::default(),
            work: paper::Work::default(),
            busy: None,
            stop: None,
            night,
            typing: None,
            filling: None,
            placing: None,
            rescuing: None,
            leafs: BTreeSet::new(),
            veils: Vec::new(),
            sheet: None,
            proofs: Vec::new(),
            signs: Vec::new(),
            mix: None,
            send: None,
            past: undo::Past::default(),
            picked: pick::Picked::default(),
            chosen: None,
            pop: None,
            aimed: None,
            secret: None,
            shown: show::Shown::default(),
            inks: strokes::Inks::default(),
            touch: touch::Touch::default(),
            mouse: Point::default(),
            inside: false,
            press: None,
            holding: None,
            opening: None,
            _watch: watch,
        };
        view.load(String::new(), cx);
        view
    }

    pub fn title(&self) -> SharedString {
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        name.strip_suffix(".pdf").or(name.strip_suffix(".PDF")).unwrap_or(&name).to_string().into()
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.state, State::Ready)
    }

    pub fn pages(&self) -> usize {
        self.lay.sizes.len()
    }

    fn take(&mut self, opened: Opened, cx: &mut Context<Self>) {
        let (paper, leaves) = paper::Paper::of(opened);
        (self.paper, self.strokes) = (paper.clone(), leaves.clone());
        (self.file.paper, self.file.leaves) = (paper, leaves);
        self.lay = lay::Lay::new(self.paper.sizes.clone());
        self.hire(cx);
        self.state = State::Ready;
        self.find_rescue(cx);
        self.check_seals(cx);
        cx.emit(Said::Ready);
        cx.notify();
    }

    fn made(&mut self, made: Made, cx: &mut Context<Self>) {
        match made {
            Made::Picture(wish, image, bytes) => self.shown.add(wish, image, bytes),
            Made::Failed(wish) => self.shown.fail(wish),
            Made::Text(page, text) => {
                self.texts.insert(page, text);
                self.look_in(page, cx);
            }
        }
        cx.notify();
    }

    pub fn arrange(&mut self, area: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = self.area.size != area.size;
        self.area = area;
        if !self.is_ready() {
            return;
        }
        if fresh || self.start.is_some() {
            self.settle();
        }
        if let Some((page, down)) = self.start.take() {
            self.go_to(page.min(self.pages() - 1), Some(down), cx);
        }
        self.hold();
        self.order(window, cx);
    }
}
