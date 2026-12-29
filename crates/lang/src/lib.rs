use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
    words: &'static str,
}

pub const LANGUAGES: &[Language] =
    &[Language { code: "en", name: "English", words: "{}" }, Language { code: "de", name: "Deutsch", words: include_str!("../words/de.json") }];

type Words = HashMap<String, String>;

static NOW: AtomicUsize = AtomicUsize::new(0);
static WORDS: OnceLock<Vec<Words>> = OnceLock::new();

fn words() -> &'static [Words] {
    WORDS.get_or_init(|| LANGUAGES.iter().map(|language| serde_json::from_str(language.words).unwrap_or_default()).collect())
}

pub fn choose(code: Option<&str>) {
    let own = sys_locale::get_locale().unwrap_or_default().to_lowercase();
    let wanted = code.unwrap_or(&own);
    let found = LANGUAGES.iter().position(|language| wanted.starts_with(language.code)).unwrap_or(0);
    NOW.store(found, Ordering::Relaxed);
}

pub fn code() -> &'static str {
    LANGUAGES[NOW.load(Ordering::Relaxed)].code
}

pub fn t(text: &'static str) -> &'static str {
    words()[NOW.load(Ordering::Relaxed)].get(text).map_or(text, String::as_str)
}

pub fn known(text: &str) -> bool {
    words().iter().skip(1).all(|words| words.contains_key(text))
}

pub fn every(text: &str) -> impl Iterator<Item = &str> {
    std::iter::once(text).chain(words().iter().filter_map(move |words| words.get(text).map(String::as_str)))
}

pub fn tf(text: &'static str, parts: &[&dyn Display]) -> String {
    let mut out = String::new();
    let mut parts = parts.iter();
    for (index, piece) in t(text).split("{}").enumerate() {
        if index > 0
            && let Some(part) = parts.next()
        {
            out.push_str(&part.to_string());
        }
        out.push_str(piece);
    }
    out
}

pub fn many(count: usize, one: &'static str, more: &'static str) -> String {
    if count == 1 { t(one).into() } else { tf(more, &[&count]) }
}

#[cfg(test)]
mod tests;
