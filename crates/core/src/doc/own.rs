use super::{Leaf, spot};
use crate::ink::{Frame, Spot, bounds, change, outlines};
use crate::model::{Nib, Stroke};
use kurbo::Affine;
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

pub const KEY: &[u8] = b"VibeView";
const MARKER: f32 = 0.45;

fn turned(stroke: &Stroke, place: Affine) -> Stroke {
    change(stroke, |at| spot(place, at), 1.)
}

fn area(stroke: &Stroke) -> Frame {
    bounds(outlines(stroke).into_iter().flatten()).grow(1.)
}

pub fn rect(object: &Object) -> Option<Frame> {
    let sides: Vec<f32> = object.as_array().ok()?.iter().filter_map(|side| side.as_float().ok()).collect();
    let [a, b, c, d] = sides[..] else { return None };
    Some(Frame::between([a, b], [c, d]))
}

pub fn annotations(doc: &Document, page: ObjectId) -> Vec<Object> {
    let list = doc.get_dictionary(page).ok().and_then(|page| page.get_deref(b"Annots", doc).ok());
    list.and_then(|list| list.as_array().ok()).cloned().unwrap_or_default()
}

pub fn dict<'a>(doc: &'a Document, object: &'a Object) -> Option<&'a Dictionary> {
    doc.dereference(object).ok()?.1.as_dict().ok()
}

pub fn read(doc: &Document, object: &Object) -> Option<Stroke> {
    let note = dict(doc, object)?;
    let data = note.get_deref(KEY, doc).ok()?.as_stream().ok()?;
    let text = data.decompressed_content_with_limit(1 << 26).unwrap_or_else(|_| data.content.clone());
    let stroke: Stroke = serde_json::from_slice(&text).ok()?;
    if stroke.points.iter().flatten().any(|side| !side.is_finite()) || stroke.points.is_empty() && stroke.areas.is_empty() {
        return None;
    }
    let (there, here) = (rect(note.get_deref(b"Rect", doc).ok()?)?, area(&stroke));
    let same = |a: f32, b: f32| (a - b).abs() < 1.;
    let kept = same(there.left, here.left) && same(there.top, here.top) && same(there.right, here.right) && same(there.bottom, here.bottom);
    kept.then_some(stroke)
}

pub fn strokes(doc: &Document, leaf: &Leaf) -> Vec<Stroke> {
    let back = leaf.place;
    annotations(doc, leaf.id).iter().filter_map(|note| read(doc, note)).map(|stroke| turned(&stroke, back)).collect()
}

fn number(value: f32) -> Object {
    Object::Real((value as f64 * 100.).round() / 100.)
}

fn color(text: &str) -> Vec<Object> {
    let value = u32::from_str_radix(text.trim_start_matches('#'), 16).unwrap_or(0x1a1a1a);
    [value >> 16 & 255, value >> 8 & 255, value & 255].map(|part| Object::Real((part as f64 / 0.255).round() / 1000.)).into()
}

fn picture(stroke: &Stroke) -> Vec<Operation> {
    let mut out = vec![Operation::new("gs", vec!["G0".into()]), Operation::new("rg", color(&stroke.color))];
    let mut add = |name: &str, spots: &[Spot]| out.push(Operation::new(name, spots.iter().flatten().map(|side| number(*side)).collect()));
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

fn packed(mut stream: Stream) -> Object {
    let _ = stream.compress();
    Object::Stream(stream)
}

pub fn make(doc: &mut Document, leaf: &Leaf, stroke: &Stroke) -> anyhow::Result<ObjectId> {
    let stroke = turned(stroke, leaf.place.inverse());
    let frame = area(&stroke);
    let sides: Vec<Object> = [frame.left, frame.top, frame.right, frame.bottom].map(number).into();
    let marker = stroke.tool == Nib::Marker;
    let strength = if marker { MARKER } else { 1. };
    let state = dictionary! { "Type" => "ExtGState", "ca" => strength, "BM" => if marker { "Multiply" } else { "Normal" } };
    let form = dictionary! {
        "Type" => "XObject", "Subtype" => "Form", "BBox" => sides.clone(),
        "Resources" => dictionary! { "ExtGState" => dictionary! { "G0" => state } },
    };
    let content = Content { operations: picture(&stroke) }.encode()?;
    let look = doc.add_object(packed(Stream::new(form, content)));
    let data = doc.add_object(packed(Stream::new(Dictionary::new(), serde_json::to_vec(&stroke)?)));
    let mut note = dictionary! {
        "Type" => "Annot", "Rect" => sides, "F" => 4, "P" => leaf.id, "NM" => Object::string_literal(stroke.id.as_str()),
        "C" => color(&stroke.color), "CA" => strength, "AP" => dictionary! { "N" => look }, "VibeView" => data,
    };
    if stroke.areas.is_empty() {
        let points: Vec<Object> = stroke.points.iter().flat_map(|point| [number(point[0]), number(point[1])]).collect();
        note.set("Subtype", "Ink");
        note.set("InkList", vec![Object::Array(points)]);
        note.set("BS", dictionary! { "W" => number(stroke.width) });
    } else {
        let quad = |area: &Frame| [area.left, area.bottom, area.right, area.bottom, area.left, area.top, area.right, area.top].map(number);
        note.set("Subtype", "Highlight");
        note.set("QuadPoints", stroke.areas.iter().flat_map(quad).collect::<Vec<_>>());
    }
    Ok(doc.add_object(note))
}
