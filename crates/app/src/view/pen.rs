use super::{Drag, Said, Tool, View};
use crate::pointer::{Phase, Sample};
use gpui::Context;
use std::sync::Arc;
use std::time::Duration;
use vibeview_core::ink::{Spot, far, guess, round, rub, shape, touches};
use vibeview_core::model::{Nib, Shape, Stroke};

pub struct Draw {
    pub page: usize,
    pub stroke: Stroke,
    form: Option<(Shape, Spot)>,
    still: Spot,
    fixed: bool,
}

impl View {
    pub(super) fn begin_draw(&mut self, page: usize, spot: Spot, press: f32, form: Option<Shape>, cx: &mut Context<Self>) {
        self.drop_marks();
        if !self.may_draw(cx) {
            return;
        }
        let saved = &self.shelf.read(cx).saved;
        let quill = saved.quills.get(saved.quill).cloned().unwrap_or_default();
        let stroke = Stroke {
            id: vibeview_core::fresh(),
            tool: if form.is_some() { Nib::Pen } else { quill.nib },
            color: quill.color,
            width: if form.is_some() { quill.width.min(5.) } else { quill.width },
            shape: form,
            points: vec![[spot[0], spot[1], press]],
            ..Stroke::default()
        };
        self.drag = Some(Drag::Draw(Draw { page, stroke, form: form.map(|form| (form, spot)), still: spot, fixed: false }));
        cx.notify();
    }

    pub(super) fn draw_to(&mut self, spot: Spot, press: f32, even: bool, cx: &mut Context<Self>) {
        let zoom = self.zoom;
        let Some(Drag::Draw(draw)) = &mut self.drag else { return };
        if draw.fixed {
            return;
        }
        if let Some((kind, from)) = draw.form {
            draw.stroke.points = shape(kind, from, spot, even);
            return cx.notify();
        }
        let last = draw.stroke.points.last().map_or(spot, |last| [last[0], last[1]]);
        if far(last, spot) * zoom < 0.7 {
            return;
        }
        draw.stroke.points.push([spot[0], spot[1], press]);
        if far(draw.still, spot) * zoom > 5. {
            draw.still = spot;
            self.wait_still(cx);
        }
        cx.notify();
    }

