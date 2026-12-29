use gpui::{RenderImage, Window};
use image::imageops::{FilterType, resize, rotate90, rotate180, rotate270};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use std::collections::HashMap;
use std::sync::Arc;
use vibeview_core::model::{Corners, Grain, Picture, Stroke};

#[derive(Default)]
pub struct Images(HashMap<(usize, i32, u32, bool), (Arc<Picture>, Option<Arc<RenderImage>>)>);

pub fn pixels(picture: &Picture) -> Option<RgbaImage> {
    let (wide, high) = (picture.wide, picture.high);
    match &picture.grain {
        Grain::Jpeg { data, .. } => Some(image::load_from_memory(data).ok()?.into_rgba8()),
        Grain::Pixels { rgb, alpha } => {
            let cover = |index: usize| alpha.as_ref().map_or(255, |alpha| alpha[index]);
            let data = rgb.as_chunks::<3>().0.iter().enumerate().flat_map(|(index, [r, g, b])| [*r, *g, *b, cover(index)]).collect();
            RgbaImage::from_raw(wide, high, data)
        }
    }
}

fn way([at, right, _]: Corners) -> i32 {
    let (x, y) = (right[0] - at[0], right[1] - at[1]);
    match (x.abs() >= y.abs(), x >= 0., y >= 0.) {
        (true, true, _) => 0,
        (false, _, true) => 1,
        (true, false, _) => 2,
        (false, _, false) => 3,
    }
}

impl Images {
    pub fn get(&mut self, stroke: &Stroke, sharp: u32, dark: bool) -> Option<Arc<RenderImage>> {
        let (picture, corners) = (stroke.picture.as_ref()?, stroke.corners?);
        let most = picture.wide.max(picture.high);
        let mut halves = 0;
        while most >> (halves + 1) >= sharp.max(1) && halves < 8 {
            halves += 1;
        }
        let ink = matches!(&picture.grain, Grain::Pixels { alpha: Some(_), .. });
        let key = (Arc::as_ptr(picture) as usize, way(corners), halves, dark && ink);
        let make = || (picture.clone(), make(picture, key.1, halves, key.3));
        self.0.entry(key).or_insert_with(make).1.clone()
    }

    pub fn clear(&mut self, window: &mut Window) {
        for (_, image) in self.0.drain().map(|(_, known)| known) {
            image.map(|image| window.drop_image(image));
        }
    }
}

fn make(picture: &Picture, turn: i32, halves: u32, light: bool) -> Option<Arc<RenderImage>> {
    let mut image = pixels(picture)?;
    if halves > 0 {
        image = resize(&image, (image.width() >> halves).max(1), (image.height() >> halves).max(1), FilterType::Triangle);
    }
    image = match turn {
        1 => rotate90(&image),
        2 => rotate180(&image),
        3 => rotate270(&image),
        _ => image,
    };
    for pixel in image.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let more = if light { 255 - r.max(g).max(b) } else { 0 };
        pixel.0 = [b + more, g + more, r + more, a];
    }
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(image)])))
}
