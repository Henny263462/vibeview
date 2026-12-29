use super::menu::{Entry, Menu};
use super::window::Main;
use crate::shelf::shelf;
use crate::view::{Fit, REAL, View};
use gpui::{Context, Entity, Pixels, Point};
use vibeview_core::doc::{Field, Kind};
use vibeview_lang::t;

impl Main {
    pub(super) fn view_menu(&self, at: Point<Pixels>, view: &Entity<View>, cx: &Context<Self>) -> Menu {
        let view = view.read(cx);
        let mut entries = Vec::new();
        if view.has_text() {
            entries.extend(["edit.copy", "text.mark", "veil.start"].map(Entry::of));
            entries.push(Entry::Split);
        }
        if view.has_picked() {
            entries.extend([Entry::of("edit.delete"), Entry::Split]);
        }
        entries.extend(["edit.all", "text.find", "go.page"].map(Entry::of));
        entries.push(Entry::Split);
        entries.extend(["file.save", "file.copy", "file.print", "file.reveal"].map(Entry::of));
        Menu { at, entries }
    }

    pub(super) fn edit_menu(&self, at: Point<Pixels>, sent: bool) -> Menu {
        let parts: [&[&'static str]; 3] = [
            &["put.text", "put.sign", "put.date", "put.check", "put.cross", "put.stamp", "put.picture"],
            &["page.show", "page.insert", "text.read", "veil.start"],
            if sent { &["seal.start", "send.start", "send.list"] } else { &["seal.start", "send.start"] },
        ];
        let mut entries = Vec::new();
        for part in parts {
            if !entries.is_empty() {
                entries.push(Entry::Split);
            }
            entries.extend(part.iter().copied().map(Entry::of));
        }
        Menu { at, entries }
    }

    pub(super) fn leaf_menu(&self, at: Point<Pixels>) -> Menu {
        let first = ["page.left", "page.right", "page.blank", "page.insert"].map(Entry::of);
        let more = ["page.extract", "page.note"].map(Entry::of);
        let entries = first.into_iter().chain([Entry::Split]).chain(more).chain([Entry::Split, Entry::of("page.delete")]).collect();
        Menu { at, entries }
    }

    pub(super) fn choice_menu(&self, at: Point<Pixels>, page: usize, field: &Field, view: &Entity<View>) -> Menu {
        let Kind::Choice { options, typed } = &field.kind else { return Menu { at, entries: Vec::new() } };
        let mut entries: Vec<Entry> = options
            .iter()
            .map(|(value, shown)| {
                let (view, field, value) = (view.clone(), field.clone(), value.clone());
                let on = field.value == value;
                Entry::check("", shown, on, move |_, _, cx| {
                    let (field, value) = (field.clone(), value.clone());
                    view.update(cx, |view, cx| view.put_value(page, field, value, cx));
                })
            })
            .collect();
        if *typed {
            let (view, field) = (view.clone(), field.clone());
            entries.push(Entry::Split);
            entries.push(Entry::check("text", t("Type something else"), false, move |_, window, cx| {
                let field = field.clone();
                view.update(cx, |view, cx| view.open_field(page, field, window, cx));
            }));
        }
        Menu { at, entries }
    }

    pub(super) fn zoom_menu(&self, at: Point<Pixels>, view: &Entity<View>, cx: &Context<Self>) -> Menu {
        let now = view.read(cx);
        let night = shelf(cx).read(cx).saved.night;
        let fits = [("page", t("Page width"), Fit::Wide), ("fit", t("Whole page"), Fit::Whole)];
        let mut entries: Vec<Entry> = fits
            .into_iter()
            .map(|(icon, title, fit)| {
                let view = view.clone();
                Entry::check(icon, title, now.is_fit(fit), move |_, _, cx| view.update(cx, |view, cx| view.fit(fit, cx)))
            })
            .collect();
        entries.push(Entry::Split);
        entries.extend([50., 75., 100., 125., 150., 200., 300.].map(|part: f32| {
            let view = view.clone();
            let on = (now.zoom / REAL * 100.).round() == part;
            Entry::check("zoom", &format!("{part} %"), on, move |_, _, cx| {
                view.update(cx, |view, cx| view.zoom_to(part / 100. * REAL, view.area.center(), cx));
            })
        }));
        entries.push(Entry::Split);
        entries.push(Entry::check("moon", t("Dark pages"), night, |main, window, cx| main.run("view.night", window, cx)));
        Menu { at, entries }
    }

    pub(super) fn more_menu(&self, at: Point<Pixels>, cx: &Context<Self>) -> Menu {
        let mut entries = vec![Entry::of("app.open")];
        if self.view().is_some() {
            entries.extend(["file.save", "file.copy", "file.print", "file.reveal"].map(Entry::of));
            entries.push(Entry::Split);
            entries.extend(["text.find", "go.page", "go.back"].map(Entry::of));
        }
        let finger = shelf(cx).read(cx).saved.finger;
        entries.push(Entry::Split);
        entries.push(Entry::check("finger", t("Draw with the finger"), finger, |main, window, cx| main.run("tool.finger", window, cx)));
        entries.extend(["app.full", "app.update", "app.settings"].map(Entry::of));
        Menu { at, entries }
    }
}
