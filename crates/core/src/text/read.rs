use super::Text;
use crate::ink::{Frame, Spot, bounds, far};
use hayro_cmap::BfString;
use hayro_interpret::font::{Glyph, GlyphRun};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask, TransformExt,
    interpret_page,
};
use hayro_syntax::Pdf;
use kurbo::{BezPath, Point, Rect};

const ASCENT: f64 = 880.;
const DESCENT: f64 = -230.;
const CONTROL: char = '\u{ad}';

#[derive(Default)]
struct Reader {
    text: Text,
    end: Option<(Spot, Spot, Frame)>,
}

pub fn read(pdf: &Pdf, page: usize) -> Text {
    let Some(page) = pdf.pages().get(page) else { return Text::default() };
    let (cache, mut reader) = (InterpreterCache::new(), Reader::default());
    let (wide, high) = page.render_dimensions();
    let place = page.initial_transform(true).to_kurbo();
    let mut context = Context::new(place, Rect::new(0., 0., wide as f64, high as f64), &cache, pdf.xref(), InterpreterSettings::default());
    interpret_page(page, &mut context, &mut reader);
    reader.text
}

fn spot(at: Point) -> Spot {
    [at.x as f32, at.y as f32]
}

impl Reader {
    fn add(&mut self, text: &str, start: Spot, end: Spot, frame: Frame) {
        let size = frame.wide().min(frame.high()).max(frame.high() * 0.5).max(0.5);
        if let Some((from, last, before)) = self.end {
            let long = far(from, last).max(1e-3);
            let way = [(last[0] - from[0]) / long, (last[1] - from[1]) / long];
            let by = [start[0] - last[0], start[1] - last[1]];
            let (along, across) = (by[0] * way[0] + by[1] * way[1], (by[0] * way[1] - by[1] * way[0]).abs());
            if across > size * 0.6 || along < -size * 2. {
                self.part("\n", Frame::NONE);
            } else if along > size * 0.18 {
                self.part(" ", if along < size * 3. { bounds([last, start]).join(before.meet(&frame)) } else { Frame::NONE });
            }
        }
        self.end = Some((start, end, frame));
        if text.trim().is_empty() {
            self.part(" ", frame);
        } else {
            self.text.push(text, frame);
        }
    }

    fn part(&mut self, mark: &str, frame: Frame) {
        if mark == "\n" && self.text.text.ends_with(' ') {
            self.text.text.pop();
            self.text.letters.pop();
        }
        if !self.text.text.is_empty() && !self.text.text.ends_with([' ', '\n']) {
            self.text.push(mark, frame);
        }
    }
}

impl Frame {
    fn meet(&self, other: &Self) -> Self {
        let (left, right) = (self.right.min(other.left), self.right.max(other.left));
        Self { left, right, top: self.top.max(other.top).min(self.bottom), bottom: self.bottom.min(other.bottom).max(self.top) }
    }
}

impl Device<'_> for Reader {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}

    fn push_clip_path(&mut self, _: &ClipPath) {}

    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode, _: bool, _: bool) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let place = props.transform * glyph.transform();
            let wide = match &**glyph {
                Glyph::Outline(outline) => outline.advance_width(),
                Glyph::Type3(drawn) => drawn.advance_width(),
            };
            let wide = wide.filter(|wide| *wide > 0.).unwrap_or(500.) as f64;
            let corners = [(0., DESCENT), (wide, DESCENT), (0., ASCENT), (wide, ASCENT)].map(|(x, y)| spot(place * Point::new(x, y)));
            let (start, end) = (spot(place * Point::ZERO), spot(place * Point::new(wide, 0.)));
            if !corners.iter().flatten().all(|side| side.is_finite()) {
                continue;
            }
            let text = match glyph.as_unicode() {
                Some(BfString::Char(CONTROL)) => "-".into(),
                Some(BfString::Char(letter)) if letter.is_control() => " ".into(),
                Some(BfString::Char(letter)) => String::from(letter),
                Some(BfString::String(letters)) => letters,
                None => continue,
            };
            if !text.is_empty() {
                self.add(&text, start, end, bounds(corners));
            }
        }
    }

    fn draw_image(&mut self, image: Image<'_, '_>, props: ImageDrawProps<'_>) {
        if let Image::Raster(image) = image {
            let (wide, high) = (image.width() as f64, image.height() as f64);
            let corners = [(0., 0.), (wide, 0.), (0., high), (wide, high)].map(|(x, y)| spot(props.transform * Point::new(x, y)));
            if corners.iter().flatten().all(|side| side.is_finite()) {
                self.text.pictures.push(bounds(corners));
            }
        }
    }

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {}
}
