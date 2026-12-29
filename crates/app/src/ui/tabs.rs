use super::leave::Goal;
use super::widgets::{icon, logo, small_icon, tip};
use super::window::Main;
use crate::commands::{find, spell};
use crate::pointer::shield;
use crate::shelf::shelf;
use crate::theme::{Colors, colors};
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, SharedString, Stateful, Window, WindowControlArea, deferred, div, prelude::*, px,
};
use vibeview_lang::t;

const LEFT: &[&str] = &["app.side", "app.open"];
const RIGHT: &[&str] = &["file.save", "file.print", "text.find", "app.look", "app.settings", "app.more"];

#[derive(Clone)]
struct Moved(usize, SharedString);

impl Render for Moved {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = colors(cx);
        div().pt(px(28.)).child(
            div()
                .px(px(12.))
                .py(px(6.))
                .rounded(px(8.))
                .bg(c.panel)
                .border_1()
                .border_color(c.line)
                .shadow_md()
                .text_size(px(13.))
                .text_color(c.text)
                .child(self.1.clone()),
        )
    }
}

struct Bar;

impl Render for Bar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Main {
    pub(super) fn header(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let c = colors(cx);
        let tabs: Vec<_> = (0..self.tabs.len()).map(|index| self.tab(index, &c, cx)).collect();
        div()
            .h(px(46.))
            .flex_none()
            .flex()
            .items_center()
            .child(div().pl(px(16.)).pr(px(10.)).h_full().flex().items_center().window_control_area(WindowControlArea::Drag).child(logo(18., cx)))
            .children(self.title_icons(LEFT, &c, cx))
            .child(div().flex().min_w_0().pr(px(4.)).overflow_hidden().children(tabs))
            .child(div().flex_1().h_full().min_w(px(40.)).window_control_area(WindowControlArea::Drag))
            .children(self.update_chip(&c, cx))
            .child(div().pr(px(6.)).flex().flex_none().children(self.title_icons(RIGHT, &c, cx)))
            .child(control("min", WindowControlArea::Min, &c))
            .child(control(if window.is_maximized() { "restore" } else { "max" }, WindowControlArea::Max, &c))
            .child(control("x", WindowControlArea::Close, &c))
    }

