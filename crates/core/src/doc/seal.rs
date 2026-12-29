use super::draw::{act, embed, letters, number, packed, placed};
use super::edit::Edit;
use super::fill::add_field;
use super::{failed, field, leaves, render, spot};
use crate::ink::{Frame, frame};
use crate::letters::{size, trace};
use crate::model::{Face, Picture, Stroke, Words};
use anyhow::{Context, Result, ensure};
use lopdf::content::Content;
use lopdf::{Document, Object, ObjectId, Stream, StringFormat, dictionary, text_string};
use std::sync::Arc;
use vibeview_lang::t;

const ROOM: usize = 24_000;
const LATER: i64 = 9_999_999_999;

pub struct Place {
    pub page: usize,
    pub area: Frame,
    pub field: Option<ObjectId>,
    pub name: String,
    pub lines: Vec<String>,
    pub date: String,
    pub ink: Vec<Stroke>,
}

#[derive(Clone)]
pub struct Draft {
    data: Vec<u8>,
    hole: std::ops::Range<usize>,
}

#[derive(Clone, Debug)]
pub struct Seal {
    pub page: Option<usize>,
    pub area: Frame,
    pub name: String,
    pub reason: String,
    pub date: String,
    pub proof: Vec<u8>,
    pub parts: [(usize, usize); 2],
    pub whole: bool,
}

impl Draft {
    pub fn parts(&self) -> [&[u8]; 2] {
        [&self.data[..self.hole.start], &self.data[self.hole.end..]]
    }

    pub fn close(mut self, proof: &[u8]) -> Result<Vec<u8>> {
        let hex: String = proof.iter().map(|byte| format!("{byte:02x}")).collect();
        ensure!(hex.len() <= self.hole.len() - 2, t("The signature does not fit into the file"));
        let at = self.hole.start + 1;
        self.data[at..at + hex.len()].copy_from_slice(hex.as_bytes());
        Ok(self.data)
    }
}

fn find(data: &[u8], from: usize, text: &[u8]) -> Option<usize> {
    data[from..].windows(text.len()).position(|part| part == text).map(|at| from + at)
}

fn look(doc: &mut Document, area: &Frame, place: &Place) -> Result<ObjectId> {
    let (wide, high) = (area.wide(), area.high());
    let mut operations = Vec::new();
    let mut means = dictionary! {};
    let has_ink = !place.ink.is_empty();
    let left = if has_ink { wide * 0.5 } else { 0. };
    if has_ink {
        let whole = place.ink.iter().map(frame).fold(Frame::NONE, Frame::join);
        let grow = ((left - 6.) / whole.wide().max(1.)).min((high - 6.) / whole.high().max(1.));
        let from = [(left - whole.wide() * grow) / 2., (high - whole.high() * grow) / 2.];
        let put = |at: [f32; 2]| [from[0] + (at[0] - whole.left) * grow, high - from[1] - (at[1] - whole.top) * grow];
        let mut pictures: Vec<(String, Arc<Picture>)> = Vec::new();
        for stroke in &place.ink {
            let stroke = crate::ink::change(stroke, put, grow);
            if let (Some(picture), Some(corners)) = (&stroke.picture, stroke.corners) {
                let name = format!("Im{}", pictures.len());
                operations.extend(placed(corners, &name));
                pictures.push((name, picture.clone()));
            } else {
                operations.extend(super::draw::ink(&stroke).into_iter().skip(1));
            }
        }
        let mut held = dictionary! {};
        pictures.iter().for_each(|(name, picture)| held.set(name.as_str(), embed(doc, picture)));
        means.set("XObject", held);
    }
    let mut words = Words { text: place.lines.join("\n"), size: 9., wide: 0., face: Face::Plain };
    let need = size(&words);
    words.size *= ((wide - left - 8.) / need.0.max(1.)).min((high - 6.) / need.1.max(1.)).min(1.6);
    let need = size(&words);
    let (x, top) = (left + 4., (high + need.1) / 2.);
    let corners = [[x, top], [x + need.0, top], [x, top - need.1]];
    operations.push(act("rg", &[number(0.1), number(0.1), number(0.12)]));
    operations.extend(letters(&trace(&words, &corners)));
    let form = dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), number(wide), number(high)], "Resources" => means };
    Ok(doc.add_object(packed(Stream::new(form, Content { operations }.encode()?))))
}

fn turn_look(doc: &mut Document, look: ObjectId, turn: i64, area: &Frame) -> Result<()> {
    let (wide, high) = (area.wide(), area.high());
    let turn = match turn.rem_euclid(360) {
        90 => [0., 1., -1., 0., wide, 0.],
        180 => [-1., 0., 0., -1., wide, high],
        270 => [0., -1., 1., 0., 0., high],
        _ => return Ok(()),
    };
    doc.get_object_mut(look)?.as_stream_mut()?.dict.set("Matrix", turn.map(number).to_vec());
    Ok(())
}

