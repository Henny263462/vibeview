use super::View;
use gpui::{Bounds, FillOptions, FillRule, Hsla, Path, PathBuilder, PathStyle, Pixels, Point, Rgba, Window, point, px};
use std::collections::HashMap;
use std::sync::Arc;
use vibeview_core::ink::{Frame, Spot, far, frame, outlines};
use vibeview_core::model::{Nib, Stroke};

struct Made {
    stroke: Arc<Stroke>,
    frame: Frame,
    spots: Vec<Vec<Spot>>,
    path: Option<([u32; 3], Path)>,
    small: Option<([u32; 3], Path)>,
}

#[derive(Default)]
pub struct Inks {
    made: HashMap<String, Made>,
}

impl Inks {
    fn made(&mut self, stroke: &Arc<Stroke>) -> &mut Made {
        let fresh = |stroke: &Arc<Stroke>| Made { stroke: stroke.clone(), frame: frame(stroke), spots: outlines(stroke), path: None, small: None };
        let made = self.made.entry(stroke.id.clone()).or_insert_with(|| fresh(stroke));
        if !Arc::ptr_eq(&made.stroke, stroke) {
            *made = fresh(stroke);
        }
        made
    }

    pub fn frame(&mut self, stroke: &Arc<Stroke>) -> Frame {
        self.made(stroke).frame
    }
}

pub fn color_of(text: &str) -> Hsla {
    Rgba::try_from(text).map_or(gpui::black(), Hsla::from)
}

fn shade(stroke: &Stroke) -> Hsla {
    let color = color_of(&stroke.color);
    if stroke.tool == Nib::Marker { color.opacity(0.45) } else { color }
}

fn trace(parts: &[Vec<Spot>], smooth: bool, least: f32, dot: impl Fn(Spot) -> Point<Pixels>) -> Option<Path> {
    let mut builder = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions { fill_rule: FillRule::NonZero }));
    for spots in parts {
        let mut last = *spots.first()?;
        builder.move_to(dot(last));
        for spot in &spots[1..] {
            if !smooth {
                builder.line_to(dot(*spot));
                last = *spot;
            } else if far(*spot, last) >= least {
                let middle = [(last[0] + spot[0]) / 2., (last[1] + spot[1]) / 2.];
                builder.curve_to(dot(middle), dot(last));
                last = *spot;
            }
        }
        builder.line_to(dot(last));
        builder.close();
    }
    builder.build().ok()
}

impl View {
    pub(super) fn paint_strokes(&mut self, page: usize, nib: Nib, window: &mut Window) {
        let mut inks = std::mem::take(&mut self.inks);
        let (origin, leaf) = (self.dot(page, [0., 0.]), self.strokes[page].clone());
        let place = [self.zoom, origin.x.as_f32(), origin.y.as_f32()].map(f32::to_bits);
        for stroke in leaf.iter().filter(|stroke| stroke.tool == nib && !self.moves(page, &stroke.id)) {
            let made = inks.made(stroke);
            if !self.screen(page, &made.frame).intersects(&self.area) {
                continue;
            }
            if made.path.as_ref().is_none_or(|(old, _)| *old != place) {
                let path = trace(&made.spots, stroke.areas.is_empty(), 0.6 / self.zoom, |spot| self.dot(page, spot));
                made.path = path.map(|path| (place, path));
            }
            if let Some((_, path)) = &made.path {
                window.paint_path(path.clone(), shade(stroke));
            }
        }
        if inks.made.len() > 6000 {
            inks.made.clear();
        }
        self.inks = inks;
    }

    pub fn paint_small(&mut self, page: usize, nib: Nib, area: Bounds<Pixels>, window: &mut Window) {
        let Some(leaf) = self.strokes.get(page).cloned() else { return };
        let zoom = area.size.width.as_f32() / self.size_of(page).0;
        let place = [zoom, area.origin.x.as_f32(), area.origin.y.as_f32()].map(f32::to_bits);
        for stroke in leaf.iter().filter(|stroke| stroke.tool == nib) {
            let made = self.inks.made(stroke);
            if made.small.as_ref().is_none_or(|(old, _)| *old != place) {
                let dot = |spot: Spot| area.origin + point(px(spot[0] * zoom), px(spot[1] * zoom));
                made.small = trace(&made.spots, stroke.areas.is_empty(), 0.6 / zoom, dot).map(|path| (place, path));
            }
            if let Some((_, path)) = &made.small {
                window.paint_path(path.clone(), shade(stroke));
            }
        }
    }

    pub(super) fn paint_stroke(&self, page: usize, stroke: &Stroke, window: &mut Window) {
        if let Some(path) = trace(&outlines(stroke), stroke.areas.is_empty(), 0.6 / self.zoom, |spot| self.dot(page, spot)) {
            window.paint_path(path, shade(stroke));
        }
    }

    pub(super) fn paint_line(&self, page: usize, spots: &[Spot], color: Hsla, window: &mut Window) {
        let Some(first) = spots.first() else { return };
        let mut builder = PathBuilder::stroke(px(1.5)).dash_array(&[px(6.), px(4.)]);
        builder.move_to(self.dot(page, *first));
        spots[1..].iter().for_each(|spot| builder.line_to(self.dot(page, *spot)));
        if spots.len() < 2 {
            builder.line_to(self.dot(page, *first) + point(px(0.5), px(0.)));
        }
        if let Ok(path) = builder.build() {
            window.paint_path(path, color);
        }
    }
}
