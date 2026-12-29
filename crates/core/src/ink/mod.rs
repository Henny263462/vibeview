mod guess;
mod hit;
mod outline;
mod shapes;

pub use guess::guess;
pub use hit::{Frame, bounds, frame, inside, rub, touches};
pub use outline::outlines;
pub use shapes::shape;

use crate::model::{Stroke, Words};

pub type Spot = [f32; 2];

pub fn change(stroke: &Stroke, place: impl Fn(Spot) -> Spot, grow: f32) -> Stroke {
    let points = stroke.points.iter().map(|point| {
        let [x, y] = place([point[0], point[1]]);
        [round(x), round(y), point[2]]
    });
    let areas = stroke.areas.iter().map(|area| Frame::between(place([area.left, area.top]), place([area.right, area.bottom])));
    let corners = stroke.corners.map(|corners| corners.map(&place));
    let words = stroke.words.as_ref().map(|words| Words { size: words.size * grow, wide: words.wide * grow, ..words.clone() });
    Stroke { points: points.collect(), areas: areas.collect(), width: stroke.width * grow, corners, words, ..stroke.clone() }
}

pub fn turn(stroke: &Stroke, size: (f32, f32), times: i32) -> Stroke {
    let place = |spot: Spot| match times.rem_euclid(4) {
        1 => [size.1 - spot[1], spot[0]],
        2 => [size.0 - spot[0], size.1 - spot[1]],
        3 => [spot[1], size.0 - spot[0]],
        _ => spot,
    };
    change(stroke, place, 1.)
}

pub fn round(value: f32) -> f32 {
    (value * 100.).round() / 100.
}

pub fn far(a: Spot, b: Spot) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[cfg(test)]
mod tests;
