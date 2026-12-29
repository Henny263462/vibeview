use super::pen::Draw;
use super::pick::Change;
use super::{Said, Tool, View};
use gpui::{Bounds, Context, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollEvent, Window, point, px, size};
use vibeview_core::doc::{Aim, Link};
use vibeview_core::ink::{Frame, Spot, touches};

const RAIL: f32 = 14.;

pub enum Drag {
    Pan { from: Point<Pixels>, at: Spot },
    Bar(f32),
    Select(Option<(usize, usize)>),
    Lasso(usize, Vec<Spot>),
    Draw(Draw),
    Rub { page: usize, at: Spot, hit: bool },
    Change(Change),
    Frame { page: usize, from: Spot, to: Spot },
}

impl View {
    pub(super) fn held_page(&self) -> Option<usize> {
        match &self.drag {
            Some(Drag::Lasso(page, _) | Drag::Rub { page, .. } | Drag::Frame { page, .. }) => Some(*page),
            Some(Drag::Draw(draw)) => Some(draw.page),
            Some(Drag::Change(change)) => Some(change.page),
            _ => None,
        }
    }

    pub(super) fn rail(&self) -> Option<Bounds<Pixels>> {
        let (top, part) = self.travel()?;
        let whole = self.area.size.height - px(8.);
        let high = (whole * part).max(px(36.));
        let at = point(self.area.right() - px(10.), self.area.top() + px(4.) + (whole - high) * top);
        Some(Bounds::new(at, size(px(6.), high)))
    }

    pub(super) fn on_bar(&self, at: Point<Pixels>) -> bool {
        self.area.contains(&at) && at.x > self.area.right() - px(RAIL) && self.rail().is_some()
    }

    fn pull_bar(&mut self, at: Point<Pixels>, grip: f32, cx: &mut Context<Self>) {
        let Some(rail) = self.rail() else { return };
        let room = self.area.size.height - px(8.) - rail.size.height;
        let top = (at.y - self.area.top() - px(4. + grip)) / room.max(px(1.));
        self.travel_to(top.clamp(0., 1.), cx);
    }