pub fn draft(base: &[u8], password: &str, place: &Place) -> Result<Draft> {
    let pdf = render(Arc::new(base.to_vec()), password).map_err(|_| failed())?;
    let mut edit = Edit::new(base, password)?;
    ensure!(edit.old().encryption_state.is_none(), t("PDFs with a password cannot be signed digitally"));
    let leaves = leaves(edit.old(), &pdf).with_context(failed)?;
    let leaf = leaves.get(place.page).with_context(failed)?;
    let back = leaf.place.inverse();
    let area = Frame::between(spot(back, [place.area.left, place.area.top]), spot(back, [place.area.right, place.area.bottom]));
    let page = edit.inherited(leaf.id);
    let turn = edit.look(&page, b"Rotate").and_then(|turn| turn.as_i64().ok()).unwrap_or(0);
    let shown = Frame::new(0., 0., place.area.wide(), place.area.high());
    let look = look(edit.new_doc(), &shown, place)?;
    turn_look(edit.new_doc(), look, turn, &area)?;
    let sign = edit.new_doc().add_object(dictionary! {
        "Type" => "Sig", "Filter" => "Adobe.PPKLite", "SubFilter" => "adbe.pkcs7.detached", "Name" => text_string(&place.name),
        "M" => Object::string_literal(place.date.as_str()), "ByteRange" => vec![0.into(), LATER.into(), LATER.into(), LATER.into()],
        "Contents" => Object::String(vec![0; ROOM], StringFormat::Hexadecimal),
    });
    let sides = [area.left, area.top, area.right, area.bottom].map(number).to_vec();
    match place.field {
        Some(id) => {
            let owner = field::chain(edit.old(), id).iter().find(|(_, dict)| dict.has(b"T")).map_or(id, |(id, _)| *id);
            edit.dict(owner)?.set("V", sign);
            edit.dict(id)?.set("AP", dictionary! { "N" => look });
        }
        None => {
            let name = format!("Signature {}", &crate::fresh()[18..]);
            let id = edit.new_doc().add_object(dictionary! {
                "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig", "F" => 132, "Rect" => sides, "P" => leaf.id, "V" => sign,
                "T" => Object::string_literal(name), "AP" => dictionary! { "N" => look },
            });
            let mut notes = edit.annotations(leaf.id);
            notes.push(id.into());
            edit.dict(leaf.id)?.set("Annots", notes);
            add_field(&mut edit, id)?;
        }
    }
    edit.part("AcroForm", |form| {
        form.set("SigFlags", 3);
        form.remove(b"XFA");
    })?;
    let count = leaves.len();
    let mut data = edit.done(password, count)?;
    let range = find(&data, base.len(), b"/ByteRange").with_context(failed)?;
    let (open, shut) = (find(&data, range, b"[").with_context(failed)?, find(&data, range, b"]").with_context(failed)?);
    let hole = find(&data, base.len(), &[b"<".as_slice(), &[b'0'; 64]].concat()).with_context(failed)?;
    let end = find(&data, hole, b">").with_context(failed)? + 1;
    ensure!(end - hole == ROOM * 2 + 2, failed());
    let text = format!("[0 {hole} {end} {}", data.len() - end);
    ensure!(text.len() <= shut - open, failed());
    data[open..shut].fill(b' ');
    data[open..open + text.len()].copy_from_slice(text.as_bytes());
    Ok(Draft { data, hole: hole..end })
}

pub fn seals(doc: &Document, data: &[u8], leaves: &[super::Leaf]) -> Vec<Seal> {
    let known = field::fields(doc, leaves);
    let mut out = Vec::new();
    for (page, field) in known.iter().enumerate().flat_map(|(page, fields)| fields.iter().map(move |field| (page, field))) {
        if !matches!(field.kind, field::Kind::Seal { signed: true }) {
            continue;
        }
        let chain = field::chain(doc, field.id);
        let Some(sign) = field::passed(doc, &chain, b"V").and_then(|sign| sign.as_dict().ok()) else { continue };
        let text = |key: &[u8]| sign.get_deref(key, doc).ok().map(field::text_of).unwrap_or_default();
        let side = |part: &Object| part.as_i64().ok().and_then(|side| usize::try_from(side).ok());
        let range = sign.get_deref(b"ByteRange", doc).and_then(Object::as_array);
        let sides: Vec<usize> = range.map(|range| range.iter().filter_map(side).collect()).unwrap_or_default();
        let proof = sign.get(b"Contents").and_then(Object::as_str).map(<[u8]>::to_vec).unwrap_or_default();
        let parts = checked(data, &sides, &proof).unwrap_or_default();
        let whole = parts[1].1 > 0 && data[parts[1].0 + parts[1].1..].iter().all(u8::is_ascii_whitespace);
        out.push(Seal { page: Some(page), area: field.area, name: text(b"Name"), reason: text(b"Reason"), date: text(b"M"), proof, parts, whole });
    }
    out
}

fn checked(data: &[u8], sides: &[usize], proof: &[u8]) -> Option<[(usize, usize); 2]> {
    let [first, one, second, two] = sides[..] else { return None };
    let end = second.checked_add(two)?;
    if first != 0 || one >= second || end > data.len() || data.get(one) != Some(&b'<') || data.get(second - 1) != Some(&b'>') {
        return None;
    }
    let hex: Vec<u8> = data[one + 1..second - 1].iter().copied().filter(|part| !part.is_ascii_whitespace()).collect();
    let value = |part: u8| (part as char).to_digit(16).map(|value| value as u8);
    let bytes: Option<Vec<u8>> = hex.chunks(2).map(|pair| Some(value(pair[0])? << 4 | pair.get(1).map_or(Some(0), |part| value(*part))?)).collect();
    (bytes? == proof && !proof.is_empty()).then_some([(0, one), (second, two)])
}
