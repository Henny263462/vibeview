use super::widgets::{choice, choices};
use super::window::Main;
use crate::shelf::shelf;
use crate::theme::{Colors, colors};
use gpui::{App, Bounds, Context, Div, FontWeight, ScrollStrategy, SharedString, Stateful, Window, canvas, div, img, prelude::*, px, uniform_list};
use std::ops::Range;
use vibeview_core::doc::Aim;
use vibeview_core::model::Nib;
use vibeview_lang::t;

const FOOT: f32 = 26.;

impl Main {
    fn lists(&self, cx: &Context<Self>) -> bool {
        shelf(cx).read(cx).saved.chapters && self.view().is_some_and(|view| !view.read(cx).chapters.is_empty())
    }

    fn chapter_here(&self, cx: &Context<Self>) -> Option<usize> {
        let view = self.view()?;
        let (view, page) = (view.read(cx), view.read(cx).page());
        view.chapters.iter().rposition(|chapter| matches!(chapter.aim, Some(Aim::Page(at, _)) if at <= page))
    }

    pub(super) fn follow(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.view() else { return };
        let row = if self.lists(cx) { self.chapter_here(cx) } else { Some(view.read(cx).page()) };
        if let Some(row) = row {
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    pub(super) fn side(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let lists = self.lists(cx);
        let view = self.view();
        let chapters = view.as_ref().map_or(0, |view| view.read(cx).chapters.len());
        let pages = view.as_ref().map_or(0, |view| view.read(cx).pages());
        let options = [(t("Pages"), false), (t("Contents"), true)].map(|(label, value)| {
            choice(label, lists == value, c).flex_1().justify_center().on_click(cx.listener(move |main, _, _, cx| {
                shelf(cx).update(cx, |shelf, cx| shelf.set(cx, |saved| saved.chapters = value));
                main.follow(cx);
            }))
        });
        let count = if lists { chapters } else { pages };
        let list = uniform_list(
            if lists { "chapters" } else { "thumbs" },
            count,
            cx.processor(move |main, range: Range<usize>, _, cx| {
                let c = colors(cx);
                let here = if lists { main.chapter_here(cx) } else { main.view().map(|view| view.read(cx).page()) };
                range.map(|index| if lists { main.chapter(index, here, &c, cx) } else { main.thumb(index, here, &c, cx) }).collect::<Vec<_>>()
            }),
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .pl(px(8.))
            .when(chapters > 0, |side| side.child(choices(c).mb(px(8.)).children(options)))
            .child(list.flex_1().min_h_0().w_full().track_scroll(&self.scroll))
    }

    fn chapter(&self, index: usize, here: Option<usize>, c: &Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let row = div().id(("chapter", index));
        let Some(view) = self.view() else { return row };
        let Some(chapter) = view.read(cx).chapters.get(index).cloned() else { return row };
        let (on, hover) = (here == Some(index), c.hover);
        let page = if let Some(Aim::Page(page, _)) = &chapter.aim { (page + 1).to_string() } else { String::new() };
        row.h(px(30.))
            .w_full()
            .pr(px(8.))
            .pl(px(9. + 13. * chapter.level.min(6) as f32))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(7.))
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(if chapter.level == 0 || on { c.text } else { c.mid })
            .when(chapter.level == 0, |row| row.font_weight(FontWeight::MEDIUM))
            .when(on, |row| row.bg(c.hover))
            .hover(move |style| style.bg(hover))
            .child(div().flex_1().min_w_0().truncate().child(SharedString::from(chapter.title.clone())))
            .child(div().flex_none().text_size(px(11.5)).text_color(c.low).child(page))
            .on_click(move |_, _, cx| {
                if let Some(aim) = &chapter.aim {
                    view.update(cx, |view, cx| view.follow(aim, cx));
                }
            })
    }

    fn thumb(&self, index: usize, here: Option<usize>, c: &Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let row = div().id(("thumb", index));
        let Some(view) = self.view().filter(|view| index < view.read(cx).pages()) else { return row };
        let wide = (shelf(cx).read(cx).saved.side_width - 52.).min(240.);
        let first = view.read(cx).size_of(0);
        let high = (wide * first.1 / first.0).min(wide * 1.5).max(wide * 0.4);
        let page = view.read(cx).size_of(index);
        let grow = (wide / page.0).min(high / page.1);
        let image = view.update(cx, |view, _| view.thumb(index));
        let on = here == Some(index);
        let ink = |nib: Nib| {
            let painter = view.clone();
            let paint = move |area: Bounds<_>, (), window: &mut Window, cx: &mut App| {
                window.paint_layer(|window| painter.update(cx, |view, _| view.paint_small(index, nib, area, window)));
            };
            canvas(|_, _, _| {}, paint).absolute().top_0().left_0().size_full()
        };
        let sheet = div()
            .relative()
            .w(px(page.0 * grow))
            .h(px(page.1 * grow))
            .bg(gpui::white())
            .overflow_hidden()
            .child(ink(Nib::Marker))
            .children(image.map(|image| img(image).absolute().top_0().left_0().w(px(page.0 * grow)).h(px(page.1 * grow))))
            .child(ink(Nib::Pen));
        row.h(px(high + FOOT + 14.))
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .cursor_pointer()
            .child(
                div().h(px(high + 8.)).flex().items_center().child(
                    div()
                        .p(px(2.))
                        .rounded(px(4.))
                        .border_2()
                        .border_color(if on { c.main.into() } else { gpui::transparent_black() })
                        .child(div().border_1().border_color(c.line).child(sheet)),
                ),
            )
            .child(
                div()
                    .h(px(FOOT - 4.))
                    .flex()
                    .items_center()
                    .text_size(px(12.))
                    .text_color(if on { c.accent } else { c.low })
                    .when(on, |label| label.font_weight(FontWeight::SEMIBOLD))
                    .child((index + 1).to_string()),
            )
            .on_click(move |_, _, cx| view.update(cx, |view, cx| view.jump(index, None, cx)))
    }
}
