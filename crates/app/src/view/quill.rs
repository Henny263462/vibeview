use super::strokes::color_of;
use super::{Tool, View};
use crate::saved::Quill;
use crate::theme::Colors;
use crate::ui::widgets::{card, icon, link, split, tip, tool_button};
use gpui::{Bounds, Context, Div, DragMoveEvent, Hsla, MouseButton, MouseDownEvent, Render, Rgba, Window, canvas, div, hsla, prelude::*, px};
use std::cell::Cell;
use std::rc::Rc;
use vibeview_core::model::Nib;
use vibeview_lang::t;

pub const MOST: usize = 12;
const WIDE: f32 = 312.;

struct Pull(&'static str);

impl Render for Pull {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

type Set = fn(&mut View, f32, &mut Context<View>);

fn range(nib: Nib) -> [f32; 2] {
    if nib == Nib::Marker { [4., 40.] } else { [0.4, 12.] }
}

fn part_of(nib: Nib, width: f32) -> f32 {
    let [least, most] = range(nib);
    ((width / least).ln() / (most / least).ln()).clamp(0., 1.)
}

fn width_of(nib: Nib, part: f32) -> f32 {
    let [least, most] = range(nib);
    (least * (most / least).powf(part) * 10.).round() / 10.
}

fn code_of(mix: [f32; 3]) -> String {
    let color = Rgba::from(hsla(mix[0].min(0.9999), mix[1], mix[2], 1.));
    let [red, green, blue] = [color.r, color.g, color.b].map(|part| (part * 255.).round() as u8);
    format!("#{red:02x}{green:02x}{blue:02x}")
}

impl View {
    fn slider(&self, id: &'static str, part: f32, steps: &[Hsla], c: &Colors, cx: &mut Context<Self>, set: Set) -> Div {
        let place = Rc::new(Cell::new(Bounds::default()));
        let (seen, thumb) = (place.clone(), 14.);
        let last = steps.len() - 1;
        let bits = steps.windows(2).enumerate().map(|(index, pair)| {
            let blend = gpui::linear_gradient(90., gpui::linear_color_stop(pair[0], 0.), gpui::linear_color_stop(pair[1], 1.));
            div().flex_1().h_full().bg(blend).when(index == 0, |bit| bit.rounded_l_full()).when(index + 1 == last, |bit| bit.rounded_r_full())
        });
        let line = div().absolute().left_0().right_0().top(px(6.)).h(px(8.)).flex().children(bits);
        let knob = div().size(px(thumb)).rounded_full().bg(gpui::white()).border_2().border_color(c.main).shadow_sm();
        let rail = div().absolute().left_0().right(px(thumb)).top(px(3.)).child(div().absolute().left(gpui::relative(part)).child(knob));
        let track = div()
            .id(id)
            .relative()
            .w_full()
            .h(px(20.))
            .cursor_pointer()
            .child(line)
            .child(rail)
            .child(canvas(move |area, _, _| seen.set(area), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                    let area = place.get();
                    set(view, ((event.position.x - area.left() - px(thumb / 2.)) / (area.size.width - px(thumb))).clamp(0., 1.), cx);
                }),
            )
            .on_drag(Pull(id), |pull, _, _, cx| cx.new(|_| Pull(pull.0)))
            .on_drag_move(cx.listener(move |view, event: &DragMoveEvent<Pull>, _, cx| {
                if event.drag(cx).0 == id {
                    let area = event.bounds;
                    let part = (event.event.position.x - area.left() - px(thumb / 2.)) / (area.size.width - px(thumb));
                    set(view, part.clamp(0., 1.), cx);
                }
            }));
        div().flex_1().min_w_0().child(track)
    }

    pub(super) fn set_quill(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Quill)) {
        self.shelf.update(cx, |shelf, cx| {
            shelf.set(cx, |saved| {
                if let Some(quill) = saved.quills.get_mut(saved.quill) {
                    change(quill);
                }
            });
        });
        cx.notify();
    }

    pub(super) fn add_quill(&mut self, cx: &mut Context<Self>) {
        self.shelf.update(cx, |shelf, cx| {
            shelf.set(cx, |saved| {
                let new = saved.quills.get(saved.quill).cloned().unwrap_or_default();
                saved.quill = (saved.quill + 1).min(saved.quills.len());
                saved.quills.insert(saved.quill, new);
            });
        });
        self.choose(Tool::Pen, cx);
        self.pop = Some(super::bar::Pop::Quill);
    }

    fn drop_quill(&mut self, cx: &mut Context<Self>) {
        self.pop = None;
        self.shelf.update(cx, |shelf, cx| {
            shelf.set(cx, |saved| {
                if saved.quills.len() > 1 {
                    saved.quills.remove(saved.quill);
                    saved.quill = saved.quill.saturating_sub(1);
                }
            });
        });
        cx.notify();
    }

    fn move_quill(&mut self, right: bool, cx: &mut Context<Self>) {
        self.shelf.update(cx, |shelf, cx| {
            shelf.set(cx, |saved| {
                let to = if right { saved.quill + 1 } else { saved.quill.wrapping_sub(1) };
                if to < saved.quills.len() {
                    saved.quills.swap(saved.quill, to);
                    saved.quill = to;
                }
            });
        });
        cx.notify();
    }

    fn blend(&mut self, index: usize, part: f32, cx: &mut Context<Self>) {
        let Some(mix) = &mut self.mix else { return };
        mix[index] = part;
        let code = code_of(*mix);
        self.set_quill(cx, |quill| quill.color = code);
    }

    fn mixer(&self, mix: [f32; 3], c: &Colors, cx: &mut Context<Self>) -> Div {
        let [hue, much, light] = mix;
        let hues: Vec<Hsla> = (0..=6).map(|step| hsla((step as f32 / 6.).min(0.9999), 1., 0.5, 1.)).collect();
        let much_steps = [hsla(hue, 0., light, 1.), hsla(hue, 1., light, 1.)];
        let light_steps = [gpui::black(), hsla(hue, much, 0.5, 1.), gpui::white()];
        let row = |name: &'static str, slider: Div| {
            let name = div().w(px(76.)).flex_none().text_size(px(12.)).text_color(c.mid).child(name);
            div().flex().items_center().gap(px(8.)).child(name).child(slider)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(row(t("Hue"), self.slider("mix-hue", hue, &hues, c, cx, |view, part, cx| view.blend(0, part, cx))))
            .child(row(t("Intensity"), self.slider("mix-much", much, &much_steps, c, cx, |view, part, cx| view.blend(1, part, cx))))
            .child(row(t("Brightness"), self.slider("mix-light", light, &light_steps, c, cx, |view, part, cx| view.blend(2, part, cx))))
    }

    pub(super) fn quill_card(&self, quill: &Quill, at: usize, count: usize, c: &Colors, cx: &mut Context<Self>) -> Div {
        let ink = color_of(&quill.color);
        let nib = |id: &'static str, name: &'static str, nib: Nib, width: f32, title: &'static str, cx: &mut Context<Self>| {
            tool_button(id, name, quill.nib == nib, c).tooltip(tip(title, "")).on_click(cx.listener(move |view, _, _, cx| {
                view.set_quill(cx, |quill| {
                    if quill.nib != nib {
                        (quill.nib, quill.width) = (nib, width);
                    }
                });
            }))
        };
        let step = |id: &'static str, name: &'static str, title: &'static str, may: bool| {
            tool_button(id, name, false, c).tooltip(tip(title, "")).when(!may, |button| button.opacity(0.35))
        };
        let head = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(nib("nib-pen", "pen", Nib::Pen, 1.8, t("Pen"), cx))
            .child(nib("nib-marker", "marker", Nib::Marker, 13., t("Highlighter"), cx))
            .child(split(c))
            .child(step("quill-left", "left", t("Move left"), at > 0).on_click(cx.listener(|view, _, _, cx| view.move_quill(false, cx))))
            .child(step("quill-right", "right", t("Move right"), at + 1 < count).on_click(cx.listener(|view, _, _, cx| view.move_quill(true, cx))))
            .child(step("quill-twin", "copy", t("Duplicate pen"), count < MOST).on_click(cx.listener(move |view, _, _, cx| {
                if count < MOST {
                    view.add_quill(cx);
                }
            })))
            .child(div().flex_1())
            .when(count > 1, |row| {
                let hover = c.hover;
                let less = div()
                    .id("quill-less")
                    .h(px(30.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .text_color(c.danger)
                    .hover(move |style| style.bg(hover))
                    .child(icon("trash", 14., c.danger))
                    .child(t("Remove pen"));
                row.child(less.on_click(cx.listener(|view, _, _, cx| view.drop_quill(cx))))
            });
        let steps = [c.line.into(), c.line.into()];
        let show = if quill.nib == Nib::Marker { quill.width * 0.6 } else { quill.width * 1.6 }.clamp(1.5, 24.);
        let look = div().w(px(40.)).h(px(24.)).flex_none().flex().items_center().justify_center().rounded(px(6.)).bg(gpui::white());
        let look = look.child(div().w(px(28.)).h(px(show)).rounded_full().bg(super::strokes::shade_of(quill.nib, ink)));
        let width = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(look)
            .child(self.slider("quill-width", part_of(quill.nib, quill.width), &steps, c, cx, |view, part, cx| {
                view.set_quill(cx, |quill| quill.width = width_of(quill.nib, part));
            }))
            .child(div().w(px(30.)).flex_none().text_right().text_size(px(12.)).text_color(c.mid).child(format!("{}", quill.width)));
        let dots = self.dots(super::pens::PALETTE, Some(&quill.color), c, cx, |view, color, cx| {
            view.mix = view.mix.map(|_| mix_of(color));
            view.set_quill(cx, |quill| quill.color = color.into());
        });
        let color = quill.color.clone();
        let own =
            link("quill-mix", if self.mix.is_some() { t("Fewer colors") } else { t("Own color") }, c).on_click(cx.listener(move |view, _, _, cx| {
                view.mix = if view.mix.is_some() { None } else { Some(mix_of(&color)) };
                cx.notify();
            }));
        let mixer = self.mix.map(|mix| self.mixer(mix, c, cx));
        card(c).w(px(WIDE + 18.)).p(px(9.)).flex().flex_col().gap(px(8.)).child(head).child(width).child(dots).children(mixer).child(own)
    }
}

fn mix_of(color: &str) -> [f32; 3] {
    let color = color_of(color);
    [color.h, color.s, color.l]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_colors_and_widths_back_and_forth() {
        for color in super::super::pens::PALETTE {
            assert_eq!(code_of(mix_of(color)), *color);
        }
        for (nib, width) in [(Nib::Pen, 0.4), (Nib::Pen, 1.8), (Nib::Pen, 12.), (Nib::Marker, 4.), (Nib::Marker, 13.), (Nib::Marker, 40.)] {
            assert!((width_of(nib, part_of(nib, width)) - width).abs() < 0.06, "{width}");
        }
    }
}
