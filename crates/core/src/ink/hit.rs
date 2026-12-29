use super::{Spot, far, shapes::on_line};
use crate::model::Stroke;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Frame {
    pub const NONE: Self = Self { left: f32::MAX, top: f32::MAX, right: f32::MIN, bottom: f32::MIN };

    pub fn new(x: f32, y: f32, wide: f32, high: f32) -> Self {
        Self { left: x, top: y, right: x + wide, bottom: y + high }
    }

    pub fn between(a: Spot, b: Spot) -> Self {
        Self { left: a[0].min(b[0]), top: a[1].min(b[1]), right: a[0].max(b[0]), bottom: a[1].max(b[1]) }
    }

    pub fn join(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    pub fn grow(self, by: f32) -> Self {
        Self { left: self.left - by, top: self.top - by, right: self.right + by, bottom: self.bottom + by }
    }

    pub fn meets(&self, other: &Self) -> bool {
        self.left <= other.right && other.left <= self.right && self.top <= other.bottom && other.top <= self.bottom
    }

    pub fn holds(&self, spot: Spot) -> bool {
        (self.left..=self.right).contains(&spot[0]) && (self.top..=self.bottom).contains(&spot[1])
    }

    pub fn covers(&self, other: &Self) -> bool {
        self.left <= other.left && self.top <= other.top && self.right >= other.right && self.bottom >= other.bottom
    }

    pub fn wide(&self) -> f32 {
        self.right - self.left
    }

    pub fn high(&self) -> f32 {
        self.bottom - self.top
    }

    pub fn middle(&self) -> Spot {
        [(self.left + self.right) / 2., (self.top + self.bottom) / 2.]
    }

    pub fn is_empty(&self) -> bool {
        self.left > self.right
    }
}

pub fn frame(stroke: &Stroke) -> Frame {
    if let Some([at, right, down]) = stroke.corners {
        return bounds([at, right, down, [right[0] + down[0] - at[0], right[1] + down[1] - at[1]]]);
    }
    if !stroke.areas.is_empty() {
        return stroke.areas.iter().copied().fold(Frame::NONE, Frame::join);
    }
    bounds(stroke.points.iter().map(|point| [point[0], point[1]])).grow(stroke.width)
}

pub fn bounds(spots: impl IntoIterator<Item = Spot>) -> Frame {
    spots.into_iter().fold(Frame::NONE, |frame, spot| frame.join(Frame::between(spot, spot)))
}

fn segments(stroke: &Stroke) -> impl Iterator<Item = (Spot, Spot)> {
    let points = &stroke.points;
    let spot = |index: usize| [points[index][0], points[index][1]];
    (0..points.len().saturating_sub(1).max((points.len() == 1) as usize)).map(move |index| (spot(index), spot((index + 1).min(points.len() - 1))))
}

pub fn touches(stroke: &Stroke, spot: Spot, reach: f32) -> bool {
    if stroke.corners.is_some() {
        return frame(stroke).grow(reach).holds(spot);
    }
    if stroke.areas.iter().any(|area| area.grow(reach).holds(spot)) {
        return true;
    }
    let reach = reach + stroke.width / 2.;
    frame(stroke).grow(reach).holds(spot) && segments(stroke).any(|(a, b)| far(on_line(spot, a, b), spot) <= reach)
}

pub fn inside(loop_: &[Spot], stroke: &Stroke) -> bool {
    if !stroke.is_ink() {
        return within(loop_, frame(stroke).middle());
    }
    let hits = stroke.points.iter().filter(|point| within(loop_, [point[0], point[1]])).count();
    hits * 10 >= stroke.points.len() * 6 && hits > 0
}

fn within(loop_: &[Spot], spot: Spot) -> bool {
    let mut odd = false;
    for index in 0..loop_.len() {
        let (a, b) = (loop_[index], loop_[(index + 1) % loop_.len()]);
        if (a[1] > spot[1]) != (b[1] > spot[1]) && spot[0] < (b[0] - a[0]) * (spot[1] - a[1]) / (b[1] - a[1]) + a[0] {
            odd = !odd;
        }
    }
    odd
}

pub fn rub(stroke: &Stroke, spot: Spot, reach: f32) -> Option<Vec<Stroke>> {
    if !touches(stroke, spot, reach) {
        return None;
    }
    let mut dense: Vec<[f32; 3]> = Vec::new();
    for pair in stroke.points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let steps = (far([a[0], a[1]], [b[0], b[1]]) / (reach / 2.).max(0.5)).ceil().clamp(1., 400.) as usize;
        dense.extend((0..steps).map(|step| {
            let part = step as f32 / steps as f32;
            std::array::from_fn(|axis| a[axis] + (b[axis] - a[axis]) * part)
        }));
    }
    dense.extend(stroke.points.last());
    let mut runs: Vec<Vec<[f32; 3]>> = vec![Vec::new()];
    for point in dense {
        if far([point[0], point[1]], spot) <= reach + stroke.width / 2. {
            runs.push(Vec::new());
        } else if let Some(run) = runs.last_mut() {
            run.push(point);
        }
    }
    let piece = |points: Vec<[f32; 3]>| Stroke { id: crate::fresh(), points, ..stroke.clone() };
    Some(runs.into_iter().filter(|run| run.len() > 1).map(piece).collect())
}
