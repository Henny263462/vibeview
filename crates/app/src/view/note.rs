use super::{Tool, View};
use crate::theme::{Colors, FONT};
use gpui::{Context, Div, Entity, KeyDownEvent, Subscription, Window, div, prelude::*, px};
use gpui_component::Sizable;
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use std::sync::Arc;
use vibeview_core::ink::{Spot, frame};
use vibeview_core::letters::size;
use vibeview_core::model::{Face, Stroke, Words};

pub const HAND: &str = "Caveat";

pub struct Typing {
    pub page: usize,
    pub stroke: Stroke,
    old: Option<String>,
    state: Entity<TextareaState>,
    _watch: Subscription,
}

impl View {
    pub(super) fn begin_text(&mut self, page: usize, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_draw(cx) {
            return;
        }
        let saved = &self.shelf.read(cx).saved;
        let words = Words { text: String::new(), size: saved.text_size, wide: 0., face: if saved.text_hand { Face::Hand } else { Face::Plain } };
        let at = [spot[0], spot[1] - words.size * 0.62];
        let color = saved.text_color.clone();
        self.open_text(page, Stroke::written(words, at, &color), false, window, cx);
    }

    pub(super) fn edit_text(&mut self, page: usize, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let known = self.strokes[page].iter().find(|stroke| stroke.id == id && stroke.words.is_some()).cloned();
        let Some(stroke) = known.filter(|_| self.may_draw(cx)) else { return false };
        self.open_text(page, (*stroke).clone(), true, window, cx);
        true
    }

    fn open_text(&mut self, page: usize, stroke: Stroke, known: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_input(cx);
        self.drop_marks();
        let text = stroke.words.as_ref().map(|words| words.text.clone()).unwrap_or_default();
        let state = cx.new(|cx| TextareaState::new(window, cx).soft_wrap(false).default_value(text));
        state.update(cx, |state, cx| state.focus(window, cx));
        let watch = cx.subscribe(&state, |view, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(typing) = &mut view.typing
                && let Some(words) = typing.stroke.words.clone()
            {
                typing.stroke.rewrite(Words { text: state.read(cx).value().to_string(), ..words });
                cx.notify();
            }
        });
        let old = known.then(|| stroke.id.clone());
        self.typing = Some(Typing { page, stroke, old, state, _watch: watch });
        cx.notify();
    }

    pub(super) fn end_text(&mut self, cx: &mut Context<Self>) {
        let Some(typing) = self.typing.take() else { return };
        let empty = typing.stroke.words.as_ref().is_none_or(|words| words.text.trim().is_empty());
        let before = typing.old.as_ref().and_then(|id| self.strokes[typing.page].iter().position(|stroke| stroke.id == *id));
        let same = before.map_or(empty, |index| *self.strokes[typing.page][index] == typing.stroke);
        if !same {
            self.keep_past();
            let leaf = Arc::make_mut(&mut self.strokes[typing.page]);
            match before {
                Some(index) if empty => drop(leaf.remove(index)),
                Some(index) => leaf[index] = Arc::new(typing.stroke),
                None => leaf.push(Arc::new(typing.stroke)),
            }
            self.save_rescue(cx);
        }
        if self.tool == Tool::Text {
            self.choose(Tool::Point, cx);
        }
        cx.notify();
    }

    pub(super) fn text_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            self.settle_input(cx);
            window.focus(&self.focus.clone(), cx);
            cx.stop_propagation();
        }
    }

    pub(super) fn is_typing(&self, page: usize, id: &str) -> bool {
        self.typing.as_ref().is_some_and(|typing| typing.page == page && typing.old.as_deref() == Some(id))
    }

    pub(super) fn text_box(&self, c: &Colors, cx: &mut Context<Self>) -> Option<Div> {
        let typing = self.typing.as_ref()?;
        let words = typing.stroke.words.as_ref()?;
        let area = self.screen(typing.page, &frame(&typing.stroke));
        let big = words.size * self.zoom;
        let (wide, high) = size(words);
        let at = area.origin - self.area.origin;
        let font = if words.face == Face::Hand { HAND } else { FONT };
        let color = super::strokes::shade(&typing.stroke, self.night);
        let input = Textarea::new(&typing.state)
            .appearance(false)
            .bordered(false)
            .xsmall()
            .font_family(font)
            .text_size(px(big))
            .line_height(px(big * 1.25))
            .text_color(color)
            .h(px(high * self.zoom + 2.));
        let edge = div()
            .absolute()
            .left(at.x - px(5.))
            .top(at.y - px(1.))
            .w(px((wide * self.zoom + big * 1.2).max(60.) + 10.))
            .rounded(px(4.))
            .border_1()
            .border_color(c.main)
            .occlude()
            .child(crate::pointer::shield())
            .capture_key_down(cx.listener(Self::text_key))
            .child(input);
        Some(edge)
    }

    pub(super) fn restyle(&mut self, cx: &mut Context<Self>, change: impl Fn(&mut Words, &mut String)) {
        let apply = |stroke: &mut Stroke| {
            if let Some(mut words) = stroke.words.clone() {
                change(&mut words, &mut stroke.color);
                stroke.rewrite(words);
            }
        };
        if let Some(typing) = &mut self.typing {
            apply(&mut typing.stroke);
            self.remember_style(cx);
            return cx.notify();
        }
        if self.picked.is_empty() || !self.may_draw(cx) {
            return;
        }
        self.keep_past();
        let ids = &self.picked.ids;
        for stroke in Arc::make_mut(&mut self.strokes[self.picked.page]).iter_mut().filter(|stroke| ids.contains(&stroke.id)) {
            apply(Arc::make_mut(stroke));
        }
        self.save_rescue(cx);
        self.remember_style(cx);
        cx.notify();
    }

    pub(super) fn styled(&self) -> Option<(Words, String)> {
        let stroke = match &self.typing {
            Some(typing) => &typing.stroke,
            None => self.picks().next().filter(|_| self.picked.ids.len() == 1)?,
        };
        Some((stroke.words.clone().filter(|words| words.face != Face::Stamp)?, stroke.color.clone()))
    }

    fn remember_style(&mut self, cx: &mut Context<Self>) {
        let Some((words, color)) = self.styled() else { return };
        self.shelf.update(cx, |shelf, cx| {
            shelf.set(cx, |saved| (saved.text_size, saved.text_hand, saved.text_color) = (words.size, words.face == Face::Hand, color));
        });
    }

    pub fn settle_input(&mut self, cx: &mut Context<Self>) {
        self.end_text(cx);
        self.end_filling(cx);
    }
}