    fn wait_still(&mut self, cx: &mut Context<Self>) {
        self.holding = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(600)).await;
            let _ = this.update(cx, |view, cx| {
                let Some(Drag::Draw(draw)) = &mut view.drag else { return };
                if let Some((kind, points)) = guess(&draw.stroke.points) {
                    (draw.stroke.shape, draw.stroke.points, draw.fixed) = (Some(kind), points, true);
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn end_draw(&mut self, draw: Draw, cx: &mut Context<Self>) {
        self.holding = None;
        let mut stroke = draw.stroke;
        if draw.form.is_some() && stroke.points.len() < 2 {
            return;
        }
        stroke.points.iter_mut().for_each(|point| *point = [round(point[0]), round(point[1]), (point[2] * 1000.).round() / 1000.]);
        self.keep_past();
        Arc::make_mut(&mut self.strokes[draw.page]).push(Arc::new(stroke));
        self.save_rescue(cx);
    }

    pub fn pen(&mut self, sample: Sample, cx: &mut Context<Self>) {
        if !self.is_ready() {
            return;
        }
        self.mouse = sample.at;
        let (page, spot) = self.held_page().map_or_else(|| self.leaf(sample.at), |page| (page, self.on_page(page, sample.at)));
        match sample.phase {
            Phase::Down => {
                self.pop = None;
                self.settle_input(cx);
                if self.tool == Tool::Point
                    && let Some(field) = self.field_at(page, spot).cloned()
                {
                    return cx.emit(Said::Field(sample.at, page, Box::new(field)));
                }
                self.show_draws(cx);
                match self.tool {
                    _ if sample.eraser => self.begin_rub(page, spot, cx),
                    Tool::Rub => self.begin_rub(page, spot, cx),
                    Tool::Point | Tool::Lasso if self.holds(page, spot) => self.begin_change(None, page, spot),
                    Tool::Lasso => self.begin_lasso(page, spot),
                    _ if sample.barrel => self.begin_lasso(page, spot),
                    Tool::Form(form) => self.begin_draw(page, spot, sample.press, Some(form), cx),
                    _ => self.begin_draw(page, spot, sample.press, None, cx),
                }
            }
            Phase::Move => match &mut self.drag {
                Some(Drag::Draw(_)) => self.draw_to(spot, sample.press, false, cx),
                Some(Drag::Rub { .. }) => self.rub_to(spot, cx),
                Some(Drag::Change(_)) => self.change_to(spot, cx),
                Some(Drag::Lasso(_, spots)) => spots.push(spot),
                _ => {}
            },
            Phase::Up => self.release(sample.at, cx),
        }
        cx.notify();
    }

    pub(super) fn rub_reach(&self) -> f32 {
        10. / self.zoom.max(0.3)
    }

    pub(super) fn begin_rub(&mut self, page: usize, spot: Spot, cx: &mut Context<Self>) {
        self.drop_marks();
        if self.may_draw(cx) {
            self.keep_past();
            self.drag = Some(Drag::Rub { page, at: spot, hit: false });
            self.rub_to(spot, cx);
        }
    }

    pub(super) fn rub_to(&mut self, to: Spot, cx: &mut Context<Self>) {
        let Some(Drag::Rub { page, at, hit }) = self.drag else { return };
        let (mut hit, reach) = (hit, self.rub_reach());
        let parts = self.shelf.read(cx).saved.rub_parts;
        let steps = (far(at, to) / (reach * 0.7)).ceil().max(1.) as usize;
        for step in 1..=steps {
            let share = step as f32 / steps as f32;
            hit |= self.rub_at(page, [at[0] + (to[0] - at[0]) * share, at[1] + (to[1] - at[1]) * share], reach, parts);
        }
        self.drag = Some(Drag::Rub { page, at: to, hit });
        cx.notify();
    }

    fn rub_at(&mut self, page: usize, spot: Spot, reach: f32, parts: bool) -> bool {
        let leaf = &mut self.strokes[page];
        let inks = &mut self.inks;
        let hit = |stroke: &Arc<Stroke>, inks: &mut super::strokes::Inks| inks.frame(stroke).grow(reach).holds(spot) && touches(stroke, spot, reach);
        let touched: Vec<usize> = (0..leaf.len()).filter(|index| hit(&leaf[*index], inks)).collect();
        if touched.is_empty() {
            return false;
        }
        let strokes = Arc::make_mut(leaf);
        for index in touched.into_iter().rev() {
            let rest = if parts { rub(&strokes[index], spot, reach).unwrap_or_default() } else { Vec::new() };
            strokes.splice(index..index + 1, rest.into_iter().map(Arc::new));
        }
        true
    }

    pub fn choose(&mut self, tool: Tool, cx: &mut Context<Self>) {
        (self.tool, self.pop) = (tool, None);
        self.placing = None;
        if matches!(tool, Tool::Pen | Tool::Rub | Tool::Lasso | Tool::Form(_)) {
            self.show_draws(cx);
        }
        if tool != Tool::Veil {
            self.veils.clear();
        }
        if tool != Tool::Point {
            self.chosen = None;
            if tool != Tool::Lasso {
                self.picked.clear();
            }
        }
        cx.notify();
    }

    fn show_draws(&mut self, cx: &mut Context<Self>) {
        if !self.shelf.read(cx).saved.draws {
            self.shelf.update(cx, |shelf, cx| shelf.set(cx, |saved| saved.draws = true));
        }
    }

    pub(super) fn drop_marks(&mut self) {
        self.picked.clear();
        self.chosen = None;
    }
}
