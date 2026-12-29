use super::{Spot, bounds, far, shape, shapes::on_line};
use crate::model::Shape;

pub fn guess(points: &[[f32; 3]]) -> Option<(Shape, Vec<[f32; 3]>)> {
    let spots: Vec<Spot> = points.iter().map(|point| [point[0], point[1]]).collect();
    let (first, last) = (*spots.first()?, *spots.last()?);
    let long: f32 = spots.windows(2).map(|pair| far(pair[0], pair[1])).sum();
    if long < 24. {
        return None;
    }
    let sway = spots.iter().map(|spot| far(on_line(*spot, first, last), *spot)).fold(0f32, f32::max);
    if sway < long * 0.05 && far(first, last) > long * 0.85 {
        return Some((Shape::Line, shape(Shape::Line, first, last, false)));
    }
    if far(first, last) > long * 0.2 {
        return None;
    }
    let area = bounds(spots.iter().copied());
    let (from, to) = ([area.left, area.top], [area.right, area.bottom]);
    let fits = |kind: Shape| {
        let ideal = shape(kind, from, to, false);
        let edge = |spot: &Spot| {
            let near = |pair: &[[f32; 3]]| far(on_line(*spot, [pair[0][0], pair[0][1]], [pair[1][0], pair[1][1]]), *spot);
            ideal.windows(2).map(near).fold(f32::MAX, f32::min)
        };
        let error = spots.iter().map(edge).sum::<f32>() / spots.len() as f32;
        (error / area.wide().max(area.high()), kind, ideal)
    };
    let corners = corners(&spots, long);
    let mut kinds = vec![fits(Shape::Ellipse), fits(Shape::Rect)];
    if corners == 3 {
        kinds.push(fits(Shape::Triangle));
    }
    if corners >= 3 {
        kinds[0].0 += 0.03;
    }
    let (error, kind, ideal) = kinds.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
    (error < 0.06).then_some((kind, ideal))
}

fn corners(spots: &[Spot], long: f32) -> usize {
    fn split(spots: &[Spot], reach: f32, kept: &mut Vec<Spot>) {
        let (Some(first), Some(last)) = (spots.first(), spots.last()) else { return };
        let distance = |spot: &Spot| if far(*first, *last) < 1. { far(*spot, *first) } else { far(on_line(*spot, *first, *last), *spot) };
        let Some((index, far)) = spots.iter().map(distance).enumerate().max_by(|a, b| a.1.total_cmp(&b.1)) else { return };
        if far > reach && index > 0 && index + 1 < spots.len() {
            split(&spots[..=index], reach, kept);
            split(&spots[index..], reach, kept);
        } else {
            kept.push(*first);
        }
    }
    let mut kept = Vec::new();
    split(spots, long * 0.045, &mut kept);
    kept.dedup_by(|a, b| far(*a, *b) < long * 0.06);
    kept.len()
}
