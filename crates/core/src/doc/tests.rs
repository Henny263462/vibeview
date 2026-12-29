use super::*;
use crate::ink::{Frame, far, frame};
use crate::model::{Nib, Shape};
use crate::text::{Needle, read};
use lopdf::content::{Content, Operation};
use lopdf::{EncryptionState, EncryptionVersion, Object, Permissions, Stream, dictionary};

pub fn sample() -> Document {
    let mut doc = Document::with_version("1.5");
    let tree = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
    let mut kids: Vec<Object> = Vec::new();
    for (index, turn) in [0, 90, 180, 270].into_iter().enumerate() {
        let write = |text: &str, x: i64, y: i64| {
            vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 24.into()]),
                Operation::new("Td", vec![x.into(), y.into()]),
                Operation::new("Tj", vec![Object::string_literal(text)]),
                Operation::new("ET", vec![]),
            ]
        };
        let operations = [write(&format!("Page number {index}"), 100, 700), write("Second line here", 100, 660)].concat();
        let content = doc.add_object(Stream::new(dictionary! {}, Content { operations }.encode().unwrap()));
        let web = dictionary! { "S" => "URI", "URI" => Object::string_literal("https://example.org") };
        let link = dictionary! { "Type" => "Annot", "Subtype" => "Link", "Rect" => vec![100.into(), 650.into(), 200.into(), 690.into()], "A" => web };
        kids.push(
            doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => tree, "Contents" => content, "Rotate" => turn, "Annots" => vec![link.into()],
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()], "CropBox" => vec![20.into(), 30.into(), 600.into(), 780.into()],
            })
            .into(),
        );
    }
    let second = kids[1].clone();
    doc.objects.insert(tree, dictionary! { "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids }.into());
    let outline = doc.new_object_id();
    let inner = doc.add_object(dictionary! { "Title" => Object::string_literal("Inner"), "Dest" => vec![1.into(), "Fit".into()] });
    let dest = vec![second, "XYZ".into(), 0.into(), 700.into(), Object::Null];
    let first = doc.add_object(dictionary! { "Title" => lopdf::text_string("Größe"), "Dest" => dest, "First" => inner, "Last" => inner });
    doc.objects.insert(outline, dictionary! { "First" => first, "Last" => first }.into());
    let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree, "Outlines" => outline });
    doc.trailer.set("Root", root);
    doc
}

