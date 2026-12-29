mod guess;
mod hit;
mod outline;
mod shapes;

pub use guess::guess;
pub use hit::{Frame, bounds, frame, inside, rub, touches};
pub use outline::outlines;
pub use shapes::shape;

use crate::model::Stroke;

pub type Spot = [f32; 2];

pub fn change(stroke: &Stroke, place: impl Fn(Spot) -> Spot, grow: f32) -> Stroke {
    let points = stroke.points.iter().map(|point| {
        let [x, y] = place([point[0], point[1]]);
        [round(x), round(y), point[2]]
    });
    let areas = stroke.areas.iter().map(|area| Frame::between(place([area.left, area.top]), place([area.right, area.bottom])));
    Stroke { points: points.collect(), areas: areas.collect(), width: stroke.width * grow, ..stroke.clone() }
}

pub fn round(value: f32) -> f32 {
    (value * 100.).round() / 100.
}

pub fn far(a: Spot, b: Spot) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[cfg(test)]
mod tests;
