use super::draw::{act, embed, exact, packed, placed};
use super::edit::{Edit, rewrite};
use super::{failed, field, leaves, load, own, render, spot};
use crate::ink::Frame;
use crate::model::Picture;
use crate::text::Word;
use anyhow::{Context, Result};
use kurbo::Affine;
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary, text_string};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const HIGH: f64 = 1.11;
const LOW: f64 = 0.23;

pub struct Swap {
    pub page: usize,
    pub picture: Picture,
    pub words: Vec<Word>,
    pub veils: Vec<Frame>,
    pub gone: Vec<String>,
}

fn fonts(doc: &mut Document, words: &[Word]) -> (HashMap<char, usize>, Vec<ObjectId>) {
    let mut codes: HashMap<char, usize> = HashMap::new();
    for letter in words.iter().flat_map(|word| word.text.chars()).chain([' ']) {
        let next = codes.len();
        codes.entry(letter).or_insert(next);
    }
    let mut letters: Vec<(char, usize)> = codes.iter().map(|(letter, code)| (*letter, *code)).collect();
    letters.sort_by_key(|(_, code)| *code);
    let blank = doc.add_object(Stream::new(Dictionary::new(), b"500 0 d0".to_vec()));
    let mut out = Vec::new();
    for part in letters.chunks(255) {
        let names: Vec<Object> = part.iter().enumerate().map(|(index, _)| format!("g{}", index + 1).into_bytes()).map(Object::Name).collect();
        let mut looks = Dictionary::new();
        names.iter().filter_map(|name| name.as_name().ok()).for_each(|name| looks.set(name.to_vec(), blank));
        let mut map = String::from("/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /Ghost def /CMapType 2 def\n");
        map += "1 begincodespacerange <00> <FF> endcodespacerange\n";
        for (index, rows) in part.chunks(100).enumerate() {
            map += &format!("{} beginbfchar\n", rows.len());
            for (row, (letter, _)) in rows.iter().enumerate() {
                let wide: String = letter.encode_utf16(&mut [0; 2]).iter().map(|unit| format!("{unit:04X}")).collect();
                map += &format!("<{:02X}> <{wide}>\n", index * 100 + row + 1);
            }
            map += "endbfchar\n";
        }
        map += "endcmap CMapName currentdict /CMap defineresource pop end end\n";
        let map = doc.add_object(packed(Stream::new(Dictionary::new(), map.into_bytes())));
        let mut order = vec![1.into()];
        order.extend(names);
        out.push(doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type3", "FontBBox" => vec![0.into(), (-230).into(), 500.into(), 880.into()],
            "FontMatrix" => vec![Object::Real(0.001), 0.into(), 0.into(), Object::Real(0.001), 0.into(), 0.into()],
            "FirstChar" => 1, "LastChar" => part.len() as i64, "Widths" => vec![Object::Integer(500); part.len()],
            "Encoding" => dictionary! { "Type" => "Encoding", "Differences" => order }, "CharProcs" => looks,
            "Resources" => Dictionary::new(), "ToUnicode" => map,
        }));
    }
    (codes, out)
}

