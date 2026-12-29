use super::{Said, View};
use gpui::{Bounds, Context, Pixels, Point, point, px};
use std::ops::Range;
use vibeview_core::ink::{Frame, Spot};

const GAP: f32 = 12.;
const EDGE: f32 = 20.;
const FOOT: f32 = 76.;
const LEAST: f32 = 0.1;
const MOST: f32 = 12.;
pub const REAL: f32 = 96. / 72.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Wide,
    Whole,
}

#[derive(Default)]
pub struct Lay {
    pub sizes: Vec<(f32, f32)>,
    tops: Vec<f32>,
    wide: f32,
    high: f32,
}

impl Lay {
    pub fn new(sizes: Vec<(f32, f32)>) -> Self {
        let (mut tops, mut high) = (Vec::with_capacity(sizes.len()), 0.);
        for size in &sizes {
            tops.push(high);
            high += size.1 + GAP;
        }
        let wide = sizes.iter().map(|size| size.0).fold(1., f32::max);
        Self { sizes, tops, wide, high: (high - GAP).max(1.) }
    }

    pub fn corner(&self, page: usize) -> Spot {
        [-self.sizes[page].0 / 2., self.tops[page]]
    }

    pub fn at(&self, y: f32) -> usize {
        self.tops.partition_point(|top| *top <= y + GAP / 2.).saturating_sub(1)
    }
}

impl View {
    pub fn spot(&self, at: Point<Pixels>) -> Spot {
        let at = at - self.area.origin;
        [at.x.as_f32() / self.zoom + self.at[0], at.y.as_f32() / self.zoom + self.at[1]]
    }

    pub fn on_page(&self, page: usize, at: Point<Pixels>) -> Spot {
        let (spot, corner) = (self.spot(at), self.lay.corner(page));
        [spot[0] - corner[0], spot[1] - corner[1]]
    }

    pub fn leaf(&self, at: Point<Pixels>) -> (usize, Spot) {
        let page = self.lay.at(self.spot(at)[1]);
        (page, self.on_page(page, at))
    }

    pub fn dot(&self, page: usize, spot: Spot) -> Point<Pixels> {
        let corner = self.lay.corner(page);
        let place = |axis: usize| px((spot[axis] + corner[axis] - self.at[axis]) * self.zoom);
        self.area.origin + point(place(0), place(1))
    }

    pub fn screen(&self, page: usize, frame: &Frame) -> Bounds<Pixels> {
        Bounds::from_corners(self.dot(page, [frame.left, frame.top]), self.dot(page, [frame.right, frame.bottom]))
    }

    pub fn sheet(&self, page: usize) -> Bounds<Pixels> {
        let (wide, high) = self.lay.sizes[page];
        self.screen(page, &Frame::new(0., 0., wide, high))
    }

    fn room(&self) -> (f32, f32) {
        (self.area.size.width.as_f32() / self.zoom, self.area.size.height.as_f32() / self.zoom)
    }

    pub fn seen(&self) -> Range<usize> {
        if self.pages() == 0 {
            return 0..0;
        }
        let high = self.room().1;
        self.lay.at(self.at[1])..(self.lay.at(self.at[1] + high) + 1).min(self.pages())
    }

    pub fn page(&self) -> usize {
        if self.pages() == 0 { 0 } else { self.lay.at(self.at[1] + self.room().1 * 0.4) }
    }

    pub fn whereabouts(&self) -> (usize, f32) {
        let page = if self.pages() == 0 { 0 } else { self.lay.at(self.at[1]) };
        let down = if self.pages() == 0 { 0. } else { self.at[1] - self.lay.tops[page] };
        (page, down.max(0.))
    }

    pub(super) fn settle(&mut self) {
        let (wide, high) = (self.area.size.width.as_f32() - EDGE * 2., self.area.size.height.as_f32() - EDGE * 2.);
        match self.fit {
            Some(Fit::Wide) => self.zoom = (wide / self.lay.wide).clamp(LEAST, REAL * 1.5),
            Some(Fit::Whole) => {
                let size = self.lay.sizes[self.page()];
                self.zoom = (wide / size.0).min(high / size.1).clamp(LEAST, MOST);
            }
            None => {}
        }
    }

    pub fn fit(&mut self, fit: Fit, cx: &mut Context<Self>) {
        let page = self.page();
        self.fit = Some(fit);
        self.settle();
        if fit == Fit::Whole {
            self.at[1] = self.lay.tops[page] - EDGE / self.zoom;
        }
        self.hold();
        cx.notify();
    }

