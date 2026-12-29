use super::{Drag, View};
use crate::theme::Colors;
use gpui::{ClipboardItem, Context, MouseDownEvent, Pixels, Point, Window, fill, px};
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;
use vibeview_core::ink::{Frame, Spot};
use vibeview_core::model::{Nib, Stroke};
use vibeview_lang::t;

type Place = (usize, usize);

pub struct Chosen {
    from: Place,
    to: Place,
    pub done: bool,
}

impl Chosen {
    fn ends(&self) -> (Place, Place) {
        (self.from.min(self.to), self.from.max(self.to))
    }
}

impl View {
    pub(super) fn begin_select(&mut self, page: usize, spot: Spot, event: &MouseDownEvent) {
        let Some(text) = self.texts.get(&page).filter(|text| !text.letters.is_empty()) else {
            self.chosen = None;
            return self.drag = Some(Drag::Select(None));
        };
        let at = text.near(spot);
        let here = at.saturating_sub((at > 0 && text.letters.get(at).is_none_or(|letter| !letter.frame.holds(spot))) as usize);
        let range = match event.click_count {
            2 => Some(text.word(here)),
            3.. => Some(text.line(here)),
            _ => None,
        };
        if let Some(range) = range.filter(|range| !range.is_empty()) {
            self.chosen = Some(Chosen { from: (page, range.start), to: (page, range.end), done: true });
            return self.drag = Some(Drag::Select(None));
        }
        if let Some(chosen) = self.chosen.as_mut().filter(|_| event.modifiers.shift) {
            (chosen.to, chosen.done) = ((page, at), false);
            return self.drag = Some(Drag::Select(Some(chosen.from)));
        }
        self.chosen = None;
        self.drag = Some(Drag::Select(text.over(spot, 14.).then_some((page, at))));
    }

    pub(super) fn select_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(Drag::Select(Some(from))) = self.drag else { return };
        let (page, spot) = self.leaf(at);
        let Some(text) = self.texts.get(&page).filter(|text| !text.letters.is_empty()) else { return };
        let to = (page, text.near(spot));
        self.chosen = (from != to).then_some(Chosen { from, to, done: false });
        let past = if at.y > self.area.bottom() - px(24.) {
            -14.
        } else if at.y < self.area.top() + px(24.) {
            14.
        } else {
            0.
        };
        self.holding = (past != 0.).then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let _ = this.update(cx, |view, cx| {
                    view.scroll(gpui::point(px(0.), px(past)), cx);
                    let mouse = view.mouse;
                    view.select_to(mouse, cx);
                });
            })
        });
        cx.notify();
    }

    pub(super) fn end_select(&mut self) {
        self.holding = None;
        if let Some(chosen) = &mut self.chosen {
            chosen.done = true;
        }
    }

    fn part(&self, page: usize) -> Option<Range<usize>> {
        let (from, to) = self.chosen.as_ref()?.ends();
        if page < from.0 || page > to.0 {
            return None;
        }
        let last = self.texts.get(&page)?.letters.len();
        Some(if page == from.0 { from.1 } else { 0 }..if page == to.0 { to.1 } else { last })
    }

    pub(super) fn chosen_areas(&self, page: usize) -> Vec<Frame> {
        self.part(page).and_then(|range| Some(self.texts.get(&page)?.areas(range))).unwrap_or_default()
    }

    pub(super) fn is_chosen(&self, page: usize, spot: Spot) -> bool {
        self.chosen.is_some() && self.chosen_areas(page).iter().any(|area| area.holds(spot))
    }

    pub fn has_text(&self) -> bool {
        self.chosen.is_some()
    }

    pub(super) fn chosen_pages(&self) -> Range<usize> {
        self.chosen.as_ref().map_or(0..0, |chosen| chosen.ends().0.0..chosen.ends().1.0 + 1)
    }

    pub fn chosen_text(&self) -> String {
        let parts = self.chosen_pages().filter_map(|page| Some(self.texts.get(&page)?.part(self.part(page)?).trim_end().to_string()));
        parts.collect::<Vec<_>>().join("\n")
    }

    pub(super) fn copy(&mut self, cx: &mut Context<Self>) {
        let text = self.chosen_text();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            cx.emit(super::Said::Note(t("Copied").into()));
        }
    }

    pub(super) fn choose_all(&mut self, cx: &mut Context<Self>) {
        let page = self.page();
        if let Some(text) = self.texts.get(&page).filter(|text| !text.letters.is_empty()) {
            self.chosen = Some(Chosen { from: (page, 0), to: (page, text.letters.len()), done: true });
            cx.notify();
        }
    }

    pub(super) fn highlight(&mut self, color: &str, cx: &mut Context<Self>) {
        if self.chosen.is_none() || !self.may_draw(cx) {
            return;
        }
        self.keep_past();
        for page in self.chosen_pages() {
            let areas = self.chosen_areas(page);
            if areas.is_empty() {
                continue;
            }
            let stroke = Stroke { id: vibeview_core::fresh(), tool: Nib::Marker, color: color.into(), areas, ..Stroke::default() };
            Arc::make_mut(&mut self.strokes[page]).push(Arc::new(stroke));
        }
        self.chosen = None;
        self.save_rescue(cx);
        cx.notify();
    }

    pub(super) fn paint_chosen(&self, page: usize, c: &Colors, window: &mut Window) {
        for area in self.chosen_areas(page) {
            window.paint_quad(fill(self.screen(page, &area), c.pick).corner_radii(px(2.)));
        }
    }
}
