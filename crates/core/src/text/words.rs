use super::Text;
use crate::ink::{Frame, Spot};

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub area: Frame,
    pub turn: i32,
}

fn way(from: Spot, to: Spot) -> i32 {
    let (x, y) = (to[0] - from[0], to[1] - from[1]);
    match (x.abs() >= y.abs(), x >= 0., y >= 0.) {
        (true, true, _) => 0,
        (true, false, _) => 2,
        (false, _, true) => 1,
        (false, _, false) => 3,
    }
}

impl Text {
    pub fn words(&self, keep: impl Fn(&Frame) -> bool) -> Vec<Word> {
        let (mut out, mut last): (Vec<Word>, Option<Spot>) = (Vec::new(), None);
        for (index, letter) in self.letters.iter().enumerate() {
            let piece = self.piece(index);
            if piece.trim().is_empty() || letter.frame.is_empty() || !keep(&letter.frame) {
                last = None;
                continue;
            }
            let here = letter.frame.middle();
            match (last, out.last_mut()) {
                (Some(from), Some(word)) => {
                    if word.text.chars().nth(1).is_none() {
                        word.turn = way(from, here);
                    }
                    word.text.push_str(piece);
                    word.area = word.area.join(letter.frame);
                }
                _ => {
                    let turn = out.last().map_or(0, |word| word.turn);
                    out.push(Word { text: piece.into(), area: letter.frame, turn });
                }
            }
            last = Some(here);
        }
        out
    }
}
