use crate::ink::Spot;
use crate::model::{Corners, Face, Words};
use std::sync::OnceLock;
use ttf_parser::{GlyphId, OutlineBuilder, Tag};

pub const INTER: &[u8] = include_bytes!("../assets/inter.ttf");
pub const HAND: &[u8] = include_bytes!("../assets/caveat.ttf");
const OTHERS: &[&str] = &["segoeui.ttf", "seguisym.ttf", "msyh.ttc", "malgun.ttf", "Nirmala.ttf"];
const ROW: f32 = 1.25;
const BASE: f32 = 0.95;
const EDGE: f32 = 0.45;

type Type = ttf_parser::Face<'static>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Move(Spot),
    Line(Spot),
    Curve(Spot, Spot),
    Cubic(Spot, Spot, Spot),
    Close,
}

fn own(face: Face) -> &'static Type {
    static OWN: OnceLock<[Type; 3]> = OnceLock::new();
    let own = OWN.get_or_init(|| {
        let set = |data: &'static [u8], weight: f32| {
            let mut face = Type::parse(data, 0).expect("own font");
            face.set_variation(Tag::from_bytes(b"wght"), weight);
            face
        };
        [set(INTER, 400.), set(HAND, 500.), set(INTER, 700.)]
    });
    &own[match face {
        Face::Plain => 0,
        Face::Hand => 1,
        Face::Stamp => 2,
    }]
}

fn others() -> &'static [Type] {
    static OTHER: OnceLock<Vec<Type>> = OnceLock::new();
    OTHER.get_or_init(|| {
        let folder = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
        let read = |name: &&str| Type::parse(std::fs::read(folder.join(name)).ok()?.leak(), 0).ok();
        OTHERS.iter().filter_map(read).collect()
    })
}

fn glyph(face: Face, letter: char) -> Option<(&'static Type, GlyphId)> {
    let own = own(face);
    if let Some(id) = own.glyph_index(letter) {
        return Some((own, id));
    }
    if letter.is_control() || letter.is_whitespace() {
        return None;
    }
    let plain = Some(self::own(Face::Plain)).into_iter().chain(others());
    plain.into_iter().find_map(|face| Some((face, face.glyph_index(letter)?)))
}

pub fn advance(face: Face, letter: char) -> f32 {
    let wide = |(face, id): (&Type, GlyphId)| face.glyph_hor_advance(id).unwrap_or(0) as f32 / face.units_per_em() as f32;
    glyph(face, letter).map_or(if letter == '\t' { 1.2 } else { 0.3 }, wide)
}

pub fn long(face: Face, text: &str) -> f32 {
    text.chars().map(|letter| advance(face, letter)).sum()
}

pub fn wrap(text: &str, most: f32, long: impl Fn(&str) -> f32) -> Vec<String> {
    let mut rows = Vec::new();
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        let mut row = String::new();
        for word in line.split_inclusive(' ') {
            if !row.is_empty() && long(&row) + long(word.trim_end()) > most {
                rows.push(std::mem::take(&mut row));
            }
            for letter in word.chars() {
                if !row.is_empty() && letter != ' ' && long(&row) + long(letter.encode_utf8(&mut [0; 4])) > most {
                    rows.push(std::mem::take(&mut row));
                }
                row.push(letter);
            }
        }
        rows.push(row);
    }
    rows
}

fn rows(words: &Words) -> Vec<String> {
    let most = if words.wide > 0. { words.wide / words.size.max(0.1) } else { f32::MAX };
    wrap(&words.text, most, |text| long(words.face, text))
}

fn edge(words: &Words) -> f32 {
    if words.face == Face::Stamp { words.size * EDGE } else { 0. }
}

pub fn size(words: &Words) -> (f32, f32) {
    let rows = rows(words);
    let wide = rows.iter().map(|row| long(words.face, row.trim_end_matches(' '))).fold(0f32, f32::max) * words.size;
    let edge = edge(words) * 2.;
    (wide.max(words.size * 0.3) + edge * 1.4, rows.len() as f32 * words.size * ROW + edge * 0.8)
}

struct Hand<'a> {
    acts: &'a mut Vec<Act>,
    grow: f32,
    at: Spot,
}

impl Hand<'_> {
    fn spot(&self, x: f32, y: f32) -> Spot {
        [self.at[0] + x * self.grow, self.at[1] - y * self.grow]
    }
}

