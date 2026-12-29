use super::{Fit, Said, Tool, View, lay::REAL};
use crate::commands::{find, spell};
use crate::pointer::shield;
use crate::theme::{Colors, colors};
use crate::ui::widgets::{card, icon, split, tip, tool_button};
use gpui::{Context, Div, Entity, Render, Stateful, Subscription, Window, deferred, div, prelude::*, px};
use gpui_component::input::{Input, InputState};
use vibeview_core::model::Shape;
use vibeview_lang::t;

const SHAPES: &[Shape] = &[Shape::Line, Shape::Arrow, Shape::Rect, Shape::Ellipse, Shape::Triangle];

#[derive(Clone, Copy, PartialEq)]
pub enum Pop {
    Quill,
    Forms,
    Rub,
    Signs,
    Stamps,
}

pub struct Field {
    pub input: Entity<InputState>,
    pub _watch: Subscription,
}

pub fn tool_name(tool: Tool) -> &'static str {
    match tool {
        Tool::Point => "tool.point",
        Tool::Pen => "tool.pen",
        Tool::Rub => "tool.rub",
        Tool::Lasso => "tool.lasso",
        Tool::Hand => "tool.hand",
        Tool::Form(Shape::Line) => "tool.line",
        Tool::Form(Shape::Arrow) => "tool.arrow",
        Tool::Form(Shape::Ellipse) => "tool.ellipse",
        Tool::Form(Shape::Triangle) => "tool.triangle",
        Tool::Form(_) => "tool.rect",
        Tool::Text => "put.text",
        Tool::Place => "put.sign",
        Tool::Veil => "veil.start",
        Tool::Seal => "seal.start",
        Tool::Spot => "send.start",
    }
}

pub fn field(state: &Entity<InputState>) -> Input {
    Input::new(state).appearance(false).bordered(false).focus_bordered(false)
}

impl View {
    pub(super) fn button(&self, id: &'static str, on: bool, c: &Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let command = find(id).expect("command");
        tool_button(id, command.icon, on, c).tooltip(tip(command.name(), spell(command.keys))).on_click(cx.listener(move |view, _, window, cx| {
            let focus = view.focus.clone();
            window.focus(&focus, cx);
            view.pop = None;
            if !view.run(id, window, cx) {
                cx.emit(Said::Run(id));
            }
        }))
    }

    pub(super) fn over(&self, pop: Pop, button: Stateful<Div>, body: impl FnOnce() -> Div, cx: &mut Context<Self>) -> Div {
        let open = self.pop == Some(pop);
        div().relative().flex_none().child(button).when(open, |spot| {
            let body = body().absolute().bottom(px(42.)).left(px(-6.)).occlude().child(shield()).on_mouse_down_out(cx.listener(
                |view, event: &gpui::MouseDownEvent, _, cx| {
                    if event.position.y < view.area.bottom() - px(62.) {
                        view.pop = None;
                        cx.notify();
                    }
                },
            ));
            spot.child(deferred(body).with_priority(1))
        })
    }

    fn forms(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let now = if let Tool::Form(_) = self.tool { self.tool } else { Tool::Form(Shape::Rect) };
        let name = if self.tool == now { find(tool_name(now)).map_or("shapes", |command| command.icon) } else { "shapes" };
        let button = tool_button("forms", name, self.tool == now, c).tooltip(tip(t("Shapes"), "")).on_click(cx.listener(move |view, _, _, cx| {
            let pop = (view.pop != Some(Pop::Forms)).then_some(Pop::Forms);
            view.choose(now, cx);
            view.pop = pop;
        }));
        let shapes: Vec<_> = SHAPES.iter().map(|shape| self.button(tool_name(Tool::Form(*shape)), self.tool == Tool::Form(*shape), c, cx)).collect();
        self.over(Pop::Forms, button, || card(c).p(px(4.)).flex().gap(px(2.)).children(shapes), cx)
    }