    pub(super) fn down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus.clone();
        window.focus(&focus, cx);
        self.mouse = event.position;
        self.pop = None;
        if !self.is_ready() {
            return;
        }
        let writes = self.typing.is_some();
        self.settle_input(cx);
        cx.notify();
        match event.button {
            MouseButton::Middle => return self.pan(event.position),
            MouseButton::Right => return self.menu(event.position, cx),
            MouseButton::Navigate(gpui::NavigationDirection::Back) => return self.back(cx),
            MouseButton::Left => {}
            _ => return,
        }
        if self.on_bar(event.position) {
            let inside = self.rail().filter(|rail| rail.top() <= event.position.y && event.position.y <= rail.bottom());
            let grip = inside.map_or(20., |rail| (event.position.y - rail.top()).as_f32());
            self.drag = Some(Drag::Bar(grip));
            return self.pull_bar(event.position, grip, cx);
        }
        let (page, spot) = self.leaf(event.position);
        if let Some(corner) = self.corner_at(event.position).filter(|_| matches!(self.tool, Tool::Point | Tool::Lasso)) {
            let page = self.picked.page;
            return self.begin_change(Some(corner), page, self.on_page(page, event.position));
        }
        if matches!(self.tool, Tool::Text) || self.tool == Tool::Point && event.click_count == 2 {
            let known = self.stroke_at(page, spot);
            if known.is_some_and(|id| self.edit_text(page, &id, window, cx)) {
                return;
            }
        }
        match self.tool {
            Tool::Hand => self.pan(event.position),
            Tool::Text if !writes => self.begin_text(page, spot, window, cx),
            Tool::Text => {}
            Tool::Place => self.put_down(page, spot, cx),
            Tool::Veil | Tool::Seal | Tool::Spot => self.drag = Some(Drag::Frame { page, from: spot, to: spot }),
            Tool::Pen => self.begin_draw(page, spot, 0.5, None, cx),
            Tool::Form(form) => self.begin_draw(page, spot, 0.5, Some(form), cx),
            Tool::Rub => self.begin_rub(page, spot, cx),
            Tool::Lasso | Tool::Point if self.holds(page, spot) => self.begin_change(None, page, spot),
            Tool::Lasso => self.begin_lasso(page, spot),
            Tool::Point => self.press(page, spot, event, window, cx),
        }
    }

    fn press(&mut self, page: usize, spot: Spot, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.picked.clear();
        if let Some(id) = self.stroke_at(page, spot) {
            self.pick(page, id, cx);
            return self.begin_change(None, page, spot);
        }
        if let Some(field) = self.field_at(page, spot).cloned() {
            return self.press_field(page, field, event.position, window, cx);
        }
        let link = self.link_at(page, spot).filter(|_| !event.modifiers.shift).map(|link| link.aim.clone());
        if let Some(aim) = link {
            self.chosen = None;
            return self.follow(&aim, cx);
        }
        self.begin_select(page, spot, event);
    }

    pub fn follow(&mut self, aim: &Aim, cx: &mut Context<Self>) {
        match aim {
            Aim::Page(page, down) => self.jump(*page, *down, cx),
            Aim::Web(address) => cx.open_url(address),
        }
    }

    pub(super) fn stroke_at(&mut self, page: usize, spot: Spot) -> Option<String> {
        let reach = 4. / self.zoom;
        let leaf = self.strokes.get(page)?.clone();
        let hit = |stroke: &&std::sync::Arc<_>| self.inks.frame(stroke).grow(reach).holds(spot) && touches(stroke, spot, reach);
        leaf.iter().rev().filter(|stroke| stroke.areas.is_empty()).find(hit).map(|stroke| stroke.id.clone())
    }

    pub(super) fn link_at(&self, page: usize, spot: Spot) -> Option<&Link> {
        self.paper.links.get(page)?.iter().rev().find(|link| link.area.holds(spot))
    }

    fn pan(&mut self, from: Point<Pixels>) {
        self.drag = Some(Drag::Pan { from, at: self.at });
    }

    fn menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let (page, spot) = self.leaf(at);
        if !self.holds(page, spot) && !self.is_chosen(page, spot) {
            let reach = 2. / self.zoom;
            let found = self.stroke_at(page, spot).or_else(|| {
                let marks = self.strokes[page].iter().rev().find(|stroke| touches(stroke, spot, reach));
                marks.map(|stroke| stroke.id.clone())
            });
            self.drop_marks();
            if let Some(id) = found {
                self.pick(page, id, cx);
            }
        }
        cx.emit(Said::Menu(at));
    }

    pub(super) fn moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        self.mouse = event.position;
        if !self.is_ready() {
            return;
        }
        let page = self.page();
        let spot = self.held_page().map(|page| self.on_page(page, event.position)).unwrap_or_default();
        match &mut self.drag {
            None => cx.notify(),
            Some(Drag::Pan { from, at }) => {
                let (by, z) = (event.position - *from, self.zoom);
                self.at = [at[0] - by.x.as_f32() / z, at[1] - by.y.as_f32() / z];
                self.hold();
                self.turned(page, cx);
            }
            Some(Drag::Bar(grip)) => {
                let grip = *grip;
                self.pull_bar(event.position, grip, cx);
            }
            Some(Drag::Select(_)) => self.select_to(event.position, cx),
            Some(Drag::Lasso(_, spots)) => {
                spots.push(spot);
                cx.notify();
            }
            Some(Drag::Draw(_)) => self.draw_to(spot, 0.5, event.modifiers.shift, cx),
            Some(Drag::Rub { .. }) => self.rub_to(spot, cx),
            Some(Drag::Change(_)) => self.change_to(spot, cx),
            Some(Drag::Frame { to, .. }) => {
                *to = spot;
                cx.notify();
            }
        }
    }

    pub(super) fn release(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.mouse = at;
        match self.drag.take() {
            Some(Drag::Lasso(page, spots)) if spots.len() > 2 => self.end_lasso(page, &spots),
            Some(Drag::Draw(draw)) => self.end_draw(draw, cx),
            Some(Drag::Rub { hit: true, .. }) => self.save_rescue(cx),
            Some(Drag::Rub { hit: false, .. }) => self.forget_past(),
            Some(Drag::Change(change)) => self.end_change(change, cx),
            Some(Drag::Select(_)) => self.end_select(),
            Some(Drag::Frame { page, from, to }) => self.end_frame(page, from, to, cx),
            _ => {}
        }
        cx.notify();
    }

    fn end_frame(&mut self, page: usize, from: Spot, to: Spot, cx: &mut Context<Self>) {
        let (wide, high) = self.size_of(page);
        let inside = |spot: Spot| [spot[0].clamp(0., wide), spot[1].clamp(0., high)];
        let area = Frame::between(inside(from), inside(to));
        let small = area.wide() * self.zoom < 4. || area.high() * self.zoom < 4.;
        match self.tool {
            Tool::Spot => self.add_mark(page, (!small).then_some(area), from, cx),
            Tool::Veil if !small => self.veils.push((page, area)),
            Tool::Seal => {
                let area = if small { Frame::new(from[0] - 100., from[1] - 28., 200., 56.) } else { area };
                self.open_sealing(page, area, None, cx);
            }
            _ => {}
        }
    }

    pub(super) fn wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        if !self.is_ready() {
            return;
        }
        self.mouse = event.position;
        let mut by = event.delta.pixel_delta(px(56.));
        if event.modifiers.control {
            return self.zoom_to(self.zoom * (by.y.as_f32() * 0.0022).exp(), event.position, cx);
        }
        if event.modifiers.shift && by.x == px(0.) {
            by = point(by.y, px(0.));
        }
        self.scroll(by, cx);
    }
}
