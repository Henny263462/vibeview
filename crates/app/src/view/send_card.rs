use super::View;
use super::bar::field;
use super::send::{Sending, Stage};
use crate::post::{Kind, host};
use crate::theme::Colors;
use crate::ui::widgets::{choice, choices, icon, link, main_button, quiet_button, small_icon, tip};
use gpui::{Context, Div, FontWeight, Hsla, Window, div, hsla, prelude::*, px};
use gpui_component::input::InputState;
use vibeview_lang::{many, t, tf};

const REMIND: &[Option<u32>] = &[None, Some(1), Some(3), Some(7)];

pub fn tint(person: usize) -> Hsla {
    const HUES: [f32; 6] = [0.6, 0.38, 0.8, 0.09, 0.95, 0.5];
    hsla(HUES[person % HUES.len()], 0.65, 0.45, 1.)
}

pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Sign => t("Signature"),
        Kind::Date => t("Date"),
        Kind::Name => t("Name"),
    }
}

pub fn boxed(input: &gpui::Entity<InputState>, c: &Colors) -> Div {
    div().px(px(8.)).rounded(px(9.)).border_1().border_color(c.line).bg(c.bg).child(field(input).h(px(34.)))
}

fn small(text: impl IntoElement, c: &Colors) -> Div {
    div().text_size(px(12.5)).line_height(px(18.)).text_color(c.low).child(text)
}

fn column() -> Div {
    div().flex().flex_col().gap(px(11.))
}

