use futures::channel::mpsc::UnboundedSender;
use gpui::RenderImage;
use hayro::hayro_interpret::{InterpreterSettings, TransformExt};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use vibeview_core::ink::Frame as Area;
use vibeview_core::text::{Text, read};

pub const TILE: u32 = 1536;
const HANDS: usize = 3;
const FRESH: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wish {
    Sheet { page: usize, wide: u32 },
    Tile { page: usize, wide: u32, column: u32, row: u32 },
    Text(usize),
}

impl Wish {
    pub fn page(self) -> Option<usize> {
        match self {
            Self::Sheet { page, .. } | Self::Tile { page, .. } => Some(page),
            Self::Text(_) => None,
        }
    }

    pub fn moved(self, page: usize) -> Self {
        match self {
            Self::Sheet { wide, .. } => Self::Sheet { page, wide },
            Self::Tile { wide, column, row, .. } => Self::Tile { page, wide, column, row },
            Self::Text(_) => Self::Text(page),
        }
    }
}

pub enum Made {
    Picture(Wish, Arc<RenderImage>, usize),
    Text(usize, Arc<Text>),
    Failed(Wish),
}

#[derive(Default)]
struct Pile {
    wishes: VecDeque<Wish>,
    busy: Vec<Wish>,
    shut: bool,
}

#[derive(Default)]
struct Desk {
    pile: Mutex<Pile>,
    bell: Condvar,
}

pub struct Press(Arc<Desk>);

