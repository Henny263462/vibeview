use super::Text;
use std::ops::Range;

pub struct Needle(Vec<char>);

fn fold(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().flat_map(char::to_lowercase).map(|letter| if letter.is_whitespace() { ' ' } else { letter })
}

impl Needle {
    pub fn new(query: &str) -> Option<Self> {
        let words: Vec<&str> = query.split_whitespace().collect();
        let letters: Vec<char> = fold(&words.join(" ")).collect();
        (!letters.is_empty()).then_some(Self(letters))
    }

    pub fn hits(&self, text: &Text) -> Vec<Range<usize>> {
        let (mut letters, mut owners) = (Vec::new(), Vec::new());
        for index in 0..text.letters.len() {
            for letter in fold(text.piece(index)) {
                letters.push(letter);
                owners.push(index);
            }
        }
        let (mut out, mut at) = (Vec::new(), 0);
        while at + self.0.len() <= letters.len() {
            if letters[at..at + self.0.len()] == self.0[..] {
                out.push(owners[at]..owners[at + self.0.len() - 1] + 1);
                at += self.0.len();
            } else {
                at += 1;
            }
        }
        out
    }
}
