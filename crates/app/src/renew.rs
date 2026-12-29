use crate::shelf::shelf;
use anyhow::Result;
use gpui::{App, AppContext, Context, Entity, EventEmitter, Global, Task};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use vibeview_update::{Channel, Count, HOME, Offer, Version, beside, fetch, look, note, swap, sweep};

pub const VERSION: &str = match option_env!("VIBEVIEW_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
const FIRST: Duration = Duration::from_secs(5);
const PAUSE: Duration = Duration::from_secs(3600);
const BEAT: Duration = Duration::from_millis(200);

pub enum State {
    Quiet,
    Looking,
    Loading(Offer, Arc<Count>),
    Current,
    Failed(String),
}

pub struct Ready;

pub struct Renew {
    pub state: State,
    pub page: Option<String>,
    exe: PathBuf,
    here: Version,
    task: Option<Task<()>>,
    _clock: Option<Task<()>>,
}

struct Shelf(Entity<Renew>);

impl Global for Shelf {}

impl EventEmitter<Ready> for Renew {}

pub fn renew(cx: &App) -> Entity<Renew> {
    cx.global::<Shelf>().0.clone()
}

fn home() -> String {
    #[cfg(feature = "drive")]
    if let Ok(home) = std::env::var("VIBEVIEW_UPDATES") {
        return home;
    }
    HOME.into()
}

fn running() -> Version {
    Version::parse(VERSION).unwrap_or(Version::new(0, 0, 0))
}

impl Renew {
    pub fn install(cx: &mut App) {
        let (exe, here) = (std::env::current_exe().unwrap_or_default(), running());
        note(&exe, VERSION);
        let kept = shelf(cx);
        if Self::official() && kept.read(cx).saved.channel.is_none() {
            kept.update(cx, |shelf, cx| shelf.set(cx, |saved| saved.channel = Some(Channel::of(&here))));
        }
        let entity = cx.new(|cx| {
            let clock = Self::official().then(|| Self::clock(cx));
            Self { state: State::Quiet, page: None, exe, here, task: None, _clock: clock }
        });
        cx.set_global(Shelf(entity));
    }

    pub fn official() -> bool {
        option_env!("VIBEVIEW_VERSION").is_some()
    }

    fn clock(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let mut pause = FIRST;
            loop {
                cx.background_executor().timer(pause).await;
                let done = this.update(cx, |renew, cx| {
                    sweep(&renew.exe);
                    if shelf(cx).read(cx).saved.updates && !renew.busy() {
                        renew.look(cx);
                    }
                });
                if done.is_err() {
                    return;
                }
                pause = PAUSE;
            }
        })
    }

    pub fn busy(&self) -> bool {
        matches!(self.state, State::Looking | State::Loading(..))
    }

    pub fn ready(&self) -> Option<&Version> {
        (self.here != running()).then_some(&self.here)
    }

    pub fn look(&mut self, cx: &mut Context<Self>) {
        if !Self::official() {
            return;
        }
        if let State::Loading(_, count) = &self.state {
            count.stop.store(true, Ordering::Relaxed);
        }
        let (channel, here) = (shelf(cx).read(cx).saved.channel.unwrap_or_default(), self.here.clone());
        let work = cx.background_executor().spawn(async move { look(&home(), channel, &here) });
        self.state = State::Looking;
        self.task = Some(cx.spawn(async move |this, cx| {
            let found = work.await;
            let _ = this.update(cx, |renew, cx| match found {
                Ok(Some(offer)) => renew.load(offer, cx),
                Ok(None) => renew.end(State::Current, cx),
                Err(error) => renew.end(State::Failed(format!("{error:#}")), cx),
            });
        }));
        cx.notify();
    }

    fn load(&mut self, offer: Offer, cx: &mut Context<Self>) {
        let (count, new) = (Arc::new(Count::default()), beside(&self.exe, "new"));
        let (seen, target, wanted) = (count.clone(), new.clone(), offer.clone());
        let work = cx.background_executor().spawn(async move { fetch(&wanted, &target, &seen) });
        let beat = cx.spawn(async move |this, cx| {
            while this.update(cx, |_, cx| cx.notify()).is_ok() {
                cx.background_executor().timer(BEAT).await;
            }
        });
        self.state = State::Loading(offer.clone(), count);
        self.task = Some(cx.spawn(async move |this, cx| {
            let done = work.await;
            drop(beat);
            let _ = this.update(cx, |renew, cx| {
                let done = done.and_then(|()| swap(&renew.exe, &new));
                renew.loaded(offer, done, cx);
            });
        }));
        cx.notify();
    }

    fn loaded(&mut self, offer: Offer, done: Result<()>, cx: &mut Context<Self>) {
        match done {
            Ok(()) => {
                (self.here, self.page) = (offer.version, Some(offer.page));
                self.end(State::Current, cx);
                cx.emit(Ready);
            }
            Err(error) => self.end(State::Failed(format!("{error:#}")), cx),
        }
    }

    fn end(&mut self, state: State, cx: &mut Context<Self>) {
        self.state = state;
        cx.notify();
    }

    pub fn start(&self, paths: &[PathBuf]) -> std::io::Result<()> {
        std::process::Command::new(&self.exe).args(paths).spawn().map(drop)
    }
}