impl Desk {
    fn lock(&self) -> MutexGuard<'_, Pile> {
        self.pile.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next(&self) -> Option<Wish> {
        let mut pile = self.lock();
        loop {
            if pile.shut {
                return None;
            }
            if let Some(wish) = pile.wishes.pop_front() {
                pile.busy.push(wish);
                return Some(wish);
            }
            pile = self.bell.wait(pile).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Press {
    pub fn new(pdf: Arc<Pdf>, night: bool, send: UnboundedSender<Made>) -> Self {
        let desk = Arc::new(Desk::default());
        for _ in 0..HANDS {
            let (desk, pdf, send) = (desk.clone(), pdf.clone(), send.clone());
            std::thread::spawn(move || work(&desk, &pdf, night, &send));
        }
        Self(desk)
    }

    pub fn wish(&self, wishes: Vec<Wish>) {
        let mut pile = self.0.lock();
        pile.wishes = wishes.into_iter().filter(|wish| !pile.busy.contains(wish)).collect();
        self.0.bell.notify_all();
    }
}

impl Drop for Press {
    fn drop(&mut self) {
        self.0.lock().shut = true;
        self.0.bell.notify_all();
    }
}

fn work(desk: &Desk, pdf: &Pdf, night: bool, send: &UnboundedSender<Made>) {
    let (mut cache, mut count) = (RenderCache::new(), 0);
    while let Some(wish) = desk.next() {
        let made = catch_unwind(AssertUnwindSafe(|| make(pdf, &cache, night, wish)));
        count += 1;
        if made.is_err() || count > FRESH {
            (cache, count) = (RenderCache::new(), 0);
        }
        let sent = send.unbounded_send(made.ok().flatten().unwrap_or(Made::Failed(wish)));
        desk.lock().busy.retain(|other| *other != wish);
        if sent.is_err() {
            return;
        }
    }
}

fn make<'a>(pdf: &'a Pdf, cache: &RenderCache<'a>, night: bool, wish: Wish) -> Option<Made> {
    let (page, wide, from, part) = match wish {
        Wish::Text(page) => return Some(Made::Text(page, Arc::new(read(pdf, page)))),
        Wish::Sheet { page, wide } => (page, wide, (0, 0), None),
        Wish::Tile { page, wide, column, row } => (page, wide, (column * TILE, row * TILE), Some(TILE)),
    };
    let size = pdf.pages().get(page)?.render_dimensions();
    let whole = (wide, tall(size, wide));
    let least = |whole: u32, from: u32| part.map_or(whole, |part| part.min(whole.saturating_sub(from)));
    let (across, down) = (least(whole.0, from.0), least(whole.1, from.1));
    let data = picture(pdf, cache, page, [whole.0 as f64 / size.0 as f64, whole.1 as f64 / size.1 as f64], from, (across, down))?;
    let (scale, mut kept) = (whole.0 as f32 / size.0, Vec::new());
    if night {
        let photo = |area: &Area| area.wide() * area.high() < size.0 * size.1 * 0.6;
        kept = read(pdf, page)
            .pictures
            .into_iter()
            .filter(photo)
            .map(|area| [area.left, area.top, area.right, area.bottom].map(|side| side * scale))
            .collect();
    }
    let data = lift(data, across, night, |x, y| {
        let at = [(x + from.0) as f32 + 0.5, (y + from.1) as f32 + 0.5];
        kept.iter().any(|area| area[0] <= at[0] && at[0] < area[2] && area[1] <= at[1] && at[1] < area[3])
    });
    let bytes = data.len();
    let image = RenderImage::new(smallvec![Frame::new(RgbaImage::from_raw(across, down, data)?)]);
    Some(Made::Picture(wish, Arc::new(image), bytes))
}

fn lift(mut data: Vec<u8>, wide: u32, night: bool, kept: impl Fn(u32, u32) -> bool) -> Vec<u8> {
    for (index, pixel) in data.chunks_exact_mut(4).enumerate() {
        let least = pixel[0].min(pixel[1]).min(pixel[2]) as u32;
        let cover = 255 - least;
        if night && kept(index as u32 % wide, index as u32 / wide) {
            pixel[3] = 255;
            continue;
        }
        if cover == 0 {
            pixel[3] = 0;
            continue;
        }
        pixel[..3].iter_mut().for_each(|part| *part = (((*part as u32 - least) * 255 + cover / 2) / cover) as u8);
        pixel[3] = cover as u8;
        if night {
            let [red, green, blue] = lighten([pixel[2], pixel[1], pixel[0]].map(|part| part as f32 / 255.));
            pixel[..3].copy_from_slice(&[blue, green, red].map(|part| (part * 235.) as u8));
        }
    }
    data
}

pub fn lighten(color: [f32; 3]) -> [f32; 3] {
    const LEAST: f32 = 0.42;
    let more = 1. - color[0].max(color[1]).max(color[2]);
    let color = color.map(|part| part + more);
    let light = color[0] * 0.213 + color[1] * 0.715 + color[2] * 0.072;
    let more = ((LEAST - light) / (1. - light)).max(0.);
    color.map(|part| part + (1. - part) * more)
}

pub fn tall(size: (f32, f32), wide: u32) -> u32 {
    ((wide as f64 * size.1 as f64 / size.0 as f64).round() as u32).max(1)
}

pub fn picture<'a>(pdf: &'a Pdf, cache: &RenderCache<'a>, page: usize, scale: [f64; 2], from: (u32, u32), size: (u32, u32)) -> Option<Vec<u8>> {
    let page = pdf.pages().get(page)?;
    let (wide, high) = (u16::try_from(size.0).ok()?, u16::try_from(size.1).ok()?);
    if wide == 0 || high == 0 {
        return None;
    }
    let place = Affine::translate((-(from.0 as f64), -(from.1 as f64))) * Affine::scale_non_uniform(scale[0], scale[1]);
    let mut paper = RenderContext::new(wide, high);
    let place = place * page.initial_transform(true).to_kurbo();
    hayro::render_into(page, cache, &InterpreterSettings::default(), &RenderSettings::default(), &mut paper, place);
    paper.flush();
    let mut pixmap = Pixmap::new(wide, high);
    let white = RasterizerSettings { target_init: TargetInit::Clear(WHITE), ..RasterizerSettings::default() };
    paper.render_with(&mut pixmap, &mut Resources::default(), white);
    let mut data = pixmap.data_as_u8_slice().to_vec();
    data.chunks_exact_mut(4).for_each(|pixel| pixel.swap(0, 2));
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::lift;

    #[test]
    fn lifted_pixels_look_the_same_on_white() {
        for red in (0..=255u32).step_by(5) {
            for green in (0..=255u32).step_by(15) {
                let pixel = [40, green as u8, red as u8, 255];
                let out = lift(pixel.to_vec(), 1, false, |_, _| false);
                for part in 0..3 {
                    let shown = (out[part] as u32 * out[3] as u32 + 255 * (255 - out[3] as u32) + 127) / 255;
                    assert!(shown.abs_diff(pixel[part] as u32) <= 1, "{pixel:?} {out:?}");
                }
            }
        }
        assert_eq!(lift(vec![255; 4], 1, false, |_, _| false)[3], 0);
    }
}
