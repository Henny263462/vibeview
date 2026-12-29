use super::settings::{Ask, Settings, UPDATES};
use super::widgets::{choice, choices, link, main_button, quiet_button};
use super::window::Main;
use crate::renew::{Renew, State, VERSION, renew};
use crate::shelf::shelf;
use crate::theme::Colors;
use gpui::{Context, Div, Stateful, Window, div, prelude::*, px};
use std::sync::atomic::Ordering;
use vibeview_lang::{t, tf};
use vibeview_update::Channel;

fn told(renew: &Renew, channel: Channel) -> String {
    let early = VERSION.contains('-');
    match (&renew.state, renew.ready()) {
        _ if !Renew::official() => t("Built by yourself. Updates only exist for the file from GitHub.").into(),
        (State::Looking, _) => t("Looking for a new version …").into(),
        (State::Loading(offer, count), _) => {
            let part = count.bytes.load(Ordering::Relaxed) * 100 / offer.size.max(1);
            tf("Downloading {}, {} %", &[&offer.version, &part])
        }
        (State::Failed(error), _) => tf("Update failed: {}", &[&error]),
        (_, Some(version)) => tf("{} is downloaded and starts the next time you open VibeView.", &[&version]),
        (State::Current, _) if early && channel == Channel::Release => t("You keep this dev version until a newer release appears.").into(),
        (State::Current, _) => t("You have the newest version.").into(),
        (State::Quiet, _) => String::new(),
    }
}

impl Settings {
    pub(super) fn updates(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let saved = shelf(cx).read(cx).saved.clone();
        let channel = saved.channel.unwrap_or_default();
        let place = renew(cx);
        let now = place.read(cx);
        let (note, ready, busy, page) = (told(now, channel), now.ready().is_some(), now.busy(), now.page.clone());
        let button = match ready {
            true => main_button("update-go", t("Restart"), c).on_click(cx.listener(|_, _, _, cx| cx.emit(Ask("app.restart")))),
            false => quiet_button("update-look", t("Check now"), c)
                .when(busy, |button| button.opacity(0.5))
                .when(!busy, |button| button.on_click(|_, _, cx| renew(cx).update(cx, |renew, cx| renew.look(cx)))),
        };
        let auto = [(t("On"), true), (t("Off"), false)].map(|(label, on)| {
            choice(label, saved.updates == on, c)
                .on_click(cx.listener(move |_, _, _, cx| shelf(cx).update(cx, |shelf, cx| shelf.set(cx, |saved| saved.updates = on))))
        });
        let channels = [("Release", Channel::Release), ("Dev", Channel::Dev)].map(|(label, new)| {
            choice(label, channel == new, c).on_click(cx.listener(move |_, _, _, cx| {
                shelf(cx).update(cx, |shelf, cx| shelf.set(cx, |saved| saved.channel = Some(new)));
                renew(cx).update(cx, |renew, cx| renew.look(cx));
            }))
        });
        let first = self.line(format!("VibeView {VERSION}"), note, c, div().flex_none().when(Renew::official(), |side| side.child(button)));
        div().child(first).when(Renew::official(), |body| {
            body.child(self.line(
                t("Update automatically"),
                t("Checks at the start and every hour and downloads in the background."),
                c,
                choices(c).children(auto),
            ))
            .child(self.line(
                t("Channel"),
                t("Release gets finished versions. Dev gets every change right away and can have bugs."),
                c,
                choices(c).children(channels),
            ))
            .children(
                page.map(|page| div().pt(px(14.)).child(link("update-page", t("What is new?"), c).on_click(move |_, _, cx| cx.open_url(&page)))),
            )
        })
    }
}

impl Main {
    pub(super) fn show_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings(UPDATES, window, cx);
        renew(cx).update(cx, |renew, cx| {
            if !renew.busy() {
                renew.look(cx);
            }
        });
    }

    pub(super) fn update_chip(&self, c: &Colors, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let version = renew(cx).read(cx).ready()?.clone();
        let hover = c.hover;
        Some(
            div()
                .id("update")
                .h(px(28.))
                .mx(px(6.))
                .px(px(11.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(7.))
                .rounded(px(8.))
                .bg(c.soft)
                .text_size(px(12.5))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(c.accent)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .child(super::widgets::icon("sync", 14., c.accent))
                .child(t("Restart"))
                .tooltip(super::widgets::tip(tf("VibeView {} is downloaded", &[&version]), ""))
                .on_click(cx.listener(|main, _, window, cx| main.run("app.restart", window, cx))),
        )
    }
}
