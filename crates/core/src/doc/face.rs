use super::draw::{act, exact, letters, number, packed};
use super::edit::Edit;
use super::field::{Kind, chain, passed};
use super::{helv, own};
use crate::ink::Frame;
use crate::letters::{self, line};
use crate::model::Face;
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Object, ObjectId, Stream, StringFormat, dictionary};

pub struct Look {
    pub area: Frame,
    turn: i64,
    size: f32,
    color: Vec<Operation>,
    back: Option<Vec<Object>>,
    edge: Option<Vec<Object>>,
    thick: f32,
    align: i64,
}

fn paint(parts: &[Object], fill: bool) -> Option<Operation> {
    let name = match (parts.len(), fill) {
        (1, true) => "g",
        (3, true) => "rg",
        (4, true) => "k",
        (1, false) => "G",
        (3, false) => "RG",
        (4, false) => "K",
        _ => return None,
    };
    Some(Operation::new(name, parts.to_vec()))
}

impl Look {
    pub fn read(edit: &Edit, id: ObjectId) -> Option<Self> {
        let doc = edit.old();
        let chain = chain(doc, id);
        let widget = chain.first()?.1;
        let form = doc.catalog().ok().and_then(|root| root.get_deref(b"AcroForm", doc).ok()?.as_dict().ok());
        let usual = |key: &[u8]| passed(doc, &chain, key).or_else(|| form?.get_deref(key, doc).ok());
        let text = usual(b"DA").and_then(|text| text.as_str().ok()).map(|text| String::from_utf8_lossy(text).into_owned()).unwrap_or_default();
        let parts: Vec<&str> = text.split_whitespace().collect();
        let before = |name: &str, count: usize| {
            let at = parts.iter().rposition(|part| *part == name).filter(|at| *at >= count)?;
            parts[at - count..at].iter().map(|part| part.parse::<f32>().ok().map(number)).collect::<Option<Vec<Object>>>()
        };
        let size = parts.iter().rposition(|part| *part == "Tf").and_then(|at| parts.get(at.checked_sub(1)?)?.parse().ok()).unwrap_or(0.);
        let color = [("rg", 3), ("g", 1), ("k", 4)].into_iter().find_map(|(name, count)| paint(&before(name, count)?, true));
        let marks = widget.get_deref(b"MK", doc).ok().and_then(|marks| marks.as_dict().ok());
        let mark = |key: &[u8]| marks.and_then(|marks| marks.get_deref(key, doc).ok());
        let shade = |key: &[u8]| mark(key).and_then(|parts| parts.as_array().ok()).filter(|parts| !parts.is_empty()).cloned();
        let style = widget.get_deref(b"BS", doc).ok().and_then(|style| style.as_dict().ok()?.get_deref(b"W", doc).ok()?.as_float().ok());
        Some(Self {
            area: own::rect(widget.get_deref(b"Rect", doc).ok()?)?,
            turn: mark(b"R").and_then(|turn| turn.as_i64().ok()).unwrap_or(0).rem_euclid(360),
            size,
            color: vec![color.unwrap_or_else(|| act("g", &[0.into()]))],
            back: shade(b"BG"),
            edge: shade(b"BC"),
            thick: style.unwrap_or(1.),
            align: usual(b"Q").and_then(|align| align.as_i64().ok()).unwrap_or(0),
        })
    }

    fn room(&self) -> (f32, f32) {
        let (wide, high) = (self.area.wide(), self.area.high());
        if self.turn % 180 == 90 { (high, wide) } else { (wide, high) }
    }

    fn ground(&self) -> Vec<Operation> {
        let (wide, high) = self.room();
        let rect = |by: f32| act("re", &[number(by), number(by), number(wide - by * 2.), number(high - by * 2.)]);
        let mut out = Vec::new();
        if let Some(back) = self.back.as_ref().and_then(|back| paint(back, true)) {
            out.extend([back, rect(0.), act("f", &[])]);
        }
        if let Some(edge) = self.edge.as_ref().and_then(|edge| paint(edge, false)).filter(|_| self.thick > 0.) {
            out.extend([edge, act("w", &[number(self.thick)]), rect(self.thick / 2.), act("S", &[])]);
        }
        out
    }

    fn store(&self, edit: &mut Edit, operations: Vec<Operation>) -> ObjectId {
        let ((wide, high), area) = (self.room(), (self.area.wide(), self.area.high()));
        let turn = match self.turn {
            90 => [0., 1., -1., 0., area.0, 0.],
            180 => [-1., 0., 0., -1., area.0, area.1],
            270 => [0., -1., 1., 0., 0., area.1],
            _ => [1., 0., 0., 1., 0., 0.],
        };
        let font = dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" };
        let form = dictionary! {
            "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), number(wide), number(high)],
            "Matrix" => turn.map(|side| exact(side as f64)).to_vec(),
            "Resources" => dictionary! { "Font" => dictionary! { "Helv" => font } },
        };
        let content = Content { operations }.encode().unwrap_or_default();
        edit.new_doc().add_object(packed(Stream::new(form, content)))
    }

