use super::tests::{bytes, drawn, guarded, opened, sample};
use super::*;
use crate::ink::{Frame, frame, turn};
use crate::model::{Face, Grain, Picture, Words};
use crate::text::{Word, read};
use lopdf::{Dictionary, dictionary};

fn keep(name: &str, data: &[u8]) {
    if let Some(folder) = std::env::var_os("VIBEVIEW_OUT") {
        std::fs::write(std::path::Path::new(&folder).join(name), data).unwrap();
    }
}

fn has(data: &[u8], text: &str) -> bool {
    data.windows(text.len()).any(|part| part == text.as_bytes())
}

fn form() -> Vec<u8> {
    let mut doc = sample();
    let page = doc.page_iter().next().unwrap();
    let rect = |x: i64, y: i64, wide: i64, high: i64| vec![x.into(), y.into(), (x + wide).into(), (y + high).into()];
    let widget = |doc: &mut Document, name: Option<&str>, more: Dictionary| {
        let mut dict = dictionary! { "Type" => "Annot", "Subtype" => "Widget", "F" => 4, "P" => page };
        if let Some(name) = name {
            dict.set("T", lopdf::text_string(name));
        }
        dict.extend(&more);
        doc.add_object(dict)
    };
    let frame = dictionary! { "BC" => vec![0.into()], "BG" => vec![1.into()] };
    let text = dictionary! { "FT" => "Tx", "Rect" => rect(100, 560, 200, 20), "DA" => Object::string_literal("/Helv 0 Tf 0 0 1 rg"), "MK" => frame };
    let name = widget(&mut doc, Some("Name"), text);
    let rows = widget(
        &mut doc,
        Some("Größe"),
        dictionary! { "FT" => "Tx", "Ff" => 4096, "Rect" => rect(100, 480, 200, 60), "V" => lopdf::text_string("alt") },
    );
    let comb = widget(&mut doc, Some("Code"), dictionary! { "FT" => "Tx", "Ff" => 1 << 24, "MaxLen" => 5, "Rect" => rect(100, 450, 100, 20) });
    let check = widget(&mut doc, Some("Ja"), dictionary! { "FT" => "Btn", "Rect" => rect(100, 420, 14, 14) });
    let look = |doc: &mut Document| {
        doc.add_object(Stream::new(dictionary! { "Subtype" => "Form", "BBox" => rect(0, 0, 14, 14) }, b"0 0 14 14 re f".to_vec()))
    };
    let (one, two) = (look(&mut doc), look(&mut doc));
    let group = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    for (index, (on, look)) in [("a", one), ("b", two)].into_iter().enumerate() {
        let mut states = Dictionary::new();
        states.set(on, look);
        let more = dictionary! { "Parent" => group, "Rect" => rect(100 + 30 * index as i64, 390, 14, 14), "AS" => "Off", "AP" => dictionary! { "N" => states } };
        kids.push(widget(&mut doc, None, more).into());
    }
    doc.objects.insert(group, dictionary! { "FT" => "Btn", "Ff" => 1 << 15, "T" => Object::string_literal("Wahl"), "Kids" => kids.clone() }.into());
    let options: Vec<Object> = vec![vec![Object::string_literal("de"), lopdf::text_string("Österreich")].into(), Object::string_literal("fr")];
    let list = widget(&mut doc, Some("Land"), dictionary! { "FT" => "Ch", "Ff" => 1 << 17, "Rect" => rect(100, 360, 100, 18), "Opt" => options });
    let sign = widget(&mut doc, Some("Sig"), dictionary! { "FT" => "Sig", "Rect" => rect(100, 300, 200, 50) });
    let mut notes: Vec<Object> = [name, rows, comb, check, list, sign].map(Object::from).to_vec();
    let mut tops = notes.clone();
    tops.push(group.into());
    notes.extend(kids);
    let dict = doc.get_dictionary_mut(page).unwrap();
    let mut all = dict.get(b"Annots").unwrap().as_array().unwrap().clone();
    all.extend(notes);
    dict.set("Annots", all);
    let form = doc.add_object(dictionary! { "Fields" => tops, "XFA" => Object::string_literal("x") });
    doc.catalog_mut().unwrap().set("AcroForm", form);
    bytes(&mut doc)
}

