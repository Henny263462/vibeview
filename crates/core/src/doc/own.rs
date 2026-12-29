use super::draw::{color, embed, ink, number, packed, placed, unpack};
use super::{Leaf, spot};
use crate::ink::{Frame, bounds, change, frame, outlines};
use crate::model::{Face, Nib, Picture, Stroke};
use kurbo::Affine;
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary, text_string};
use std::collections::HashMap;
use std::sync::Arc;

pub const KEY: &[u8] = b"VibeView";
const PICTURE: &[u8] = b"VibeViewPicture";
const MARKER: f32 = 0.45;

pub type Seen = HashMap<ObjectId, Arc<Picture>>;
pub type Stored = HashMap<usize, ObjectId>;

fn turned(stroke: &Stroke, place: Affine) -> Stroke {
    change(stroke, |at| spot(place, at), 1.)
}

fn area(stroke: &Stroke) -> Frame {
    if stroke.corners.is_some() {
        return frame(stroke).grow(1.);
    }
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
    if stroke.points.iter().flatten().any(|side| !side.is_finite()) || stroke.points.is_empty() && stroke.is_ink() {
        return None;
    }
    let (there, here) = (rect(note.get_deref(b"Rect", doc).ok()?)?, area(&stroke));
    let same = |a: f32, b: f32| (a - b).abs() < 1.;
    let kept = same(there.left, here.left) && same(there.top, here.top) && same(there.right, here.right) && same(there.bottom, here.bottom);
    kept.then_some(stroke)
}

fn pictured(doc: &Document, note: &Object, seen: &mut Seen) -> Option<Arc<Picture>> {
    let id = dict(doc, note)?.get(PICTURE).ok()?.as_reference().ok()?;
    if let Some(picture) = seen.get(&id) {
        return Some(picture.clone());
    }
    let picture = Arc::new(unpack(doc, id)?);
    seen.insert(id, picture.clone());
    Some(picture)
}

pub fn strokes(doc: &Document, leaf: &Leaf, seen: &mut Seen) -> Vec<Stroke> {
    let notes = annotations(doc, leaf.id);
    let own = notes.iter().filter_map(|note| {
        let mut stroke = turned(&read(doc, note)?, leaf.place);
        stroke.picture = pictured(doc, note, seen);
        Some(stroke)
    });
    own.filter(|stroke| stroke.corners.is_none() || stroke.words.is_some() || stroke.picture.is_some()).collect()
}

fn kind(note: &mut Dictionary, stroke: &Stroke) {
    if let Some(words) = &stroke.words {
        let size = words.size;
        let shade: Vec<String> = color(&stroke.color).iter().filter_map(|part| part.as_float().ok()).map(|part| part.to_string()).collect();
        note.set("Subtype", if words.face == Face::Stamp { "Stamp" } else { "FreeText" });
        note.set("Contents", text_string(&words.text));
        note.set("DA", Object::string_literal(format!("/Helv {size:.1} Tf {} rg", shade.join(" "))));
    } else if stroke.picture.is_some() {
        note.set("Subtype", "Stamp");
    } else if stroke.areas.is_empty() {
        let points: Vec<Object> = stroke.points.iter().flat_map(|point| [number(point[0]), number(point[1])]).collect();
        note.set("Subtype", "Ink");
        note.set("InkList", vec![Object::Array(points)]);
        note.set("BS", dictionary! { "W" => number(stroke.width) });
    } else {
        let quad = |area: &Frame| [area.left, area.bottom, area.right, area.bottom, area.left, area.top, area.right, area.top].map(number);
        note.set("Subtype", "Highlight");
        note.set("QuadPoints", stroke.areas.iter().flat_map(quad).collect::<Vec<_>>());
    }
}

pub fn make(doc: &mut Document, leaf: &Leaf, stroke: &Stroke, stored: &mut Stored) -> anyhow::Result<ObjectId> {
    let stroke = turned(stroke, leaf.place.inverse());
    let frame = area(&stroke);
    let sides: Vec<Object> = [frame.left, frame.top, frame.right, frame.bottom].map(number).into();
    let marker = stroke.tool == Nib::Marker;
    let strength = if marker { MARKER } else { 1. };
    let state = dictionary! { "Type" => "ExtGState", "ca" => strength, "BM" => if marker { "Multiply" } else { "Normal" } };
    let mut means = dictionary! { "ExtGState" => dictionary! { "G0" => state } };
    let picture = stroke.picture.as_ref().map(|picture| *stored.entry(Arc::as_ptr(picture) as usize).or_insert_with(|| embed(doc, picture)));
    let operations = match (picture, stroke.corners) {
        (Some(picture), Some(corners)) => {
            means.set("XObject", dictionary! { "Im0" => picture });
            placed(corners, "Im0")
        }
        _ => ink(&stroke),
    };
    let form = dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => sides.clone(), "Resources" => means };
    let content = Content { operations }.encode()?;
    let look = doc.add_object(packed(Stream::new(form, content)));
    let data = doc.add_object(packed(Stream::new(Dictionary::new(), serde_json::to_vec(&stroke)?)));
    let mut note = dictionary! {
        "Type" => "Annot", "Rect" => sides, "F" => 4, "P" => leaf.id, "NM" => Object::string_literal(stroke.id.as_str()),
        "C" => color(&stroke.color), "CA" => strength, "AP" => dictionary! { "N" => look }, "VibeView" => data,
    };
    kind(&mut note, &stroke);
    if let Some(picture) = picture {
        note.set(PICTURE, picture);
    }
    Ok(doc.add_object(note))
}
