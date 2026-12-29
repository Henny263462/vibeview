use super::settings::CLAIM;
use super::widgets::{heading, icon, link, logo, main_button};
use super::window::Main;
use crate::shelf::shelf;
use crate::theme::Colors;
use gpui::{Context, Div, FontWeight, SharedString, Stateful, div, prelude::*, px};
use std::path::PathBuf;
use vibeview_lang::t;

const SHOWN: usize = 7;

impl Main {
    fn recent(&self, index: usize, path: PathBuf, c: &Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let (hover, line) = (c.hover, c.line);
        let name = SharedString::from(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
        let place = path.parent().unwrap_or(&path).display().to_string();
        let gone = path.clone();
        div()
            .id(("recent", index))
            .group("recent")
            .h(px(44.))
            .px(px(13.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(icon("pdf", 17., c.accent))
            .child(div().max_w(px(270.)).truncate().font_weight(FontWeight::MEDIUM).child(name))
            .child(div().flex_1().min_w_0().truncate().text_size(px(12.)).text_color(c.low).child(place))
            .when(self.rescued.contains(&path), |row| {
                row.child(div().flex_none().text_size(px(12.)).text_color(c.accent).child(t("Unsaved changes")))
            })
            .child(
                div()
                    .id(("forget", index))
                    .p(px(4.))
                    .rounded(px(6.))
                    .invisible()
                    .group_hover("recent", |style| style.visible())
                    .hover(move |style| style.bg(line))
                    .child(icon("x", 13., c.low))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        shelf(cx).update(cx, |shelf, cx| shelf.set(cx, |saved| saved.recent.retain(|recent| recent.path != gone)));
                    })),
            )
            .on_click(cx.listener(move |main, _, window, cx| main.open(vec![path.clone()], window, cx)))
    }

    pub(super) fn blank(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let paths: Vec<PathBuf> = shelf(cx).read(cx).saved.recent.iter().take(SHOWN).map(|recent| recent.path.clone()).collect();
        let rows: Vec<_> = paths.into_iter().enumerate().map(|(index, path)| self.recent(index, path, c, cx)).collect();
        let claim =
            link("claim", t("Open PDFs with VibeView by default"), c).on_click(cx.listener(|main, _, window, cx| main.settings(CLAIM, window, cx)));
        let page = div()
            .w(px(520.))
            .pb(px(30.))
            .flex()
            .flex_col()
            .child(div().flex().justify_center().child(logo(62., cx)))
            .child(div().pt(px(18.)).flex().justify_center().text_size(px(25.)).line_height(px(32.)).font_weight(FontWeight::BOLD).child("VibeView"))
            .child(div().pt(px(5.)).pb(px(22.)).flex().justify_center().text_color(c.mid).child(t("Drop a PDF here or open one.")))
            .child(
                div()
                    .flex()
                    .justify_center()
                    .child(main_button("open", t("Open PDF"), c).w(px(220.)).on_click(cx.listener(|main, _, window, cx| main.ask_files(window, cx)))),
            )
            .when(!self.chosen, |page| page.child(div().pt(px(14.)).flex().justify_center().child(claim)))
            .when(!rows.is_empty(), |page| page.child(div().pt(px(26.)).pb(px(5.)).px(px(13.)).child(heading(t("Recent"), c))).children(rows));
        div().size_full().flex().items_center().justify_center().child(page)
    }
}
