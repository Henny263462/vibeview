use super::{Leaves, View};
use gpui::Context;

const MOST: usize = 300;

#[derive(Default)]
pub struct Past {
    undo: Vec<Leaves>,
    redo: Vec<Leaves>,
}

impl View {
    pub(super) fn keep_past(&mut self) {
        self.past.undo.push(self.strokes.clone());
        if self.past.undo.len() > MOST {
            self.past.undo.remove(0);
        }
        self.past.redo.clear();
    }

    pub(super) fn forget_past(&mut self) {
        self.past.undo.pop();
    }

    pub fn can_undo(&self) -> bool {
        !self.past.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.past.redo.is_empty()
    }

    pub fn undo(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            return;
        }
        let from = if back { &mut self.past.undo } else { &mut self.past.redo };
        let Some(leaves) = from.pop() else { return };
        let here = std::mem::replace(&mut self.strokes, leaves);
        if back {
            self.past.redo.push(here)
        } else {
            self.past.undo.push(here)
        }
        self.picked.clear();
        cx.notify();
    }
}
