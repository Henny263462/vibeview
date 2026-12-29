use super::{Spot, far, round};
use crate::model::Shape;
use std::f32::consts::{PI, TAU};

pub fn on_line(spot: Spot, a: Spot, b: Spot) -> Spot {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    let long = x * x + y * y;
    let part = if long == 0. { 0. } else { (((spot[0] - a[0]) * x + (spot[1] - a[1]) * y) / long).clamp(0., 1.) };
    [a[0] + x * part, a[1] + y * part]
}

pub fn shape(kind: Shape, from: Spot, to: Spot, even: bool) -> Vec<[f32; 3]> {
    let mut to = to;
    if even {
        if matches!(kind, Shape::Line | Shape::Arrow) {
            let step = PI / 12.;
            let turn = ((to[1] - from[1]).atan2(to[0] - from[0]) / step).round() * step;
            let long = far(from, to);
            to = [from[0] + turn.cos() * long, from[1] + turn.sin() * long];
        } else {
            let side = (to[0] - from[0]).abs().max((to[1] - from[1]).abs());
            to = [from[0] + side.copysign(to[0] - from[0]), from[1] + side.copysign(to[1] - from[1])];
        }
    }
    let spots: Vec<Spot> = match kind {
        Shape::Line | Shape::Other => vec![from, to],
        Shape::Arrow => {
            let turn = (to[1] - from[1]).atan2(to[0] - from[0]);
            let long = (far(from, to) * 0.3).clamp(6., 18.);
            let wing = |side: f32| [to[0] + (turn + side).cos() * long, to[1] + (turn + side).sin() * long];
            vec![from, to, wing(PI * 0.85), to, wing(-PI * 0.85)]
        }
        Shape::Rect => vec![from, [to[0], from[1]], to, [from[0], to[1]], from],
        Shape::Triangle => {
            let top = [(from[0] + to[0]) / 2., from[1]];
            vec![top, to, [from[0], to[1]], top]
        }
        Shape::Ellipse => {
            let (middle, wide, high) = ([(from[0] + to[0]) / 2., (from[1] + to[1]) / 2.], (to[0] - from[0]) / 2., (to[1] - from[1]) / 2.);
            (0..=64).map(|step| step as f32 / 64. * TAU).map(|turn| [middle[0] + turn.cos() * wide, middle[1] + turn.sin() * high]).collect()
        }
    };
    spots.into_iter().map(|spot| [round(spot[0]), round(spot[1]), 0.5]).collect()
}