fn ghost(doc: &mut Document, words: &[Word], back: Affine) -> (Vec<Operation>, Dictionary) {
    let words: Vec<Word> = words.iter().filter(|word| !word.text.is_empty() && word.area.wide() > 0. && word.area.high() > 0.).cloned().collect();
    let (codes, fonts) = fonts(doc, &words);
    let mut out = vec![act("BT", &[]), act("Tr", &[3.into()])];
    let mut last = None;
    for Word { text, area, turn } in &words {
        let letters: Vec<usize> = text.chars().chain([' ']).map(|letter| codes[&letter]).collect();
        let (left, top, right, bottom) = (area.left as f64, area.top as f64, area.right as f64, area.bottom as f64);
        let (along, across) = if turn % 2 == 0 { (right - left, bottom - top) } else { (bottom - top, right - left) };
        let (wide, high) = (along / ((letters.len() - 1) as f64 * 0.5), across / HIGH);
        let low = LOW * high;
        let sides = match turn {
            1 => [0., wide, high, 0., left + low, top],
            2 => [-wide, 0., 0., high, right, top + low],
            3 => [0., -wide, -high, 0., right - low, bottom],
            _ => [wide, 0., 0., -high, left, bottom - low],
        };
        let place = back * Affine::new(sides);
        out.push(act("Tm", &place.as_coeffs().map(exact)));
        for run in letters.chunk_by(|a, b| a / 255 == b / 255) {
            let font = run[0] / 255;
            if last != Some(font) {
                out.push(act("Tf", &[format!("VV{font}").into(), 1.into()]));
                last = Some(font);
            }
            let data = run.iter().map(|code| (code % 255 + 1) as u8).collect();
            out.push(act("Tj", &[Object::String(data, StringFormat::Hexadecimal)]));
        }
    }
    out.push(act("ET", &[]));
    let mut held = Dictionary::new();
    fonts.into_iter().enumerate().for_each(|(index, font)| held.set(format!("VV{index}"), font));
    (out, held)
}

fn stream(edit: &mut Edit, operations: Vec<Operation>) -> Result<Object> {
    let content = Content { operations }.encode()?;
    Ok(edit.new_doc().add_object(packed(Stream::new(Dictionary::new(), content))).into())
}

pub fn layer(base: &[u8], password: &str, pages: &[(usize, Vec<Word>)]) -> Result<Vec<u8>> {
    let pdf = render(Arc::new(base.to_vec()), password).map_err(|_| failed())?;
    let mut edit = Edit::new(base, password)?;
    let leaves = leaves(edit.old(), &pdf).with_context(failed)?;
    for (page, words) in pages {
        let leaf = leaves.get(*page).with_context(failed)?;
        let mut dict = edit.inherited(leaf.id);
        let (mut operations, held) = ghost(edit.new_doc(), words, leaf.place.inverse());
        operations.insert(0, act("Q", &[]));
        let (front, back) = (stream(&mut edit, vec![act("q", &[])])?, stream(&mut edit, operations)?);
        let old = match dict.get(b"Contents") {
            Ok(Object::Reference(id)) if edit.get(*id).is_some_and(|object| object.as_stream().is_ok()) => vec![Object::Reference(*id)],
            Ok(_) => edit.look(&dict, b"Contents").and_then(|list| list.as_array().cloned().ok()).unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        dict.set("Contents", [vec![front], old, vec![back]].concat());
        let mut means = edit.look(&dict, b"Resources").and_then(|means| means.as_dict().cloned().ok()).unwrap_or_default();
        let mut fonts = edit.look(&means, b"Font").and_then(|fonts| fonts.as_dict().cloned().ok()).unwrap_or_default();
        held.iter().for_each(|(name, font)| fonts.set(name.clone(), font.clone()));
        means.set("Font", fonts);
        dict.set("Resources", means);
        edit.new_doc().objects.insert(leaf.id, dict.into());
    }
    edit.done(password, leaves.len())
}

fn kept_links(doc: &Document, leaf: &super::Leaf, veils: &[Frame]) -> Vec<Object> {
    let mut out = Vec::new();
    for note in own::annotations(doc, leaf.id) {
        let Some(dict) = own::dict(doc, &note).filter(|dict| dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|name| name == b"Link")) else {
            continue;
        };
        let Some(area) = dict.get_deref(b"Rect", doc).ok().and_then(own::rect) else { continue };
        let area = Frame::between(spot(leaf.place, [area.left, area.top]), spot(leaf.place, [area.right, area.bottom]));
        if veils.iter().any(|veil| veil.meets(&area)) {
            continue;
        }
        let mut link = dictionary! { "Type" => "Annot", "Subtype" => "Link", "Border" => vec![0.into(), 0.into(), 0.into()] };
        link.set("Rect", vec![area.left, area.top, area.right, area.bottom].into_iter().map(|side| Object::Real(side as f64)).collect::<Vec<_>>());
        for key in [b"A".as_slice(), b"Dest"] {
            if let Ok(value) = dict.get(key) {
                link.set(key, value.clone());
            }
        }
        out.push(link.into());
    }
    out
}

