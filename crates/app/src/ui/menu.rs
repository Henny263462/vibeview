use super::widgets::{card, icon};
use super::window::Main;
use crate::commands::{find, spell};
use crate::theme::Colors;
use gpui::{Context, Div, MouseButton, Pixels, Point, Stateful, Window, anchored, div, prelude::*, px};
use std::rc::Rc;

pub type Act = Rc<dyn Fn(&mut Main, &mut Window, &mut Context<Main>)>;

pub enum Entry {
    Row { icon: &'static str, title: String, keys: String, bad: bool, act: Act },
    Check { icon: &'static str, title: String, on: bool, act: Act },
    Split,
}

pub struct Menu {
    pub at: Point<Pixels>,
    pub entries: Vec<Entry>,
}

impl Entry {
    pub fn check(icon: &'static str, title: &str, on: bool, act: impl Fn(&mut Main, &mut Window, &mut Context<Main>) + 'static) -> Self {
        Self::Check { icon, title: title.into(), on, act: Rc::new(act) }
    }

    pub fn of(id: &'static str) -> Self {
        let command = find(id).expect("command");
        Self::Row {
            icon: command.icon,
            title: command.name().into(),
            keys: spell(command.keys),
            bad: id.ends_with("delete"),
            act: Rc::new(move |main, window, cx| main.run(id, window, cx)),
        }
    }
}

impl Main {
    pub(super) fn draw_menu(&self, menu: &Menu, c: &Colors, cx: &mut Context<Self>) -> Div {
        let rows: Vec<_> = menu.entries.iter().enumerate().map(|(index, entry)| self.entry(index, entry, c, cx)).collect();
        let list = card(c)
            .id("menu")
            .occlude()
            .p(px(5.))
            .w(px(296.))
            .max_h(px(620.))
            .overflow_y_scroll()
            .text_size(px(13.))
            .child(crate::pointer::shield())
            .children(rows)
            .on_mouse_down_out(cx.listener(|main, _, _, cx| {
                main.menu = None;
                cx.notify();
            }));
        div().child(anchored().position(menu.at).snap_to_window_with_margin(px(8.)).child(list))
    }

    fn entry(&self, index: usize, entry: &Entry, c: &Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let row = div().id(("entry", index));
        match entry {
            Entry::Split => row.h(px(1.)).my(px(5.)).mx(px(6.)).bg(c.line),
            Entry::Check { icon: name, title, on, act } => {
                let (act, hover) = (act.clone(), c.hover);
                let color = if *on || name.is_empty() { c.text } else { c.low };
                row.h(px(28.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_color(color)
                    .hover(move |style| style.bg(hover))
                    .when(!name.is_empty(), |row| row.child(icon(name, 15., color)))
                    .child(div().flex_1().min_w_0().truncate().child(title.clone()))
                    .when(*on, |row| row.child(icon("check", 14., c.accent)))
                    .on_click(cx.listener(move |main, _, window, cx| {
                        main.menu = None;
                        act(main, window, cx);
                        cx.notify();
                    }))
            }
            Entry::Row { icon: name, title, keys, bad, act } => {
                let (act, hover) = (act.clone(), c.hover);
                row.h(px(30.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_color(if *bad { c.danger } else { c.text })
                    .hover(move |style| style.bg(hover))
                    .child(icon(name, 15., if *bad { c.danger } else { c.low }))
                    .child(div().flex_1().min_w_0().truncate().child(title.clone()))
                    .child(div().flex_none().text_size(px(11.5)).text_color(c.low).child(keys.clone()))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |main, _, window, cx| {
                        main.menu = None;
                        act(main, window, cx);
                        cx.notify();
                    }))
            }
        }
    }
}
