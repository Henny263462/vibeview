use super::paper::{Paper, Quiet};
use super::show::Kept;
use super::{Said, View};
use crate::ocr::Eyes;
use crate::press::picture;
use anyhow::{Context as _, Result};
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::Context;
use hayro::RenderCache;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use vibeview_core::doc::layer;
use vibeview_core::text::read;
use vibeview_lang::t;

const SHARP: f32 = 200. / 72.;

fn look(paper: &Paper, stop: &AtomicBool, send: &UnboundedSender<usize>) -> Result<Vec<u8>> {
    let pdf = paper.pdf.as_ref().context("pdf")?;
    let (eyes, cache, mut found) = (Eyes::new()?, RenderCache::new(), Vec::new());
    for (page, size) in paper.sizes.iter().enumerate() {
        anyhow::ensure!(!stop.load(Ordering::Relaxed), Quiet(t("Stopped").into()));
        let _ = send.unbounded_send(page);
        if read(pdf, page).text.chars().filter(|letter| letter.is_alphanumeric()).count() > 3 {
            continue;
        }
        let scale = SHARP.min(Eyes::most() as f32 / size.0.max(size.1));
        let (wide, high) = ((size.0 * scale) as u32, (size.1 * scale) as u32);
        let Some(pixels) = picture(pdf, &cache, page, [scale as f64; 2], (0, 0), (wide, high)) else { continue };
        let words = eyes.read(&pixels, wide, high, scale)?;
        if !words.is_empty() {
            found.push((page, words));
        }
    }
    anyhow::ensure!(!found.is_empty(), Quiet(t("There is nothing to recognize, the text is already selectable").into()));
    layer(&paper.base, &paper.password, &found)
}

impl View {
    pub(super) fn read_scans(&mut self, cx: &mut Context<Self>) {
        if !self.may_draw(cx) || self.is_busy() {
            return;
        }
        let (send, mut heard) = unbounded();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone());
        let all = self.pages();
        cx.spawn(async move |this, cx| {
            while let Some(page) = heard.next().await {
                let _ = this.update(cx, |view, cx| view.step("Reading page {} of {}", page, all, cx));
            }
        })
        .detach();
        self.step("Reading page {} of {}", 0, all, cx);
        let done = |view: &mut Self, paper: Arc<Paper>, _: super::Leaves, cx: &mut Context<Self>| {
            let kept: Vec<Kept> = (0..view.pages()).map(Kept::Same).collect();
            let blank: Vec<usize> = view.texts.iter().filter(|(_, text)| text.letters.is_empty()).map(|(page, _)| *page).collect();
            blank.iter().for_each(|page| drop(view.texts.remove(page)));
            let leaves = view.strokes.clone();
            view.wear_anew(paper, leaves, &kept, cx);
            cx.emit(Said::Note(t("Done. You can search and select the text now.").into()));
        };
        self.rework(move |paper| look(paper, &stop, &send), done, cx);
    }

    pub(super) fn halt(&mut self, cx: &mut Context<Self>) {
        if let Some(stop) = &self.stop {
            stop.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }
}
