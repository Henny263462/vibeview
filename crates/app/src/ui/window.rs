use super::leave::Leaving;
use super::menu::Menu;
use super::settings::Desk;
use crate::commands::match_keys;
use crate::shelf::shelf;
use crate::theme::{self, FONT, colors};
use crate::view::{Said, View};
use gpui::{
    AnyElement, Context, Entity, ExternalPaths, FocusHandle, KeyDownEvent, SharedString, Subscription, Task, UniformListScrollHandle, Window, div,
    prelude::*, px,
};
use std::path::PathBuf;
use std::time::Duration;
use vibeview_lang::tf;

pub struct Tab {
    pub view: Entity<View>,
    _watch: Subscription,
}

pub struct Main {
    pub(super) focus: FocusHandle,
    pub(super) tabs: Vec<Tab>,
    pub(super) active: Option<usize>,
    pub(super) menu: Option<Menu>,
    pub(super) desk: Option<Desk>,
    pub(super) toast: Option<(SharedString, bool, Task<()>)>,
    pub(super) gap: Option<usize>,
    pub(super) shut: Vec<PathBuf>,
    pub(super) leaving: Option<Leaving>,
    pub(super) scroll: UniformListScrollHandle,
    pub(super) chosen: bool,
    pub(super) slot: Option<usize>,
    pub(super) rescued: Vec<PathBuf>,
    _watch: Vec<Subscription>,
}

impl Main {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let watch = vec![
            cx.observe(&shelf(cx), |_, _, cx| cx.notify()),
            cx.subscribe(&crate::renew::renew(cx), |_, _, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, window, cx| theme::apply(window, cx)),
            cx.observe_window_activation(window, |main, _, cx| {
                main.chosen = crate::claim::is_chosen();
                cx.notify();
            }),
        ];
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            focus,
            tabs: Vec::new(),
            active: None,
            menu: None,
            desk: None,
            toast: None,
            gap: None,
            shut: Vec::new(),
            leaving: None,
            scroll: UniformListScrollHandle::new(),
            chosen: crate::claim::is_chosen(),
            slot: None,
            rescued: crate::rescue::all(),
            _watch: watch,
        }
    }

    pub fn view(&self) -> Option<Entity<View>> {
        Some(self.tabs.get(self.active?)?.view.clone())
    }

    pub fn open(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        for path in paths {
            let path = std::path::absolute(&path).unwrap_or(path);
            if let Some(index) = self.tabs.iter().position(|tab| tab.view.read(cx).path == path) {
                self.show(Some(index), window, cx);
                continue;
            }
            if !path.is_file() {
                shelf(cx).update(cx, |shelf, cx| shelf.set(cx, |saved| saved.recent.retain(|recent| recent.path != path)));
                self.say(tf("“{}” does not exist", &[&path.display()]), true, cx);
                continue;
            }
            let view = cx.new(|cx| View::new(path, cx));
            let watch = cx.subscribe_in(&view, window, Self::said);
            let index = self.active.map_or(self.tabs.len(), |index| index + 1).min(self.tabs.len());
            self.tabs.insert(index, Tab { view, _watch: watch });
            self.show(Some(index), window, cx);
        }
    }

    fn dropped(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let is_picture = |path: &PathBuf| {
            path.extension().is_some_and(|ending| ["png", "jpg", "jpeg"].contains(&ending.to_string_lossy().to_lowercase().as_str()))
        };
        match (paths, self.view()) {
            ([path], Some(view)) if is_picture(path) => view.update(cx, |view, cx| view.add_picture(path, cx)),
            _ => self.open(paths.to_vec(), window, cx),
        }
    }

    pub fn show(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let index = index.filter(|index| *index < self.tabs.len());
        if let Some(old) = self.view().filter(|_| self.active != index) {
            self.remember(&old, cx);
            old.update(cx, |view, _| view.rest(false, window));
        }
        (self.active, self.menu) = (index, None);
        self.refocus(window, cx);
        self.follow(cx);
        let title = self.view().map_or("VibeView".into(), |view| format!("{} – VibeView", view.read(cx).title()));
        window.set_window_title(&title);
        cx.notify();
    }

    pub(super) fn refocus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.view().map_or(self.focus.clone(), |view| view.read(cx).focus.clone());
        window.focus(&focus, cx);
    }

    pub(super) fn remember(&self, view: &Entity<View>, cx: &mut Context<Self>) {
        let view = view.read(cx);
        if view.is_ready() {
            let (path, (page, down)) = (view.path.clone(), view.whereabouts());
            shelf(cx).update(cx, |shelf, cx| shelf.set(cx, |saved| saved.used(&path, page, down)));
        }
    }

    pub(super) fn drop_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.tabs[index].view.clone();
        self.remember(&view, cx);
        view.update(cx, |view, _| view.rest(true, window));
        self.shut.push(view.read(cx).path.clone());
        self.tabs.remove(index);
        let next = match self.active.take() {
            Some(active) if active > index => Some(active - 1),
            Some(active) if active == index => (!self.tabs.is_empty()).then(|| index.min(self.tabs.len() - 1)),
            other => other,
        };
        self.show(next, window, cx);
    }

    fn said(&mut self, view: &Entity<View>, said: &Said, window: &mut Window, cx: &mut Context<Self>) {
        match said {
            Said::Menu(at) => self.menu = Some(self.view_menu(*at, view, cx)),
            Said::Zoom(at) => self.menu = Some(self.zoom_menu(*at, view, cx)),
            Said::Run(id) => self.run(id, window, cx),
            Said::Edit(at) => self.menu = Some(self.edit_menu(*at, !shelf(cx).read(cx).saved.sign_home.is_empty())),
            Said::Choose(at, page, field) => self.menu = Some(self.choice_menu(*at, *page, field, view)),
            Said::Field(at, page, field) => {
                let (at, page, field) = (*at, *page, (**field).clone());
                view.update(cx, |view, cx| view.press_field(page, field, at, window, cx));
            }
            Said::Open(path, note) => {
                self.open(vec![path.clone()], window, cx);
                if let Some(note) = note {
                    self.say(note.clone(), false, cx);
                }
            }
            Said::Problem(text) => self.say(text.clone(), true, cx),
            Said::Note(text) => self.say(text.clone(), false, cx),
            Said::Ready => {
                let path = view.read(cx).path.clone();
                shelf(cx).update(cx, |shelf, cx| {
                    shelf.set(cx, |saved| {
                        let old = saved.recent.iter().find(|recent| recent.path == path).map_or((0, 0.), |recent| (recent.page, recent.down));
                        saved.used(&path, old.0, old.1);
                    })
                });
                self.follow(cx);
            }
            Said::Turned => self.follow(cx),
        }
        cx.notify();
    }

    pub fn say(&mut self, text: impl Into<SharedString>, bad: bool, cx: &mut Context<Self>) {
        let fade = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(if bad { 8 } else { 3 })).await;
            let _ = this.update(cx, |main: &mut Self, cx| {
                main.toast = None;
                cx.notify();
            });
        });
        self.toast = Some((text.into(), bad, fade));
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.leaving.is_some() {
            match key {
                "escape" => self.stay(window, cx),
                "enter" => self.keep(window, cx),
                _ => {}
            }
            return cx.stop_propagation();
        }
        if event.prefer_character_input {
            return;
        }
        if key == "escape" {
            if self.menu.take().is_none() && window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            return cx.notify();
        }
        let Some(id) = match_keys(&event.keystroke) else { return };
        let typing = !self.focus.is_focused(window) && self.view().is_some_and(|view| !view.read(cx).focus.is_focused(window));
        if typing && id.starts_with("edit.") {
            return;
        }
        self.run(id, window, cx);
        cx.stop_propagation();
    }
}

