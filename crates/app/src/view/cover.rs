use super::bar::{Field, field};
use super::{State, View};
use crate::commands::spell;
use crate::theme::Colors;
use crate::ui::widgets::{card, icon, main_button, tip};
use gpui::{Context, Div, FontWeight, Stateful, Window, div, prelude::*, px};
use gpui_component::input::{InputEvent, InputState};
use vibeview_lang::{t, tf};

impl View {
    pub(super) fn place_card(&self, c: &Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let hover = c.hover;
        let whole = tf("of {}", &[&self.pages()]);
        let row = div().id("page").h(px(30.)).px(px(9.)).flex().flex_none().items_center().gap(px(5.)).rounded(px(8.)).text_size(px(12.5));
        match &self.aimed {
            Some(aimed) => row.bg(c.hover).child(div().w(px(46.)).child(field(&aimed.input).h(px(26.)))).child(div().text_color(c.low).child(whole)),
            None => row
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .tooltip(tip(t("Go to page"), spell("ctrl-g")))
                .child(div().font_weight(FontWeight::SEMIBOLD).child((self.page() + 1).to_string()))
                .child(div().text_color(c.low).child(whole))
                .on_click(cx.listener(|view, _, window, cx| view.ask_page(window, cx))),
        }
    }

    pub(super) fn ask_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = (self.page() + 1).to_string();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(now));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let watch = cx.subscribe_in(&input, window, |view, input, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                let page = input.read(cx).value().trim().parse::<usize>().ok();
                view.aimed = None;
                window.focus(&view.focus.clone(), cx);
                if let Some(page) = page.filter(|page| *page > 0) {
                    view.jump(page.min(view.pages()) - 1, None, cx);
                }
                cx.notify();
            }
            InputEvent::Blur => {
                view.aimed = None;
                cx.notify();
            }
            _ => {}
        });
        self.aimed = Some(Field { input, _watch: watch });
        cx.notify();
    }

    fn locked_card(&mut self, wrong: bool, c: &Colors, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.secret.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("Password")).masked(true));
            input.update(cx, |input, cx| input.focus(window, cx));
            let watch = cx.subscribe(&input, |view, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    view.unlock(cx);
                }
            });
            self.secret = Some(Field { input, _watch: watch });
        }
        let input = self.secret.as_ref().map(|secret| field(&secret.input).h(px(36.)));
        let note = if wrong { t("That password is wrong.") } else { t("This PDF is protected with a password.") };
        card(c)
            .w(px(340.))
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(icon("lock", 17., c.accent))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(self.title())),
            )
            .child(div().text_size(px(13.)).text_color(if wrong { c.danger } else { c.mid }).child(note))
            .child(div().px(px(8.)).rounded(px(9.)).border_1().border_color(c.line).bg(c.bg).children(input))
            .child(main_button("unlock", t("Open"), c).on_click(cx.listener(|view, _, _, cx| view.unlock(cx))))
    }

    fn unlock(&mut self, cx: &mut Context<Self>) {
        if let Some(secret) = self.secret.take() {
            let password = secret.input.read(cx).value().to_string();
            self.load(password, cx);
        }
    }

    pub(super) fn cover(&mut self, c: &Colors, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let body = match &self.state {
            State::Ready => return None,
            State::Loading => div().text_color(c.low).child(t("Opening …")),
            State::Password(wrong) => {
                let wrong = *wrong;
                self.locked_card(wrong, c, window, cx)
            }
            State::Broken(reason) => div()
                .max_w(px(460.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .child(icon("warn", 30., c.low))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(t("This file cannot be opened")))
                .child(div().text_size(px(13.)).text_center().text_color(c.mid).child(reason.clone())),
        };
        Some(div().absolute().top_0().left_0().size_full().occlude().flex().items_center().justify_center().child(body))
    }
}
