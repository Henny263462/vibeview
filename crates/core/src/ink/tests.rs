use super::*;
use crate::model::{Nib, Shape};

fn stroke(points: Vec<[f32; 3]>) -> Stroke {
    Stroke { id: "a".into(), width: 4., points, ..Stroke::default() }
}

fn wobble(points: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let mut out = Vec::new();
    for pair in points.windows(2) {
        let steps = (far([pair[0][0], pair[0][1]], [pair[1][0], pair[1][1]]) / 4.).ceil() as usize;
        for step in 0..steps {
            let part = step as f32 / steps as f32;
            let shake = (out.len() as f32 * 0.4).sin() * 2.;
            out.push([pair[0][0] + (pair[1][0] - pair[0][0]) * part + shake, pair[0][1] + (pair[1][1] - pair[0][1]) * part - shake, 0.5]);
        }
    }
    out
}

#[test]
fn draws_an_outline_around_the_line() {
    let line = stroke(vec![[0., 0., 0.5], [50., 0., 0.5], [100., 0., 0.5]]);
    let area = bounds(whole(&line));
    assert!((area.left + 2.).abs() < 0.2 && (area.right - 102.).abs() < 0.2 && (area.bottom - 2.).abs() < 0.2);
    let strong = bounds(whole(&stroke(vec![[0., 0., 1.], [50., 0., 1.]])));
    assert!(strong.bottom > area.bottom + 0.5);
    let marker = Stroke { tool: Nib::Marker, ..stroke(vec![[0., 0., 1.], [50., 0., 0.]]) };
    assert!((bounds(whole(&marker)).bottom - 2.).abs() < 0.1);
    assert!(whole(&stroke(vec![[5., 5., 0.5]])).len() > 8 && whole(&stroke(Vec::new())).is_empty());
}

#[test]
fn outlines_stay_finite_on_strange_input() {
    let odd = stroke(vec![[1., 1., 0.], [1., 1., 1.], [9., 1., 2.], [1., 1., -1.], [1., 9., 0.5]]);
    assert!(whole(&odd).iter().all(|spot| spot[0].is_finite() && spot[1].is_finite()));
}

#[test]
fn rubs_out_only_the_middle() {
    let line = stroke(vec![[0., 0., 0.5], [100., 0., 0.5]]);
    let rest = rub(&line, [50., 0.], 8.).unwrap();
    assert_eq!(rest.len(), 2);
    assert!(rest[0].points.iter().all(|point| point[0] < 41.) && rest[1].points.iter().all(|point| point[0] > 59.));
    assert!(rub(&line, [50., 30.], 8.).is_none());
    assert!(touches(&line, [50., 5.], 4.) && !touches(&line, [50., 20.], 4.));
}

#[test]
fn catches_with_the_lasso() {
    let around = [[-10., -10.], [60., -10.], [60., 10.], [-10., 10.]];
    assert!(inside(&around, &stroke(vec![[0., 0., 0.5], [50., 0., 0.5]])));
    assert!(!inside(&around, &stroke(vec![[0., 0., 0.5], [200., 0., 0.5], [250., 0., 0.5]])));
}

#[test]
fn guesses_shapes_drawn_by_hand() {
    for kind in [Shape::Line, Shape::Rect, Shape::Ellipse, Shape::Triangle] {
        let ideal = shape(kind, [20., 20.], [220., 160.], false);
        assert_eq!(guess(&wobble(&ideal)).map(|(kind, _)| kind), Some(kind));
    }
    let letter: Vec<[f32; 3]> = (0..60).map(|step| step as f32 / 6.).map(|turn| [turn * 20., (turn * 2.).sin() * 40., 0.5]).collect();
    assert!(guess(&letter).is_none());
}

#[test]
fn keeps_shapes_even() {
    let square = bounds(shape(Shape::Rect, [0., 0.], [40., 90.], true).iter().map(|point| [point[0], point[1]]));
    assert_eq!((square.wide(), square.high()), (90., 90.));
    let line = shape(Shape::Line, [0., 0.], [100., 4.], true);
    assert_eq!(line[1][1], 0.);
}

fn whole(stroke: &Stroke) -> Vec<Spot> {
    outlines(stroke).concat()
}

#[test]
fn splits_the_outline_where_a_line_turns_back() {
    let arrow = Stroke { points: shape(Shape::Arrow, [0., 0.], [100., 0.], false), ..stroke(Vec::new()) };
    assert_eq!(outlines(&arrow).len(), 4);
    assert_eq!(outlines(&stroke(vec![[0., 0., 0.5], [50., 0., 0.5], [50., 50., 0.5]])).len(), 1);
}
