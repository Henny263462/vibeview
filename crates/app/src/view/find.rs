use super::View;
use crate::theme::Colors;
use crate::ui::widgets::{card, icon, small_icon, tip};
use gpui::{Context, Div, Entity, KeyDownEvent, Subscription, Window, div, fill, prelude::*, px};
use gpui_component::input::{Input, InputEvent, InputState};
use std::collections::BTreeMap;
use std::ops::Range;
use vibeview_core::ink::Frame;
use vibeview_core::text::Needle;
use vibeview_lang::{t, tf};

pub struct Find {
    query: Entity<InputState>,
    needle: Option<Needle>,
    found: BTreeMap<usize, Vec<Range<usize>>>,
    now: Option<(usize, usize)>,
    from: usize,
    _watch: Subscription,
}

impl Find {
    fn count(&self) -> usize {
        self.found.values().map(Vec::len).sum()
    }

    fn place(&self) -> usize {
        self.now.map_or(0, |(page, index)| self.found.range(..page).map(|(_, hits)| hits.len()).sum::<usize>() + index + 1)
    }

    fn near(&self, page: usize) -> Option<(usize, usize)> {
        let next = self.found.range(page..).next().or_else(|| self.found.iter().next())?;
        Some((*next.0, 0))
    }
}

impl View {
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = Some(self.chosen_text()).filter(|text| !text.is_empty() && !text.contains('\n') && text.len() < 200);
        if self.find.is_none() {
            let query = cx.new(|cx| InputState::new(window, cx).placeholder(t("Find in this PDF")));
            let watch = cx.subscribe(&query, |view, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    view.look_for(cx);
                }
            });
            self.find = Some(Find { query, needle: None, found: BTreeMap::new(), now: None, from: 0, _watch: watch });
        }
        let Some(find) = &self.find else { return };
        find.query.clone().update(cx, |query, cx| {
            if let Some(text) = chosen {
                query.set_value(text, window, cx);
            }
            query.focus(window, cx);
            query.select_all(window, cx);
        });
        self.look_for(cx);
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find = None;
        window.focus(&self.focus.clone(), cx);
        cx.notify();
    }

    fn look_for(&mut self, cx: &mut Context<Self>) {
        let page = self.page();
        let Some(find) = &mut self.find else { return };
        find.needle = Needle::new(&find.query.read(cx).value());
        (find.from, find.now) = (page, None);
        find.found.clear();
        if let Some(needle) = &find.needle {
            let hits = self.texts.iter().map(|(page, text)| (*page, needle.hits(text)));
            find.found = hits.filter(|(_, hits)| !hits.is_empty()).collect();
        }
        find.now = find.near(page);
        self.show_found(cx);
    }

    pub(super) fn find_again(&mut self, cx: &mut Context<Self>) {
        let pages: Vec<usize> = self.texts.keys().copied().collect();
        let Some(find) = &mut self.find else { return };
        (find.now, find.from) = (None, 0);
        find.found.clear();
        pages.into_iter().for_each(|page| self.look_in(page, cx));
    }

    pub(super) fn look_in(&mut self, page: usize, cx: &mut Context<Self>) {
        let (Some(find), Some(text)) = (&mut self.find, self.texts.get(&page)) else { return };
        let hits = find.needle.as_ref().map(|needle| needle.hits(text)).unwrap_or_default();
        if hits.is_empty() {
            return;
        }
        find.found.insert(page, hits);
        if find.now.is_none() {
            find.now = find.near(find.from);
            self.show_found(cx);
        }
    }

    pub(super) fn unread(&self) -> impl Iterator<Item = usize> + use<'_> {
        let from = self.find.as_ref().filter(|find| find.needle.is_some()).map(|find| find.from);
        let (from, count) = from.map_or((0, 0), |from| (from, self.pages()));
        (from..count).chain(0..from).filter(|page| !self.texts.contains_key(page))
    }

    pub(super) fn next_found(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else { return };
        let Some((page, index)) = find.now else { return };
        let here = find.found.get(&page).map_or(0, Vec::len);
        find.now = if on && index + 1 < here {
            Some((page, index + 1))
        } else if on {
            find.near(page + 1)
        } else if index > 0 {
            Some((page, index - 1))
        } else {
            let before = find.found.range(..page).next_back().or_else(|| find.found.iter().next_back());
            before.map(|(page, hits)| (*page, hits.len() - 1))
        };
        self.show_found(cx);
    }

    fn show_found(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some((page, index)) = self.find.as_ref().and_then(|find| find.now) else { return };
        let range = self.find.as_ref().and_then(|find| find.found.get(&page)?.get(index).cloned());
        let areas = range.and_then(|range| Some(self.texts.get(&page)?.areas(range))).unwrap_or_default();
        let frame = areas.into_iter().fold(Frame::NONE, Frame::join);
        if !frame.is_empty() {
            self.show_frame(page, &frame, cx);
        }
    }

    pub(super) fn paint_found(&self, page: usize, c: &Colors, window: &mut Window) {
        let (Some(find), Some(text)) = (&self.find, self.texts.get(&page)) else { return };
        for (index, range) in find.found.get(&page).into_iter().flatten().enumerate() {
            let on = find.now == Some((page, index));
            let color = if on { gpui::Hsla::from(c.main).opacity(0.5) } else { gpui::rgba(0xffc80066).into() };
            for area in text.areas(range.clone()) {
                window.paint_quad(fill(self.screen(page, &area), color).corner_radii(px(2.)));
            }
        }
    }

    fn find_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let shift = event.keystroke.modifiers.shift;
        match event.keystroke.key.as_str() {
            "escape" => self.close_find(window, cx),
            "enter" | "f3" => self.next_found(!shift, cx),
            "down" => self.next_found(true, cx),
            "up" => self.next_found(false, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn find_bar(&self, c: &Colors, cx: &mut Context<Self>) -> Option<Div> {
        let find = self.find.as_ref()?;
        let reading = self.unread().next().is_some();
        let count = match find.count() {
            _ if find.needle.is_none() => String::new(),
            0 if reading => t("Searching …").into(),
            0 => t("Nothing found").into(),
            many => tf("{} of {}", &[&find.place(), &format!("{many}{}", if reading { " …" } else { "" })]),
        };
        let row = card(c)
            .relative()
            .occlude()
            .child(crate::pointer::shield())
            .px(px(10.))
            .w(px(380.))
            .h(px(42.))
            .flex()
            .items_center()
            .gap(px(4.))
            .text_size(px(13.))
            .child(icon("search", 15., c.low))
            .child(div().flex_1().min_w_0().child(Input::new(&find.query).appearance(false).bordered(false).focus_bordered(false).h(px(28.))))
            .child(div().flex_none().text_size(px(12.)).text_color(c.low).child(count))
            .child(
                small_icon("find-up", "up", c)
                    .tooltip(tip(t("Previous match"), t("Shift Enter")))
                    .on_click(cx.listener(|view, _, _, cx| view.next_found(false, cx))),
            )
            .child(
                small_icon("find-down", "down", c)
                    .tooltip(tip(t("Next match"), t("Enter")))
                    .on_click(cx.listener(|view, _, _, cx| view.next_found(true, cx))),
            )
            .child(
                small_icon("find-shut", "x", c)
                    .tooltip(tip(t("Close"), "Esc"))
                    .on_click(cx.listener(|view, _, window, cx| view.close_find(window, cx))),
            );
        Some(div().absolute().top(px(12.)).right(px(22.)).capture_key_down(cx.listener(Self::find_key)).child(row))
    }
}