use lopdf::Stream;

fn named<'a>(opened: &'a Opened, name: &str) -> &'a Field {
    opened.fields.iter().flatten().find(|field| field.name == name).unwrap()
}

#[test]
fn fills_every_kind_of_field() {
    let mut data = form();
    let steps = [("Name", "Jürgen Groß"), ("Größe", "Zeile eins\nПривет"), ("Code", "12AB"), ("Ja", "Yes"), ("Wahl", "b"), ("Land", "de")];
    for (name, value) in steps {
        let before = opened(data.clone(), "");
        let field = match name {
            "Wahl" => before.fields.iter().flatten().find(|field| matches!(&field.kind, Kind::Radio { on, .. } if on == value)).unwrap(),
            _ => named(&before, name),
        };
        data = fill(&data, "", field, value).unwrap();
        let after = opened(data.clone(), "");
        if name != "Wahl" && name != "Ja" {
            assert_eq!(named(&after, name).value, value);
        }
    }
    keep("form.pdf", &data);
    let back = opened(data.clone(), "");
    assert!(matches!(&named(&back, "Ja").kind, Kind::Check { set: true, .. }));
    let radios: Vec<bool> =
        back.fields[0].iter().filter_map(|field| if let Kind::Radio { set, .. } = field.kind { Some(set) } else { None }).collect();
    assert_eq!(radios, [false, true]);
    let text = read(&back.pdf, 0).text;
    assert!(text.contains("Jürgen Groß") && text.contains("Zeile eins") && text.contains("Österreich"), "{text}");
    let off = fill(&data, "", named(&back, "Ja"), "Off").unwrap();
    assert!(matches!(&named(&opened(off, ""), "Ja").kind, Kind::Check { set: false, .. }));
}

#[test]
fn shows_values_that_have_no_picture_yet() {
    let back = opened(form(), "");
    assert!(read(&back.pdf, 0).text.contains("alt"));
    assert_eq!(*back.base, form());
}

fn numbers(data: &[u8], password: &str) -> Vec<String> {
    let back = opened(data.to_vec(), password);
    (0..back.sizes.len()).map(|page| read(&back.pdf, page).text.chars().filter(char::is_ascii_digit).collect()).collect()
}

fn own(index: usize) -> Slot {
    Slot { from: From::Own(index), turn: 0 }
}

#[test]
fn moves_turns_and_deletes_pages() {
    for (base, password) in [(form(), ""), (guarded(false), "user"), (guarded(true), "user")] {
        let sizes = opened(base.clone(), password).sizes;
        let moved = arrange(&base, password, &[own(2), own(0), own(1), own(3)], None).unwrap();
        assert_eq!(numbers(&moved, password), ["2", "0", "1", "3"]);
        let turn = |turn| Slot { from: From::Own(0), turn };
        let turned = arrange(&base, password, &[turn(1), own(1), own(2), own(3)], None).unwrap();
        assert_eq!(opened(turned, password).sizes[0], (sizes[0].1, sizes[0].0));
        let blank = Slot { from: From::Blank(300., 400.), turn: 0 };
        let fresh = arrange(&base, password, &[own(0), blank, own(3), own(2), own(1)], None).unwrap();
        assert_eq!(numbers(&fresh, password), ["0", "", "3", "2", "1"]);
        let less = arrange(&base, password, &[own(3), own(1)], None).unwrap();
        assert_eq!(numbers(&less, password), ["3", "1"]);
        assert!(less.len() < base.len());
        let back = opened(less.clone(), password);
        assert!(back.locked.is_none() && back.fields.iter().all(Vec::is_empty));
        if password.is_empty() {
            keep("less.pdf", &less);
            let all = Document::load_mem(&less).unwrap();
            let texts: Vec<String> =
                all.objects.values().filter_map(|object| object.as_stream().ok()).map(|part| String::from_utf8_lossy(&part.content).into()).collect();
            assert!(!texts.iter().any(|text| text.contains("number 0") || text.contains("number 2")));
        } else {
            assert!(matches!(open(less, "wrong"), Err(Trouble::Password)));
        }
    }
}

