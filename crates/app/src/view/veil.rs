use super::paper::Paper;
use super::show::Kept;
use super::{Drag, Leaves, Said, Tool, View};
use crate::press::picture;
use crate::theme::Colors;
use crate::ui::widgets::{link, small_icon, tip};
use anyhow::{Context as _, Result};
use gpui::{Context, Div, FontWeight, Window, div, fill, outline, prelude::*, px};
use hayro::RenderCache;
use std::collections::BTreeSet;
use std::sync::Arc;
use vibeview_core::doc::{Swap, plain, redact, write};
use vibeview_core::ink::{Frame, frame};
use vibeview_core::model::{Grain, Picture, Stroke};
use vibeview_core::text::read;
use vibeview_lang::t;

const SHARP: f32 = 300. / 72.;
const LARGEST: f32 = 6000.;

type Veils = Vec<(usize, Frame)>;

fn burnt(stroke: &Stroke, page: usize, veils: &Veils) -> bool {
    veils.iter().any(|(at, veil)| *at == page && veil.meets(&frame(stroke)))
}

fn cover(paper: &Paper, leaves: &Leaves, veils: &Veils) -> Result<Vec<u8>> {
    let strokes: Vec<Vec<Arc<Stroke>>> =
        leaves.iter().enumerate().map(|(page, leaf)| leaf.iter().filter(|stroke| burnt(stroke, page, veils)).cloned().collect()).collect();
    let pages: Vec<&[_]> = strokes.iter().map(Vec::as_slice).collect();
    let pdf = plain(write(&paper.base, &paper.password, &pages)?, &paper.password)?;
    let (cache, mut swaps) = (RenderCache::new(), Vec::new());
    for page in veils.iter().map(|(page, _)| *page).collect::<BTreeSet<_>>() {
        let (size, areas) = (paper.sizes[page], veils.iter().filter(|(at, _)| *at == page).map(|(_, area)| *area).collect::<Vec<_>>());
        let scale = SHARP.min(LARGEST / size.0.max(size.1));
        let (wide, high) = (((size.0 * scale) as u32).max(1), ((size.1 * scale) as u32).max(1));
        let data = picture(&pdf, &cache, page, [wide as f64 / size.0 as f64, high as f64 / size.1 as f64], (0, 0), (wide, high));
        let mut data = data.context(t("A page could not be drawn"))?;
        for area in &areas {
            let [left, right] = [(area.left * scale).floor(), (area.right * scale).ceil()].map(|side| side.clamp(0., wide as f32) as usize);
            let [top, bottom] = [(area.top * scale).floor(), (area.bottom * scale).ceil()].map(|side| side.clamp(0., high as f32) as usize);
            for row in top..bottom {
                let start = row * wide as usize;
                data[(start + left) * 4..(start + right) * 4].as_chunks_mut::<4>().0.fill([0, 0, 0, 255]);
            }
        }
        let rgb: Vec<u8> = data.as_chunks::<4>().0.iter().flat_map(|[b, g, r, _]| [*r, *g, *b]).collect();
        let text = read(&pdf, page);
        let hidden = |area: &Frame| areas.iter().any(|veil| veil.meets(&area.grow(-area.high().min(area.wide()) * 0.12)));
        let gone = text.words(|area| hidden(area)).into_iter().map(|word| word.text).collect();
        swaps.push(Swap { page, picture: pressed(rgb, wide, high)?, words: text.words(|area| !hidden(area)), veils: areas, gone });
    }
    redact(&paper.base, &paper.password, &swaps)
}

fn pressed(rgb: Vec<u8>, wide: u32, high: u32) -> Result<Picture> {
    let pixels = rgb.as_chunks::<3>().0;
    let gray = pixels.iter().all(|[r, g, b]| r.abs_diff(*g) < 3 && g.abs_diff(*b) < 3);
    if gray {
        let rgb = pixels.iter().flat_map(|[_, g, _]| [*g; 3]).collect();
        return Ok(Picture { wide, high, grain: Grain::Pixels { rgb, alpha: None } });
    }
    let mut data = Vec::new();
    let image = image::RgbImage::from_raw(wide, high, rgb).context("image")?;
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 90).encode_image(&image)?;
    Ok(Picture { wide, high, grain: Grain::Jpeg { data, gray: false } })
}

impl View {
    pub(super) fn begin_veil(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.may_draw(cx) {
            return false;
        }
        let marked: Veils = self.chosen_pages().flat_map(|page| self.chosen_areas(page).into_iter().map(move |area| (page, area))).collect();
        self.choose(Tool::Veil, cx);
        self.veils = marked;
        true
    }

    pub(super) fn veil_row(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let some = !self.veils.is_empty();
        let less = small_icon("veil-less", "undo", c).tooltip(tip(t("Take back the last one"), "")).on_click(cx.listener(|view, _, _, cx| {
            view.veils.pop();
            cx.notify();
        }));
        let hover = c.main_hover;
        let done = div()
            .id("veil-done")
            .px(px(11.))
            .h(px(28.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .bg(c.main)
            .text_color(c.on_main)
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(t("Black out"))
            .on_click(cx.listener(|view, _, _, cx| view.end_veil(cx)));
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().text_color(if some { c.text } else { c.mid }).child(self.veil_count()))
            .when(some, |row| row.child(less).child(done))
            .child(link("veil-stop", t("Cancel"), c).on_click(cx.listener(|view, _, _, cx| view.choose(Tool::Point, cx))))
    }

    fn end_veil(&mut self, cx: &mut Context<Self>) {
        let (veils, leaves) = (std::mem::take(&mut self.veils), self.strokes.clone());
        self.choose(Tool::Point, cx);
        if veils.is_empty() {
            return;
        }
        let sealed = !self.paper.seals.is_empty();
        self.busy = Some((t("Blacking out …").into(), 0.5));
        let marks = veils.clone();
        let done = move |view: &mut Self, paper: Arc<Paper>, _: Leaves, cx: &mut Context<Self>| {
            let touched = |page: usize| marks.iter().any(|(at, _)| *at == page);
            let kept: Vec<Kept> = (0..view.pages()).map(|page| if touched(page) { Kept::Stale(page) } else { Kept::Same(page) }).collect();
            let rest = |(page, leaf): (usize, &Arc<Vec<Arc<Stroke>>>)| match touched(page) {
                true => Arc::new(leaf.iter().filter(|stroke| !burnt(stroke, page, &marks)).cloned().collect()),
                false => leaf.clone(),
            };
            let leaves = view.strokes.iter().enumerate().map(rest).collect();
            view.wear_anew(paper, leaves, &kept, cx);
            let note = if sealed {
                t("Blacked out. The digital signature is no longer valid.")
            } else {
                t("Blacked out. It is gone for good once you save.")
            };
            cx.emit(Said::Note(note.into()));
        };
        self.rework(move |paper| cover(paper, &leaves, &veils), done, cx);
    }

    pub(super) fn paint_veils(&self, page: usize, c: &Colors, window: &mut Window) {
        let pulled = match self.drag {
            Some(Drag::Frame { page: at, from, to }) if at == page => Some(Frame::between(from, to)),
            _ => None,
        };
        let shade = if self.tool == Tool::Veil { gpui::black().opacity(0.72) } else { gpui::Hsla::from(c.main).opacity(0.12) };
        for area in self.veils.iter().filter(|(at, _)| *at == page).map(|(_, area)| *area).chain(pulled) {
            let area = self.screen(page, &area);
            window.paint_quad(fill(area, shade));
            window.paint_quad(outline(area, c.main, gpui::BorderStyle::Solid));
        }
    }
}