fn forget(doc: &mut Document, gone: &[String]) {
    let counts = |word: &&str| word.chars().count() > if word.starts_with(char::is_lowercase) { 3 } else { 2 };
    let parts =
        |text: &str| -> HashSet<String> { text.split(|letter: char| !letter.is_alphanumeric()).filter(counts).map(str::to_lowercase).collect() };
    let gone: HashSet<String> = gone.iter().flat_map(|text| parts(text)).collect();
    let tells = |object: &Object| !gone.is_disjoint(&parts(&field::text_of(object)));
    for object in doc.objects.values_mut() {
        let Ok(dict) = object.as_dict_mut() else { continue };
        let marks: [&[u8]; 6] = [b"Dest", b"A", b"Parent", b"First", b"Next", b"Prev"];
        if marks.iter().any(|key| dict.has(key)) && dict.get(b"Title").is_ok_and(tells) {
            dict.set("Title", text_string("█████"));
        }
    }
    if let Ok(root) = doc.catalog_mut() {
        root.remove(b"Metadata");
    }
    if let Some(info) = doc.trailer.get(b"Info").ok().and_then(|info| info.as_reference().ok())
        && let Ok(info) = doc.get_dictionary_mut(info)
    {
        let bad: Vec<Vec<u8>> = info.iter().filter(|(_, value)| tells(value)).map(|(key, _)| key.to_vec()).collect();
        bad.iter().for_each(|key| drop(info.remove(key)));
    }
}

pub fn redact(base: &[u8], password: &str, swaps: &[Swap]) -> Result<Vec<u8>> {
    let pdf = render(Arc::new(base.to_vec()), password).map_err(|_| failed())?;
    let (_, doc) = load(base, password)?;
    let leaves = leaves(&doc, &pdf).with_context(failed)?;
    let mut edit = Edit::new(base, password)?;
    for swap in swaps {
        let leaf = leaves.get(swap.page).with_context(failed)?;
        let size = pdf.pages()[swap.page].render_dimensions();
        let flip = |frame: &Frame| Frame::between([frame.left, size.1 - frame.top], [frame.right, size.1 - frame.bottom]);
        let picture = embed(edit.new_doc(), &swap.picture);
        let mut operations = placed([[0., size.1], [size.0, size.1], [0., 0.]], "Im0");
        let (text, held) = ghost(edit.new_doc(), &swap.words, Affine::new([1., 0., 0., -1., 0., size.1 as f64]));
        operations.extend(text);
        let content = stream(&mut edit, operations)?;
        let mut links = kept_links(&doc, leaf, &swap.veils);
        for link in &mut links {
            let area = link.as_dict().ok().and_then(|link| own::rect(link.get(b"Rect").ok()?)).unwrap_or(Frame::NONE);
            let area = flip(&area);
            let sides = [area.left, area.top, area.right, area.bottom].map(|side| Object::Real(side as f64));
            link.as_dict_mut()?.set("Rect", sides.to_vec());
        }
        let parent = edit.peek(leaf.id).and_then(|page| page.get(b"Parent").ok()).cloned().with_context(failed)?;
        let side = |value: f32| Object::Real(value as f64);
        let page = dictionary! {
            "Type" => "Page", "Parent" => parent, "Contents" => content, "Rotate" => 0, "Annots" => links,
            "MediaBox" => vec![0.into(), 0.into(), side(size.0), side(size.1)], "CropBox" => vec![0.into(), 0.into(), side(size.0), side(size.1)],
            "Resources" => dictionary! { "XObject" => dictionary! { "Im0" => picture }, "Font" => held },
        };
        edit.new_doc().objects.insert(leaf.id, page.into());
    }
    let gone: Vec<String> = swaps.iter().flat_map(|swap| swap.gone.clone()).collect();
    rewrite(&edit.bytes()?, password, &HashSet::new(), |doc| forget(doc, &gone))
}