#[test]
fn brings_in_another_pdf_with_its_form_and_drawings() {
    let guest = write(&form(), "", &drawn()).unwrap();
    let other = |index| Slot { from: From::Other(index), turn: 0 };
    let both = arrange(&form(), "", &[own(0), other(0), other(1), own(1), own(2), own(3)], Some(&guest)).unwrap();
    keep("both.pdf", &both);
    let back = opened(both.clone(), "");
    assert_eq!(
        numbers(&both, ""),
        ["0", "0", "1", "1", "2", "3"].map(|text| text.to_string()).map(|text| if text == "0" { "0".into() } else { text })
    );
    assert_eq!(back.strokes.iter().map(Vec::len).collect::<Vec<_>>(), [0, 1, 2, 0, 0, 0]);
    let filled = fill(&both, "", back.fields[1].iter().find(|field| field.name == "Name 2").unwrap(), "zwei").unwrap();
    let back = opened(filled, "");
    assert_eq!((named(&back, "Name").value.as_str(), named(&back, "Name 2").value.as_str()), ("", "zwei"));
    assert!(arrange(&form(), "", &[own(0), other(0)], Some(&guarded(false))).is_err());
}

fn picture() -> Picture {
    let rgb = (0..40 * 20).flat_map(|at: u32| [(at % 256) as u8, 40, 200]).collect();
    Picture { wide: 40, high: 20, grain: Grain::Pixels { rgb, alpha: Some((0..800).map(|at: u32| (at % 256) as u8).collect()) } }
}

#[test]
fn text_and_pictures_stay_editable() {
    let base = bytes(&mut sample());
    let words = Words { text: "Hallo Größe ☂\nzweite Zeile".into(), size: 14., wide: 0., face: Face::Plain };
    let note = Stroke::written(words.clone(), [60., 80.], "#2f7de1");
    let stamp = Stroke::written(Words { face: Face::Stamp, text: "BEZAHLT".into(), ..words }, [200., 200.], "#e5484d");
    let shown = Arc::new(picture());
    let one = Stroke::pictured(shown.clone(), Frame::new(50., 300., 80., 40.));
    let two = Stroke { group: Some("g".into()), ..Stroke::pictured(shown, Frame::new(250., 300., 160., 80.)) };
    let all = vec![vec![note.clone(), stamp, one.clone(), two]; 4];
    let saved = write(&base, "", &all).unwrap();
    keep("notes.pdf", &saved);
    let back = opened(saved, "");
    for page in &back.strokes {
        assert_eq!(page.len(), 4);
        assert_eq!((&page[0].words, &page[0].color), (&note.words, &note.color));
        assert_eq!((&page[2].picture, &page[3].group), (&one.picture, &Some("g".to_string())));
        assert!(Arc::ptr_eq(page[2].picture.as_ref().unwrap(), page[3].picture.as_ref().unwrap()));
        let (a, b) = (frame(&page[2]), frame(&one));
        assert!((a.left - b.left).abs() < 0.05 && (a.bottom - b.bottom).abs() < 0.05);
    }
    let round = (0..4).fold(note.clone(), |stroke, step| turn(&stroke, if step % 2 == 0 { (600., 800.) } else { (800., 600.) }, 1));
    assert!((frame(&round).left - frame(&note).left).abs() < 0.1);
}

fn word(text: &str, area: Frame) -> Word {
    Word { text: text.into(), area, turn: 0 }
}

