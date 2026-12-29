use super::{Drag, Tool, View};
use crate::pointer::{Finger, Phase, Sample};
use gpui::{Context, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, Task, Window, px};
use std::time::{Duration, Instant};

const STILL: f32 = 9.;

#[derive(Default)]
pub struct Touch {
    down: Vec<(u32, Point<Pixels>)>,
    start: Point<Pixels>,
    act: Act,
    speed: Point<f32>,
    heard: Option<Instant>,
    tapped: Option<(Instant, Point<Pixels>)>,
    wait: Option<Task<()>>,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Act {
    #[default]
    Tap,
    Pan,
    Pinch,
    Draw,
    Change,
    Frame,
    Done,
}

fn far(one: Point<Pixels>, two: Point<Pixels>) -> f32 {
    let by = one - two;
    by.x.as_f32().hypot(by.y.as_f32())
}

fn click(at: Point<Pixels>, button: MouseButton, count: usize, window: &mut Window, cx: &mut Context<View>) {
    let modifiers = Modifiers::default();
    window.defer(cx, move |window, cx| {
        for input in [
            PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: None, modifiers }),
            PlatformInput::MouseDown(MouseDownEvent { button, position: at, modifiers, click_count: count, first_mouse: false }),
            PlatformInput::MouseUp(MouseUpEvent { button, position: at, modifiers, click_count: count }),
        ] {
            window.dispatch_event(input, cx);
        }
    });
}

impl View {
    pub fn finger(&mut self, finger: Finger, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_ready() {
            return;
        }
        match finger.phase {
            Phase::Down => self.finger_down(finger, window, cx),
            Phase::Move => self.finger_moved(finger, cx),
            Phase::Up => self.finger_up(finger, window, cx),
        }
        cx.notify();
    }

    fn pair(&self) -> Option<(Point<Pixels>, f32)> {
        let [(_, one), (_, two), ..] = self.touch.down[..] else { return None };
        Some(((one + two) / 2., far(one, two).max(10.)))
    }

    fn finger_down(&mut self, finger: Finger, window: &mut Window, cx: &mut Context<Self>) {
        self.touch.wait = None;
        self.touch.down.push((finger.id, finger.at));
        if self.touch.down.len() > 1 {
            match self.drag.take().filter(|_| self.touch.act == Act::Draw) {
                Some(Drag::Rub { hit: false, .. }) => self.forget_past(),
                Some(Drag::Rub { hit: true, .. }) => self.undo(true, cx),
                _ => {}
            }
            (self.touch.act, self.holding) = (Act::Pinch, None);
            return;
        }
        (self.touch.start, self.touch.act, self.touch.speed) = (finger.at, Act::Tap, Point::default());
        self.touch.heard = Some(Instant::now());
        let draws = self.shelf.read(cx).saved.finger;
        if matches!(self.tool, Tool::Veil | Tool::Seal | Tool::Spot) {
            let (page, from) = self.leaf(finger.at);
            (self.touch.act, self.drag) = (Act::Frame, Some(Drag::Frame { page, from, to: from }));
            return;
        }
        if draws && !matches!(self.tool, Tool::Point | Tool::Hand | Tool::Text | Tool::Place) {
            self.touch.act = Act::Draw;
            return self.pen(sample(finger), cx);
        }
        let corner = self.corner_at(finger.at);
        let page = self.picked.page;
        if !self.picked.is_empty() && (corner.is_some() || self.holds(page, self.on_page(page, finger.at))) {
            self.touch.act = Act::Change;
            return self.begin_change(corner, page, self.on_page(page, finger.at));
        }
        self.touch.wait = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(550)).await;
            let _ = this.update_in(cx, |view, window, cx| {
                if view.touch.act == Act::Tap && view.touch.down.len() == 1 {
                    view.touch.act = Act::Done;
                    click(view.touch.start, MouseButton::Right, 1, window, cx);
                }
            });
        }));
    }

    fn finger_moved(&mut self, finger: Finger, cx: &mut Context<Self>) {
        let before = self.pair();
        let Some(place) = self.touch.down.iter().position(|(id, _)| *id == finger.id) else { return };
        let old = std::mem::replace(&mut self.touch.down[place].1, finger.at);
        match self.touch.act {
            Act::Pinch => {
                let (Some((from, apart)), Some((to, now))) = (before, self.pair()) else { return };
                self.scroll(to - from, cx);
                self.zoom_to(self.zoom * now / apart, to, cx);
            }
            Act::Draw => self.pen(sample(finger), cx),
            Act::Change => self.change_to(self.on_page(self.picked.page, finger.at), cx),
            Act::Frame => {
                if let Some(Drag::Frame { page, from, .. }) = self.drag {
                    self.drag = Some(Drag::Frame { page, from, to: self.on_page(page, finger.at) });
                }
            }
            Act::Tap if far(self.touch.start, finger.at) > STILL => {
                (self.touch.act, self.touch.wait) = (Act::Pan, None);
                self.touch.heard = Some(Instant::now());
            }
            Act::Pan => {
                let by = finger.at - old;
                let past = self.touch.heard.replace(Instant::now()).map_or(8., |heard| heard.elapsed().as_secs_f32() * 1000.).max(1.);
                let speed = by.map(|by| by.as_f32() / past);
                self.touch.speed = self.touch.speed * 0.6 + speed * 0.4;
                self.scroll(by, cx);
            }
            Act::Tap | Act::Done => {}
        }
    }

    fn finger_up(&mut self, finger: Finger, window: &mut Window, cx: &mut Context<Self>) {
        self.touch.down.retain(|(id, _)| *id != finger.id);
        if !self.touch.down.is_empty() {
            return;
        }
        self.touch.wait = None;
        match std::mem::replace(&mut self.touch.act, Act::Done) {
            Act::Tap => {
                let twice = self.touch.tapped.is_some_and(|(when, at)| when.elapsed() < Duration::from_millis(400) && far(at, finger.at) < 24.);
                self.touch.tapped = (!twice).then(|| (Instant::now(), finger.at));
                click(self.touch.start, MouseButton::Left, 1 + twice as usize, window, cx);
            }
            Act::Draw | Act::Change | Act::Frame if self.drag.is_some() => self.release(finger.at, cx),
            Act::Pan if self.touch.heard.is_some_and(|heard| heard.elapsed() < Duration::from_millis(60)) => self.glide(cx),
            _ => {}
        }
        if matches!(self.drag, Some(Drag::Pan { .. })) {
            self.drag = None;
        }
    }

    fn glide(&mut self, cx: &mut Context<Self>) {
        self.touch.wait = Some(cx.spawn(async move |this, cx| {
            let mut last = Instant::now();
            loop {
                cx.background_executor().timer(Duration::from_millis(7)).await;
                let past = last.elapsed().as_secs_f32() * 1000.;
                last = Instant::now();
                let going = this.update(cx, |view, cx| {
                    let speed = view.touch.speed;
                    view.scroll(speed.map(|speed| px(speed * past)), cx);
                    view.touch.speed = speed * 0.997f32.powf(past);
                    speed.x.hypot(speed.y) > 0.03
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        }));
    }
}

fn sample(finger: Finger) -> Sample {
    Sample { phase: finger.phase, at: finger.at, press: 0.5, eraser: false, barrel: false }
}
