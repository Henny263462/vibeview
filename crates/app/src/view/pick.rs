use super::{Drag, View};
use crate::theme::Colors;
use gpui::{Bounds, Context, Pixels, Point, Window, fill, outline, px, size};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use vibeview_core::ink::{Frame, Spot, change, far, frame, inside};
use vibeview_core::model::Stroke;

#[derive(Default)]
pub struct Picked {
    pub page: usize,
    pub ids: HashSet<String>,
}

pub struct Change {
    pub page: usize,
    corner: Option<usize>,
    from: Spot,
    frame: Frame,
    base: Vec<Arc<Stroke>>,
    pub strokes: Vec<Stroke>,
    began: bool,
}

impl Picked {
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn clear(&mut self) {
        self.ids.clear();
    }
}

impl View {
    pub(super) fn picks(&self) -> impl Iterator<Item = &Arc<Stroke>> {
        let leaf = self.strokes.get(self.picked.page).map_or(&[][..], |leaf| leaf.as_slice());
        leaf.iter().filter(|stroke| self.picked.ids.contains(&stroke.id))
    }

    pub fn has_picked(&self) -> bool {
        !self.picked.is_empty()
    }

    pub(super) fn picked_frame(&self) -> Option<Frame> {
        let whole = match &self.drag {
            Some(Drag::Change(change)) => change.strokes.iter().map(frame).fold(Frame::NONE, Frame::join),
            _ => self.picks().map(|stroke| frame(stroke)).fold(Frame::NONE, Frame::join),
        };
        (!whole.is_empty()).then_some(whole)
    }

    pub(super) fn holds(&self, page: usize, spot: Spot) -> bool {
        page == self.picked.page && self.picked_frame().is_some_and(|frame| frame.grow(6. / self.zoom).holds(spot))
    }

    pub(super) fn moves(&self, page: usize, id: &str) -> bool {
        matches!(&self.drag, Some(Drag::Change(change)) if change.page == page && self.picked.ids.contains(id))
    }

    pub(super) fn pick(&mut self, page: usize, id: String, cx: &mut Context<Self>) {
        self.chosen = None;
        let group = self.strokes[page].iter().find(|stroke| stroke.id == id).and_then(|stroke| stroke.group.clone());
        let mates = self.strokes[page].iter().filter(|stroke| group.is_some() && stroke.group == group).map(|stroke| stroke.id.clone());
        self.picked = Picked { page, ids: mates.chain([id]).collect() };
        cx.notify();
    }

    pub(super) fn begin_lasso(&mut self, page: usize, spot: Spot) {
        self.drop_marks();
        self.drag = Some(Drag::Lasso(page, vec![spot]));
    }

    pub(super) fn end_lasso(&mut self, page: usize, spots: &[Spot]) {
        let ids = self.strokes[page].iter().filter(|stroke| inside(spots, stroke)).map(|stroke| stroke.id.clone()).collect();
        self.picked = Picked { page, ids };
    }

    fn corners(&self, frame: &Frame) -> [Point<Pixels>; 4] {
        let area = self.screen(self.picked.page, frame).dilate(px(6.));
        [area.origin, area.top_right(), area.bottom_right(), area.bottom_left()]
    }

    pub(super) fn corner_at(&self, at: Point<Pixels>) -> Option<usize> {
        let near = |corner: &Point<Pixels>| (corner.x - at.x).abs() < px(9.) && (corner.y - at.y).abs() < px(9.);
        self.corners(&self.picked_frame()?).iter().position(near)
    }

    pub(super) fn paint_picked(&self, c: &Colors, window: &mut Window) {
        let Some(frame) = self.picked_frame() else { return };
        let area = self.screen(self.picked.page, &frame).dilate(px(6.));
        window.paint_quad(outline(area, c.main, gpui::BorderStyle::Dashed).corner_radii(px(4.)));
        for corner in self.corners(&frame) {
            let area = Bounds::centered_at(corner, size(px(10.), px(10.)));
            window.paint_quad(fill(area, gpui::white()).corner_radii(px(3.)));
            window.paint_quad(outline(area, c.main, gpui::BorderStyle::Solid).corner_radii(px(3.)));
        }
    }

