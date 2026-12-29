use super::View;
use super::image::Images;
use gpui::{Bounds, Corners, FillOptions, FillRule, Hsla, Path, PathBuilder, PathStyle, Pixels, Point, Rgba, Window, point, px};
use std::collections::HashMap;
use std::sync::Arc;
use vibeview_core::ink::{Frame, Spot, far, frame, outlines};
use vibeview_core::letters::{Act, trace as write};
use vibeview_core::model::{Nib, Stroke};

struct Made {
    stroke: Arc<Stroke>,
    frame: Frame,
    shape: Shape,
    path: Option<([u32; 3], Path)>,
    small: Option<([u32; 3], Path)>,
}

enum Shape {
    Spots(Vec<Vec<Spot>>),
    Letters(Vec<Act>),
}

#[derive(Default)]
pub struct Inks {
    made: HashMap<String, Made>,
    images: Images,
}

#[derive(Clone, Copy)]
pub struct Place {
    pub zoom: f32,
    pub origin: Point<Pixels>,
}

impl Place {
    pub fn dot(&self, spot: Spot) -> Point<Pixels> {
        self.origin + point(px(spot[0] * self.zoom), px(spot[1] * self.zoom))
    }

    pub fn area(&self, frame: &Frame) -> Bounds<Pixels> {
        Bounds::from_corners(self.dot([frame.left, frame.top]), self.dot([frame.right, frame.bottom]))
    }

    fn key(&self) -> [u32; 3] {
        [self.zoom, self.origin.x.as_f32(), self.origin.y.as_f32()].map(f32::to_bits)
    }
}

impl Shape {
    fn of(stroke: &Stroke) -> Self {
        match (&stroke.words, &stroke.corners) {
            (Some(words), Some(corners)) => Self::Letters(write(words, corners)),
            _ => Self::Spots(outlines(stroke)),
        }
    }

    fn path(&self, smooth: bool, place: Place) -> Option<Path> {
        let mut builder = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions { fill_rule: FillRule::NonZero }));
        let dot = |spot: Spot| place.dot(spot);
        match self {
            Self::Spots(parts) => parts.iter().for_each(|spots| draw(spots, smooth, 0.6 / place.zoom, dot, &mut builder)),
            Self::Letters(acts) if acts.is_empty() => return None,
            Self::Letters(acts) => acts.iter().for_each(|act| match *act {
                Act::Move(to) => builder.move_to(dot(to)),
                Act::Line(to) => builder.line_to(dot(to)),
                Act::Curve(by, to) => builder.curve_to(dot(to), dot(by)),
                Act::Cubic(one, two, to) => builder.cubic_bezier_to(dot(to), dot(one), dot(two)),
                Act::Close => builder.close(),
            }),
        }
        builder.build().ok()
    }
}

impl Inks {
    fn made(&mut self, stroke: &Arc<Stroke>) -> &mut Made {
        let fresh = |stroke: &Arc<Stroke>| Made { stroke: stroke.clone(), frame: frame(stroke), shape: Shape::of(stroke), path: None, small: None };
        let made = self.made.entry(stroke.id.clone()).or_insert_with(|| fresh(stroke));
        if !Arc::ptr_eq(&made.stroke, stroke) {
            *made = fresh(stroke);
        }
        made
    }

    pub fn frame(&mut self, stroke: &Arc<Stroke>) -> Frame {
        self.made(stroke).frame
    }

    pub fn drop_images(&mut self, window: &mut Window) {
        self.images.clear(window);
    }

    fn picture(&mut self, stroke: &Stroke, place: Place, dark: bool, window: &mut Window) {
        let area = place.area(&frame(stroke));
        let sharp = (area.size.width.max(area.size.height).as_f32() * window.scale_factor()) as u32;
        if let Some(image) = self.images.get(stroke, sharp, dark) {
            let _ = window.paint_image(area, area, Corners::default(), image, 0, false);
        }
    }
}

pub fn color_of(text: &str) -> Hsla {
    Rgba::try_from(text).map_or(gpui::black(), Hsla::from)
}

pub fn lighten(color: Hsla) -> Hsla {
    let color = Rgba::from(color);
    let [r, g, b] = crate::press::lighten([color.r, color.g, color.b]);
    Rgba { r, g, b, a: color.a }.into()
}

pub fn shade_of(nib: Nib, color: Hsla) -> Hsla {
    if nib == Nib::Marker { color.opacity(0.45) } else { color }
}

pub fn shade(stroke: &Stroke, dark: bool) -> Hsla {
    let color = color_of(&stroke.color);
    match (stroke.tool, dark) {
        (Nib::Marker, _) => color.opacity(0.45),
        (_, true) => lighten(color),
        _ => color,
    }
}

fn draw(spots: &[Spot], smooth: bool, least: f32, dot: impl Fn(Spot) -> Point<Pixels>, builder: &mut PathBuilder) {
    let Some(mut last) = spots.first().copied() else { return };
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

impl View {
    pub(super) fn place_of(&self, page: usize) -> Place {
        Place { zoom: self.zoom, origin: self.dot(page, [0., 0.]) }
    }

    pub(super) fn paint_strokes(&mut self, page: usize, nib: Nib, window: &mut Window) {
        let mut inks = std::mem::take(&mut self.inks);
        let (place, leaf) = (self.place_of(page), self.strokes[page].clone());
        for stroke in leaf.iter().filter(|stroke| stroke.tool == nib && !self.moves(page, &stroke.id) && !self.is_typing(page, &stroke.id)) {
            let made = inks.made(stroke);
            if !self.screen(page, &made.frame).intersects(&self.area) {
                continue;
            }
            if stroke.picture.is_some() {
                inks.picture(stroke, place, self.night, window);
                continue;
            }
            if made.path.as_ref().is_none_or(|(old, _)| *old != place.key()) {
                made.path = made.shape.path(stroke.areas.is_empty(), place).map(|path| (place.key(), path));
            }
            if let Some((_, path)) = &made.path {
                window.paint_path(path.clone(), shade(stroke, self.night));
            }
        }
        if inks.made.len() > 6000 {
            inks.made.clear();
        }
        self.inks = inks;
    }

    pub fn paint_small(&mut self, page: usize, nib: Nib, area: Bounds<Pixels>, window: &mut Window) {
        let Some(leaf) = self.strokes.get(page).cloned() else { return };
        let place = Place { zoom: area.size.width.as_f32() / self.size_of(page).0, origin: area.origin };
        for stroke in leaf.iter().filter(|stroke| stroke.tool == nib) {
            if stroke.picture.is_some() {
                self.inks.picture(stroke, place, self.night, window);
                continue;
            }
            let made = self.inks.made(stroke);
            if made.small.as_ref().is_none_or(|(old, _)| *old != place.key()) {
                made.small = made.shape.path(stroke.areas.is_empty(), place).map(|path| (place.key(), path));
            }
            if let Some((_, path)) = &made.small {
                window.paint_path(path.clone(), shade(stroke, self.night));
            }
        }
    }

    pub(super) fn paint_stroke(&mut self, page: usize, stroke: &Stroke, faint: f32, window: &mut Window) {
        self.paint_loose(stroke, self.place_of(page), self.night, faint, window);
    }

    pub fn paint_loose(&mut self, stroke: &Stroke, place: Place, dark: bool, faint: f32, window: &mut Window) {
        if stroke.picture.is_some() {
            self.inks.picture(stroke, place, dark, window);
        } else if let Some(path) = Shape::of(stroke).path(stroke.areas.is_empty(), place) {
            window.paint_path(path, shade(stroke, dark).opacity(faint));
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
