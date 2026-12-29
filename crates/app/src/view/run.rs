use super::{Fit, Tool, View, lay::REAL};
use gpui::{Context, KeyDownEvent, Window, point, px};
use vibeview_core::model::{Nib, Shape};

const STEP: f32 = 60.;

impl View {
    pub(super) fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_ready() || !self.focus.is_focused(window) {
            return;
        }
        if self.sheet.is_some() && event.keystroke.key != "escape" {
            return;
        }
        let held = event.keystroke.modifiers;
        if held.control || held.alt || held.platform {
            return;
        }
        let whole = self.is_fit(Fit::Whole);
        match event.keystroke.key.as_str() {
            "space" => self.leap(if held.shift { -0.9 } else { 0.9 }, cx),
            "pagedown" => self.leap(0.9, cx),
            "pageup" => self.leap(-0.9, cx),
            "down" if !whole => self.scroll(point(px(0.), px(-STEP)), cx),
            "up" if !whole => self.scroll(point(px(0.), px(STEP)), cx),
            "right" | "down" => self.turn(true, cx),
            "left" | "up" => self.turn(false, cx),
            "home" => self.go_to(0, None, cx),
            "end" => self.go_to(self.pages() - 1, None, cx),
            "f3" if self.find.is_some() => self.next_found(!held.shift, cx),
            "escape" if self.pop.is_some() => self.pop = None,
            "escape" if self.sheet.is_some() => self.sheet = None,
            "escape" if self.chosen.is_some() || !self.picked.is_empty() => self.drop_marks(),
            "escape" if !self.leafs.is_empty() => self.leafs.clear(),
            "escape" if self.tool == Tool::Spot => self.to_stage(super::send::Stage::People, cx),
            "escape" if self.tool != Tool::Point => self.choose(Tool::Point, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn turn(&mut self, on: bool, cx: &mut Context<Self>) {
        let page = self.page();
        let next = if on { (page + 1).min(self.pages() - 1) } else { page.saturating_sub(1) };
        self.go_to(next, None, cx);
        if self.is_fit(Fit::Whole) {
            self.fit(Fit::Whole, cx);
        }
    }

    pub fn run(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.is_ready() {
            return false;
        }
        if self.sheet.is_some() && !["app.", "tab."].iter().any(|front| id.starts_with(front)) {
            return true;
        }
        if !["view.", "text.find", "app."].iter().any(|front| id.starts_with(front)) {
            self.settle_input(cx);
        }
        let tool = match id {
            "tool.point" => Some(Tool::Point),
            "tool.hand" => Some(Tool::Hand),
            "tool.pen" => Some(Tool::Pen),
            "tool.rub" => Some(Tool::Rub),
            "tool.lasso" => Some(Tool::Lasso),
            "tool.line" => Some(Tool::Form(Shape::Line)),
            "tool.arrow" => Some(Tool::Form(Shape::Arrow)),
            "tool.rect" => Some(Tool::Form(Shape::Rect)),
            "tool.ellipse" => Some(Tool::Form(Shape::Ellipse)),
            "tool.triangle" => Some(Tool::Form(Shape::Triangle)),
            "put.text" => Some(Tool::Text),
            "veil.start" => Some(Tool::Veil),
            _ => None,
        };
        if tool == Some(Tool::Veil) && !self.begin_veil(cx) || tool == Some(Tool::Text) && !self.may_draw(cx) {
            return true;
        }
        if let Some(tool) = tool {
            self.choose(tool, cx);
            return true;
        }
        match id {
            "file.save" => self.save(None, cx).detach(),
            "file.copy" => self.save_as(cx),
            "go.back" => self.back(cx),
            "go.page" => self.ask_page(window, cx),
            "edit.undo" => self.undo(true, cx),
            "edit.redo" => self.undo(false, cx),
            "edit.copy" => self.copy(cx),
            "edit.all" => self.choose_all(cx),
            "edit.delete" if self.picked.is_empty() && !self.leafs.is_empty() => self.leaf_run("page.delete", window, cx),
            "edit.delete" => self.delete_picked(cx),
            "tool.draw" => {
                let on = !self.shelf.read(cx).saved.draws;
                self.shelf.update(cx, |shelf, cx| shelf.set(cx, |saved| saved.draws = on));
                self.choose(if on { Tool::Pen } else { Tool::Point }, cx);
            }
            "put.sign" => self.show_signs(cx),
            "put.stamp" => self.pop = Some(super::bar::Pop::Stamps),
            "put.date" => self.put_date(cx),
            "put.check" => self.place_strokes(super::put::check(), true, cx),
            "put.cross" => self.place_strokes(super::put::cross(), true, cx),
            "put.picture" => self.ask_picture(window, cx),
            "text.read" => self.read_scans(cx),
            "seal.start" => self.begin_seal(cx),
            "send.start" => self.begin_send(false, window, cx),
            "send.list" => self.begin_send(true, window, cx),
            "view.night" => self.shelf.update(cx, |shelf, cx| shelf.set(cx, |saved| saved.night = !saved.night)),
            id if id.starts_with("page.") => self.leaf_run(id, window, cx),
            "text.find" => self.open_find(window, cx),
            "text.mark" => {
                let quills = &self.shelf.read(cx).saved.quills;
                let color = quills.iter().find(|quill| quill.nib == Nib::Marker).map_or("#ffd14a".into(), |quill| quill.color.clone());
                self.highlight(&color, cx);
            }
            "view.in" => self.step_zoom(true, cx),
            "view.out" => self.step_zoom(false, cx),
            "view.real" => self.zoom_to(REAL, self.area.center(), cx),
            "view.wide" => self.fit(Fit::Wide, cx),
            "view.whole" => self.fit(Fit::Whole, cx),
            _ => return false,
        }
        true
    }
}
