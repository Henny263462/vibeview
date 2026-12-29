use super::View;
use crate::press::{TILE, Wish, tall};
use gpui::{Bounds, Context, Pixels, RenderImage, Window, point, px, size};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const THUMB: u32 = 256;
const LARGEST: u64 = 12_000_000;
const ROOM: usize = 420 << 20;
const REST: usize = 48 << 20;
const PAUSE: Duration = Duration::from_millis(110);

struct Print {
    image: Arc<RenderImage>,
    bytes: usize,
    used: u64,
    stale: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kept {
    Same(usize),
    Stale(usize),
    New,
}

impl Kept {
    pub fn old(self) -> Option<usize> {
        match self {
            Self::Same(page) | Self::Stale(page) => Some(page),
            Self::New => None,
        }
    }
}

#[derive(Default)]
pub struct Shown {
    prints: HashMap<Wish, Print>,
    failed: HashSet<Wish>,
    gone: Vec<Arc<RenderImage>>,
    thumbs: Vec<usize>,
    round: u64,
    waits: Option<Instant>,
}

impl Shown {
    pub fn add(&mut self, wish: Wish, image: Arc<RenderImage>, bytes: usize) {
        let old = self.prints.insert(wish, Print { image, bytes, used: self.round, stale: false });
        self.gone.extend(old.map(|print| print.image));
    }

    pub fn renew(&mut self, kept: &[Kept]) {
        self.failed.clear();
        let mut places: HashMap<usize, Vec<(usize, bool)>> = HashMap::new();
        for (index, kept) in kept.iter().enumerate() {
            if let Some(old) = kept.old() {
                places.entry(old).or_default().push((index, matches!(kept, Kept::Stale(_))));
            }
        }
        for (wish, print) in std::mem::take(&mut self.prints) {
            let places = wish.page().and_then(|page| places.get(&page)).map_or(&[][..], Vec::as_slice);
            for (page, stale) in places {
                let print = Print { image: print.image.clone(), stale: *stale || print.stale, ..print };
                self.prints.insert(wish.moved(*page), print);
            }
            if places.is_empty() {
                self.gone.push(print.image);
            }
        }
    }

    pub fn fail(&mut self, wish: Wish) {
        self.failed.insert(wish);
    }

    pub fn wait(&mut self) {
        self.waits = Some(Instant::now());
    }

    fn get(&mut self, wish: &Wish) -> Option<Arc<RenderImage>> {
        let print = self.prints.get_mut(wish)?;
        print.used = self.round;
        Some(print.image.clone())
    }

    fn best(&mut self, page: usize, wide: u32) -> Option<Arc<RenderImage>> {
        let near = |wish: &Wish| match wish {
            Wish::Sheet { page: other, wide: found } if *other == page => Some((*found < wide, found.abs_diff(wide), *wish)),
            _ => None,
        };
        let wish = self.prints.keys().filter_map(near).min_by_key(|(small, apart, _)| (*small, *apart))?.2;
        self.get(&wish)
    }

    fn trim(&mut self, room: usize, window: &mut Window) {
        for image in self.gone.drain(..) {
            if !self.prints.values().any(|print| Arc::ptr_eq(&print.image, &image)) {
                let _ = window.drop_image(image);
            }
        }
        let mut sum: usize = self.prints.values().map(|print| print.bytes).sum();
        if sum <= room {
            return;
        }
        let mut old: Vec<(u64, Wish)> =
            self.prints.iter().filter(|(_, print)| print.used < self.round).map(|(wish, print)| (print.used, *wish)).collect();
        old.sort_by_key(|(used, _)| *used);
        for (_, wish) in old {
            if sum <= room {
                return;
            }
            if let Some(print) = self.prints.remove(&wish) {
                sum -= print.bytes;
                let _ = window.drop_image(print.image);
            }
        }
    }
}

impl View {
    pub(super) fn repaint(&mut self, cx: &mut Context<Self>) {
        let kept: Vec<Kept> = (0..self.pages()).map(Kept::Stale).collect();
        self.shown.renew(&kept);
        self.hire(cx);
    }

    pub(super) fn wide(&self, page: usize, scale: f32) -> u32 {
        ((self.lay.sizes[page].0 * self.zoom * scale).round() as u32).max(1)
    }

    fn sheets(&self, page: usize, scale: f32) -> (u32, bool) {
        let wide = self.wide(page, scale);
        let high = tall(self.lay.sizes[page], wide) as u64;
        if wide as u64 * high <= LARGEST && high < 16_000 && wide < 16_000 {
            return (wide, true);
        }
        let part = (LARGEST as f64 / 4. / (wide as f64 * high as f64)).sqrt().min(8000. / high.max(wide as u64) as f64);
        (((wide as f64 * part) as u32).max(1), false)
    }