impl OutlineBuilder for Hand<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.acts.push(Act::Move(self.spot(x, y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.acts.push(Act::Line(self.spot(x, y)));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.acts.push(Act::Curve(self.spot(x1, y1), self.spot(x, y)));
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.acts.push(Act::Cubic(self.spot(x1, y1), self.spot(x2, y2), self.spot(x, y)));
    }

    fn close(&mut self) {
        self.acts.push(Act::Close);
    }
}

pub fn line(face: Face, text: &str, size: f32, at: Spot, acts: &mut Vec<Act>) {
    let mut x = at[0];
    for letter in text.chars() {
        if let Some((face, id)) = glyph(face, letter) {
            face.outline_glyph(id, &mut Hand { acts, grow: size / face.units_per_em() as f32, at: [x, at[1]] });
        }
        x += advance(face, letter) * size;
    }
}

fn ring(wide: f32, high: f32, thick: f32, acts: &mut Vec<Act>) {
    let mut rect = |by: f32, back: bool| {
        let (left, top, right, bottom, turn) = (by, by, wide - by, high - by, (wide.min(high) * 0.16 - by * 0.5).max(0.1));
        let mut spots = vec![
            ([left, top], [left + turn, top], [left, top + turn]),
            ([right, top], [right, top + turn], [right - turn, top]),
            ([right, bottom], [right - turn, bottom], [right, bottom - turn]),
            ([left, bottom], [left, bottom - turn], [left + turn, bottom]),
        ];
        if back {
            spots.reverse();
            spots.iter_mut().for_each(|(_, one, two)| std::mem::swap(one, two));
        }
        acts.push(Act::Move(spots[0].1));
        for index in 1..=4 {
            let (corner, after, before) = spots[index % 4];
            acts.extend([Act::Line(before), Act::Curve(corner, after)]);
        }
        acts.push(Act::Close);
    };
    rect(0., false);
    rect(thick, true);
}

pub fn trace(words: &Words, corners: &Corners) -> Vec<Act> {
    let mut acts = Vec::new();
    let ((wide, high), edge) = (size(words), edge(words));
    if edge > 0. {
        ring(wide, high, words.size * 0.12, &mut acts);
    }
    for (index, row) in rows(words).iter().enumerate() {
        let at = [edge * 1.4, edge * 0.8 + (index as f32 * ROW + BASE) * words.size];
        line(words.face, row, words.size, at, &mut acts);
    }
    let [at, right, down] = *corners;
    let across = [(right[0] - at[0]) / wide, (right[1] - at[1]) / wide];
    let below = [(down[0] - at[0]) / high, (down[1] - at[1]) / high];
    let place = |spot: Spot| [0, 1].map(|axis| at[axis] + across[axis] * spot[0] + below[axis] * spot[1]);
    acts.iter().map(|act| act.placed(place)).collect()
}

impl Act {
    pub fn placed(self, place: impl Fn(Spot) -> Spot) -> Self {
        match self {
            Self::Move(to) => Self::Move(place(to)),
            Self::Line(to) => Self::Line(place(to)),
            Self::Curve(by, to) => Self::Curve(place(by), place(to)),
            Self::Cubic(one, two, to) => Self::Cubic(place(one), place(two), place(to)),
            Self::Close => Self::Close,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_long_text_and_measures_it() {
        let words = Words { text: "Das ist ein langer Satz\n\nEnde".into(), size: 10., wide: 60., face: Face::Plain };
        let (wide, high) = size(&words);
        assert!(wide <= 60. && wide > 30., "{wide}");
        assert_eq!((high / 12.5).round() as usize, rows(&words).len());
        assert_eq!(rows(&words).concat(), "Das ist ein langer SatzEnde");
        let long = Words { text: "Donaudampfschifffahrt".into(), ..words };
        assert!(rows(&long).len() > 1 && size(&long).0 <= 60.);
    }

    #[test]
    fn finds_shapes_for_foreign_letters() {
        for (text, face) in [("Grüße", Face::Hand), ("Привет", Face::Plain), ("OK", Face::Stamp)] {
            let words = Words { text: text.into(), size: 12., wide: 0., face };
            let acts = trace(&words, &[[0., 0.], [size(&words).0, 0.], [0., size(&words).1]]);
            assert!(acts.len() > 20, "{text}");
        }
        assert!(advance(Face::Plain, '☂') > 0.3);
    }
}
