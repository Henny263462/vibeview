mod find;
mod read;
mod words;

pub use find::Needle;
pub use read::read;
pub use words::Word;

use crate::ink::{Frame, Spot};
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct Letter {
    pub at: usize,
    pub frame: Frame,
}

#[derive(Clone, Debug, Default)]
pub struct Text {
    pub text: String,
    pub letters: Vec<Letter>,
    pub pictures: Vec<Frame>,
}

impl Text {
    pub(crate) fn push(&mut self, text: &str, frame: Frame) {
        self.letters.push(Letter { at: self.text.len(), frame });
        self.text.push_str(text);
    }

    fn piece(&self, index: usize) -> &str {
        let end = self.letters.get(index + 1).map_or(self.text.len(), |next| next.at);
        self.letters.get(index).map_or("", |letter| &self.text[letter.at..end])
    }

    pub fn part(&self, range: Range<usize>) -> &str {
        let place = |index: usize| self.letters.get(index).map_or(self.text.len(), |letter| letter.at);
        &self.text[place(range.start)..place(range.end.max(range.start))]
    }

    pub fn over(&self, spot: Spot, reach: f32) -> bool {
        self.letters.iter().any(|letter| !letter.frame.is_empty() && letter.frame.grow(reach).holds(spot))
    }

    pub fn near(&self, spot: Spot) -> usize {
        let away = |frame: &Frame| {
            let x = (frame.left - spot[0]).max(spot[0] - frame.right).max(0.);
            let y = (frame.top - spot[1]).max(spot[1] - frame.bottom).max(0.);
            y * 1000. + x
        };
        let seen = self.letters.iter().enumerate().filter(|(_, letter)| !letter.frame.is_empty());
        let best = seen.min_by(|a, b| away(&a.1.frame).total_cmp(&away(&b.1.frame)));
        best.map_or(0, |(index, letter)| index + (spot[0] > letter.frame.middle()[0]) as usize)
    }

    fn spread(&self, at: usize, fits: impl Fn(&str) -> bool) -> Range<usize> {
        let at = at.min(self.letters.len().saturating_sub(1));
        let (mut start, mut end) = (at, at);
        while start > 0 && fits(self.piece(start - 1)) {
            start -= 1;
        }
        while end < self.letters.len() && fits(self.piece(end)) {
            end += 1;
        }
        start..end
    }

    pub fn word(&self, at: usize) -> Range<usize> {
        self.spread(at, |piece| piece.chars().all(|letter| letter.is_alphanumeric() || letter == '_'))
    }

    pub fn line(&self, at: usize) -> Range<usize> {
        self.spread(at, |piece| piece != "\n")
    }

    pub fn areas(&self, range: Range<usize>) -> Vec<Frame> {
        let mut out: Vec<Frame> = Vec::new();
        for letter in self.letters.get(range.start..range.end.min(self.letters.len())).unwrap_or_default() {
            let frame = letter.frame;
            if frame.is_empty() {
                continue;
            }
            match out.last_mut().filter(|last| joins(last, &frame)) {
                Some(last) => *last = last.join(frame),
                None => out.push(frame),
            }
        }
        out
    }
}

fn joins(line: &Frame, next: &Frame) -> bool {
    let shared = line.bottom.min(next.bottom) - line.top.max(next.top);
    let high = line.high().min(next.high());
    shared > high * 0.5 && next.left < line.right + high * 3. && next.right > line.left - high * 0.5
}
