use super::*;
use std::collections::BTreeSet;
use std::path::Path;

fn sources(folder: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).expect("folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|ending| ending == "rs") && !path.ends_with("tests.rs") {
            out.push(std::fs::read_to_string(path).expect("source"));
        }
    }
}

fn literal(text: &str) -> Option<String> {
    let body = text.trim_start().strip_prefix('"')?;
    let mut end = 0;
    while !body[end..].starts_with('"') {
        end += if body[end..].starts_with('\\') { 2 } else { body[end..].chars().next()?.len_utf8() };
    }
    serde_json::from_str(&format!("\"{}\"", &body[..end])).ok()
}

fn used() -> BTreeSet<String> {
    let mut texts = Vec::new();
    for name in ["app", "core", "update"] {
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name).join("src"), &mut texts);
    }
    let mut used = BTreeSet::new();
    for text in &texts {
        for call in ["t(", "tf("] {
            for (at, _) in text.match_indices(call) {
                if text[..at].chars().next_back().is_none_or(|letter| !letter.is_alphanumeric() && letter != '_' && letter != '.') {
                    used.extend(literal(&text[at + call.len()..]));
                }
            }
        }
        for (at, _) in text.match_indices("many(") {
            let rest = &text[at..text[at..].find(';').map_or(text.len(), |end| at + end)];
            let quoted: Vec<&str> = rest.split('"').collect();
            used.extend(quoted.get(1).map(|one| one.to_string()));
            used.extend(quoted.get(3).map(|more| more.to_string()));
        }
    }
    used.retain(|text| text.chars().any(char::is_alphabetic));
    used
}

#[test]
fn every_text_has_a_translation() {
    let used = used();
    assert!(used.len() > 90);
    for (language, words) in LANGUAGES.iter().zip(words()).skip(1) {
        let missing: Vec<&String> = used.iter().filter(|text| !words.contains_key(*text)).collect();
        assert!(missing.is_empty(), "{} lacks {missing:#?}", language.name);
        let odd: Vec<&String> =
            words.iter().filter(|(from, to)| from.matches("{}").count() != to.matches("{}").count()).map(|(from, _)| from).collect();
        assert!(odd.is_empty(), "{odd:#?}");
    }
}

#[test]
fn fills_the_gaps() {
    assert_eq!(tf("{} of {}", &[&2, &"x"]), "2 of x");
}