    fn title_icons(&self, items: &[&'static str], c: &Colors, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let view = self.view();
        let changed = view.as_ref().is_some_and(|view| view.read(cx).is_changed());
        let shown = items.iter().filter(|id| id.starts_with("app.") && **id != "app.side" || view.is_some()).filter_map(|id| find(id));
        shown
            .map(|command| {
                let id = command.id;
                let name = if id == "app.look" && !c.dark { "sun" } else { command.icon };
                small_icon(id, name, c)
                    .when(id == "file.save" && !changed, |button| button.opacity(0.4))
                    .tooltip(tip(command.name(), spell(command.keys)))
                    .on_click(cx.listener(move |main, event: &ClickEvent, window, cx| match id {
                        "app.more" => {
                            main.menu = Some(main.more_menu(event.position(), cx));
                            cx.notify();
                        }
                        _ => main.run(id, window, cx),
                    }))
            })
            .collect()
    }

    fn tab(&self, index: usize, c: &Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let view = self.tabs[index].view.read(cx);
        let (label, changed, place) = (view.title(), view.is_changed(), view.path.display().to_string());
        let on = self.active == Some(index);
        let gap = self.gap.filter(|_| cx.has_active_drag());
        let edge = match gap {
            Some(gap) if gap == index => Some(false),
            Some(gap) if gap == index + 1 && gap == self.tabs.len() => Some(true),
            _ => None,
        };
        let (color, hover, line, main) = (if on { c.text } else { c.mid }, c.hover, c.line, c.main);
        div()
            .id(("tab", index))
            .group("tab")
            .h(px(32.))
            .ml(px(4.))
            .pl(px(11.))
            .pr(px(7.))
            .flex()
            .min_w(px(102.))
            .max_w(px(210.))
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .cursor_pointer()
            .tooltip(tip(place, ""))
            .when(on, |tab| tab.bg(c.hover))
            .hover(move |style| style.bg(hover))
            .child(icon("pdf", 15., if on { c.accent } else { c.low }))
            .child(div().flex_auto().min_w_0().truncate().child(label.clone()))
            .child(
                div()
                    .id(("close", index))
                    .size(px(18.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .when(!on && !changed, |close| close.invisible().group_hover("tab", |style| style.visible()))
                    .hover(move |style| style.bg(line))
                    .child(match changed {
                        true => div().size(px(7.)).rounded_full().bg(c.accent).into_any_element(),
                        false => icon("x", 12., c.low).into_any_element(),
                    })
                    .when(changed, |close| close.tooltip(tip(t("Not saved yet"), "")))
                    .on_click(cx.listener(move |main, _, window, cx| {
                        cx.stop_propagation();
                        main.leave(Goal::Close(index), window, cx);
                    })),
            )
            .on_click(cx.listener(move |main, _, window, cx| main.show(Some(index), window, cx)))
            .on_mouse_down(MouseButton::Middle, cx.listener(move |main, _, window, cx| main.leave(Goal::Close(index), window, cx)))
            .on_drag(Moved(index, label), |moved, _, _, cx| cx.new(|_| moved.clone()))
            .on_drag_move(cx.listener(move |main, event: &gpui::DragMoveEvent<Moved>, _, cx| {
                let (area, x) = (event.bounds, event.event.position.x);
                if area.contains(&event.event.position) {
                    let gap = index + (x > area.center().x) as usize;
                    if main.gap != Some(gap) {
                        main.gap = Some(gap);
                        cx.notify();
                    }
                }
            }))
            .relative()
            .children(edge.map(|right| {
                let line = div().absolute().top(px(3.)).bottom(px(3.)).w(px(2.)).bg(main);
                if right { line.right(px(-3.)) } else { line.left(px(-3.)) }
            }))
            .on_drop(cx.listener(move |main, moved: &Moved, window, cx| {
                let gap = main.gap.take().unwrap_or(index);
                let tab = main.tabs.remove(moved.0);
                let to = (gap - (gap > moved.0) as usize).min(main.tabs.len());
                main.tabs.insert(to, tab);
                main.show(Some(to), window, cx);
            }))
    }

    pub(super) fn grip(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        struct Pull;
        let line = colors(cx).main;
        div()
            .id("grip")
            .w(px(8.))
            .h_full()
            .flex_none()
            .flex()
            .justify_center()
            .cursor_col_resize()
            .group("grip")
            .child(div().w(px(2.)).h_full().rounded_full().group_hover("grip", move |style| style.bg(line)))
            .on_drag(Pull, |_, _, _, cx| cx.new(|_| Bar))
            .on_drag_move(cx.listener(|_, event: &gpui::DragMoveEvent<Pull>, _, cx| {
                let wide = event.event.position.x.as_f32().clamp(150., 480.);
                shelf(cx).update(cx, |shelf, cx| shelf.set(cx, |saved| saved.side_width = wide));
            }))
    }

    pub(super) fn covers(&self, c: &Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if let Some(question) = self.question(c, cx) {
            let shade = div()
                .id("shade")
                .absolute()
                .size_full()
                .occlude()
                .bg(gpui::black().opacity(if c.dark { 0.45 } else { 0.25 }))
                .flex()
                .justify_center()
                .child(shield())
                .child(div().occlude().h_full().flex().flex_col().justify_center().child(question));
            out.push(deferred(shade).with_priority(1).into_any_element());
        }
        if let Some(menu) = &self.menu {
            out.push(deferred(self.draw_menu(menu, c, cx)).with_priority(2).into_any_element());
        }
        if let Some((text, bad, _)) = &self.toast {
            let toast = div().absolute().left_0().right_0().bottom(px(76.)).flex().justify_center().child(
                div()
                    .max_w(px(560.))
                    .px(px(14.))
                    .py(px(9.))
                    .flex()
                    .gap(px(9.))
                    .items_center()
                    .rounded(px(10.))
                    .bg(c.panel)
                    .border_1()
                    .border_color(c.line)
                    .shadow_lg()
                    .text_size(px(13.))
                    .child(icon(if *bad { "warn" } else { "info" }, 16., if *bad { c.danger } else { c.accent }))
                    .child(div().min_w_0().child(text.clone())),
            );
            out.push(deferred(toast).with_priority(3).into_any_element());
        }
        out
    }
}

pub fn control(name: &'static str, area: WindowControlArea, c: &Colors) -> Stateful<Div> {
    let closes = matches!(area, WindowControlArea::Close);
    let hover = if closes { gpui::rgb(0xc42b1c) } else { c.hover };
    div()
        .id(name)
        .w(px(46.))
        .h_full()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .window_control_area(area)
        .hover(move |style| style.bg(hover))
        .child(icon(name, 15., c.mid))
}
