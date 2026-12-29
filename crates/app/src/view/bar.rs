use super::{Fit, Said, State, Tool, View, lay::REAL};
use crate::commands::{find, spell};
use crate::pointer::shield;
use crate::theme::{Colors, colors};
use crate::ui::widgets::{card, icon, main_button, split, tip, tool_button};
use gpui::{Context, Div, Entity, FontWeight, Render, Stateful, Subscription, Window, deferred, div, prelude::*, px};
use gpui_component::input::{Input, InputEvent, InputState};
use vibeview_core::model::Shape;
use vibeview_lang::{t, tf};

const SHAPES: &[Shape] = &[Shape::Line, Shape::Arrow, Shape::Rect, Shape::Ellipse, Shape::Triangle];

#[derive(Clone, Copy, PartialEq)]
pub enum Pop {
    Quill,
    Forms,
    Rub,
}

pub struct Field {
    pub input: Entity<InputState>,
    _watch: Subscription,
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
    }
}

fn field(state: &Entity<InputState>) -> Input {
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

    fn place_card(&self, c: &Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let hover = c.hover;
        let whole = tf("of {}", &[&self.pages()]);
        let row = div().id("page").h(px(30.)).px(px(9.)).flex().flex_none().items_center().gap(px(5.)).rounded(px(8.)).text_size(px(12.5));
        match &self.aimed {
            Some(aimed) => row.bg(c.hover).child(div().w(px(46.)).child(field(&aimed.input).h(px(26.)))).child(div().text_color(c.low).child(whole)),
            None => row
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .tooltip(tip(t("Go to page"), spell("ctrl-g")))
                .child(div().font_weight(FontWeight::SEMIBOLD).child((self.page() + 1).to_string()))
                .child(div().text_color(c.low).child(whole))
                .on_click(cx.listener(|view, _, window, cx| view.ask_page(window, cx))),
        }
    }

    pub(super) fn ask_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = (self.page() + 1).to_string();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(now));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let watch = cx.subscribe_in(&input, window, |view, input, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                let page = input.read(cx).value().trim().parse::<usize>().ok();
                view.aimed = None;
                window.focus(&view.focus.clone(), cx);
                if let Some(page) = page.filter(|page| *page > 0) {
                    view.jump(page.min(view.pages()) - 1, None, cx);
                }
                cx.notify();
            }
            InputEvent::Blur => {
                view.aimed = None;
                cx.notify();
            }
            _ => {}
        });
        self.aimed = Some(Field { input, _watch: watch });
        cx.notify();
    }

    fn bar(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let saved = self.shelf.read(cx).saved.clone();
        let wide = self.area.size.width;
        let room = move |least: f32| wide == px(0.) || wide > px(least);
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
            .child(self.pens(&saved, room(470.), c, cx))
            .child(split(c))
            .child(self.rubber(&saved, c, cx))
            .child(self.button("tool.lasso", self.tool == Tool::Lasso, c, cx))
            .child(self.forms(c, cx))
            .when(room(640.), |bar| bar.child(split(c)).child(step("edit.undo", self.can_undo(), cx)).child(step("edit.redo", self.can_redo(), cx)))
            .when(room(760.), |bar| bar.child(split(c)).child(self.zooms(c, cx)))
            .child(split(c))
            .child(self.place_card(c, cx));
        div().absolute().bottom(px(14.)).left_0().right_0().flex().justify_center().child(bar)
    }

    fn locked_card(&mut self, wrong: bool, c: &Colors, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.secret.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("Password")).masked(true));
            input.update(cx, |input, cx| input.focus(window, cx));
            let watch = cx.subscribe(&input, |view, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    view.unlock(cx);
                }
            });
            self.secret = Some(Field { input, _watch: watch });
        }
        let input = self.secret.as_ref().map(|secret| field(&secret.input).h(px(36.)));
        let note = if wrong { t("That password is wrong.") } else { t("This PDF is protected with a password.") };
        card(c)
            .w(px(340.))
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(icon("lock", 17., c.accent))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(self.title())),
            )
            .child(div().text_size(px(13.)).text_color(if wrong { c.danger } else { c.mid }).child(note))
            .child(div().px(px(8.)).rounded(px(9.)).border_1().border_color(c.line).bg(c.bg).children(input))
            .child(main_button("unlock", t("Open"), c).on_click(cx.listener(|view, _, _, cx| view.unlock(cx))))
    }

    fn unlock(&mut self, cx: &mut Context<Self>) {
        if let Some(secret) = self.secret.take() {
            let password = secret.input.read(cx).value().to_string();
            self.load(password, cx);
        }
    }

    fn cover(&mut self, c: &Colors, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let body = match &self.state {
            State::Ready => return None,
            State::Loading => div().text_color(c.low).child(t("Opening …")),
            State::Password(wrong) => {
                let wrong = *wrong;
                self.locked_card(wrong, c, window, cx)
            }
            State::Broken(reason) => div()
                .max_w(px(460.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .child(icon("warn", 30., c.low))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(t("This file cannot be opened")))
                .child(div().text_size(px(13.)).text_center().text_color(c.mid).child(reason.clone())),
        };
        Some(div().absolute().top_0().left_0().size_full().occlude().flex().items_center().justify_center().child(body))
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
                page.children(self.picked_card(&c, cx)).children(self.chosen_card(&c, cx)).child(self.bar(&c, cx)).children(self.find_bar(&c, cx))
            })
    }
}
