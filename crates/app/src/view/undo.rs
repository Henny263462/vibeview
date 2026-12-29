use super::paper::Paper;
use super::show::Kept;
use super::{Leaves, View};
use gpui::Context;
use std::sync::Arc;

const MOST: usize = 300;
const ROOM: usize = 300 << 20;

struct Step {
    paper: Arc<Paper>,
    leaves: Leaves,
}

#[derive(Default)]
pub struct Past {
    undo: Vec<Step>,
    redo: Vec<Step>,
}

impl Past {
    fn weight(&self) -> usize {
        let mut last = std::ptr::null();
        let mut sum = 0;
        for step in &self.undo {
            if Arc::as_ptr(&step.paper) != last {
                (last, sum) = (Arc::as_ptr(&step.paper), sum + step.paper.base.len());
            }
        }
        sum
    }
}

impl View {
    pub(super) fn keep_past(&mut self) {
        self.past.undo.push(Step { paper: self.paper.clone(), leaves: self.strokes.clone() });
        while self.past.undo.len() > MOST || self.past.undo.len() > 1 && self.past.weight() > ROOM {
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
        if self.drag.is_some() || self.is_busy() {
            return;
        }
        let from = if back { &mut self.past.undo } else { &mut self.past.redo };
        let Some(step) = from.pop() else { return };
        let here = Step { paper: self.paper.clone(), leaves: std::mem::replace(&mut self.strokes, step.leaves) };
        if back {
            self.past.redo.push(here)
        } else {
            self.past.undo.push(here)
        }
        self.picked.clear();
        if !Arc::ptr_eq(&self.paper, &step.paper) {
            let like = self.paper.sizes == step.paper.sizes;
            let kept: Vec<Kept> = (0..step.paper.sizes.len()).map(|page| if like { Kept::Stale(page) } else { Kept::New }).collect();
            self.wear(step.paper, &kept, cx);
        }
        self.save_rescue(cx);
        cx.notify();
    }
}