impl Render for Main {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = colors(cx);
        let (side, wide) = (shelf(cx).read(cx).saved.side, shelf(cx).read(cx).saved.side_width);
        let view = self.view();
        let bare = window.is_fullscreen() && view.is_some();
        let side = side && !bare && view.as_ref().is_some_and(|view| view.read(cx).is_ready());
        let content: AnyElement = match view {
            Some(view) => view.into_any_element(),
            None => self.blank(&c, cx).into_any_element(),
        };
        let middle = div().flex_1().min_w_0().h_full().overflow_hidden().bg(c.panel).child(content);
        let middle = if bare { middle } else { middle.rounded(px(10.)).border_1().border_color(c.line) };
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .when(!bare, |body| body.pb(px(8.)).pr(px(8.)))
            .when(!side && !bare, |body| body.pl(px(8.)))
            .when(side, |body| body.child(div().w(px(wide)).h_full().flex_none().child(self.side(&c, cx))).child(self.grip(cx)))
            .child(middle);
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(c.bg)
            .text_color(c.text)
            .font_family(FONT)
            .text_size(px(14.))
            .line_height(px(20.))
            .track_focus(&self.focus)
            .capture_any_mouse_up(cx.listener(|_, _, _, cx| {
                let main = cx.entity();
                cx.defer(move |cx| main.update(cx, |main, _| main.slot = None));
            }))
            .on_key_down(cx.listener(Self::key))
            .on_drop(cx.listener(|main, paths: &ExternalPaths, window, cx| main.dropped(paths.paths(), window, cx)))
            .when(!bare, |page| page.child(self.header(window, cx)))
            .child(body)
            .children(self.covers(&c, cx))
    }
}
