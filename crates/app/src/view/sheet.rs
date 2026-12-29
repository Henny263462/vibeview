use super::maker::Maker;
use super::seal::Sealing;
use super::{Tool, View};
use crate::pointer::shield;
use crate::theme::Colors;
use crate::ui::widgets::{card, icon, small_icon};
use gpui::{Context, Div, FontWeight, SharedString, Window, deferred, div, prelude::*, px};
use vibeview_lang::{many, t, tf};

pub enum Sheet {
    Sign(Maker),
    Seal(Sealing),
    Send,
}

impl View {
    pub(super) fn shut_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sheet = None;
        window.focus(&self.focus.clone(), cx);
        cx.notify();
    }

    pub(super) fn sheet_card(&mut self, c: &Colors, window: &mut Window, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (mark, title, wide, body): (_, SharedString, _, Div) = match self.sheet.take()? {
            Sheet::Sign(mut maker) => {
                let body = self.maker_body(&mut maker, c, window, cx);
                self.sheet = Some(Sheet::Sign(maker));
                ("sign", t("New signature").into(), 500., body)
            }
            Sheet::Seal(mut sealing) => {
                let body = self.sealing_body(&mut sealing, c, window, cx);
                self.sheet = Some(Sheet::Seal(sealing));
                ("seal", t("Sign digitally").into(), 460., body)
            }
            Sheet::Send => {
                let body = self.send_body(c, window, cx);
                self.sheet = Some(Sheet::Send);
                ("send", self.send_title().into(), 540., body)
            }
        };
        let head = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(icon(mark, 17., c.accent))
            .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(small_icon("sheet-shut", "x", c).on_click(cx.listener(|view, _, window, cx| view.shut_sheet(window, cx))));
        let sheet = card(c).occlude().w(px(wide)).p(px(18.)).flex().flex_col().gap(px(14.)).child(head).child(body);
        let shade = div()
            .id("sheet")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .bg(gpui::black().opacity(if c.dark { 0.45 } else { 0.25 }))
            .flex()
            .items_center()
            .justify_center()
            .child(shield())
            .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    view.shut_sheet(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(sheet);
        Some(deferred(shade).with_priority(1).into_any_element())
    }

    pub(super) fn top_cards(&self, c: &Colors, cx: &mut Context<Self>) -> Option<Div> {
        let chip = |body: Div| {
            card(c).relative().occlude().child(shield()).px(px(12.)).h(px(40.)).flex().items_center().gap(px(10.)).text_size(px(13.)).child(body)
        };
        let mut chips = Vec::new();
        if let Some((text, part)) = &self.busy {
            let line = div().w(px(120.)).h(px(4.)).rounded_full().bg(c.line).child(div().h_full().rounded_full().bg(c.main).w(px(120. * part)));
            let halt = small_icon("halt", "x", c).on_click(cx.listener(|view, _, _, cx| view.halt(cx)));
            let row = div().flex().items_center().gap(px(12.)).child(text.clone()).child(line);
            chips.push(chip(row.when(self.stop.is_some(), |row| row.child(halt))));
        }
        if self.tool == Tool::Spot {
            chips.push(chip(self.places_row(c, cx)));
        } else if self.tool == Tool::Veil {
            chips.push(chip(self.veil_row(c, cx)));
        } else if let Some(note) = self.tool_note() {
            chips.push(chip(div().text_color(c.mid).child(note)));
        } else if self.busy.is_none()
            && let Some(row) = self.proof_row(c, cx)
        {
            chips.push(chip(row));
        }
        let row = div().absolute().top(px(12.)).left_0().right_0().flex().flex_col().items_center().gap(px(8.));
        (!chips.is_empty()).then(|| row.children(chips))
    }

    fn tool_note(&self) -> Option<&'static str> {
        match self.tool {
            Tool::Text if self.typing.is_none() => Some(t("Click where the text should go. Esc ends it.")),
            Tool::Place => Some(t("Click where it should go. Esc ends it.")),
            Tool::Seal => Some(t("Drag a frame for the signature or click a spot.")),
            _ => None,
        }
    }

    pub(super) fn veil_count(&self) -> SharedString {
        match self.veils.len() {
            0 => t("Drag over what should disappear").into(),
            count => many(count, "One spot marked", "{} spots marked").into(),
        }
    }

    pub(super) fn step(&mut self, text: &'static str, done: usize, all: usize, cx: &mut Context<Self>) {
        self.busy = Some((tf(text, &[&(done + 1).min(all), &all]).into(), done as f32 / all.max(1) as f32));
        cx.notify();
    }
}