    pub(super) fn place(&self, page: usize, scale: f32) -> Bounds<Pixels> {
        let sheet = self.sheet(page);
        let wide = self.wide(page, scale);
        let round = |side: Pixels| px((side.as_f32() * scale).round() / scale);
        let high = tall(self.lay.sizes[page], wide);
        Bounds::new(point(round(sheet.origin.x), round(sheet.origin.y)), size(px(wide as f32 / scale), px(high as f32 / scale)))
    }

    pub(super) fn tiles(&self, page: usize, scale: f32) -> Vec<(Wish, Bounds<Pixels>)> {
        let (sheet, wide) = (self.place(page, scale), self.wide(page, scale));
        let seen = sheet.intersect(&self.area);
        if seen.is_empty() || self.sheets(page, scale).1 {
            return Vec::new();
        }
        let high = tall(self.lay.sizes[page], wide);
        let cell = |from: Pixels, start: Pixels| ((from - start).as_f32().max(0.) * scale) as u32 / TILE;
        let last = |whole: u32| (whole - 1) / TILE;
        let columns = cell(seen.left(), sheet.left())..=cell(seen.right(), sheet.left()).min(last(wide));
        let rows = cell(seen.top(), sheet.top())..=cell(seen.bottom(), sheet.top()).min(last(high));
        let place = |column: u32, row: u32| {
            let (x, y) = (column * TILE, row * TILE);
            let part = size(px(TILE.min(wide - x) as f32 / scale), px(TILE.min(high - y) as f32 / scale));
            Bounds::new(sheet.origin + point(px(x as f32 / scale), px(y as f32 / scale)), part)
        };
        rows.flat_map(|row| columns.clone().map(move |column| (column, row)))
            .map(|(column, row)| (Wish::Tile { page, wide, column, row }, place(column, row)))
            .collect()
    }

    pub(super) fn order(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shown.round += 1;
        let (scale, seen) = (window.scale_factor(), self.seen());
        let calm = self.shown.waits.is_none_or(|since| since.elapsed() >= PAUSE);
        let middle = self.page();
        let mut wishes = Vec::new();
        let mut pages: Vec<usize> = seen.clone().collect();
        pages.sort_by_key(|page| page.abs_diff(middle));
        for page in &pages {
            let known = calm || self.shown.best(*page, 1).is_none();
            wishes.extend(known.then(|| Wish::Sheet { page: *page, wide: self.sheets(*page, scale).0 }));
        }
        if calm {
            pages.iter().for_each(|page| wishes.extend(self.tiles(*page, scale).into_iter().map(|(wish, _)| wish)));
        } else {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
        wishes.extend(pages.iter().map(|page| Wish::Text(*page)));
        let around = [seen.end, seen.start.wrapping_sub(1), seen.end + 1].into_iter().filter(|page| calm && *page < self.pages());
        wishes.extend(around.map(|page| Wish::Sheet { page, wide: self.sheets(page, scale).0 }));
        wishes.extend(std::mem::take(&mut self.shown.thumbs).into_iter().map(|page| Wish::Sheet { page, wide: THUMB }));
        wishes.extend(self.unread().map(Wish::Text));
        for wish in &wishes {
            self.shown.get(wish);
        }
        let done = |wish: &Wish| match wish {
            Wish::Text(page) => self.texts.contains_key(page),
            _ => self.shown.prints.get(wish).is_some_and(|print| !print.stale),
        };
        wishes.retain(|wish| !done(wish) && !self.shown.failed.contains(wish));
        if let Some((press, _)) = &self.press {
            press.wish(wishes);
        }
        self.shown.trim(ROOM, window);
    }

    pub(super) fn sheet_image(&mut self, page: usize, scale: f32) -> Option<Arc<RenderImage>> {
        let wide = self.sheets(page, scale).0;
        self.shown.best(page, wide)
    }

    pub(super) fn tile_image(&mut self, wish: &Wish) -> Option<Arc<RenderImage>> {
        self.shown.get(wish)
    }

    pub fn thumb(&mut self, page: usize) -> Option<Arc<RenderImage>> {
        self.shown.thumbs.push(page);
        self.shown.best(page, THUMB)
    }

    pub fn size_of(&self, page: usize) -> (f32, f32) {
        self.lay.sizes[page]
    }

    pub fn rest(&mut self, all: bool, window: &mut Window) {
        self.shown.round += 1;
        self.shown.trim(if all { 0 } else { REST }, window);
        if all {
            self.inks.drop_images(window);
        }
        if let Some((press, _)) = &self.press {
            press.wish(Vec::new());
        }
    }
}
