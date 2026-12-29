use super::{Leaf, TAIL, leaves, load, own, render};
use crate::model::Stroke;
use anyhow::{Context, Result, anyhow};
use lopdf::{IncrementalDocument, Object};
use std::borrow::Borrow;
use std::sync::Arc;
use vibeview_lang::t;

pub fn failed() -> anyhow::Error {
    anyhow!(t("The structure of this PDF is damaged"))
}

fn place<S: Borrow<Stroke>>(file: &mut IncrementalDocument, leaf: &Leaf, strokes: &[S], stored: &mut own::Stored) -> Result<bool> {
    let old = own::annotations(file.get_prev_documents(), leaf.id);
    let mut list: Vec<Object> = old.iter().filter(|note| own::read(file.get_prev_documents(), note).is_none()).cloned().collect();
    if list.len() == old.len() && strokes.is_empty() {
        return Ok(false);
    }
    for stroke in strokes {
        list.push(own::make(&mut file.new_document, leaf, stroke.borrow(), stored)?.into());
    }
    file.opt_clone_object_to_new_document(leaf.id)?;
    let page = file.new_document.get_object_mut(leaf.id)?.as_dict_mut()?;
    if list.is_empty() {
        page.remove(b"Annots");
    } else {
        page.set("Annots", list);
    }
    Ok(true)
}

pub fn write<S: Borrow<Stroke>>(base: &[u8], password: &str, strokes: &[impl AsRef<[S]>]) -> Result<Vec<u8>> {
    let pdf = render(Arc::new(base.to_vec()), password).map_err(|_| failed())?;
    let (whole, doc) = load(base, password).with_context(failed)?;
    let leaves = leaves(&doc, &pdf).filter(|leaves| leaves.len() == strokes.len()).with_context(failed)?;
    let mut file = IncrementalDocument::create_from(whole.into_owned(), doc);
    let (mut changed, mut stored) = (false, own::Stored::new());
    for (leaf, strokes) in leaves.iter().zip(strokes) {
        changed |= place(&mut file, leaf, strokes.as_ref(), &mut stored)?;
    }
    if !changed {
        return Ok(base.to_vec());
    }
    let mut out = Vec::with_capacity(base.len() + (1 << 16));
    file.save_to(&mut out)?;
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    out.extend_from_slice(TAIL);
    out.extend_from_slice(format!("{}\n", base.len()).as_bytes());
    let check = render(Arc::new(out.clone()), password).map_err(|_| failed())?;
    anyhow::ensure!(check.pages().len() == strokes.len(), failed());
    Ok(out)
}
