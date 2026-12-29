use super::bar::{Field, field};
use super::put::{framed, picture};
use super::sheet::Sheet;
use super::signs::{load, sized, store};
use super::strokes::{Place, color_of};
use super::{Said, View};
use crate::theme::Colors;
use crate::ui::widgets::{choice, choices, main_button, quiet_button, tool_button};
use gpui::{
    Bounds, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, PathPromptOptions, Pixels, Point, Window, canvas, div, prelude::*, px,
};
use gpui_component::input::InputState;
use std::sync::Arc;
use std::time::Instant;
use vibeview_core::model::{Face, Grain, Picture, Stroke, Words};
use vibeview_lang::t;

const INKS: &[&str] = &["#17181b", "#1d3fa8"];
const WIDE: f32 = 464.;
const HIGH: f32 = 190.;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Drawn,
    Typed,
    Pictured,
}

pub struct Maker {
    way: Way,
    ink: &'static str,
    lines: Vec<Vec<[f32; 3]>>,
    open: Option<(Instant, f32)>,
    pad: Bounds<Pixels>,
    name: Option<Field>,
    picture: Option<Arc<Picture>>,
}

pub fn ink_only(picture: Picture) -> Option<Picture> {
    let image = super::image::pixels(&picture)?;
    if image.pixels().any(|pixel| pixel.0[3] < 128) {
        return Some(cut(image));
    }
    let light = |pixel: &image::Rgba<u8>| pixel.0[..3].iter().map(|part| *part as f32).sum::<f32>() / 3.;
    let mut all: Vec<u8> = image.pixels().map(|pixel| light(pixel) as u8).collect();
    all.sort_unstable();
    let (dark, paper) = (all[all.len() / 200] as f32, all[all.len() * 3 / 5] as f32);
    let (from, to) = (dark + (paper - dark) * 0.35, dark + (paper - dark) * 0.8);
    let mut image = image;
    for pixel in image.pixels_mut() {
        let cover = 1. - ((light(pixel) - from) / (to - from).max(1.)).clamp(0., 1.);
        pixel.0[3] = (cover * 255.) as u8;
    }
    Some(cut(image))
}

fn cut(image: image::RgbaImage) -> Picture {
    let mut area = [image.width(), image.height(), 0, 0];
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel.0[3] > 40 {
            area = [area[0].min(x), area[1].min(y), area[2].max(x + 1), area[3].max(y + 1)];
        }
    }
    let [left, top, right, bottom] = if area[2] == 0 { [0, 0, image.width(), image.height()] } else { area };
    let image = image::imageops::crop_imm(&image, left, top, right - left, bottom - top).to_image();
    let rgb = image.pixels().flat_map(|pixel| [pixel.0[0], pixel.0[1], pixel.0[2]]).collect();
    let alpha = Some(image.pixels().map(|pixel| pixel.0[3]).collect());
    Picture { wide: image.width(), high: image.height(), grain: Grain::Pixels { rgb, alpha } }
}

impl Maker {
    fn strokes(&self, cx: &Context<View>) -> Vec<Stroke> {
        match self.way {
            Way::Drawn => self.lines.iter().map(|line| self.stroke(line)).collect(),
            Way::Typed => {
                let text = self.name.as_ref().map(|name| name.input.read(cx).value().trim().to_string()).unwrap_or_default();
                let words = Words { text, size: 64., wide: 0., face: Face::Hand };
                if words.text.is_empty() { Vec::new() } else { vec![Stroke::written(words, [0., 0.], self.ink)] }
            }
            Way::Pictured => self.picture.iter().map(|picture| framed((**picture).clone(), 420.)).collect(),
        }
    }

    fn stroke(&self, line: &[[f32; 3]]) -> Stroke {
        Stroke { id: vibeview_core::fresh(), color: self.ink.into(), width: 3.4, points: line.to_vec(), ..Stroke::default() }
    }

    fn press(&mut self, at: Point<Pixels>, fresh: bool) {
        let spot = [(at.x - self.pad.origin.x).as_f32(), (at.y - self.pad.origin.y).as_f32()];
        if fresh {
            self.lines.push(vec![[spot[0], spot[1], 0.6]]);
            return self.open = Some((Instant::now(), 0.6));
        }
        let (Some((when, press)), Some(line)) = (self.open, self.lines.last_mut()) else { return };
        let last = line[line.len() - 1];
        let way = (spot[0] - last[0]).hypot(spot[1] - last[1]);
        if way < 1. {
            return;
        }
        let speed = way / (when.elapsed().as_secs_f32() * 1000.).max(1.);
        let press = press * 0.75 + (0.8 - speed * 0.22).clamp(0.25, 0.8) * 0.25;
        line.push([spot[0], spot[1], press]);
        self.open = Some((Instant::now(), press));
    }
}

impl View {
    pub(super) fn new_sign(&mut self) {
        self.pop = None;
        let pad = Bounds::default();
        self.sheet = Some(Sheet::Sign(Maker { way: Way::Drawn, ink: INKS[1], lines: Vec::new(), open: None, pad, name: None, picture: None }));
    }

