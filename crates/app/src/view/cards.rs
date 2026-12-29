use super::View;
use super::pens::{MARKS, PALETTE};
use crate::pointer::shield;
use crate::theme::Colors;
use crate::ui::widgets::{card, icon, split, tip, tool_button};
use gpui::{Context, Div, div, prelude::*, px};
use vibeview_core::ink::{Frame, frame};
use vibeview_core::model::{Face, Words};
use vibeview_lang::t;

const SIZES: &[f32] = &[6., 8., 9., 10., 11., 12., 14., 16., 18., 20., 24., 28., 32., 40., 48., 64., 80.];
const INKS: &[&str] = &["#17181b", "#e5484d", "#2fa866", "#2f7de1", "#7a5af8"];

impl View {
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

    fn style_bar(&self, words: &Words, color: &str, c: &Colors, cx: &mut Context<Self>) -> Div {
        let step = |id: &'static str, name: &'static str, title: &'static str, up: bool, cx: &mut Context<Self>| {
            tool_button(id, name, false, c).tooltip(tip(title, "")).on_click(cx.listener(move |view, _, _, cx| {
                view.restyle(cx, |words, _| {
                    let next = if up { SIZES.iter().find(|size| **size > words.size) } else { SIZES.iter().rev().find(|size| **size < words.size) };
                    words.size = next.copied().unwrap_or(words.size);
                })
            }))
        };
        let hand = words.face == Face::Hand;
        let face = tool_button("text-hand", "sign", hand, c).tooltip(tip(t("Handwriting"), "")).on_click(cx.listener(move |view, _, _, cx| {
            view.restyle(cx, |words, _| words.face = if hand { Face::Plain } else { Face::Hand });
        }));
        let dots = self.dots(INKS, Some(color), c, cx, |view, color, cx| view.restyle(cx, |_, now| *now = color.into()));
        let size = div().w(px(24.)).flex().justify_center().text_size(px(13.)).text_color(c.mid).child(format!("{}", words.size.round()));
        card(c)
            .child(step("text-less", "minus", t("Smaller"), false, cx))
            .child(size)
            .child(step("text-more", "plus", t("Bigger"), true, cx))
            .child(face)
            .child(split(c))
            .child(dots)
    }

    pub(super) fn picked_card(&self, c: &Colors, cx: &mut Context<Self>) -> Option<Div> {
        let styled = self.styled();
        if let (Some(typing), Some((words, color))) = (&self.typing, &styled) {
            let bar = self.style_bar(words, color, c, cx);
            return self.float(typing.page, &frame(&typing.stroke), 320., bar);
        }
        let area = self.picked_frame().filter(|_| self.drag.is_none() && self.seen().contains(&self.picked.page))?;
        let less = self.button("edit.delete", false, c, cx);
        if let Some((words, color)) = styled {
            return self.float(self.picked.page, &area, 360., self.style_bar(&words, &color, c, cx).child(split(c)).child(less));
        }
        if self.picks().all(|stroke| stroke.picture.is_some()) {
            return self.float(self.picked.page, &area, 50., card(c).child(less));
        }
        let dots = self.dots(PALETTE, None, c, cx, |view, color, cx| view.recolor(color, cx));
        let step = |id: &'static str, name: &'static str, title: &'static str, factor: f32, cx: &mut Context<Self>| {
            tool_button(id, name, false, c).tooltip(tip(title, "")).on_click(cx.listener(move |view, _, _, cx| view.rewidth(factor, cx)))
        };
        let thin = step("ink-less", "minus", t("Thinner"), 0.8, cx);
        let thick = step("ink-more", "plus", t("Thicker"), 1.25, cx);
        self.float(self.picked.page, &area, 440., card(c).child(dots).child(split(c)).child(thin).child(thick).child(split(c)).child(less))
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
