use super::bar::Pop;
use super::strokes::color_of;
use super::{Tool, View};
use crate::commands::{find, spell};
use crate::pointer::shield;
use crate::saved::{Quill, Saved};
use crate::theme::Colors;
use crate::ui::widgets::{card, choice, choices, icon, split, tip, tool_button};
use gpui::{Context, Div, Stateful, div, prelude::*, px};
use vibeview_core::ink::Frame;
use vibeview_core::model::Nib;
use vibeview_lang::t;

const PALETTE: &[&str] =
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
            .tooltip(tip(label, if on { t("click again to adjust") } else { "" }))
            .child(icon(name, 16., if on { c.accent } else { c.mid }))
            .child(div().w(px(16.)).h(px(4.)).rounded_full().bg(color_of(&quill.color)).when(hard, |line| line.border_1().border_color(c.low)))
            .on_click(cx.listener(move |view, _, _, cx| {
                let again = view.tool == Tool::Pen && view.shelf.read(cx).saved.quill == index;
                let pop = (again && view.pop != Some(Pop::Quill)).then_some(Pop::Quill);
                view.shelf.update(cx, |shelf, cx| shelf.set(cx, |saved| saved.quill = index));
                view.choose(Tool::Pen, cx);
                view.pop = pop;
            }))
    }

    pub(super) fn pens(&self, saved: &Saved, roomy: bool, c: &Colors, cx: &mut Context<Self>) -> Div {
        let plus = tool_button("quill-plus", "plus", false, c).tooltip(tip(t("Add pen"), "")).on_click(cx.listener(|view, _, _, cx| {
            view.shelf.update(cx, |shelf, cx| {
                shelf.set(cx, |saved| {
                    let new = saved.quills.get(saved.quill).cloned().unwrap_or_default();
                    saved.quills.push(new);
                    saved.quill = saved.quills.len() - 1;
                });
            });
            view.choose(Tool::Pen, cx);
            view.pop = Some(Pop::Quill);
        }));
        let shown = saved.quills.iter().enumerate().filter(|(index, _)| roomy || *index == saved.quill);
        let quills: Vec<_> = shown
            .map(|(index, quill)| {
                let button = self.quill(index, quill, saved.quill, c, cx);
                if index != saved.quill {
                    return div().flex_none().child(button);
                }
                let body = self.quill_card(quill, saved.quills.len() > 1, c, cx);
                self.over(Pop::Quill, button, || body, cx)
            })
            .collect();
        div().flex().flex_none().gap(px(1.)).children(quills).when(roomy && saved.quills.len() < 7, |bar| bar.child(plus))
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

    fn dots(&self, colors: &'static [&'static str], now: Option<&str>, c: &Colors, cx: &mut Context<Self>, pick: Pick) -> Div {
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

    fn quill_card(&self, quill: &Quill, many: bool, c: &Colors, cx: &mut Context<Self>) -> Div {
        let marker = quill.nib == Nib::Marker;
        let sizes = if marker { [8., 13., 20., 30.] } else { [1., 1.8, 3., 5.] };
        let sizes: Vec<_> = sizes
            .into_iter()
            .enumerate()
            .map(|(index, size)| {
                let on = (quill.width - size).abs() < 0.1;
                let show = if marker { size * 0.7 } else { size * 2.4 + 1. };
                tool_button(("size", index), "", on, c)
                    .relative()
                    .child(div().absolute().size(px(show)).rounded_full().bg(color_of(&quill.color)).border_1().border_color(c.line))
                    .on_click(cx.listener(move |view, _, _, cx| view.set_quill(cx, |quill| quill.width = size)))
            })
            .collect();
        let nib = |id: &'static str, name: &'static str, nib: Nib, width: f32, title: &'static str, cx: &mut Context<Self>| {
            tool_button(id, name, quill.nib == nib, c).tooltip(tip(title, "")).on_click(cx.listener(move |view, _, _, cx| {
                view.set_quill(cx, |quill| {
                    if quill.nib != nib {
                        (quill.nib, quill.width) = (nib, width);
                    }
                });
            }))
        };
        let less = tool_button("quill-less", "trash", false, c).tooltip(tip(t("Remove pen"), "")).on_click(cx.listener(|view, _, _, cx| {
            view.pop = None;
            view.shelf.update(cx, |shelf, cx| {
                shelf.set(cx, |saved| {
                    saved.quills.remove(saved.quill);
                    saved.quill = saved.quill.saturating_sub(1);
                });
            });
        }));
        let row = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(nib("nib-pen", "pen", Nib::Pen, 1.8, t("Pen"), cx))
            .child(nib("nib-marker", "marker", Nib::Marker, 13., t("Highlighter"), cx))
            .child(split(c))
            .children(sizes)
            .child(div().flex_1())
            .when(many, |row| row.child(less));
        let dots = self.dots(PALETTE, Some(&quill.color), c, cx, |view, color, cx| view.set_quill(cx, |quill| quill.color = color.into()));
        card(c).p(px(8.)).flex().flex_col().gap(px(6.)).child(row).child(dots)
    }

    fn set_quill(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Quill)) {
        self.shelf.update(cx, |shelf, cx| {
            shelf.set(cx, |saved| {
                if let Some(quill) = saved.quills.get_mut(saved.quill) {
                    change(quill);
                }
            });
        });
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

    fn float(&self, page: usize, frame: &Frame, wide: f32, bar: Div) -> Option<Div> {
        let area = self.screen(page, frame);
        let (at, room) = (area.origin - self.area.origin, self.area.size);
        if !area.intersects(&self.area) {
            return None;
        }
        let left = (at.x + (area.size.width - px(wide)) / 2.).min(room.width - px(wide + 8.)).max(px(8.));
        let above = at.y - px(56.);
        let below = (at.y + area.size.height + px(16.)).min(room.height - px(110.)).max(px(8.));
        let high = if above > px(6.) { above.min(room.height - px(110.)) } else { below };
        let bar = bar.relative().occlude().child(shield()).p(px(5.)).flex().items_center().gap(px(2.));
        Some(div().absolute().left(left).top(high).w(px(wide)).flex().justify_center().child(bar))
    }

    pub(super) fn picked_card(&self, c: &Colors, cx: &mut Context<Self>) -> Option<Div> {
        let frame = self.picked_frame().filter(|_| self.drag.is_none() && self.seen().contains(&self.picked.page))?;
        let dots = self.dots(PALETTE, None, c, cx, |view, color, cx| view.recolor(color, cx));
        let bar = card(c).child(dots).child(split(c)).child(self.button("edit.delete", false, c, cx));
        self.float(self.picked.page, &frame, 370., bar)
    }

    pub(super) fn chosen_card(&self, c: &Colors, cx: &mut Context<Self>) -> Option<Div> {
        self.chosen.as_ref().filter(|chosen| chosen.done && self.drag.is_none())?;
        let areas = |page: usize| self.chosen_areas(page).into_iter().fold(Frame::NONE, Frame::join);
        let (page, frame) = self.seen().map(|page| (page, areas(page))).find(|(_, frame)| !frame.is_empty())?;
        let dots = self.dots(MARKS, None, c, cx, |view, color, cx| view.highlight(color, cx));
        let bar = card(c).child(icon("marker", 15., c.low).mx(px(4.))).child(dots).child(split(c)).child(self.button("edit.copy", false, c, cx));
        self.float(page, &frame, 220., bar)
    }
}
