mod draw;
mod edit;
mod face;
mod field;
mod fill;
mod ghost;
mod helv;
mod look;
mod own;
mod pages;
mod seal;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trials;
mod write;

pub use field::{Field, Kind};
pub use fill::{dress, fill};
pub use ghost::{Swap, layer, redact};
pub use look::{Aim, Chapter, Link};
pub use pages::{From, Slot, arrange, paper};
pub use seal::{Draft, Place, Seal, draft};
use write::failed;
pub use write::write;

use crate::ink::Spot;
use crate::model::Stroke;
use anyhow::anyhow;
use hayro_interpret::TransformExt;
use hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use kurbo::{Affine, Point};
pub use lopdf::ObjectId as Id;
use lopdf::{Document, IncrementalDocument, LoadOptions, Object, ObjectId};
use std::borrow::Cow;
use std::sync::Arc;
use vibeview_lang::t;

const TAIL: &[u8] = b"%VibeView ";

pub struct Opened {
    pub pdf: Arc<Pdf>,
    pub base: Arc<Vec<u8>>,
    pub password: String,
    pub sizes: Vec<(f32, f32)>,
    pub strokes: Vec<Vec<Stroke>>,
    pub chapters: Vec<Chapter>,
    pub links: Vec<Vec<Link>>,
    pub fields: Vec<Vec<Field>>,
    pub seals: Vec<Seal>,
    pub locked: Option<String>,
}

pub enum Trouble {
    Password,
    Other(anyhow::Error),
}

struct Leaf {
    id: ObjectId,
    place: Affine,
}

fn spot(place: Affine, at: Spot) -> Spot {
    let at = place * Point::new(at[0] as f64, at[1] as f64);
    [at.x as f32, at.y as f32]
}

fn render(data: Arc<Vec<u8>>, password: &str) -> Result<Pdf, Trouble> {
    Pdf::new_with_password(data, password).map_err(|error| match error {
        LoadPdfError::Decryption(DecryptionError::PasswordProtected) => Trouble::Password,
        LoadPdfError::Decryption(_) => Trouble::Other(anyhow!(t("This kind of encryption is not supported"))),
        LoadPdfError::Invalid => Trouble::Other(anyhow!(t("This is not a readable PDF file"))),
    })
}

fn load<'a>(data: &'a [u8], password: &str) -> lopdf::Result<(Cow<'a, [u8]>, Document)> {
    let read = |data: &[u8]| Document::load_mem_with_options(data, LoadOptions::with_password(password));
    match read(data) {
        Err(lopdf::Error::InvalidPassword) => {
            let moved = lock_as_object(data)?;
            let doc = read(&moved)?;
            Ok((moved.into(), doc))
        }
        doc => Ok((data.into(), doc?)),
    }
}

fn lock_as_object(data: &[u8]) -> lopdf::Result<Vec<u8>> {
    let doc = Document::load_mem(data)?;
    let Ok(lock) = doc.trailer.get(b"Encrypt").and_then(Object::as_dict).cloned() else {
        return Err(lopdf::Error::InvalidPassword);
    };
    let mut file = IncrementalDocument::create_from(data.to_vec(), doc);
    let id = file.new_document.add_object(lock);
    file.new_document.trailer.set("Encrypt", id);
    let mut out = Vec::with_capacity(data.len() + 2048);
    file.save_to(&mut out)?;
    Ok(out)
}

fn leaves(doc: &Document, pdf: &Pdf) -> Option<Vec<Leaf>> {
    let ids: Vec<ObjectId> = doc.page_iter().collect();
    let pages = pdf.pages();
    (ids.len() == pages.len())
        .then(|| ids.into_iter().zip(pages.iter()).map(|(id, page)| Leaf { id, place: page.initial_transform(true).to_kurbo() }).collect())
}

fn before(data: &[u8]) -> Option<usize> {
    let from = data.len().saturating_sub(40);
    let at = from + data[from..].windows(TAIL.len()).rposition(|part| part == TAIL)?;
    let size: usize = std::str::from_utf8(&data[at + TAIL.len()..]).ok()?.trim().parse().ok()?;
    (size > 0 && size < at).then_some(size)
}

pub fn plain(data: Vec<u8>, password: &str) -> anyhow::Result<Pdf> {
    render(Arc::new(data), password).map_err(|trouble| match trouble {
        Trouble::Password => anyhow!(t("That password is wrong.")),
        Trouble::Other(error) => error,
    })
}

pub fn open(data: Vec<u8>, password: &str) -> Result<Opened, Trouble> {
    let data = Arc::new(data);
    let pdf = render(data.clone(), password)?;
    let sizes = pdf.pages().iter().map(|page| page.render_dimensions()).collect::<Vec<_>>();
    if sizes.is_empty() {
        return Err(Trouble::Other(anyhow!(t("This PDF has no pages"))));
    }
    let count = sizes.len();
    let bare = |locked: String| Opened {
        pdf: Arc::new(Pdf::new_with_password(data.clone(), password).expect("read before")),
        base: data.clone(),
        password: password.into(),
        sizes: sizes.clone(),
        strokes: vec![Vec::new(); count],
        chapters: Vec::new(),
        links: vec![Vec::new(); count],
        fields: vec![Vec::new(); count],
        seals: Vec::new(),
        locked: Some(locked),
    };
    let doc = match load(&data, password) {
        Ok((_, doc)) => doc,
        Err(error) => return Ok(bare(error.to_string())),
    };
    let Some(leaves) = leaves(&doc, &pdf) else { return Ok(bare(t("The page list is damaged").into())) };
    let mut seen = own::Seen::new();
    let strokes: Vec<Vec<Stroke>> = leaves.iter().map(|leaf| own::strokes(&doc, leaf, &mut seen)).collect();
    let (fields, seals) = (field::fields(&doc, &leaves), seal::seals(&doc, &data, &leaves));
    let (chapters, links) = look::look(&doc, &leaves);
    let (mut base, mut shown) = (data.clone(), pdf);
    if strokes.iter().any(|page| !page.is_empty()) {
        let old = before(&data)
            .map(|size| Arc::new(data[..size].to_vec()))
            .filter(|old| render(old.clone(), password).is_ok_and(|old| old.pages().len() == count));
        base = old.unwrap_or(base);
        let clean = write(&base, password, &vec![Vec::<Stroke>::new(); count]).map_err(Trouble::Other)?;
        let worn = dress(&clean, password).ok().flatten();
        shown = render(Arc::new(worn.unwrap_or(clean)), password)?;
    } else if let Ok(Some(worn)) = fill::dressed(&data, password, &doc, &leaves) {
        shown = render(Arc::new(worn), password)?;
    }
    Ok(Opened { pdf: Arc::new(shown), base, password: password.into(), sizes, strokes, chapters, links, fields, seals, locked: None })
}
