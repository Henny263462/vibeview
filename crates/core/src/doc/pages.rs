use super::edit::{Edit, INHERITED, checked, rewrite};
use super::{failed, field, fill, load, own};
use anyhow::{Context, Result, anyhow};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary, text_string};
use std::collections::{HashMap, HashSet};
use vibeview_lang::t;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum From {
    Own(usize),
    Blank(f32, f32),
    Other(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub from: From,
    pub turn: i32,
}

fn turned(dict: &mut Dictionary, turn: i32) {
    let old = dict.get(b"Rotate").and_then(Object::as_i64).unwrap_or(0);
    dict.set("Rotate", (old + turn as i64 * 90).rem_euclid(360));
}

fn whole(edit: &Edit, page: ObjectId, tree: ObjectId) -> Dictionary {
    let mut dict = edit.inherited(page);
    for key in INHERITED {
        if let (true, Some(value)) = (key != b"Resources", edit.look(&dict, key)) {
            dict.set(key, value);
        }
    }
    dict.set("Parent", tree);
    dict
}

fn gather(doc: &Document, from: &Object, pages: &HashSet<ObjectId>, found: &mut HashSet<ObjectId>) {
    let mut open = vec![from];
    while let Some(object) = open.pop() {
        match object {
            Object::Reference(id) if !pages.contains(id) => {
                if let (true, Some(object)) = (found.insert(*id), doc.objects.get(id)) {
                    open.push(object);
                }
            }
            Object::Array(parts) => open.extend(parts),
            Object::Dictionary(dict) => {
                open.extend(dict.iter().filter(|(key, _)| *key != b"Parent" && *key != b"StructParents").map(|(_, part)| part))
            }
            Object::Stream(stream) => open.extend(stream.dict.iter().map(|(_, part)| part)),
            _ => {}
        }
    }
}

struct Guest {
    pages: Vec<ObjectId>,
    fields: Vec<ObjectId>,
}

fn invite(edit: &mut Edit, data: &[u8], tree: ObjectId) -> Result<Guest> {
    let (_, mut doc) = load(data, "").map_err(|error| match error {
        lopdf::Error::InvalidPassword => anyhow!(t("The PDF to insert is protected with a password")),
        other => other.into(),
    })?;
    doc.renumber_objects_with(edit.new_doc().max_id + 1);
    let pages: Vec<ObjectId> = doc.page_iter().collect();
    let known: HashSet<ObjectId> = pages.iter().copied().collect();
    let host = Edit { file: lopdf::IncrementalDocument::create_from(Vec::new(), doc) };
    let mut fields = Vec::new();
    let mut found = HashSet::new();
    let mut ready = Vec::new();
    for id in &pages {
        let dict = whole(&host, *id, tree);
        gather(host.old(), &Object::Dictionary(dict.clone()), &known, &mut found);
        for note in own::annotations(host.old(), *id).iter().filter_map(|note| note.as_reference().ok()) {
            let chain = field::chain(host.old(), note);
            if field::passed(host.old(), &chain, b"FT").is_some()
                && let Some((top, _)) = chain.last()
                && !fields.contains(top)
            {
                fields.push(*top);
                gather(host.old(), &Object::Reference(*top), &known, &mut found);
            }
        }
        ready.push((*id, dict));
    }
    found.remove(&tree);
    let guest = host.old();
    let new = edit.new_doc();
    for id in found {
        if let Some(object) = guest.objects.get(&id) {
            new.objects.insert(id, object.clone());
        }
    }
    ready.into_iter().for_each(|(id, dict)| drop(new.objects.insert(id, dict.into())));
    new.max_id = new.max_id.max(guest.max_id);
    Ok(Guest { pages, fields })
}

fn rename(edit: &mut Edit, field: ObjectId, taken: &mut HashSet<String>) -> Result<()> {
    let name = edit.peek(field).and_then(|dict| edit.look(dict, b"T")).map(|name| field::text_of(&name)).unwrap_or_default();
    let free = (1..).map(|count| if count == 1 { name.clone() } else { format!("{name} {count}") }).find(|name| !taken.contains(name));
    let free = free.unwrap_or_default();
    if free != name {
        edit.dict(field)?.set("T", text_string(&free));
    }
    taken.insert(free);
    Ok(())
}

fn taken(edit: &Edit) -> HashSet<String> {
    let doc = edit.old();
    let form = doc.catalog().and_then(|root| root.get_deref(b"AcroForm", doc)).and_then(Object::as_dict);
    let fields = form.and_then(|form| form.get_deref(b"Fields", doc)).and_then(Object::as_array);
    let names = fields.into_iter().flatten().filter_map(|field| Some(field::text_of(own::dict(doc, field)?.get_deref(b"T", doc).ok()?)));
    names.collect()
}

pub fn arrange(base: &[u8], password: &str, slots: &[Slot], other: Option<&[u8]>) -> Result<Vec<u8>> {
    anyhow::ensure!(!slots.is_empty(), t("A PDF needs at least one page"));
    let mut edit = Edit::new(base, password)?;
    let old: Vec<ObjectId> = edit.old().page_iter().collect();
    let tree = edit.old().catalog()?.get(b"Pages")?.as_reference().ok().with_context(failed)?;
    let same = slots.len() == old.len() && slots.iter().enumerate().all(|(index, slot)| slot.from == From::Own(index));
    if same {
        for (id, slot) in old.iter().zip(slots).filter(|(_, slot)| slot.turn % 4 != 0) {
            let mut dict = whole(&edit, *id, tree);
            turned(&mut dict, slot.turn);
            let turn = dict.get(b"Rotate")?.clone();
            edit.dict(*id)?.set("Rotate", turn);
        }
        return edit.done(password, old.len());
    }
    let guest = other.map(|data| invite(&mut edit, data, tree)).transpose()?;
    let (mut kids, mut used): (Vec<Object>, HashMap<ObjectId, usize>) = (Vec::new(), HashMap::new());
    for slot in slots {
        let known = match slot.from {
            From::Own(index) => Some(*old.get(index).with_context(failed)?),
            From::Other(index) => Some(*guest.as_ref().and_then(|guest| guest.pages.get(index)).with_context(failed)?),
            From::Blank(..) => None,
        };
        let mut dict = match (known, slot.from) {
            (Some(id), _) => whole(&edit, id, tree),
            (None, From::Blank(wide, high)) => dictionary! {
                "Type" => "Page", "Parent" => tree, "Resources" => Dictionary::new(),
                "MediaBox" => vec![0.into(), 0.into(), Object::Real(wide as f64), Object::Real(high as f64)],
            },
            _ => Dictionary::new(),
        };
        turned(&mut dict, slot.turn);
        let count = known.map_or(0, |id| *used.entry(id).and_modify(|count| *count += 1).or_insert(0));
        let id = match known {
            Some(id) if count == 0 => id,
            Some(_) => {
                dict.remove(b"Annots");
                edit.new_doc().new_object_id()
            }
            None => edit.new_doc().new_object_id(),
        };
        edit.new_doc().objects.insert(id, dict.into());
        kids.push(id.into());
    }
    edit.new_doc().objects.insert(tree, dictionary! { "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids }.into());
    if let Some(guest) = guest {
        let mut taken = taken(&edit);
        for field in guest.fields {
            rename(&mut edit, field, &mut taken)?;
            fill::add_field(&mut edit, field)?;
        }
    }
    let root = edit.root()?;
    edit.dict(root)?.remove(b"PageLabels");
    let gone: HashSet<ObjectId> = old.into_iter().filter(|id| !used.contains_key(id)).collect();
    let out = edit.bytes()?;
    if gone.is_empty() { checked(out, password, slots.len()) } else { rewrite(&out, password, &gone, |_| {}) }
}

pub fn paper(wide: f32, high: f32) -> Result<Vec<u8>> {
    let mut doc = Document::with_version("1.7");
    let tree = doc.new_object_id();
    let content = doc.add_object(Stream::new(Dictionary::new(), Vec::new()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => tree, "Resources" => Dictionary::new(), "Contents" => content,
        "MediaBox" => vec![0.into(), 0.into(), Object::Real(wide as f64), Object::Real(high as f64)],
    });
    doc.objects.insert(tree, dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] }.into());
    let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
    doc.trailer.set("Root", root);
    let mut out = Vec::new();
    doc.save_to(&mut out)?;
    Ok(out)
}
