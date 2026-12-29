use super::{Leaf, own, spot};
use crate::ink::Frame;
use lopdf::{Dictionary, Document, Object, ObjectId, decode_text_string};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Text { rows: bool, secret: bool, most: Option<usize>, comb: bool },
    Check { on: String, set: bool },
    Radio { on: String, set: bool },
    Choice { options: Vec<(String, String)>, typed: bool },
    Seal { signed: bool },
}

#[derive(Clone, Debug)]
pub struct Field {
    pub id: ObjectId,
    pub owner: ObjectId,
    pub area: Frame,
    pub kind: Kind,
    pub value: String,
    pub name: String,
    pub fixed: bool,
}

impl Field {
    pub fn is_open(&self) -> bool {
        !self.fixed && !matches!(self.kind, Kind::Seal { signed: true })
    }
}

pub fn text_of(object: &Object) -> String {
    match object {
        Object::Name(name) => String::from_utf8_lossy(name).into_owned(),
        Object::Array(parts) => parts.first().map(text_of).unwrap_or_default(),
        Object::Stream(stream) => String::from_utf8_lossy(&stream.decompressed_content_with_limit(1 << 20).unwrap_or_default()).into_owned(),
        text => decode_text_string(text).unwrap_or_default(),
    }
}

pub fn chain(doc: &Document, id: ObjectId) -> Vec<(ObjectId, &Dictionary)> {
    let mut out = Vec::new();
    let mut next = Some(id);
    while let Some((id, dict)) = next.and_then(|id| Some((id, doc.get_dictionary(id).ok()?))).filter(|_| out.len() < 32) {
        out.push((id, dict));
        next = dict.get(b"Parent").and_then(Object::as_reference).ok();
    }
    out
}

pub fn passed<'a>(doc: &'a Document, chain: &[(ObjectId, &'a Dictionary)], key: &[u8]) -> Option<&'a Object> {
    chain.iter().find_map(|(_, dict)| dict.get_deref(key, doc).ok())
}

pub fn on_state(doc: &Document, widget: &Dictionary) -> Option<String> {
    let looks = widget.get_deref(b"AP", doc).ok()?.as_dict().ok()?.get_deref(b"N", doc).ok()?.as_dict().ok()?;
    looks.iter().map(|(name, _)| name).find(|name| *name != b"Off").map(|name| String::from_utf8_lossy(name).into_owned())
}

fn options(doc: &Document, list: Option<&Object>) -> Vec<(String, String)> {
    let list = list.and_then(|list| list.as_array().ok()).into_iter().flatten().filter_map(|part| Some(doc.dereference(part).ok()?.1));
    list.map(|part| match part {
        Object::Array(pair) => {
            let side = |at: usize| pair.get(at).and_then(|side| Some(text_of(doc.dereference(side).ok()?.1))).unwrap_or_default();
            (side(0), side(1))
        }
        part => (text_of(part), text_of(part)),
    })
    .collect()
}

fn field(doc: &Document, leaf: &Leaf, note: &Object) -> Option<Field> {
    let id = note.as_reference().ok()?;
    let widget = doc.get_dictionary(id).ok()?;
    if widget.get_deref(b"Subtype", doc).ok()?.as_name().ok()? != b"Widget" {
        return None;
    }
    let shown = widget.get_deref(b"F", doc).ok().and_then(|flags| flags.as_i64().ok()).unwrap_or(0);
    if shown & 0x22 != 0 {
        return None;
    }
    let chain = chain(doc, id);
    let sort = passed(doc, &chain, b"FT")?.as_name().ok()?;
    let owner = chain.iter().find(|(_, dict)| dict.has(b"T")).map_or(id, |(id, _)| *id);
    let flags = passed(doc, &chain, b"Ff").and_then(|flags| flags.as_i64().ok()).unwrap_or(0);
    let has = |bit: u32| flags >> (bit - 1) & 1 == 1;
    let value = passed(doc, &chain, b"V");
    let state = widget.get_deref(b"AS", doc).ok().map(text_of);
    let on = on_state(doc, widget).unwrap_or_else(|| "Yes".into());
    let now = state.or_else(|| value.map(text_of)).unwrap_or_default();
    let kind = match sort {
        b"Tx" => {
            let most = passed(doc, &chain, b"MaxLen").and_then(|most| usize::try_from(most.as_i64().ok()?).ok()).filter(|most| *most > 0);
            Kind::Text { rows: has(13), secret: has(14), most, comb: has(25) && most.is_some() }
        }
        b"Btn" if has(17) => return None,
        b"Btn" if has(16) => Kind::Radio { set: now == on, on },
        b"Btn" => Kind::Check { set: now == on, on },
        b"Ch" => Kind::Choice { options: options(doc, passed(doc, &chain, b"Opt")), typed: has(18) && has(19) },
        b"Sig" => Kind::Seal { signed: value.is_some_and(|value| value.as_dict().is_ok()) },
        _ => return None,
    };
    let area = own::rect(widget.get_deref(b"Rect", doc).ok()?)?;
    let area = Frame::between(spot(leaf.place, [area.left, area.top]), spot(leaf.place, [area.right, area.bottom]));
    let mut names: Vec<String> = chain.iter().filter_map(|(_, dict)| Some(text_of(dict.get_deref(b"T", doc).ok()?))).collect();
    names.reverse();
    let name = passed(doc, &chain, b"TU").map(text_of).filter(|name| !name.is_empty()).unwrap_or_else(|| names.join("."));
    (area.wide() > 0.5 && area.high() > 0.5).then(|| Field {
        id,
        owner,
        area,
        kind,
        value: value.map(text_of).unwrap_or_default().replace("\r\n", "\n").replace('\r', "\n"),
        name,
        fixed: has(1),
    })
}

pub fn fields(doc: &Document, leaves: &[Leaf]) -> Vec<Vec<Field>> {
    if doc.catalog().map_or(true, |root| !root.has(b"AcroForm")) {
        return vec![Vec::new(); leaves.len()];
    }
    leaves.iter().map(|leaf| own::annotations(doc, leaf.id).iter().filter_map(|note| field(doc, leaf, note)).collect()).collect()
}