pub fn bytes(doc: &mut Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

pub fn drawn() -> Vec<Vec<Stroke>> {
    let line = Stroke {
        id: "a".into(),
        color: "#d9501c".into(),
        width: 2.5,
        points: vec![[50., 60., 0.4], [120., 90., 0.8], [200., 60., 0.5]],
        ..Stroke::default()
    };
    let marker = Stroke { id: "b".into(), tool: Nib::Marker, width: 18., shape: Some(Shape::Line), ..line.clone() };
    let lit =
        Stroke { id: "c".into(), points: Vec::new(), areas: vec![Frame::new(80., 60., 100., 20.), Frame::new(80., 90., 50., 20.)], ..marker.clone() };
    vec![vec![line.clone()], vec![marker, lit], vec![], vec![line]]
}

pub fn opened(data: Vec<u8>, password: &str) -> Opened {
    match open(data, password) {
        Ok(opened) => opened,
        Err(Trouble::Password) => panic!("password"),
        Err(Trouble::Other(error)) => panic!("{error:#}"),
    }
}

fn close(one: &[Vec<Stroke>], two: &[Vec<Stroke>]) {
    assert_eq!(one.len(), two.len());
    for (one, two) in one.iter().flatten().zip(two.iter().flatten()) {
        assert_eq!((&one.id, &one.color, one.tool, one.width, one.shape), (&two.id, &two.color, two.tool, two.width, two.shape));
        assert_eq!((one.points.len(), one.areas.len()), (two.points.len(), two.areas.len()));
        assert!(one.points.iter().zip(&two.points).all(|(a, b)| far([a[0], a[1]], [b[0], b[1]]) < 0.05 && a[2] == b[2]));
        let (a, b) = (frame(one), frame(two));
        assert!((a.left - b.left).abs() < 0.05 && (a.bottom - b.bottom).abs() < 0.05, "{a:?} {b:?}");
    }
}

#[test]
fn drawings_survive_on_turned_pages() {
    let base = bytes(&mut sample());
    let saved = write(&base, "", &drawn()).unwrap();
    assert!(saved.starts_with(&base));
    let back = opened(saved.clone(), "");
    assert!(back.locked.is_none());
    close(&back.strokes, &drawn());
    assert_eq!(*back.base, base);
    assert!(back.links.iter().all(|links| links.len() == 1));
    let plain = opened(base.clone(), "");
    assert_eq!(back.sizes, plain.sizes);
    assert_eq!(write(&back.base, "", &vec![Vec::<Stroke>::new(); 4]).unwrap(), base);
}

#[test]
fn saving_again_does_not_grow_the_file() {
    let base = bytes(&mut sample());
    let once = write(&base, "", &drawn()).unwrap();
    let twice = write(&opened(once.clone(), "").base, "", &drawn()).unwrap();
    assert!(twice.len().abs_diff(once.len()) < 64);
}

#[test]
fn drawings_stay_editable_after_another_program_wrote_the_file() {
    let saved = write(&bytes(&mut sample()), "", &drawn()).unwrap();
    let mut other = Document::load_mem(&saved).unwrap();
    let mut out = Vec::new();
    other.save_modern(&mut out).unwrap();
    let back = opened(out, "");
    close(&back.strokes, &drawn());
    let less = write(&back.base, "", &[vec![drawn()[0][0].clone()], vec![], vec![], vec![]]).unwrap();
    assert_eq!(opened(less, "").strokes.iter().flatten().count(), 1);
}

#[test]
fn leaves_drawings_alone_that_were_moved_elsewhere() {
    let saved = write(&bytes(&mut sample()), "", &drawn()).unwrap();
    let mut other = Document::load_mem(&saved).unwrap();
    for object in other.objects.values_mut() {
        if let Ok(note) = object.as_dict_mut()
            && note.has(own::KEY)
        {
            note.set("Rect", vec![0.into(), 0.into(), 90.into(), 90.into()]);
        }
    }
    let back = opened(bytes(&mut other), "");
    assert_eq!(back.strokes.iter().flatten().count(), 0);
    let again = write(&back.base, "", &drawn()).unwrap();
    let notes = Document::load_mem(&again).unwrap();
    assert_eq!(notes.page_iter().map(|page| own::annotations(&notes, page).len()).sum::<usize>(), 4 + 4 + 4);
}

#[test]
fn reads_chapters_and_links() {
    let back = opened(bytes(&mut sample()), "");
    assert_eq!(back.chapters.iter().map(|chapter| (chapter.title.as_str(), chapter.level)).collect::<Vec<_>>(), [("Größe", 0), ("Inner", 1)]);
    assert!(matches!(back.chapters[0].aim, Some(Aim::Page(1, Some(_)))));
    assert_eq!(back.chapters[1].aim, Some(Aim::Page(1, None)));
    assert_eq!(back.links[0][0].aim, Aim::Web("https://example.org".into()));
    assert!((back.links[0][0].area.top - 90.).abs() < 0.1 && (back.links[0][0].area.left - 80.).abs() < 0.1);
}

pub fn guarded(inline: bool) -> Vec<u8> {
    let mut doc = sample();
    doc.trailer.set("ID", vec![Object::string_literal("0123456789abcdef"), Object::string_literal("0123456789abcdef")]);
    let version =
        EncryptionVersion::V2 { document: &doc, owner_password: "owner", user_password: "user", key_length: 128, permissions: Permissions::all() };
    let state = EncryptionState::try_from(version).unwrap();
    doc.encrypt(&state).unwrap();
    if inline {
        let id = doc.trailer.get(b"Encrypt").unwrap().as_reference().unwrap();
        let lock = doc.objects.remove(&id).unwrap();
        doc.trailer.set("Encrypt", lock);
    }
    bytes(&mut doc)
}

#[test]
fn needs_the_password_and_keeps_it() {
    for inline in [false, true] {
        let base = guarded(inline);
        assert!(matches!(open(base.clone(), ""), Err(Trouble::Password)));
        assert!(opened(base.clone(), "user").locked.is_none());
        let saved = write(&base, "user", &drawn()).unwrap();
        assert!(saved.starts_with(&base));
        assert!(matches!(open(saved.clone(), "wrong"), Err(Trouble::Password)));
        let back = opened(saved, "user");
        close(&back.strokes, &drawn());
        assert_eq!(*back.base, base);
        assert!(read(&back.pdf, 0).text.contains("Page number 0"));
    }
}

#[test]
fn reads_text_and_finds_it_on_every_page() {
    let back = opened(bytes(&mut sample()), "");
    for page in 0..4 {
        let text = read(&back.pdf, page);
        assert_eq!(text.text.trim(), format!("Page number {page}\nSecond line here"));
        let hits = Needle::new("NUMBER  ").unwrap().hits(&text);
        assert_eq!(hits.len(), 1);
        assert_eq!(text.part(hits[0].clone()), "number");
        let (wide, high) = back.sizes[page];
        let areas = text.areas(hits[0].clone());
        assert!(areas.iter().all(|area| area.left > 0. && area.top > 0. && area.right < wide && area.bottom < high));
        assert_eq!(Needle::new(&format!("{page} second")).unwrap().hits(&text).len(), 1);
        let middle = areas[0].middle();
        assert_eq!(text.part(text.word(text.near([middle[0], middle[1]]))), "number");
    }
}

#[test]
fn refuses_what_is_no_pdf() {
    assert!(matches!(open(b"hello".to_vec(), ""), Err(Trouble::Other(_))));
}