impl View {
    pub(super) fn send_title(&self) -> &'static str {
        match self.send.as_ref().map(|sending| sending.stage) {
            Some(Stage::Door) => t("Connect a signing service"),
            Some(Stage::Check) => t("Send now?"),
            Some(Stage::List) => t("Sent documents"),
            _ => t("Send for signing"),
        }
    }

    pub(super) fn send_body(&mut self, c: &Colors, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(sending) = self.send.take() else { return div() };
        let body = match sending.stage {
            Stage::Door => self.door_body(&sending, c, cx),
            Stage::Check => self.check_body(&sending, c, cx),
            Stage::List => self.list_body(&sending, c, cx),
            _ => self.people_body(&sending, c, cx),
        };
        let trouble = sending.trouble.clone().map(|text| {
            let row = div().flex().gap(px(8.)).text_size(px(13.)).line_height(px(18.)).text_color(c.danger);
            row.child(icon("alert", 15., c.danger).mt(px(1.5))).child(div().flex_1().min_w_0().child(text))
        });
        self.send = Some(sending);
        column().children(trouble).child(body)
    }

    fn door_body(&self, sending: &Sending, c: &Colors, cx: &mut Context<Self>) -> Div {
        let about = t(
            "Sending works through Documenso, an open signing service. Use its cloud or your own server. You need an account there and an API key from its settings.",
        );
        let go = main_button("door-go", if sending.busy { t("Connecting …") } else { t("Connect") }, c)
            .when(sending.busy, |button| button.opacity(0.5))
            .on_click(cx.listener(|view, _, _, cx| view.enter_door(cx)));
        let site = link("door-site", t("Open documenso.com"), c).on_click(|_, _, cx| cx.open_url("https://documenso.com"));
        column()
            .child(small(about, c))
            .child(small(t("Address"), c).child(boxed(&sending.home.input, c).mt(px(4.))))
            .child(small(t("API key"), c).child(boxed(&sending.token.input, c).mt(px(4.))))
            .child(small(t("The key is kept in the Windows Credential Manager."), c))
            .child(div().flex().items_center().child(site).child(div().flex_1()).child(go))
    }

    fn people_body(&self, sending: &Sending, c: &Colors, cx: &mut Context<Self>) -> Div {
        let many_lines = sending.lines.len() > 1;
        let lines = sending.lines.iter().enumerate().map(|(index, line)| {
            let dot = div().w(px(20.)).flex_none().flex().justify_center().text_size(px(12.5)).text_color(c.low);
            let mark = if sending.in_turn {
                dot.child(format!("{}.", index + 1))
            } else {
                dot.child(div().size(px(9.)).rounded_full().bg(if line.signs { tint(index) } else { c.line.into() }))
            };
            let hover = c.hover;
            let role = div()
                .id(("line-role", index))
                .w(px(102.))
                .h(px(34.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.))
                .rounded(px(9.))
                .border_1()
                .border_color(c.line)
                .cursor_pointer()
                .text_size(px(12.5))
                .text_color(c.mid)
                .hover(move |style| style.bg(hover))
                .tooltip(tip(t("Click to switch"), ""))
                .child(if line.signs { t("Signs") } else { t("Gets a copy") })
                .on_click(cx.listener(move |view, _, _, cx| {
                    if let Some(sending) = &mut view.send {
                        sending.lines[index].signs = !sending.lines[index].signs;
                    }
                    cx.notify();
                }));
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(mark.flex().items_center())
                .child(boxed(&line.name.input, c).w(px(150.)))
                .child(boxed(&line.email.input, c).flex_1().min_w_0())
                .child(role)
                .when(many_lines, |row| {
                    row.child(small_icon(("line-less", index), "x", c).on_click(cx.listener(move |view, _, _, cx| view.drop_line(index, cx))))
                })
        });
        let list = div().id("lines").max_h(px(250.)).overflow_y_scroll().flex().flex_col().gap(px(6.)).children(lines);
        let plus = link("line-plus", t("Add another person"), c).on_click(cx.listener(|view, _, window, cx| view.add_line(window, cx)));
        let turns = [(t("All at once"), false), (t("One after the other"), true)].map(|(label, value)| {
            choice(label, sending.in_turn == value, c).on_click(cx.listener(move |view, _, _, cx| {
                if let Some(sending) = &mut view.send {
                    sending.in_turn = value;
                }
                cx.notify();
            }))
        });
        let times = REMIND.iter().map(|days| {
            let label = match days {
                None => t("Never").to_string(),
                Some(days) => many(*days as usize, "Daily", "Every {} days"),
            };
            choice(label, sending.remind == *days, c).on_click(cx.listener(move |view, _, _, cx| {
                if let Some(sending) = &mut view.send {
                    sending.remind = *days;
                }
                cx.notify();
            }))
        });
        let row = |name: &'static str, body: Div| {
            let name = div().w(px(92.)).flex_none().text_size(px(13.)).text_color(c.mid).child(name);
            div().flex().items_center().child(name).child(body)
        };
        let home = sending.door.as_ref().map(|door| host(&door.home).to_string()).unwrap_or_default();
        let leave = link("door-leave", t("Sign out"), c).text_size(px(12.5)).on_click(cx.listener(|view, _, window, cx| view.leave_door(window, cx)));
        let next = main_button("send-next", t("Mark the places"), c).on_click(cx.listener(|view, _, window, cx| view.to_places(window, cx)));
        column()
            .child(list)
            .child(plus)
            .when(many_lines, |body| body.child(row(t("Order"), choices(c).children(turns))))
            .child(row(t("Reminder"), choices(c).children(times)))
            .child(boxed(&sending.message.input, c))
            .child(div().flex().items_center().gap(px(8.)).child(small(home, c)).child(leave).child(div().flex_1()).child(next))
    }

    fn check_body(&self, sending: &Sending, c: &Colors, cx: &mut Context<Self>) -> Div {
        let people = sending.people(cx);
        let rows = people.iter().enumerate().map(|(index, person)| {
            let count = sending.marks.iter().filter(|mark| mark.person == index).count();
            let note = if person.signs { many(count, "One place", "{} places") } else { t("Gets a copy").to_string() };
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .text_size(px(13.))
                .child(div().size(px(9.)).flex_none().rounded_full().bg(if person.signs { tint(index) } else { c.line.into() }))
                .child(div().font_weight(FontWeight::MEDIUM).child(person.name.clone()))
                .child(div().flex_1().min_w_0().truncate().text_color(c.mid).child(person.email.clone()))
                .child(div().flex_none().text_color(c.low).child(note))
        });
        let home = sending.door.as_ref().map(|door| host(&door.home).to_string()).unwrap_or_default();
        let about = tf("“{}” is uploaded to {}. Everyone listed gets an e-mail from there.", &[&self.title(), &home]);
        let back = quiet_button("send-back", t("Back"), c).on_click(cx.listener(|view, _, window, cx| view.to_places(window, cx)));
        let go = main_button("send-go", if sending.busy { t("Sending …") } else { t("Send") }, c)
            .when(sending.busy, |button| button.opacity(0.5))
            .on_click(cx.listener(|view, _, window, cx| view.send_off(window, cx)));
        let list = div().id("people").max_h(px(260.)).overflow_y_scroll().flex().flex_col().gap(px(8.)).children(rows);
        column().child(small(about, c).text_color(c.mid)).child(list).child(div().flex().justify_end().gap(px(8.)).child(back).child(go))
    }

    pub(super) fn places_row(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        let Some(sending) = &self.send else { return div() };
        let people = sending.people(cx);
        let chips = people.iter().enumerate().filter(|(_, person)| person.signs).map(|(index, person)| {
            let (on, hover) = (sending.who == index, c.hover);
            div()
                .id(("who", index))
                .h(px(28.))
                .px(px(9.))
                .max_w(px(140.))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(px(8.))
                .cursor_pointer()
                .when(on, |chip| chip.bg(tint(index).opacity(0.22)))
                .when(!on, |chip| chip.hover(move |style| style.bg(hover)))
                .child(div().size(px(9.)).flex_none().rounded_full().bg(tint(index)))
                .child(div().min_w_0().truncate().child(person.name.clone()))
                .on_click(cx.listener(move |view, _, _, cx| {
                    if let Some(sending) = &mut view.send {
                        sending.who = index;
                    }
                    cx.notify();
                }))
        });
        let kinds = [Kind::Sign, Kind::Date, Kind::Name].map(|kind| {
            choice(kind_name(kind), sending.kind == kind, c).h(px(24.)).px(px(9.)).text_size(px(12.5)).on_click(cx.listener(move |view, _, _, cx| {
                if let Some(sending) = &mut view.send {
                    sending.kind = kind;
                }
                cx.notify();
            }))
        });
        let lacks = self.without_place(cx);
        let on = lacks.is_none();
        let hover = c.main_hover;
        let next = div()
            .id("places-next")
            .h(px(28.))
            .px(px(11.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .cursor_pointer()
            .font_weight(FontWeight::MEDIUM)
            .bg(c.main)
            .text_color(c.on_main)
            .when(!on, |button| button.opacity(0.4))
            .when(on, |button| button.hover(move |style| style.bg(hover)))
            .when_some(lacks, |button, name| button.tooltip(tip(tf("{} still needs a place to sign", &[&name]), "")))
            .child(t("Next"))
            .on_click(cx.listener(move |view, _, _, cx| {
                if on {
                    view.to_stage(Stage::Check, cx);
                }
            }));
        let most = (self.area.size.width - px(400.)).max(px(120.));
        let list = div().id("whos").max_w(most).overflow_x_scroll().flex().gap(px(4.)).children(chips);
        let back = small_icon("places-back", "back", c).tooltip(tip(t("Back"), ""));
        let back = back.on_click(cx.listener(|view, _, _, cx| view.to_stage(Stage::People, cx)));
        div().flex().items_center().gap(px(5.)).child(back).child(list).child(choices(c).children(kinds)).child(next)
    }

    pub(super) fn places(&self, c: &Colors, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(sending) = self.send.as_ref().filter(|_| self.tool == super::Tool::Spot) else { return Vec::new() };
        let people = sending.people(cx);
        let seen = self.seen();
        let marks = sending.marks.iter().enumerate().filter(|(_, mark)| seen.contains(&mark.page));
        marks
            .map(|(index, mark)| {
                let area = self.screen(mark.page, &mark.area);
                let (at, color) = (area.origin - self.area.origin, tint(mark.person));
                let name = people.get(mark.person).map(|person| person.name.clone()).unwrap_or_default();
                let label = format!("{name}: {}", kind_name(mark.kind));
                let shut = small_icon(("mark-less", index), "x", c).size(px(20.)).on_click(cx.listener(move |view, _, _, cx| {
                    if let Some(sending) = &mut view.send {
                        sending.marks.remove(index);
                    }
                    cx.notify();
                }));
                div()
                    .absolute()
                    .left(at.x)
                    .top(at.y)
                    .w(area.size.width)
                    .h(area.size.height)
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .px(px(6.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(color)
                    .bg(color.opacity(0.16))
                    .occlude()
                    .child(crate::pointer::shield())
                    .overflow_hidden()
                    .text_size(px(12.))
                    .text_color(color)
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(shut)
            })
            .collect()
    }
}
