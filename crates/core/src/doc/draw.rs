use crate::ink::{Spot, outlines};
use crate::letters::{Act, trace};
use crate::model::{Grain, Picture, Stroke};
use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

pub fn number(value: f32) -> Object {
    Object::Real((value as f64 * 100.).round() / 100.)
}

pub fn exact(value: f64) -> Object {
    Object::Real((value * 1e5).round() / 1e5)
}

pub fn act(name: &str, sides: &[Object]) -> Operation {
    Operation::new(name, sides.to_vec())
}

pub fn color(text: &str) -> Vec<Object> {
    let value = u32::from_str_radix(text.trim_start_matches('#'), 16).unwrap_or(0x1a1a1a);
    [value >> 16 & 255, value >> 8 & 255, value & 255].map(|part| Object::Real((part as f64 / 0.255).round() / 1000.)).into()
}

pub fn packed(mut stream: Stream) -> Object {
    let _ = stream.compress();
    Object::Stream(stream)
}

fn move_by(name: &str, spots: &[Spot]) -> Operation {
    Operation::new(name, spots.iter().flatten().map(|side| number(*side)).collect())
}

pub fn letters(acts: &[Act]) -> Vec<Operation> {
    let mut last = [0f32; 2];
    let mut out: Vec<Operation> = acts
        .iter()
        .map(|act| {
            let from = last;
            match *act {
                Act::Move(to) => {
                    last = to;
                    move_by("m", &[to])
                }
                Act::Line(to) => {
                    last = to;
                    move_by("l", &[to])
                }
                Act::Curve(by, to) => {
                    last = to;
                    let toward = |end: Spot| [end[0] + (by[0] - end[0]) * 2. / 3., end[1] + (by[1] - end[1]) * 2. / 3.];
                    move_by("c", &[toward(from), toward(to), to])
                }
                Act::Cubic(one, two, to) => {
                    last = to;
                    move_by("c", &[one, two, to])
                }
                Act::Close => move_by("h", &[]),
            }
        })
        .collect();
    out.push(move_by("f", &[]));
    out
}

pub fn ink(stroke: &Stroke) -> Vec<Operation> {
    let mut out = vec![act("gs", &["G0".into()]), Operation::new("rg", color(&stroke.color))];
    if let (Some(words), Some(corners)) = (&stroke.words, &stroke.corners) {
        out.extend(letters(&trace(words, corners)));
        return out;
    }
    let mut add = |name: &str, spots: &[Spot]| out.push(move_by(name, spots));
    for part in outlines(stroke) {
        let Some(first) = part.first() else { continue };
        add("m", &[*first]);
        if !stroke.areas.is_empty() {
            part[1..].iter().for_each(|spot| add("l", &[*spot]));
            add("h", &[]);
            continue;
        }
        let (mut from, mut last) = (*first, *first);
        for spot in &part[1..] {
            let to = [(last[0] + spot[0]) / 2., (last[1] + spot[1]) / 2.];
            let toward = |end: Spot| [end[0] + (last[0] - end[0]) * 2. / 3., end[1] + (last[1] - end[1]) * 2. / 3.];
            add("c", &[toward(from), toward(to), to]);
            (from, last) = (to, *spot);
        }
        add("l", &[last]);
        add("h", &[]);
    }
    add("f", &[]);
    out
}

pub fn placed([at, right, down]: [Spot; 3], name: &str) -> Vec<Operation> {
    let sides = [right[0] - at[0], right[1] - at[1], at[0] - down[0], at[1] - down[1], down[0], down[1]].map(|side| exact(side as f64));
    vec![act("q", &[]), act("cm", &sides), act("Do", &[name.into()]), act("Q", &[])]
}

pub fn embed(doc: &mut Document, picture: &Picture) -> ObjectId {
    let head = |space: &str, bits: i64| {
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => picture.wide as i64, "Height" => picture.high as i64,
            "ColorSpace" => space, "BitsPerComponent" => bits,
        }
    };
    match &picture.grain {
        Grain::Jpeg { data, gray } => {
            let mut dict = head(if *gray { "DeviceGray" } else { "DeviceRGB" }, 8);
            dict.set("Filter", "DCTDecode");
            doc.add_object(Stream::new(dict, data.clone()))
        }
        Grain::Pixels { rgb, alpha } => {
            let mask = alpha.as_ref().map(|alpha| doc.add_object(packed(Stream::new(head("DeviceGray", 8), alpha.clone()))));
            let gray = rgb.chunks_exact(3).all(|part| part[0] == part[1] && part[1] == part[2]);
            let data = if gray { rgb.iter().step_by(3).copied().collect() } else { rgb.clone() };
            let mut dict = head(if gray { "DeviceGray" } else { "DeviceRGB" }, 8);
            if let Some(mask) = mask {
                dict.set("SMask", mask);
            }
            doc.add_object(packed(Stream::new(dict, data)))
        }
    }
}

pub fn unpack(doc: &Document, id: ObjectId) -> Option<Picture> {
    let stream = doc.get_object(id).ok()?.as_stream().ok()?;
    let side = |dict: &Dictionary, key: &[u8]| dict.get(key).ok()?.as_i64().ok()?.try_into().ok();
    let (wide, high): (u32, u32) = (side(&stream.dict, b"Width")?, side(&stream.dict, b"Height")?);
    let gray = stream.dict.get(b"ColorSpace").ok()?.as_name().ok()? == b"DeviceGray";
    let count = wide as usize * high as usize;
    if stream.dict.get(b"Filter").and_then(Object::as_name).is_ok_and(|name| name == b"DCTDecode") {
        return Some(Picture { wide, high, grain: Grain::Jpeg { data: stream.content.clone(), gray } });
    }
    let whole = |stream: &Stream, size: usize| {
        let data = stream.decompressed_content_with_limit(size + 1024).unwrap_or_else(|_| stream.content.clone());
        (data.len() >= size).then_some(data)
    };
    let data = whole(stream, count * if gray { 1 } else { 3 })?;
    let rgb = if gray { data.iter().flat_map(|part| [*part; 3]).collect() } else { data };
    let mask = stream.dict.get(b"SMask").ok().and_then(|mask| doc.dereference(mask).ok()?.1.as_stream().ok());
    Some(Picture { wide, high, grain: Grain::Pixels { rgb, alpha: mask.and_then(|mask| whole(mask, count)) } })
}
