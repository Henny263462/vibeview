use super::widgets::{card, icon, main_button, quiet_button};
use super::window::Main;
use crate::shelf::shelf;
use crate::theme::Colors;
use gpui::{Context, Div, EntityId, FontWeight, Window, WindowBounds, div, prelude::*, px};
use std::collections::HashSet;
use vibeview_lang::{t, tf};

#[derive(Clone, Copy, PartialEq)]
pub enum Goal {
    Close(usize),
    Quit,
    Restart,
}

pub struct Leaving {
    goal: Goal,
    given_up: HashSet<EntityId>,
}

impl Main {
    fn open_question(&self, goal: Goal, given_up: &HashSet<EntityId>, cx: &Context<Self>) -> Option<usize> {
        let asks = |index: &usize| {
            let view = &self.tabs[*index].view;
            view.read(cx).is_changed() && !given_up.contains(&view.entity_id())
        };
        match goal {
            Goal::Close(index) => Some(index).filter(asks),
            _ => (0..self.tabs.len()).find(asks),
        }
    }

    pub fn leave(&mut self, goal: Goal, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.iter().for_each(|tab| tab.view.update(cx, |view, cx| view.settle_input(cx)));
        self.go_on(goal, HashSet::new(), window, cx);
    }

    fn go_on(&mut self, goal: Goal, given_up: HashSet<EntityId>, window: &mut Window, cx: &mut Context<Self>) {
        self.leaving = None;
        if let Some(index) = self.open_question(goal, &given_up, cx) {
            self.show(Some(index), window, cx);
            self.leaving = Some(Leaving { goal, given_up });
            window.focus(&self.focus.clone(), cx);
            return cx.notify();
        }
        match goal {
            Goal::Close(index) => return self.drop_tab(index, window, cx),
            Goal::Quit | Goal::Restart => {}
        }
        self.store(window, cx);
        self.shut_desk(cx);
        if goal == Goal::Restart {
            return self.restart(cx);
        }
        cx.quit();
    }

    pub fn may_shut(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.tabs.iter().for_each(|tab| tab.view.update(cx, |view, cx| view.settle_input(cx)));
        if self.open_question(Goal::Quit, &HashSet::new(), cx).is_some() {
            self.leave(Goal::Quit, window, cx);
            return false;
        }
        self.store(window, cx);
        self.shut_desk(cx);
        true
    }

    fn store(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.view() {
            self.remember(&view, cx);
        }
        let (full, bounds) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (false, bounds),
            WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => (true, bounds),
        };
        shelf(cx).update(cx, |shelf, _| {
            let place = [bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height].map(|side| side.as_f32());
            (shelf.saved.place, shelf.saved.full) = (Some(place), full);
            shelf.saved.store();
        });
    }

    pub(super) fn stay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leaving = None;
        self.refocus(window, cx);
        cx.notify();
    }

    pub(super) fn keep(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(leaving), Some(view)) = (self.leaving.take(), self.view()) else { return };
        let saved = view.update(cx, |view, cx| view.save(None, cx));
        cx.spawn_in(window, async move |this, cx| {
            let saved = saved.await;
            let _ = this
                .update_in(cx, |main, window, cx| if saved { main.go_on(leaving.goal, leaving.given_up, window, cx) } else { main.stay(window, cx) });
        })
        .detach();
        cx.notify();
    }

    fn give_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(mut leaving), Some(view)) = (self.leaving.take(), self.view()) else { return };
        leaving.given_up.insert(view.entity_id());
        view.update(cx, |view, cx| view.drop_rescue(cx));
        self.go_on(leaving.goal, leaving.given_up, window, cx);
    }

    pub(super) fn question(&self, c: &Colors, cx: &mut Context<Self>) -> Option<Div> {
        self.leaving.as_ref()?;
        let title = tf("Save the changes to “{}”?", &[&self.view()?.read(cx).title()]);
        let buttons = div()
            .pt(px(8.))
            .flex()
            .gap(px(8.))
            .child(main_button("leave-save", t("Save"), c).on_click(cx.listener(|main, _, window, cx| main.keep(window, cx))))
            .child(quiet_button("leave-drop", t("Don't save"), c).on_click(cx.listener(|main, _, window, cx| main.give_up(window, cx))))
            .child(div().flex_1())
            .child(quiet_button("leave-stay", t("Cancel"), c).on_click(cx.listener(|main, _, window, cx| main.stay(window, cx))));
        Some(
            card(c)
                .w(px(430.))
                .p(px(20.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .child(icon("save", 18., c.accent).mt(px(1.)))
                        .child(div().min_w_0().font_weight(FontWeight::SEMIBOLD).child(title)),
                )
                .child(div().text_size(px(13.)).text_color(c.mid).child(t("Otherwise everything since the last save is lost.")))
                .child(buttons),
        )
    }
}