    fn zooms(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let hover = c.hover;
        let part = div()
            .id("zoom")
            .h(px(30.))
            .w(px(50.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .cursor_pointer()
            .text_size(px(12.5))
            .text_color(c.mid)
            .hover(move |style| style.bg(hover))
            .tooltip(tip(t("Zoom"), ""))
            .child(format!("{} %", (self.zoom / REAL * 100.).round()))
            .on_click(cx.listener(|_, event: &gpui::ClickEvent, _, cx| cx.emit(Said::Zoom(event.position()))));
        div().flex().flex_none().child(self.button("view.out", false, c, cx)).child(part).child(self.button("view.in", false, c, cx))
    }

    fn draws(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let saved = self.shelf.read(cx).saved.clone();
        let wide = self.area.size.width;
        if !saved.draws {
            return div().flex().child(self.button("tool.draw", false, c, cx));
        }
        div()
            .flex()
            .items_center()
            .gap(px(1.))
            .child(self.button("tool.draw", true, c, cx))
            .child(split(c))
            .child(self.pens(&saved, wide == px(0.) || wide > px(560.), c, cx))
            .child(split(c))
            .child(self.rubber(&saved, c, cx))
            .child(self.button("tool.lasso", self.tool == Tool::Lasso, c, cx))
            .child(self.forms(c, cx))
    }

    fn edits(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let on = matches!(self.tool, Tool::Text | Tool::Place | Tool::Veil | Tool::Seal | Tool::Spot);
        let (hover, color) = (if on { c.soft } else { c.hover }, if on { c.accent } else { c.mid });
        let button = div()
            .id("edits")
            .h(px(30.))
            .px(px(9.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(7.))
            .rounded(px(8.))
            .cursor_pointer()
            .text_size(px(12.5))
            .text_color(color)
            .when(on, |button| button.bg(c.soft))
            .hover(move |style| style.bg(hover))
            .child(icon("edit", 15., color))
            .child(t("Edit"))
            .on_click(cx.listener(|view, event: &gpui::ClickEvent, _, cx| {
                view.pop = None;
                cx.emit(Said::Edit(event.position()));
            }));
        let body = match self.pop {
            Some(Pop::Stamps) => self.stamp_card(c, cx),
            Some(Pop::Signs) => self.sign_card(c, cx),
            _ => div(),
        };
        let pop = self.pop.filter(|pop| matches!(pop, Pop::Stamps | Pop::Signs)).unwrap_or(Pop::Stamps);
        self.over(pop, button, || body, cx)
    }

    fn bar(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let wide = self.area.size.width;
        let draws = self.shelf.read(cx).saved.draws;
        let room = move |least: f32| wide == px(0.) || wide > px(least + if draws { 330. } else { 0. });
        let step = |id: &'static str, on: bool, cx: &mut Context<Self>| self.button(id, false, c, cx).when(!on, |button| button.opacity(0.35));
        let bar = card(c)
            .relative()
            .occlude()
            .child(shield())
            .p(px(5.))
            .flex()
            .items_center()
            .gap(px(1.))
            .child(self.button("tool.point", self.tool == Tool::Point, c, cx))
            .child(self.button("tool.hand", self.tool == Tool::Hand, c, cx))
            .child(split(c))
            .child(self.draws(c, cx))
            .child(self.edits(c, cx))
            .when(self.can_undo() || self.can_redo(), |bar| {
                bar.child(split(c)).child(step("edit.undo", self.can_undo(), cx)).child(step("edit.redo", self.can_redo(), cx))
            })
            .when(room(480.), |bar| bar.child(split(c)).child(self.zooms(c, cx)))
            .child(split(c))
            .child(self.place_card(c, cx));
        div().absolute().bottom(px(14.)).left_0().right_0().flex().justify_center().child(bar)
    }

    pub fn is_fit(&self, fit: Fit) -> bool {
        self.fit == Some(fit)
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = colors(cx);
        let cover = self.cover(&c, window, cx);
        let ready = self.is_ready();
        let sheet = self.sheet_card(&c, window, cx);
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .key_context("View")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(super::canvas::Canvas(cx.entity()))
            .children(cover)
            .when(ready, |page| {
                page.children(self.field_box(&c, cx))
                    .children(self.text_box(&c, cx))
                    .children(self.places(&c, cx))
                    .children(self.picked_card(&c, cx))
                    .children(self.chosen_card(&c, cx))
                    .children(self.top_cards(&c, cx))
                    .child(self.bar(&c, cx))
                    .children(self.find_bar(&c, cx))
                    .children(sheet)
            })
    }
}
