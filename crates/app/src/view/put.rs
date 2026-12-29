use super::{Said, Tool, View};
use gpui::{Context, PathPromptOptions, Window};
use std::path::Path;
use std::sync::Arc;
use vibeview_core::ink::{Frame, Spot, change, frame};
use vibeview_core::model::{Face, Grain, Picture, Stroke, Words};
use vibeview_lang::{t, tf};

const BLUE: &str = "#1d3fa8";
const LARGEST: u32 = 2400;

pub struct Placing {
    pub strokes: Vec<Stroke>,
    pub again: bool,
}

pub const STAMPS: &[(&str, &str)] = &[
    ("Paid", "#2fa866"),
    ("Done", "#2fa866"),
    ("Approved", "#2f7de1"),
    ("Draft", "#6b7280"),
    ("A copy", "#6b7280"),
    ("Confidential", "#e5484d"),
    ("Urgent", "#e5484d"),
    ("Rejected", "#e5484d"),
];

pub fn whole(strokes: &[Stroke]) -> Frame {
    strokes.iter().map(frame).fold(Frame::NONE, Frame::join)
}

pub fn moved(strokes: &[Stroke], to: Spot, grow: f32) -> Vec<Stroke> {
    let middle = whole(strokes).middle();
    let place = |spot: Spot| [to[0] + (spot[0] - middle[0]) * grow, to[1] + (spot[1] - middle[1]) * grow];
    strokes.iter().map(|stroke| change(stroke, place, grow)).collect()
}

fn line(spots: &[Spot]) -> Stroke {
    let points = spots.iter().map(|spot| [spot[0], spot[1], 0.5]).collect();
    Stroke { id: vibeview_core::fresh(), color: BLUE.into(), width: 1.9, points, ..Stroke::default() }
}

fn along(spots: &[Spot]) -> Vec<Spot> {
    let part =
        |pair: &[Spot]| (0..8).map(|step| [0, 1].map(|axis| pair[0][axis] + (pair[1][axis] - pair[0][axis]) * step as f32 / 8.)).collect::<Vec<_>>();
    spots.windows(2).flat_map(part).chain(spots.last().copied()).collect()
}

pub fn check() -> Vec<Stroke> {
    vec![line(&along(&[[0., 6.], [3.6, 10.], [11., 0.]]))]
}

pub fn cross() -> Vec<Stroke> {
    vec![line(&along(&[[0., 0.], [9.5, 9.5]])), line(&along(&[[9.5, 0.], [0., 9.5]]))]
}

pub fn stamp(text: &str, color: &str) -> Vec<Stroke> {
    let words = Words { text: text.to_uppercase(), size: 20., wide: 0., face: Face::Stamp };
    vec![Stroke::written(words, [0., 0.], color)]
}

pub fn today() -> String {
    let now = jiff::ZonedDateTime::now();
    now.strftime(if vibeview_lang::code() == "de" { "%d.%m.%Y" } else { "%Y-%m-%d" }).to_string()
}

pub fn picture(path: &Path) -> anyhow::Result<Picture> {
    let data = std::fs::read(path)?;
    let jpeg = data.starts_with(&[0xff, 0xd8]);
    let mut reader = image::ImageReader::new(std::io::Cursor::new(&data)).with_guessed_format()?;
    reader.limits(image::Limits::default());
    let mut decoder = reader.into_decoder()?;
    let turned = image::ImageDecoder::orientation(&mut decoder)?;
    let color = image::ImageDecoder::color_type(&decoder);
    let mut image = image::DynamicImage::from_decoder(decoder)?;
    let plain = turned == image::metadata::Orientation::NoTransforms;
    let (wide, high) = (image.width(), image.height());
    if jpeg && plain && wide.max(high) <= LARGEST && matches!(color, image::ColorType::Rgb8 | image::ColorType::L8) {
        return Ok(Picture { wide, high, grain: Grain::Jpeg { data, gray: color == image::ColorType::L8 } });
    }
    image.apply_orientation(turned);
    if wide.max(high) > LARGEST {
        image = image.resize(LARGEST, LARGEST, image::imageops::FilterType::Triangle);
    }
    let (wide, high) = (image.width(), image.height());
    if jpeg {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&image.to_rgb8())?;
        return Ok(Picture { wide, high, grain: Grain::Jpeg { data: out, gray: false } });
    }
    let image = image.into_rgba8();
    let alpha: Vec<u8> = image.pixels().map(|pixel| pixel.0[3]).collect();
    let rgb = image.pixels().flat_map(|pixel| [pixel.0[0], pixel.0[1], pixel.0[2]]).collect();
    Ok(Picture { wide, high, grain: Grain::Pixels { rgb, alpha: alpha.iter().any(|part| *part < 255).then_some(alpha) } })
}

pub fn framed(picture: Picture, most: f32) -> Stroke {
    let (wide, high) = (picture.wide as f32, picture.high as f32);
    let grow = (most / wide.max(high)).min(1.);
    Stroke::pictured(Arc::new(picture), Frame::new(0., 0., wide * grow, high * grow))
}

impl View {
    pub(super) fn place_strokes(&mut self, strokes: Vec<Stroke>, again: bool, cx: &mut Context<Self>) {
        if strokes.is_empty() || !self.may_draw(cx) {
            return;
        }
        self.choose(Tool::Place, cx);
        self.placing = Some(Placing { strokes, again });
    }

    pub(super) fn held_strokes(&self, page: usize, spot: Spot) -> Option<Vec<Stroke>> {
        let placing = self.placing.as_ref().filter(|_| self.tool == Tool::Place)?;
        let (wide, high) = self.size_of(page);
        let area = whole(&placing.strokes);
        let grow = (wide * 0.9 / area.wide()).min(high * 0.9 / area.high()).min(1.);
        Some(moved(&placing.strokes, spot, grow))
    }

    pub(super) fn put_down(&mut self, page: usize, spot: Spot, cx: &mut Context<Self>) {
        let Some(mut strokes) = self.held_strokes(page, spot) else { return };
        let again = self.placing.as_ref().is_some_and(|placing| placing.again);
        let group = (strokes.len() > 1).then(vibeview_core::fresh);
        for stroke in &mut strokes {
            (stroke.id, stroke.group) = (vibeview_core::fresh(), group.clone());
        }
        self.keep_past();
        let ids = strokes.iter().map(|stroke| stroke.id.clone()).collect();
        Arc::make_mut(&mut self.strokes[page]).extend(strokes.into_iter().map(Arc::new));
        self.save_rescue(cx);
        if !again {
            self.choose(Tool::Point, cx);
            self.picked = super::pick::Picked { page, ids };
        }
        cx.notify();
    }

    pub(super) fn ask_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(t("Open").into()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |view, cx| view.add_picture(&path, cx));
        })
        .detach();
    }

    pub fn add_picture(&mut self, path: &Path, cx: &mut Context<Self>) {
        let path = path.to_path_buf();
        let read = cx.background_executor().spawn(async move { picture(&path) });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |view, cx| match read {
                Ok(picture) => view.place_strokes(vec![framed(picture, 260.)], false, cx),
                Err(error) => cx.emit(Said::Problem(tf("This picture cannot be read: {}", &[&format!("{error:#}")]))),
            });
        })
        .detach();
    }

    pub(super) fn put_date(&mut self, cx: &mut Context<Self>) {
        let saved = &self.shelf.read(cx).saved;
        let words = Words { text: today(), size: saved.text_size, wide: 0., face: Face::Plain };
        self.place_strokes(vec![Stroke::written(words, [0., 0.], &saved.text_color.clone())], false, cx);
    }
}
