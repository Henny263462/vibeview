use super::{Leaf, own, spot};
use crate::ink::{Frame, Spot};
use lopdf::{Dictionary, Document, Object, ObjectId, decode_text_string};
use std::collections::{HashMap, HashSet};

const MOST: usize = 20_000;
const DEEP: usize = 24;

#[derive(Clone, Debug, PartialEq)]
pub enum Aim {
    Page(usize, Option<f32>),
    Web(String),
}

#[derive(Clone, Debug)]
pub struct Chapter {
    pub title: String,
    pub level: usize,
    pub aim: Option<Aim>,
}

#[derive(Clone, Debug)]
pub struct Link {
    pub area: Frame,
    pub aim: Aim,
}

struct Guide<'a> {
    doc: &'a Document,
    leaves: &'a [Leaf],
    pages: HashMap<ObjectId, usize>,
    names: HashMap<Vec<u8>, &'a Object>,
}

pub fn look(doc: &Document, leaves: &[Leaf]) -> (Vec<Chapter>, Vec<Vec<Link>>) {
    let pages = leaves.iter().enumerate().map(|(index, leaf)| (leaf.id, index)).collect();
    let mut guide = Guide { doc, leaves, pages, names: HashMap::new() };
    let Ok(root) = doc.catalog() else { return (Vec::new(), vec![Vec::new(); leaves.len()]) };
    if let Some(old) = guide.dict(root, b"Dests") {
        guide.names.extend(old.iter().map(|(name, aim)| (name.clone(), aim)));
    }
    if let Some(tree) = guide.dict(root, b"Names").and_then(|names| guide.dict(names, b"Dests")) {
        guide.gather(tree, 0);
    }
    let mut chapters = Vec::new();
    if let Some(first) = guide.dict(root, b"Outlines").and_then(|outline| outline.get(b"First").ok()) {
        guide.walk(first, 0, &mut HashSet::new(), &mut chapters);
    }
    let links = leaves.iter().map(|leaf| own::annotations(doc, leaf.id).iter().filter_map(|note| guide.link(leaf, note)).collect()).collect();
    (chapters, links)
}

impl<'a> Guide<'a> {
    fn dict(&self, from: &'a Dictionary, key: &[u8]) -> Option<&'a Dictionary> {
        from.get_deref(key, self.doc).ok()?.as_dict().ok()
    }

    fn gather(&mut self, node: &'a Dictionary, deep: usize) {
        if let Some(pairs) = node.get_deref(b"Names", self.doc).ok().and_then(|names| names.as_array().ok()) {
            for pair in pairs.chunks_exact(2) {
                if let Ok(name) = pair[0].as_str() {
                    self.names.insert(name.to_vec(), &pair[1]);
                }
            }
        }
        let kids = node.get_deref(b"Kids", self.doc).ok().and_then(|kids| kids.as_array().ok());
        for kid in kids.into_iter().flatten().filter(|_| deep < DEEP) {
            if let Some(kid) = own::dict(self.doc, kid) {
                self.gather(kid, deep + 1);
            }
        }
    }

    fn walk(&self, first: &'a Object, level: usize, seen: &mut HashSet<ObjectId>, out: &mut Vec<Chapter>) {
        let mut next = Some(first);
        while let Some(object) = next {
            let fresh = object.as_reference().is_ok_and(|id| seen.insert(id));
            let Some(item) = own::dict(self.doc, object).filter(|_| fresh && out.len() < MOST) else { return };
            let title = item.get_deref(b"Title", self.doc).ok().and_then(|title| decode_text_string(title).ok()).unwrap_or_default();
            out.push(Chapter { title: title.split_whitespace().collect::<Vec<_>>().join(" "), level, aim: self.aim(item) });
            if let Some(child) = item.get(b"First").ok().filter(|_| level < DEEP) {
                self.walk(child, level + 1, seen, out);
            }
            next = item.get(b"Next").ok();
        }
    }

    fn link(&self, leaf: &Leaf, note: &Object) -> Option<Link> {
        let note = own::dict(self.doc, note)?;
        if note.get_deref(b"Subtype", self.doc).ok()?.as_name().ok()? != b"Link" {
            return None;
        }
        let area = own::rect(note.get_deref(b"Rect", self.doc).ok()?)?;
        let area = Frame::between(spot(leaf.place, [area.left, area.top]), spot(leaf.place, [area.right, area.bottom]));
        Some(Link { area, aim: self.aim(note)? })
    }

    fn aim(&self, item: &Dictionary) -> Option<Aim> {
        if let Ok(place) = item.get_deref(b"Dest", self.doc) {
            return self.place(place, 0);
        }
        let act = item.get_deref(b"A", self.doc).ok()?.as_dict().ok()?;
        match act.get_deref(b"S", self.doc).ok()?.as_name().ok()? {
            b"GoTo" => self.place(act.get_deref(b"D", self.doc).ok()?, 0),
            b"URI" => {
                let text = String::from_utf8_lossy(act.get_deref(b"URI", self.doc).ok()?.as_str().ok()?).trim().to_string();
                let known = ["https://", "http://", "mailto:"].iter().any(|start| text.to_lowercase().starts_with(start));
                known.then_some(Aim::Web(text))
            }
            _ => None,
        }
    }

    fn place(&self, object: &Object, deep: usize) -> Option<Aim> {
        let object = self.doc.dereference(object).ok()?.1;
        match object {
            Object::Name(name) | Object::String(name, _) if deep < 4 => self.place(self.names.get(name)?, deep + 1),
            Object::Dictionary(dict) if deep < 4 => self.place(dict.get(b"D").ok()?, deep + 1),
            Object::Array(parts) => {
                let index = match parts.first()? {
                    Object::Integer(index) => usize::try_from(*index).ok().filter(|index| *index < self.leaves.len())?,
                    page => *self.pages.get(&page.as_reference().ok()?)?,
                };
                let side = |at: usize| parts.get(at).and_then(|side| side.as_float().ok());
                let spot_of = |at: Spot| spot(self.leaves[index].place, at)[1];
                let high = match parts.get(1).and_then(|kind| kind.as_name().ok()) {
                    Some(b"XYZ") => side(3).map(|y| spot_of([side(2).unwrap_or(0.), y])),
                    Some(b"FitH" | b"FitBH") => side(2).map(|y| spot_of([0., y])),
                    Some(b"FitR") => side(5).map(|y| spot_of([side(2).unwrap_or(0.), y])),
                    _ => None,
                };
                Some(Aim::Page(index, high))
            }
            _ => None,
        }
    }
}