    pub(super) fn maker_body(&mut self, maker: &mut Maker, c: &Colors, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if maker.name.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("Your name")));
            let watch = cx.observe(&input, |_, _, cx| cx.notify());
            maker.name = Some(Field { input, _watch: watch });
        }
        let ways = [(t("Draw it"), Way::Drawn), (t("Type it"), Way::Typed), (t("Use a picture"), Way::Pictured)].map(|(label, way)| {
            choice(label, maker.way == way, c).flex_1().justify_center().on_click(cx.listener(move |view, _, window, cx| {
                let Some(Sheet::Sign(maker)) = &mut view.sheet else { return };
                maker.way = way;
                if way == Way::Typed
                    && let Some(name) = &maker.name
                {
                    name.input.clone().update(cx, |input, cx| input.focus(window, cx));
                }
                if way == Way::Pictured && maker.picture.is_none() {
                    view.ask_sign(cx);
                }
                cx.notify();
            }))
        });
        let strokes = maker.strokes(cx);
        let empty = strokes.is_empty();
        let pad = match maker.way {
            Way::Drawn => self.pad(strokes, c, cx),
            _ => self.show_strokes("sign-look", strokes, WIDE, HIGH, cx),
        };
        let inks = INKS.iter().enumerate().map(|(index, ink)| {
            let on = maker.ink == *ink;
            tool_button(("sign-ink", index), "", on, c)
                .relative()
                .child(div().absolute().size(px(14.)).rounded_full().bg(color_of(ink)).border_1().border_color(c.line))
                .on_click(cx.listener(move |view, _, _, cx| {
                    if let Some(Sheet::Sign(maker)) = &mut view.sheet {
                        maker.ink = ink;
                    }
                    cx.notify();
                }))
        });
        let clear = quiet_button("sign-clear", if maker.way == Way::Pictured { t("Other picture") } else { t("Clear") }, c).on_click(cx.listener(
            |view, _, window, cx| {
                let Some(Sheet::Sign(maker)) = &mut view.sheet else { return };
                match maker.way {
                    Way::Drawn => maker.lines.clear(),
                    Way::Typed => maker.name.iter().for_each(|name| name.input.update(cx, |input, cx| input.set_value("", window, cx))),
                    Way::Pictured => view.ask_sign(cx),
                }
                cx.notify();
            },
        ));
        let done = main_button("sign-done", t("Save signature"), c)
            .when(empty, |button| button.opacity(0.4))
            .on_click(cx.listener(|view, _, window, cx| view.keep_sign(window, cx)));
        let name = maker.name.as_ref().filter(|_| maker.way == Way::Typed);
        let name = name.map(|name| div().px(px(8.)).rounded(px(9.)).border_1().border_color(c.line).bg(c.bg).child(field(&name.input).h(px(36.))));
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(choices(c).children(ways))
            .children(name)
            .child(pad.border_1().border_color(c.line))
            .child(div().text_size(px(12.5)).text_color(c.low).child(t("Works for initials too. Signatures stay on this computer.")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .when(maker.way != Way::Pictured, |row| row.children(inks))
                    .child(div().flex_1())
                    .child(clear)
                    .child(done),
            )
    }

    fn pad(&self, strokes: Vec<Stroke>, c: &Colors, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let (view, empty) = (cx.entity().clone(), strokes.is_empty());
        let paint = move |area: Bounds<Pixels>, (), window: &mut Window, cx: &mut gpui::App| {
            view.update(cx, |view, _| {
                let place = Place { zoom: 1., origin: area.origin };
                strokes.iter().for_each(|stroke| view.paint_loose(stroke, place, false, 1., window));
                if let Some(Sheet::Sign(maker)) = &mut view.sheet {
                    maker.pad = area;
                }
            });
        };
        let up = |view: &mut Self, _: &gpui::MouseUpEvent, _: &mut Window, _: &mut Context<Self>| {
            if let Some(Sheet::Sign(maker)) = &mut view.sheet {
                maker.open = None;
            }
        };
        let base = div().absolute().left(px(28.)).right(px(28.)).bottom(px(46.)).h(px(1.)).bg(gpui::rgb(0xd5d6d8));
        let hint = div().absolute().left_0().right_0().bottom(px(18.)).flex().justify_center().text_size(px(12.)).text_color(gpui::rgb(0x8a8f94));
        div()
            .id("pad")
            .relative()
            .w(px(WIDE))
            .h(px(HIGH))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(gpui::white())
            .cursor_crosshair()
            .child(base)
            .when(empty, |pad| pad.child(hint.child(t("Sign here with the mouse, pen or finger"))))
            .child(canvas(|_, _, _| {}, paint).absolute().top_0().left_0().size_full())
            .border_color(c.line)
            .on_mouse_down(MouseButton::Left, cx.listener(|view, event: &MouseDownEvent, _, cx| view.pad_press(event.position, true, cx)))
            .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, _, cx| view.pad_press(event.position, false, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(up))
    }

    fn pad_press(&mut self, at: Point<Pixels>, fresh: bool, cx: &mut Context<Self>) {
        if let Some(Sheet::Sign(maker)) = &mut self.sheet
            && (fresh || maker.open.is_some())
        {
            maker.press(at, fresh);
            cx.notify();
        }
    }

    fn ask_sign(&mut self, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(t("Open").into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let read = cx.background_executor().spawn(async move { picture(&path).ok().and_then(ink_only) }).await;
            let _ = this.update(cx, |view, cx| {
                match (read, &mut view.sheet) {
                    (Some(picture), Some(Sheet::Sign(maker))) => maker.picture = Some(Arc::new(picture)),
                    (None, _) => cx.emit(Said::Problem(t("This is not a picture VibeView can read").into())),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn keep_sign(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sheet::Sign(maker)) = &self.sheet else { return };
        let strokes = maker.strokes(cx);
        if strokes.is_empty() {
            return;
        }
        if let Err(error) = store(&strokes) {
            return cx.emit(Said::Problem(format!("{error:#}")));
        }
        self.signs = load();
        self.shut_sheet(window, cx);
        self.place_strokes(sized(&strokes, 150., 62.), false, cx);
    }
}
