use super::settings::Settings;
use super::widgets::{choice, choices, main_button};
use crate::saved::{Look, Saved};
use crate::shelf::shelf;
use crate::theme::{self, Colors};
use gpui::{Context, Div, Stateful, div, prelude::*, px};
use vibeview_lang::{LANGUAGES, t};

impl Settings {
    fn pick(&self, button: Stateful<Div>, cx: &mut Context<Self>, change: impl Fn(&mut Saved) + 'static) -> Stateful<Div> {
        button.on_click(cx.listener(move |_, _, window, cx| {
            shelf(cx).update(cx, |shelf, cx| shelf.set(cx, &change));
            theme::apply(window, cx);
        }))
    }

    fn speech(&self, button: Stateful<Div>, code: Option<&'static str>, cx: &mut Context<Self>) -> Stateful<Div> {
        self.pick(button, cx, move |saved| {
            saved.language = code.map(String::from);
            vibeview_lang::choose(code);
        })
    }

    pub(super) fn general(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let saved = shelf(cx).read(cx).saved.clone();
        let looks = [(t("Like Windows"), Look::System), (t("Dark"), Look::Dark), (t("Light"), Look::Light)]
            .map(|(label, look)| self.pick(choice(label, saved.look == look, c), cx, move |saved| saved.look = look));
        let own = self.speech(choice(t("Like Windows"), saved.language.is_none(), c), None, cx);
        let spoken: Vec<_> = LANGUAGES
            .iter()
            .map(|language| self.speech(choice(language.name, saved.language.as_deref() == Some(language.code), c), Some(language.code), cx))
            .collect();
        let fingers = [(t("On"), true), (t("Off"), false)]
            .map(|(label, on)| self.pick(choice(label, saved.finger == on, c), cx, move |saved| saved.finger = on));
        let parts = [(t("Whole strokes"), false), (t("Only what it touches"), true)]
            .map(|(label, on)| self.pick(choice(label, saved.rub_parts == on, c), cx, move |saved| saved.rub_parts = on));
        div()
            .child(self.line(t("Language"), "", c, choices(c).child(own).children(spoken)))
            .child(self.line(t("Brightness"), "", c, choices(c).children(looks)))
            .child(self.line(t("Draw with the finger"), t("Otherwise a finger scrolls and only the pen draws."), c, choices(c).children(fingers)))
            .child(self.line(t("Eraser removes"), "", c, choices(c).children(parts)))
    }

    pub(super) fn claim(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let (title, note) = if self.chosen {
            (t("VibeView opens your PDFs"), t("A double click on a PDF opens it here."))
        } else {
            (
                t("Another app opens your PDFs"),
                t("Windows only lets you change this yourself: the button opens the right page. Click “Set default” there."),
            )
        };
        let button = main_button("claim", t("Open Windows settings"), c).on_click(cx.listener(|settings, _, _, cx| {
            settings.trouble = crate::claim::ask().err().map(|error| format!("{error:#}"));
            cx.notify();
        }));
        let trouble = self.trouble.clone().map(|text| div().pt(px(10.)).text_size(px(13.)).text_color(c.danger).child(text));
        div().child(self.line(title, note, c, button)).children(trouble)
    }
}
