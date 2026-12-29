use super::edit::Edit;
use super::face::{Look, bare, label};
use super::field::{Field, Kind, on_state};
use super::{Leaf, field, leaves, load, render};
use anyhow::{Context, Result};
use lopdf::{Dictionary, Document, Object, ObjectId, dictionary, text_string};
use std::sync::Arc;
use vibeview_lang::t;

fn widgets(edit: &Edit, owner: ObjectId) -> Vec<ObjectId> {
    let kids = edit.peek(owner).and_then(|dict| edit.look(dict, b"Kids")).and_then(|kids| kids.as_array().cloned().ok()).unwrap_or_default();
    let kids: Vec<ObjectId> = kids.iter().filter_map(|kid| kid.as_reference().ok()).collect();
    if kids.is_empty() { vec![owner] } else { kids }
}

fn show(edit: &mut Edit, id: ObjectId, look: Object) -> Result<()> {
    let mut looks = edit.peek(id).and_then(|dict| edit.look(dict, b"AP")).and_then(|looks| looks.as_dict().cloned().ok()).unwrap_or_default();
    looks.set("N", look);
    edit.dict(id)?.set("AP", looks);
    Ok(())
}

fn states(edit: &mut Edit, id: ObjectId, on: &str, round: bool) -> Result<()> {
    let Some(look) = Look::read(edit, id) else { return Ok(()) };
    let (yes, no) = (look.tick(edit, round, true), look.tick(edit, round, false));
    let mut looks = Dictionary::new();
    looks.set(on, yes);
    looks.set("Off", no);
    show(edit, id, looks.into())
}

pub fn fill(base: &[u8], password: &str, field: &Field, value: &str) -> Result<Vec<u8>> {
    let mut edit = Edit::new(base, password)?;
    let pages = edit.old().page_iter().count();
    anyhow::ensure!(field.is_open(), t("This field cannot be changed"));
    match &field.kind {
        Kind::Text { .. } | Kind::Choice { .. } => {
            let text = if let Kind::Choice { options, .. } = &field.kind { label(options, value) } else { value.into() };
            let owner = edit.dict(field.owner)?;
            owner.set("V", text_string(&value.replace('\n', "\r")));
            owner.remove(b"RV");
            owner.remove(b"I");
            for id in widgets(&edit, field.owner) {
                let Some(look) = Look::read(&edit, id) else { continue };
                let look = look.write(&mut edit, &field.kind, &text);
                show(&mut edit, id, look.into())?;
            }
        }
        Kind::Check { .. } | Kind::Radio { .. } => {
            let round = matches!(field.kind, Kind::Radio { .. });
            edit.dict(field.owner)?.set("V", Object::Name(value.into()));
            for id in widgets(&edit, field.owner) {
                let known = edit.old().get_dictionary(id).ok().and_then(|dict| on_state(edit.old(), dict));
                let on = known.clone().unwrap_or_else(|| "Yes".into());
                if known.is_none() {
                    states(&mut edit, id, &on, round)?;
                }
                edit.dict(id)?.set("AS", Object::Name(if on == value { value.into() } else { "Off".into() }));
            }
        }
        Kind::Seal { .. } => {}
    }
    edit.part("AcroForm", |form| drop(form.remove(b"XFA")))?;
    edit.done(password, pages)
}

fn missing(edit: &Edit, field: &Field, all: bool) -> bool {
    let Some(widget) = edit.peek(field.id) else { return false };
    match &field.kind {
        Kind::Text { .. } | Kind::Choice { .. } => !field.value.is_empty() && (all || bare(widget, edit)),
        Kind::Check { .. } | Kind::Radio { .. } => bare(widget, edit),
        Kind::Seal { .. } => false,
    }
}

pub fn dress(base: &[u8], password: &str) -> Result<Option<Vec<u8>>> {
    let pdf = render(Arc::new(base.to_vec()), password).map_err(|_| super::failed())?;
    let (_, doc) = load(base, password)?;
    let leaves = leaves(&doc, &pdf).with_context(super::failed)?;
    dressed(base, password, &doc, &leaves)
}

pub fn dressed(base: &[u8], password: &str, doc: &Document, leaves: &[Leaf]) -> Result<Option<Vec<u8>>> {
    let form = doc.catalog().and_then(|root| root.get_deref(b"AcroForm", doc)).and_then(Object::as_dict);
    let Ok(form) = form else { return Ok(None) };
    let all = form.get(b"NeedAppearances").and_then(Object::as_bool).unwrap_or(false);
    let fields: Vec<Field> = field::fields(doc, leaves).into_iter().flatten().collect();
    let mut edit = Edit::new(base, password)?;
    let bare: Vec<&Field> = fields.iter().filter(|field| missing(&edit, field, all)).collect();
    if bare.is_empty() {
        return Ok(None);
    }
    for field in bare {
        match &field.kind {
            Kind::Text { .. } | Kind::Choice { .. } => {
                let text = if let Kind::Choice { options, .. } = &field.kind { label(options, &field.value) } else { field.value.clone() };
                let Some(look) = Look::read(&edit, field.id) else { continue };
                let look = look.write(&mut edit, &field.kind, &text);
                show(&mut edit, field.id, look.into())?;
            }
            Kind::Check { on, set } | Kind::Radio { on, set } => {
                states(&mut edit, field.id, on, matches!(field.kind, Kind::Radio { .. }))?;
                edit.dict(field.id)?.set("AS", Object::Name(if *set { on.clone().into() } else { "Off".into() }));
            }
            Kind::Seal { .. } => {}
        }
    }
    Ok(Some(edit.done(password, leaves.len())?))
}

pub fn add_field(edit: &mut Edit, id: ObjectId) -> Result<()> {
    let mut list = edit.peek(edit.root()?).and_then(|root| edit.look(root, b"AcroForm")).and_then(|form| edit.look(form.as_dict().ok()?, b"Fields"));
    let mut fields = list.take().and_then(|list| list.as_array().cloned().ok()).unwrap_or_default();
    fields.push(id.into());
    edit.part("AcroForm", |form| {
        form.set("Fields", fields);
        if !form.has(b"DA") {
            form.set("DA", Object::string_literal("/Helv 0 Tf 0 g"));
            let font = dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" };
            if !form.has(b"DR") {
                form.set("DR", dictionary! { "Font" => dictionary! { "Helv" => font } });
            }
        }
    })
}
