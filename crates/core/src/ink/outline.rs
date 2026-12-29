use super::{Frame, Spot, far};
use crate::model::{Nib, Shape, Stroke};

const TURN: usize = 8;

pub fn outlines(stroke: &Stroke) -> Vec<Vec<Spot>> {
    if !stroke.areas.is_empty() {
        let corners = |area: &Frame| vec![[area.left, area.top], [area.right, area.top], [area.right, area.bottom], [area.left, area.bottom]];
        return stroke.areas.iter().map(corners).collect();
    }
    if stroke.corners.is_some() {
        return Vec::new();
    }
    let points = thin(&stroke.points, stroke.width);
    let mut parts = Vec::new();
    let mut start = 0;
    for index in 1..points.len().saturating_sub(1) {
        let [a, b, c] = [points[index - 1], points[index], points[index + 1]];
        let (before, after) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        let long = before[0].hypot(before[1]) * after[0].hypot(after[1]);
        if before[0] * after[0] + before[1] * after[1] < long * -0.5 {
            parts.push(outline(stroke, &points[start..=index]));
            start = index;
        }
    }
    if !points.is_empty() {
        parts.push(outline(stroke, &points[start..]));
    }
    parts
}

fn outline(stroke: &Stroke, points: &[[f32; 3]]) -> Vec<Spot> {
    let half = |force: f32| match stroke.tool {
        Nib::Marker => stroke.width / 2.,
        Nib::Pen => stroke.width / 2. * (0.45 + 1.1 * force.clamp(0., 1.)),
    };
    let Some(first) = points.first() else { return Vec::new() };
    if points.len() == 1 {
        return arc([first[0], first[1]], half(first[2]).max(0.5), 0., std::f32::consts::TAU, TURN * 2);
    }
    let count = points.len();
    let at = |index: usize| [points[index][0], points[index][1]];
    let way = |from: Spot, to: Spot| {
        let long = far(from, to).max(1e-4);
        [(to[0] - from[0]) / long, (to[1] - from[1]) / long]
    };
    let sharp = if stroke.shape.is_some_and(|shape| shape != Shape::Ellipse) { 0.97 } else { 0.2 };
    let (mut left, mut right) = (Vec::with_capacity(count * 2), Vec::with_capacity(count * 2));
    for index in 0..count {
        let here = at(index);
        let before = if index > 0 { way(at(index - 1), here) } else { way(here, at(1)) };
        let after = if index + 1 < count { way(here, at(index + 1)) } else { before };
        let near = points[index.saturating_sub(1)..(index + 2).min(count)].iter().map(|point| point[2]);
        let force = near.clone().sum::<f32>() / near.len() as f32;
        let wide = half(force).max(0.35);
        if before[0] * after[0] + before[1] * after[1] < sharp && index > 0 && index + 1 < count {
            let from = before[1].atan2(before[0]);
            let turn = (after[1].atan2(after[0]) - from + std::f32::consts::PI * 3.) % std::f32::consts::TAU - std::f32::consts::PI;
            let quarter = std::f32::consts::FRAC_PI_2;
            left.extend(arc(here, wide, from + quarter, from + quarter + turn, TURN));
            right.extend(arc(here, wide, from - quarter, from - quarter + turn, TURN));
            continue;
        }
        let sum = [before[0] + after[0], before[1] + after[1]];
        let long = sum[0].hypot(sum[1]).max(1e-4);
        let side = [-sum[1] / long * wide, sum[0] / long * wide];
        left.push([here[0] + side[0], here[1] + side[1]]);
        right.push([here[0] - side[0], here[1] - side[1]]);
    }
    let cap = |place: Spot, way: Spot, force: f32| {
        let start = way[1].atan2(way[0]) + std::f32::consts::FRAC_PI_2;
        arc(place, half(force).max(0.35), start, start - std::f32::consts::PI, TURN)
    };
    let last = count - 1;
    let end = cap(at(last), way(at(last - 1), at(last)), points[last][2]);
    let start = cap(at(0), way(at(1), at(0)), points[0][2]);
    left.extend(end);
    left.extend(right.into_iter().rev());
    left.extend(start);
    left
}

fn thin(points: &[[f32; 3]], width: f32) -> Vec<[f32; 3]> {
    let gap = (width * 0.18).clamp(0.3, 1.5);
    let mut kept: Vec<[f32; 3]> = Vec::with_capacity(points.len());
    for (index, point) in points.iter().enumerate() {
        let near = kept.last().is_some_and(|last| far([last[0], last[1]], [point[0], point[1]]) < gap);
        if !near {
            kept.push(*point);
        } else if index + 1 == points.len() && kept.len() > 1 {
            kept.pop();
            kept.push(*point);
        }
    }
    kept
}

fn arc(middle: Spot, wide: f32, from: f32, to: f32, steps: usize) -> Vec<Spot> {
    let place = |step: usize| {
        let turn = from + (to - from) * step as f32 / steps as f32;
        [middle[0] + turn.cos() * wide, middle[1] + turn.sin() * wide]
    };
    (0..=steps).map(place).collect()
}
