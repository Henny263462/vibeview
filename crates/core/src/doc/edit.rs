use super::{failed, load, own, render};
use anyhow::{Context, Result};
use lopdf::{Dictionary, Document, IncrementalDocument, Object, ObjectId};
use std::collections::HashSet;
use std::sync::Arc;

pub const INHERITED: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

pub struct Edit {
    pub file: IncrementalDocument,
}

impl Edit {
    pub fn new(base: &[u8], password: &str) -> Result<Self> {
        let (whole, doc) = load(base, password).with_context(failed)?;
        Ok(Self { file: IncrementalDocument::create_from(whole.into_owned(), doc) })
    }

    pub fn old(&self) -> &Document {
        self.file.get_prev_documents()
    }

    pub fn new_doc(&mut self) -> &mut Document {
        &mut self.file.new_document
    }

    pub fn get(&self, id: ObjectId) -> Option<&Object> {
        self.file.new_document.objects.get(&id).or_else(|| self.old().objects.get(&id))
    }

    pub fn follow<'a>(&'a self, mut object: &'a Object) -> Option<&'a Object> {
        for _ in 0..16 {
            match object {
                Object::Reference(id) => object = self.get(*id)?,
                _ => return Some(object),
            }
        }
        None
    }

    pub fn look(&self, dict: &Dictionary, key: &[u8]) -> Option<Object> {
        self.follow(dict.get(key).ok()?).cloned()
    }

    pub fn peek(&self, id: ObjectId) -> Option<&Dictionary> {
        self.get(id)?.as_dict().ok()
    }

    pub fn dict(&mut self, id: ObjectId) -> Result<&mut Dictionary> {
        self.file.opt_clone_object_to_new_document(id)?;
        Ok(self.file.new_document.get_object_mut(id)?.as_dict_mut()?)
    }

    pub fn root(&self) -> Result<ObjectId> {
        Ok(self.old().trailer.get(b"Root")?.as_reference()?)
    }

    pub fn part(&mut self, key: &str, change: impl FnOnce(&mut Dictionary)) -> Result<()> {
        let root = self.root()?;
        let held = self.peek(root).and_then(|root| root.get(key.as_bytes()).ok()).cloned();
        match held {
            Some(Object::Reference(id)) => change(self.dict(id)?),
            other => {
                let mut dict = other.and_then(|held| held.as_dict().cloned().ok()).unwrap_or_default();
                change(&mut dict);
                self.dict(root)?.set(key, dict);
            }
        }
        Ok(())
    }

    pub fn inherited(&self, page: ObjectId) -> Dictionary {
        let mut dict = self.peek(page).cloned().unwrap_or_default();
        let mut up = dict.get(b"Parent").and_then(Object::as_reference).ok();
        for _ in 0..64 {
            let Some(node) = up.and_then(|id| self.peek(id)) else { break };
            for key in INHERITED {
                if let (false, Ok(value)) = (dict.has(key), node.get(key)) {
                    dict.set(key, value.clone());
                }
            }
            up = node.get(b"Parent").and_then(Object::as_reference).ok();
        }
        dict
    }

    pub fn annotations(&self, page: ObjectId) -> Vec<Object> {
        let list = self.peek(page).and_then(|page| self.look(page, b"Annots"));
        list.and_then(|list| list.as_array().cloned().ok()).unwrap_or_default()
    }

    pub fn bytes(mut self) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(self.file.get_prev_documents_bytes().len() + (1 << 16));
        self.file.save_to(&mut out)?;
        if !out.ends_with(b"\n") {
            out.push(b'\n');
        }
        Ok(out)
    }

    pub fn done(self, password: &str, pages: usize) -> Result<Vec<u8>> {
        checked(self.bytes()?, password, pages)
    }
}

pub fn checked(out: Vec<u8>, password: &str, pages: usize) -> Result<Vec<u8>> {
    let data = Arc::new(out);
    let found = render(data.clone(), password).map_err(|_| failed())?;
    anyhow::ensure!(found.pages().len() == pages, failed());
    drop(found);
    Ok(Arc::unwrap_or_clone(data))
}

fn alive(doc: &Document, field: &Object, widgets: &HashSet<ObjectId>, deep: usize) -> bool {
    let Some(dict) = own::dict(doc, field).filter(|_| deep < 32) else { return false };
    match dict.get_deref(b"Kids", doc).and_then(Object::as_array) {
        Ok(kids) => kids.iter().any(|kid| alive(doc, kid, widgets, deep + 1)),
        Err(_) => !dict.has(b"Rect") || field.as_reference().is_ok_and(|id| widgets.contains(&id)),
    }
}

fn trim_fields(doc: &mut Document) {
    let widgets: HashSet<ObjectId> =
        doc.page_iter().flat_map(|page| own::annotations(doc, page)).filter_map(|note| note.as_reference().ok()).collect();
    let holders: Vec<(ObjectId, &str)> = doc
        .objects
        .iter()
        .filter_map(|(id, object)| Some((*id, object.as_dict().ok()?)))
        .filter(|(_, dict)| dict.has(b"Kids") && (dict.has(b"T") || dict.has(b"FT")))
        .map(|(id, _)| (id, "Kids"))
        .collect();
    for (id, key) in holders {
        let kids =
            doc.get_dictionary(id).and_then(|dict| dict.get_deref(key.as_bytes(), doc)).and_then(Object::as_array).cloned().unwrap_or_default();
        let kept: Vec<Object> = kids.iter().filter(|kid| alive(doc, kid, &widgets, 0)).cloned().collect();
        if kept.len() < kids.len()
            && let Ok(dict) = doc.get_dictionary_mut(id)
        {
            dict.set(key, kept);
        }
    }
    let Ok(form) = doc.catalog().and_then(|root| root.get_deref(b"AcroForm", doc)).and_then(Object::as_dict).cloned() else { return };
    let fields = form.get_deref(b"Fields", doc).and_then(Object::as_array).cloned().unwrap_or_default();
    let kept: Vec<Object> = fields.into_iter().filter(|field| alive(doc, field, &widgets, 0)).collect();
    let empty = kept.is_empty();
    let mut form = form;
    form.set("Fields", kept);
    form.remove(b"XFA");
    if let Ok(root) = doc.catalog_mut() {
        if empty {
            root.remove(b"AcroForm");
        } else {
            root.set("AcroForm", form);
        }
    }
}

pub fn rewrite(data: &[u8], password: &str, gone: &HashSet<ObjectId>, change: impl FnOnce(&mut Document)) -> Result<Vec<u8>> {
    let (_, mut doc) = load(data, password).with_context(failed)?;
    let pages = doc.page_iter().count();
    gone.iter().for_each(|id| drop(doc.objects.remove(id)));
    doc.traverse_objects(|object| {
        if matches!(object, Object::Reference(id) if gone.contains(id)) {
            *object = Object::Null;
        }
    });
    if let Ok(root) = doc.catalog_mut() {
        root.remove(b"StructTreeRoot");
        root.remove(b"MarkInfo");
    }
    trim_fields(&mut doc);
    change(&mut doc);
    doc.prune_objects();
    if let Some(state) = doc.encryption_state.take() {
        doc.encrypt(&state)?;
    }
    let mut out = Vec::with_capacity(data.len());
    doc.save_to(&mut out)?;
    checked(out, password, pages)
}