    pub(super) fn begin_change(&mut self, corner: Option<usize>, page: usize, from: Spot) {
        let Some(frame) = self.picked_frame().filter(|_| page == self.picked.page) else { return };
        let base: Vec<Arc<Stroke>> = self.picks().cloned().collect();
        let strokes = base.iter().map(|stroke| (**stroke).clone()).collect();
        self.drag = Some(Drag::Change(Change { page, corner, from, frame, base, strokes, began: false }));
    }

    pub(super) fn change_to(&mut self, to: Spot, cx: &mut Context<Self>) {
        let zoom = self.zoom;
        let Some(Drag::Change(drag)) = &mut self.drag else { return };
        if !drag.began && far(drag.from, to) * zoom < 3. {
            return;
        }
        drag.began = true;
        let by = [to[0] - drag.from[0], to[1] - drag.from[1]];
        let area = drag.frame;
        let (anchor, start) = match drag.corner {
            None => {
                drag.strokes = drag.base.iter().map(|stroke| change(stroke, |spot| [spot[0] + by[0], spot[1] + by[1]], 1.)).collect();
                return cx.notify();
            }
            Some(0) => ([area.right, area.bottom], [area.left, area.top]),
            Some(1) => ([area.left, area.bottom], [area.right, area.top]),
            Some(2) => ([area.left, area.top], [area.right, area.bottom]),
            Some(_) => ([area.right, area.top], [area.left, area.bottom]),
        };
        let axis = (area.high() > area.wide()) as usize;
        let whole = start[axis] - anchor[axis];
        let grow = if whole.abs() < 1. { 1. } else { ((whole + by[axis]) / whole).clamp(0.05, 40.) };
        let place = |spot: Spot| [anchor[0] + (spot[0] - anchor[0]) * grow, anchor[1] + (spot[1] - anchor[1]) * grow];
        drag.strokes = drag.base.iter().map(|stroke| change(stroke, place, grow)).collect();
        cx.notify();
    }

    pub(super) fn end_change(&mut self, change: Change, cx: &mut Context<Self>) {
        if !change.began || !self.may_draw(cx) {
            return;
        }
        self.keep_past();
        let mut new: HashMap<String, Stroke> = change.strokes.into_iter().map(|stroke| (stroke.id.clone(), stroke)).collect();
        for stroke in Arc::make_mut(&mut self.strokes[change.page]).iter_mut() {
            if let Some(changed) = new.remove(&stroke.id) {
                *stroke = Arc::new(changed);
            }
        }
        self.save_rescue(cx);
    }

    pub(super) fn recolor(&mut self, color: &str, cx: &mut Context<Self>) {
        if self.picked.is_empty() || !self.may_draw(cx) {
            return;
        }
        self.keep_past();
        let ids = &self.picked.ids;
        for stroke in Arc::make_mut(&mut self.strokes[self.picked.page]).iter_mut().filter(|stroke| ids.contains(&stroke.id)) {
            Arc::make_mut(stroke).color = color.into();
        }
        self.save_rescue(cx);
        cx.notify();
    }

    pub(super) fn rewidth(&mut self, factor: f32, cx: &mut Context<Self>) {
        if self.picked.is_empty() || !self.may_draw(cx) {
            return;
        }
        self.keep_past();
        let ids = &self.picked.ids;
        for stroke in Arc::make_mut(&mut self.strokes[self.picked.page]).iter_mut().filter(|stroke| ids.contains(&stroke.id)) {
            let stroke = Arc::make_mut(stroke);
            stroke.width = (stroke.width * factor).clamp(0.3, 60.);
        }
        self.save_rescue(cx);
        cx.notify();
    }

    pub(super) fn delete_picked(&mut self, cx: &mut Context<Self>) {
        if self.picked.is_empty() || !self.may_draw(cx) {
            return;
        }
        self.keep_past();
        let ids = std::mem::take(&mut self.picked.ids);
        Arc::make_mut(&mut self.strokes[self.picked.page]).retain(|stroke| !ids.contains(&stroke.id));
        self.save_rescue(cx);
        cx.notify();
    }
}
