use super::menu::{Entry, Menu};
use super::window::Main;
use crate::shelf::shelf;
use crate::view::{Fit, REAL, View};
use gpui::{Context, Entity, Pixels, Point};
use vibeview_lang::t;

impl Main {
    pub(super) fn view_menu(&self, at: Point<Pixels>, view: &Entity<View>, cx: &Context<Self>) -> Menu {
        let view = view.read(cx);
        let mut entries = Vec::new();
        if view.has_text() {
            entries.extend(["edit.copy", "text.mark"].map(Entry::of));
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

    pub(super) fn zoom_menu(&self, at: Point<Pixels>, view: &Entity<View>, cx: &Context<Self>) -> Menu {
        let now = view.read(cx);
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
