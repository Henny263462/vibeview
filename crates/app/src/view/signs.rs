use super::View;
use super::bar::Pop;
use super::put::{framed, moved, picture, whole};
use super::strokes::Place;
use crate::saved::folder;
use crate::theme::Colors;
use crate::ui::widgets::{card, icon, quiet_button};
use gpui::{Bounds, Context, Div, Pixels, Window, canvas, div, prelude::*, px};
use vibeview_core::model::Stroke;
use vibeview_lang::t;

#[derive(Clone)]
pub struct Sign {
    pub id: String,
    pub strokes: Vec<Stroke>,
}

pub fn load() -> Vec<Sign> {
    let mut files: Vec<_> = std::fs::read_dir(folder().join("signs")).into_iter().flatten().flatten().map(|file| file.path()).collect();
    files.sort();
    let read = |path: &std::path::PathBuf| {
        let strokes = match path.extension()?.to_str()? {
            "json" => vibeview_core::files::read_json(path).ok()?,
            "png" => vec![framed(picture(path).ok()?, 460.)],
            _ => return None,
        };
        Some(Sign { id: path.file_stem()?.to_string_lossy().into_owned(), strokes })
    };
    files.iter().filter_map(read).filter(|sign| !sign.strokes.is_empty()).collect()
}

pub fn store(strokes: &[Stroke]) -> anyhow::Result<()> {
    let place = folder().join("signs").join(vibeview_core::fresh());
    match strokes.first().and_then(|stroke| stroke.picture.as_ref()).and_then(|picture| super::image::pixels(picture)) {
        Some(image) => {
            std::fs::create_dir_all(folder().join("signs"))?;
            Ok(image.save(place.with_extension("png"))?)
        }
        None => vibeview_core::files::write_json(&place.with_extension("json"), &strokes),
    }
}

pub fn sized(strokes: &[Stroke], wide: f32, high: f32) -> Vec<Stroke> {
    let area = whole(strokes);
    moved(strokes, [0., 0.], (wide / area.wide()).min(high / area.high()))
}

impl View {
    pub(super) fn show_signs(&mut self, cx: &mut Context<Self>) {
        if !self.may_draw(cx) {
            return;
        }
        self.signs = load();
        if self.signs.is_empty() {
            self.new_sign()
        } else {
            self.pop = Some(Pop::Signs)
        }
        cx.notify();
    }

    pub(super) fn show_strokes(
        &self,
        id: impl Into<gpui::ElementId>,
        strokes: Vec<Stroke>,
        wide: f32,
        high: f32,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let view = cx.entity().clone();
        let strokes = if strokes.is_empty() { strokes } else { sized(&strokes, wide - 22., high - 16.) };
        let paint = move |area: Bounds<Pixels>, (), window: &mut Window, cx: &mut gpui::App| {
            let place = Place { zoom: 1., origin: area.center() };
            view.update(cx, |view, _| strokes.iter().for_each(|stroke| view.paint_loose(stroke, place, false, 1., window)));
        };
        div().id(id).w(px(wide)).h(px(high)).rounded(px(8.)).bg(gpui::white()).child(canvas(|_, _, _| {}, paint).size_full())
    }

    pub(super) fn sign_card(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let (line, main) = (c.line, c.main);
        let tiles: Vec<_> = self
            .signs
            .iter()
            .enumerate()
            .map(|(index, sign)| {
                let (strokes, id) = (sign.strokes.clone(), sign.id.clone());
                let less = div()
                    .id(("sign-less", index))
                    .absolute()
                    .top(px(4.))
                    .right(px(4.))
                    .p(px(3.))
                    .rounded(px(5.))
                    .bg(c.panel)
                    .invisible()
                    .group_hover("sign", |style| style.visible())
                    .child(icon("trash", 13., c.danger))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        cx.stop_propagation();
                        for ending in ["json", "png"] {
                            let _ = std::fs::remove_file(folder().join("signs").join(format!("{id}.{ending}")));
                        }
                        view.signs = load();
                        view.pop = view.pop.filter(|_| !view.signs.is_empty());
                        cx.notify();
                    }));
                let tile = self.show_strokes(("sign", index), sign.strokes.clone(), 208., 74., cx);
                tile.group("sign")
                    .relative()
                    .border_1()
                    .border_color(line)
                    .cursor_pointer()
                    .hover(move |style| style.border_color(main))
                    .child(less)
                    .on_click(cx.listener(move |view, _, window, cx| {
                        window.focus(&view.focus.clone(), cx);
                        view.place_strokes(sized(&strokes, 150., 62.), false, cx);
                    }))
            })
            .collect();
        let plus = quiet_button("sign-plus", t("New signature"), c).h(px(34.)).on_click(cx.listener(|view, _, _, cx| {
            view.new_sign();
            cx.notify();
        }));
        let list = div().id("signs").max_h(px(330.)).overflow_y_scroll().flex().flex_col().gap(px(6.)).children(tiles);
        card(c).p(px(8.)).flex().flex_col().gap(px(8.)).child(list).child(plus)
    }

    pub(super) fn stamp_card(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let (line, main) = (c.line, c.main);
        let rows: Vec<_> = super::put::STAMPS
            .iter()
            .enumerate()
            .map(|(index, (name, color))| {
                let strokes = super::put::stamp(vibeview_lang::t(name), color);
                self.show_strokes(("stamp", index), strokes.clone(), 176., 52., cx)
                    .border_1()
                    .border_color(line)
                    .cursor_pointer()
                    .hover(move |style| style.border_color(main))
                    .on_click(cx.listener(move |view, _, _, cx| view.place_strokes(strokes.clone(), false, cx)))
            })
            .collect();
        card(c).p(px(8.)).w(px(376.)).flex().flex_wrap().gap(px(6.)).children(rows)
    }
}
