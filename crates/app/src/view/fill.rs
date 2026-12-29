use super::show::Kept;
use super::{Said, View};
use crate::theme::Colors;
use gpui::{Context, Div, Entity, KeyDownEvent, Pixels, Point, SharedString, Subscription, Window, div, fill, prelude::*, px};
use gpui_component::Sizable;
use gpui_component::input::{IndentInline, Input, InputEvent, InputState, OutdentInline, Textarea, TextareaState};
use vibeview_core::doc::{self, Field, Kind};
use vibeview_core::ink::{Frame, Spot};

enum Entry {
    Line(Entity<InputState>),
    Rows(Entity<TextareaState>),
}

pub struct Filling {
    page: usize,
    field: Field,
    entry: Entry,
    _watch: Subscription,
}

impl Entry {
    fn text(&self, cx: &Context<View>) -> String {
        match self {
            Self::Line(state) => state.read(cx).value(),
            Self::Rows(state) => state.read(cx).value(),
        }
        .to_string()
    }
}

fn takes_text(field: &Field) -> bool {
    field.is_open() && matches!(field.kind, Kind::Text { .. })
}

impl View {
    pub(super) fn field_at(&self, page: usize, spot: Spot) -> Option<&Field> {
        self.paper.locked.is_none().then_some(())?;
        self.paper.fields.get(page)?.iter().rev().find(|field| field.is_open() && field.area.holds(spot))
    }

    pub fn press_field(&mut self, page: usize, field: Field, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_marks();
        match &field.kind {
            Kind::Text { .. } => self.open_field(page, field, window, cx),
            Kind::Check { on, set } => self.put_value(page, field.clone(), if *set { "Off".into() } else { on.clone() }, cx),
            Kind::Radio { set: true, .. } => {}
            Kind::Radio { on, .. } => self.put_value(page, field.clone(), on.clone(), cx),
            Kind::Choice { .. } => cx.emit(Said::Choose(at, page, Box::new(field))),
            Kind::Seal { .. } => self.open_sealing(page, field.area, Some(field.id), cx),
        }
    }

    pub fn open_field(&mut self, page: usize, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_input(cx);
        let text: SharedString = field.value.clone().into();
        let (rows, secret) = match field.kind {
            Kind::Text { rows, secret, .. } => (rows, secret),
            _ => (false, false),
        };
        let focus = |view: &mut View, _: &InputEvent, cx: &mut Context<View>| view.end_filling(cx);
        let (entry, watch) = if rows {
            let state = cx.new(|cx| TextareaState::new(window, cx).default_value(text));
            state.update(cx, |state, cx| state.focus(window, cx));
            let watch = cx.subscribe(&state, move |view, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Blur) {
                    focus(view, event, cx);
                }
            });
            (Entry::Rows(state), watch)
        } else {
            let state = cx.new(|cx| InputState::new(window, cx).default_value(text).masked(secret));
            state.update(cx, |state, cx| {
                state.focus(window, cx);
                state.select_all(window, cx);
            });
            let watch = cx.subscribe(&state, move |view, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    focus(view, event, cx);
                }
            });
            (Entry::Line(state), watch)
        };
        let area = field.area;
        self.filling = Some(Filling { page, field, entry, _watch: watch });
        self.show_frame(page, &area, cx);
        cx.notify();
    }

    pub(super) fn end_filling(&mut self, cx: &mut Context<Self>) {
        let Some(filling) = self.filling.take() else { return };
        cx.notify();
        let mut text = filling.entry.text(cx);
        if let Kind::Text { most: Some(most), .. } = filling.field.kind {
            text = text.chars().take(most).collect();
        }
        if text != filling.field.value {
            self.put_value(filling.page, filling.field, text, cx);
        }
    }

    pub fn put_value(&mut self, page: usize, field: Field, value: String, cx: &mut Context<Self>) {
        if !self.may_draw(cx) {
            return;
        }
        let make = move |paper: &super::paper::Paper| doc::fill(&paper.base, &paper.password, &field, &value);
        let done = move |view: &mut View, paper: std::sync::Arc<super::paper::Paper>, _, cx: &mut Context<View>| {
            let changed = |at: usize| paper.fields.get(at).is_some_and(|fields| !fields.is_empty());
            let kept: Vec<Kept> = (0..view.pages()).map(|at| if at == page || changed(at) { Kept::Stale(at) } else { Kept::Same(at) }).collect();
            let leaves = view.strokes.clone();
            view.wear_anew(paper, leaves, &kept, cx);
        };
        self.rework(make, done, cx);
    }

    fn next_field(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(filling) = &self.filling else { return };
        let here = (filling.page, filling.field.id);
        let all: Vec<(usize, &Field)> =
            self.paper.fields.iter().enumerate().flat_map(|(page, list)| list.iter().map(move |field| (page, field))).collect();
        let all: Vec<(usize, &Field)> = all.into_iter().filter(|(_, field)| takes_text(field)).collect();
        let Some(at) = all.iter().position(|(page, field)| (*page, field.id) == here) else { return };
        let next = if back { at + all.len() - 1 } else { at + 1 } % all.len();
        let (page, field) = (all[next].0, all[next].1.clone());
        self.open_field(page, field, window, cx);
    }

    fn field_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "tab" if !held.control => self.next_field(held.shift, window, cx),
            "escape" => {
                self.end_filling(cx);
                window.focus(&self.focus.clone(), cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn field_box(&self, c: &Colors, cx: &mut Context<Self>) -> Option<Div> {
        let filling = self.filling.as_ref()?;
        let area = self.screen(filling.page, &filling.field.area);
        let at = area.origin - self.area.origin;
        let (wide, high) = (area.size.width, area.size.height.max(px(18.)));
        let big = (high.as_f32() * 0.68).min(12. * self.zoom);
        let (paper, ink) = if self.night { (c.panel.into(), c.text.into()) } else { (gpui::white(), gpui::black()) };
        let body = match &filling.entry {
            Entry::Line(state) => {
                let input = Input::new(state).appearance(false).bordered(false).xsmall();
                input.text_color(ink).text_size(px(big)).line_height(px(big * 1.25)).py_0().h(px(big * 1.25)).into_any_element()
            }
            Entry::Rows(state) => {
                let (size, input) = (11. * self.zoom, Textarea::new(state).appearance(false).bordered(false).xsmall());
                input.text_color(ink).text_size(px(size)).line_height(px(size * 1.25)).h(high - px(2.)).into_any_element()
            }
        };
        let edge = div()
            .absolute()
            .left(at.x)
            .top(at.y)
            .w(wide)
            .h(high)
            .flex()
            .flex_col()
            .justify_center()
            .bg(paper)
            .border_1()
            .border_color(c.main)
            .rounded(px(3.))
            .overflow_hidden()
            .occlude()
            .child(crate::pointer::shield())
            .capture_key_down(cx.listener(Self::field_key))
            .capture_action(cx.listener(|view, _: &IndentInline, window, cx| {
                view.next_field(false, window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|view, _: &OutdentInline, window, cx| {
                view.next_field(true, window, cx);
                cx.stop_propagation();
            }))
            .child(body);
        Some(edge)
    }

    pub(super) fn paint_fields(&self, page: usize, c: &Colors, window: &mut Window) {
        if self.paper.locked.is_some() {
            return;
        }
        for field in self.paper.fields.get(page).into_iter().flatten().filter(|field| field.is_open()) {
            let area = self.screen(page, &Frame { ..field.area });
            window.paint_quad(fill(area, gpui::Hsla::from(c.main).opacity(0.09)).corner_radii(px(2.)));
        }
    }
}