#[test]
fn a_text_layer_can_be_read_and_lies_on_the_words() {
    for (data, password) in [(bytes(&mut sample()), ""), (guarded(false), "user")] {
        let before = opened(data.clone(), password);
        let found: Vec<(usize, Vec<Word>)> = (0..4)
            .map(|page| (page, vec![word("Größe‑ϑ", Frame::new(50., 300. + page as f32, 90., 20.)), word("unten", Frame::new(150., 300., 60., 20.))]))
            .collect();
        let out = layer(&data, password, &found).unwrap();
        keep(&format!("layer{password}.pdf"), &out);
        let after = opened(out, password);
        for page in 0..4 {
            let text = read(&after.pdf, page);
            assert!(text.text.contains("Größe‑ϑ unten") && text.text.contains("Second line"), "{}", text.text);
            let area = text.words(|_| true).into_iter().find(|word| word.text == "unten").unwrap().area;
            assert!(
                (area.left - 150.).abs() < 1. && (area.right - 210.).abs() < 1. && (area.top - 300.).abs() < 1. && (area.bottom - 320.).abs() < 1.,
                "{area:?}"
            );
            assert_eq!(read(&before.pdf, page).words(|_| true)[0].text, "Page");
        }
    }
}

#[test]
fn redacted_text_is_gone_from_the_file() {
    for (data, password) in [(form(), ""), (guarded(false), "user")] {
        let before = opened(data.clone(), password);
        let text = read(&before.pdf, 1);
        let veil = text.words(|_| true).into_iter().find(|word| word.text == "Second").unwrap().area;
        let left = text.words(|area| !area.grow(-1.).meets(&veil));
        let swap = Swap { page: 1, picture: picture(), words: left, veils: vec![veil], gone: vec!["Größe".into()] };
        let out = redact(&data, password, &[swap]).unwrap();
        keep(&format!("redacted{password}.pdf"), &out);
        let after = opened(out.clone(), password);
        let text = read(&after.pdf, 1).text;
        assert!(text.contains("line here") && !text.contains("Second"), "{text}");
        assert_eq!(after.sizes.len(), 4);
        assert!((after.sizes[1].0 - before.sizes[1].0).abs() < 0.01 && (after.sizes[1].1 - before.sizes[1].1).abs() < 0.01);
        assert_eq!(after.chapters[0].title, "█████");
        assert_eq!(after.links[1].len(), 0);
        assert!(read(&after.pdf, 0).text.contains("Second line"));
        assert!(!has(&out, "XFA"));
    }
}

#[test]
fn a_draft_has_a_hole_for_the_signature() {
    let base = write(&form(), "", &drawn()).unwrap();
    let field = named(&opened(base.clone(), ""), "Sig").clone();
    for (page, field) in [(0, Some(field.id)), (1, None), (3, None)] {
        let place = Place {
            page,
            area: Frame::new(100., 200., 180., 60.),
            field,
            name: "Jürgen".into(),
            lines: vec!["Digital signiert von".into(), "Jürgen".into()],
            date: "D:20261229120000Z".into(),
            ink: drawn()[0].clone(),
        };
        let draft = draft(&base, "", &place).unwrap();
        assert_eq!(draft.parts()[0].len() + draft.parts()[1].len() + 48_002, draft.clone().close(&[]).unwrap().len());
        let done = draft.close(&[0x30, 0x03, 1, 2, 3]).unwrap();
        keep(&format!("sealed{page}.pdf"), &done);
        let back = opened(done.clone(), "");
        let seal = &back.seals[0];
        assert_eq!((back.seals.len(), seal.name.as_str(), seal.whole, seal.page), (1, "Jürgen", true, Some(page)));
        assert_eq!(seal.proof[..5], [0x30, 3, 1, 2, 3]);
        assert_eq!(back.strokes.iter().map(Vec::len).sum::<usize>(), 4);
        let more = write(&back.base, "", &vec![Vec::<Stroke>::new(); 4]).unwrap();
        assert!(!opened(more, "").seals[0].whole);
    }
    assert!(
        draft(
            &guarded(false),
            "user",
            &Place { page: 0, area: Frame::new(1., 1., 99., 9.), field: None, name: String::new(), lines: vec![], date: String::new(), ink: vec![] }
        )
        .is_err()
    );
}