    pub fn write(&self, edit: &mut Edit, kind: &Kind, text: &str) -> ObjectId {
        let shown = if matches!(kind, Kind::Text { secret: true, .. }) { "*".repeat(text.chars().count()) } else { text.to_string() };
        let plain = helv::encoded(&shown).is_some();
        let long = |text: &str| if plain { helv::long(text) } else { letters::long(Face::Plain, text) };
        let (wide, high) = self.room();
        let edge = if self.edge.is_some() { self.thick } else { 0. };
        let (inner, rows) = ((wide - edge * 2. - 4.).max(1.), matches!(kind, Kind::Text { rows: true, .. }));
        let comb = if let Kind::Text { most: Some(most), comb: true, .. } = kind { Some(wide / *most as f32) } else { None };
        let mut size = if self.size > 0. { self.size } else { ((high - edge * 2.) * 0.68).clamp(4., if rows { 10. } else { 12. }) };
        if self.size <= 0. && !rows && comb.is_none() {
            size = size.min(inner / long(&shown).max(0.01)).max(4.);
        }
        let lines = if rows { letters::wrap(&shown, inner / size, &long) } else { vec![shown.replace('\n', " ")] };
        let first = if rows { high - edge - 2. - size * 0.9 } else { (high - size * 0.925) / 2. + size * 0.207 };
        let mut out = self.ground();
        out.extend([act("BMC", &["Tx".into()]), act("q", &[])]);
        out.extend([act("re", &[number(edge), number(edge), number(wide - edge * 2.), number(high - edge * 2.)]), act("W", &[]), act("n", &[])]);
        out.extend(self.color.clone());
        for (index, row) in lines.iter().enumerate() {
            let y = first - index as f32 * size * 1.15;
            let pieces: Vec<(f32, String)> = match comb {
                Some(cell) => {
                    let place = |(at, letter): (usize, char)| {
                        let letter = letter.to_string();
                        (cell * at as f32 + (cell - long(&letter) * size) / 2., letter)
                    };
                    row.chars().enumerate().map(place).collect()
                }
                None => {
                    let rest = inner - long(row.trim_end()) * size;
                    vec![(edge + 2. + rest.max(0.) * [0., 0.5, 1.][self.align.clamp(0, 2) as usize], row.clone())]
                }
            };
            for (x, text) in pieces {
                out.extend(written(&text, size, x, y));
            }
        }
        out.extend([act("Q", &[]), act("EMC", &[])]);
        self.store(edit, out)
    }

    pub fn tick(&self, edit: &mut Edit, round: bool, on: bool) -> ObjectId {
        let (wide, high) = self.room();
        let mut out = self.ground();
        if on {
            let (side, x, y) = (wide.min(high), wide / 2., high / 2.);
            out.extend(self.color.clone());
            let spots: &[[f32; 2]] = if round {
                &[[-0.2, 0.], [0., -0.2], [0.2, 0.], [0., 0.2]]
            } else {
                &[[-0.3, 0.02], [-0.22, 0.1], [-0.09, -0.05], [0.24, 0.29], [0.32, 0.21], [-0.09, -0.21]]
            };
            for (index, spot) in spots.iter().enumerate() {
                out.push(act(if index == 0 { "m" } else { "l" }, &[number(x + spot[0] * side), number(y + spot[1] * side)]));
            }
            out.push(act("f", &[]));
        }
        self.store(edit, out)
    }
}

fn written(text: &str, size: f32, x: f32, y: f32) -> Vec<Operation> {
    if let Some(data) = helv::encoded(text) {
        return vec![
            act("BT", &[]),
            act("Tf", &["Helv".into(), number(size)]),
            act("Td", &[number(x), number(y)]),
            act("Tj", &[Object::String(data, StringFormat::Literal)]),
            act("ET", &[]),
        ];
    }
    let mut acts = Vec::new();
    line(Face::Plain, text, size, [x, 0.], &mut acts);
    letters(&acts.into_iter().map(|act| act.placed(|spot| [spot[0], y - spot[1]])).collect::<Vec<_>>())
}

pub fn bare(widget: &Dictionary, edit: &Edit) -> bool {
    let looks = widget.get(b"AP").ok().and_then(|looks| edit.follow(looks)).and_then(|looks| looks.as_dict().ok());
    looks.and_then(|looks| edit.follow(looks.get(b"N").ok()?)).is_none()
}

pub fn label(options: &[(String, String)], value: &str) -> String {
    options.iter().find(|(out, _)| out == value).map_or(value, |(_, shown)| shown).to_string()
}