    pub(super) fn hold(&mut self) {
        let ((wide, high), edge) = (self.room(), EDGE / self.zoom);
        let half = self.lay.wide / 2. + edge;
        self.at[0] = if half * 2. <= wide { -wide / 2. } else { self.at[0].clamp(-half, half - wide) };
        let last = self.lay.high + FOOT / self.zoom - high;
        self.at[1] = self.at[1].min(last).max(-edge);
    }

    pub(super) fn travel(&self) -> Option<(f32, f32)> {
        let (high, start) = (self.room().1, -EDGE / self.zoom);
        let way = self.lay.high + FOOT / self.zoom - high - start;
        (self.is_ready() && way > 1.).then(|| ((self.at[1] - start) / way, high / (way + high)))
    }

    pub(super) fn travel_to(&mut self, part: f32, cx: &mut Context<Self>) {
        let (high, start, page) = (self.room().1, -EDGE / self.zoom, self.page());
        self.at[1] = start + part * (self.lay.high + FOOT / self.zoom - high - start);
        self.hold();
        self.turned(page, cx);
    }

    pub fn scroll(&mut self, by: Point<Pixels>, cx: &mut Context<Self>) {
        let (old, page) = (self.at, self.page());
        self.at = [self.at[0] - by.x.as_f32() / self.zoom, self.at[1] - by.y.as_f32() / self.zoom];
        self.hold();
        if old != self.at {
            self.turned(page, cx);
        }
    }

    pub(super) fn turned(&mut self, old: usize, cx: &mut Context<Self>) {
        if self.page() != old {
            cx.emit(Said::Turned);
        }
        cx.notify();
    }

    pub fn zoom_to(&mut self, zoom: f32, around: Point<Pixels>, cx: &mut Context<Self>) {
        let (keep, page) = (self.spot(around), self.page());
        (self.zoom, self.fit) = (zoom.clamp(LEAST, MOST), None);
        let now = self.spot(around);
        self.at = [self.at[0] + keep[0] - now[0], self.at[1] + keep[1] - now[1]];
        self.hold();
        self.shown.wait();
        self.turned(page, cx);
    }

    pub fn step_zoom(&mut self, up: bool, cx: &mut Context<Self>) {
        const STEPS: [f32; 15] = [0.1, 0.25, 0.33, 0.5, 0.67, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 2., 3., 4., 6.];
        let now = self.zoom / REAL;
        let next = if up { STEPS.iter().find(|step| **step > now * 1.01) } else { STEPS.iter().rev().find(|step| **step < now * 0.99) };
        let next = next.copied().unwrap_or(if up { MOST / REAL } else { LEAST });
        self.zoom_to(next * REAL, self.area.center(), cx);
    }

    pub fn go_to(&mut self, page: usize, down: Option<f32>, cx: &mut Context<Self>) {
        if page >= self.pages() {
            return;
        }
        let old = self.page();
        self.at[1] = self.lay.tops[page] + down.map_or(-GAP / 2., |down| down.clamp(-GAP / 2., self.lay.sizes[page].1));
        self.hold();
        self.turned(old, cx);
    }

    pub fn jump(&mut self, page: usize, down: Option<f32>, cx: &mut Context<Self>) {
        self.trail.push(self.at);
        self.go_to(page, down, cx);
    }

    pub(super) fn back(&mut self, cx: &mut Context<Self>) {
        if let Some(at) = self.trail.pop() {
            self.at = at;
            self.hold();
            cx.emit(Said::Turned);
            cx.notify();
        }
    }

    pub(super) fn show_frame(&mut self, page: usize, frame: &Frame, cx: &mut Context<Self>) {
        let (area, old) = (self.screen(page, frame), self.page());
        let (top, low) = (self.area.top() + px(60.), self.area.bottom() - px(110.));
        if area.top() < top || area.bottom() > low {
            self.at[1] = self.lay.tops[page] + frame.top - self.room().1 * 0.35;
        }
        if area.left() < self.area.left() || area.right() > self.area.right() {
            self.at[0] = self.lay.corner(page)[0] + frame.left - self.room().0 * 0.3;
        }
        self.hold();
        self.turned(old, cx);
    }

    pub(super) fn leap(&mut self, part: f32, cx: &mut Context<Self>) {
        self.scroll(point(px(0.), -self.area.size.height * part), cx);
    }
}
