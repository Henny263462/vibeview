use super::bar::Pop;
use super::strokes::color_of;
use super::{Tool, View};
use crate::commands::{find, spell};
use crate::saved::{Quill, Saved};
use crate::theme::Colors;
use crate::ui::widgets::{card, choice, choices, icon, tip, tool_button};
use gpui::{Context, Div, MouseButton, Stateful, div, prelude::*, px};
use vibeview_core::model::Nib;
use vibeview_lang::t;

pub const PALETTE: &[&str] =
    &["#17181b", "#6b7280", "#e5484d", "#d9501c", "#f0a020", "#ffd14a", "#2fa866", "#14a3b8", "#2f7de1", "#7a5af8", "#d6409f", "#8d5a3a"];
pub const MARKS: &[&str] = &["#ffd14a", "#7ddc8a", "#7cc4ff", "#ff9ec4", "#ffb35c"];

type Pick = fn(&mut View, &'static str, &mut Context<View>);

impl View {
    fn quill(&self, index: usize, quill: &Quill, now: usize, c: &Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let on = self.tool == Tool::Pen && index == now;
        let hover = if on { c.soft } else { c.hover };
        let hard = c.dark && color_of(&quill.color).l < 0.2;
        let marker = quill.nib == Nib::Marker;
        let (name, label) = if marker { ("marker", t("Highlighter")) } else { ("pen", t("Pen")) };
        div()
            .id(("quill", index))
            .size(px(30.))
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(2.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(on, |button| button.bg(c.soft))
            .hover(move |style| style.bg(hover))
            .tooltip(tip(label, if on { t("click again to edit") } else { t("right click to edit") }))
            .child(icon(name, 16., if on { c.accent } else { c.mid }))
            .child(div().w(px(16.)).h(px(4.)).rounded_full().bg(color_of(&quill.color)).when(hard, |line| line.border_1().border_color(c.low)))
            .on_click(cx.listener(move |view, _, _, cx| {
                let again = view.tool == Tool::Pen && view.shelf.read(cx).saved.quill == index;
                let pop = (again && view.pop != Some(Pop::Quill)).then_some(Pop::Quill);
                view.shelf.update(cx, |shelf, cx| shelf.set(cx, |saved| saved.quill = index));
                view.choose(Tool::Pen, cx);
                view.pop = pop;
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |view, _, _, cx| {
                    view.shelf.update(cx, |shelf, cx| shelf.set(cx, |saved| saved.quill = index));
                    view.choose(Tool::Pen, cx);
                    view.pop = Some(Pop::Quill);
                }),
            )
    }

    pub(super) fn pens(&self, saved: &Saved, roomy: bool, c: &Colors, cx: &mut Context<Self>) -> Div {
        let plus = tool_button("quill-plus", "plus", false, c).tooltip(tip(t("Add pen"), "")).on_click(cx.listener(|view, _, _, cx| {
            view.add_quill(cx);
        }));
        let (open, hover) = (self.pop == Some(Pop::Quill), c.hover);
        let more = div()
            .id("quill-more")
            .w(px(18.))
            .h(px(30.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .when(open, |button| button.bg(c.soft))
            .hover(move |style| style.bg(hover))
            .tooltip(tip(t("Edit pen"), ""))
            .child(icon("up", 12., if open { c.accent } else { c.low }))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.choose(Tool::Pen, cx);
                view.pop = (!open).then_some(Pop::Quill);
            }));
        let mut more = Some(more);
        let shown = saved.quills.iter().enumerate().filter(|(index, _)| roomy || *index == saved.quill);
        let quills: Vec<_> = shown
            .map(|(index, quill)| {
                let button = self.quill(index, quill, saved.quill, c, cx);
                if index != saved.quill {
                    return div().flex_none().child(button);
                }
                let body = self.quill_card(quill, index, saved.quills.len(), c, cx);
                self.over(Pop::Quill, button, || body, cx).flex().child(more.take().expect("one pen"))
            })
            .collect();
        div().flex().flex_none().gap(px(1.)).children(quills).when(roomy && saved.quills.len() < super::quill::MOST, |bar| bar.child(plus))
    }

    pub(super) fn rubber(&self, saved: &Saved, c: &Colors, cx: &mut Context<Self>) -> Div {
        let command = find("tool.rub").expect("command");
        let button = tool_button("tool.rub", command.icon, self.tool == Tool::Rub, c).tooltip(tip(command.name(), spell(command.keys))).on_click(
            cx.listener(|view, _, _, cx| {
                let again = view.tool == Tool::Rub && view.pop != Some(Pop::Rub);
                view.choose(Tool::Rub, cx);
                view.pop = again.then_some(Pop::Rub);
            }),
        );
        let body = self.rub_card(saved.rub_parts, c, cx);
        self.over(Pop::Rub, button, || body, cx)
    }

    pub(super) fn dots(&self, colors: &'static [&'static str], now: Option<&str>, c: &Colors, cx: &mut Context<Self>, pick: Pick) -> Div {
        let dots: Vec<_> = colors
            .iter()
            .enumerate()
            .map(|(index, color)| {
                let on = now == Some(*color);
                let edge = if c.dark { c.low } else { c.line };
                div()
                    .id(("color", index))
                    .size(px(24.))
                    .p(px(3.))
                    .rounded_full()
                    .border_2()
                    .border_color(if on { c.main.into() } else { gpui::transparent_black() })
                    .cursor_pointer()
                    .child(div().size_full().rounded_full().bg(color_of(color)).border_1().border_color(edge))
                    .on_click(cx.listener(move |view, _, _, cx| pick(view, color, cx)))
            })
            .collect();
        div().flex().gap(px(2.)).children(dots)
    }

    fn rub_card(&self, parts: bool, c: &Colors, cx: &mut Context<Self>) -> Div {
        let options = [(t("Whole strokes"), false), (t("Only what it touches"), true)].map(|(label, value)| {
            choice(label, parts == value, c).on_click(cx.listener(move |view, _, _, cx| {
                view.pop = None;
                view.shelf.update(cx, |shelf, cx| shelf.set(cx, |saved| saved.rub_parts = value));
            }))
        });
        card(c).p(px(4.)).child(choices(c).children(options))
    }
}
