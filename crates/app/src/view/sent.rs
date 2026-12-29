use super::send::Sending;
use super::{Said, View};
use crate::post::{Door, Sent, Signer, State};
use crate::theme::Colors;
use crate::ui::widgets::{icon, link, small_icon, tip};
use gpui::{ClipboardItem, Context, Div, FontWeight, SharedString, div, prelude::*, px};
use std::sync::Arc;
use vibeview_lang::{t, tf};

fn state_name(state: State) -> &'static str {
    match state {
        State::Draft => t("Draft"),
        State::Pending => t("Waiting"),
        State::Completed => t("Everyone has signed"),
        State::Rejected => t("Declined"),
        State::Cancelled => t("Withdrawn"),
        State::Other => "",
    }
}

fn day(text: &str) -> String {
    let Ok(when) = text.parse::<jiff::Timestamp>() else { return String::new() };
    let when = when.to_zoned_datetime(jiff::tz::TimeZone::system());
    when.strftime(if vibeview_lang::code() == "de" { "%d.%m.%Y" } else { "%Y-%m-%d" }).to_string()
}

fn clean(name: &str) -> String {
    name.replace(|letter: char| letter.is_control() || "\\/:*?\"<>|".contains(letter), "_")
}

impl View {
    pub(super) fn load_list(&mut self, cx: &mut Context<Self>) {
        let done = |view: &mut View, list: Vec<Sent>, _: &mut Context<View>| {
            if let Some(sending) = &mut view.send {
                (sending.list, sending.sure) = (Some(list), None);
            }
        };
        self.ask_door(|door| door.list(), done, cx);
    }

    pub(super) fn fetch_signed(&mut self, sent: &Sent, cx: &mut Context<Self>) {
        let folder = self.path.parent().map(std::path::PathBuf::from).unwrap_or_default();
        let name = clean(&format!("{}-{}.pdf", sent.title.trim_end_matches(".pdf"), t("signed")));
        let (asked, id) = (cx.prompt_for_new_path(&folder, Some(&name)), sent.id.clone());
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = asked.await else { return };
            let _ = this.update(cx, |view, cx| {
                let path = Arc::new(path);
                let place = path.clone();
                let work = move |door: Door| door.fetch(&id).and_then(|data| vibeview_core::files::write(&place, &data));
                let done = move |view: &mut View, (), cx: &mut Context<View>| {
                    view.sheet = None;
                    cx.emit(Said::Open(path.to_path_buf(), Some(t("Saved").into())));
                };
                view.ask_door(work, done, cx);
            });
        })
        .detach();
    }

    pub(super) fn list_body(&self, sending: &Sending, c: &Colors, cx: &mut Context<Self>) -> Div {
        let again = small_icon("list-again", "sync", c).tooltip(tip(t("Load again"), ""));
        let again = again.on_click(cx.listener(|view, _, _, cx| view.load_list(cx)));
        let note = match &sending.list {
            None if sending.busy => t("Loading …"),
            None => t("The list could not be loaded"),
            Some(list) if list.is_empty() => t("Nothing sent yet"),
            Some(_) => t("Newest first"),
        };
        let head = div().flex().items_center().text_size(px(12.5)).text_color(c.low).child(div().flex_1().child(note)).child(again);
        let rows = sending.list.iter().flatten().enumerate().map(|(index, sent)| self.sent_row(index, sent, sending, c, cx));
        let list = div().id("sent").max_h(px(380.)).overflow_y_scroll().flex().flex_col().gap(px(8.)).children(rows);
        div().flex().flex_col().gap(px(8.)).child(head).child(list)
    }

    fn sent_row(&self, index: usize, sent: &Sent, sending: &Sending, c: &Colors, cx: &mut Context<Self>) -> Div {
        let color = match sent.status {
            State::Completed => c.accent.into(),
            State::Rejected => c.danger.into(),
            _ => gpui::Hsla::from(c.mid),
        };
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(sent.title.clone()))
            .child(div().flex_none().text_size(px(12.)).text_color(c.low).child(day(&sent.created_at)))
            .child(div().flex_none().text_size(px(12.5)).text_color(color).child(state_name(sent.status)));
        let waits = sent.status == State::Pending;
        let people: Vec<Div> = sent
            .recipients
            .iter()
            .enumerate()
            .map(|(at, signer)| {
                let url = sending.door.as_ref().filter(|_| waits && signer.is_open() && !signer.token.is_empty()).map(|door| door.link(signer));
                Self::signer_row((index, at), signer, url, c, cx)
            })
            .collect();
        let mut deeds = Vec::new();
        if sent.status == State::Completed {
            let sent = sent.clone();
            let load = link(("sent-load", index), t("Download signed PDF"), c);
            deeds.push(load.text_color(c.accent).on_click(cx.listener(move |view, _, _, cx| view.fetch_signed(&sent, cx))));
        }
        if waits {
            let (one, two) = (sent.clone(), sent.id.clone());
            deeds.push(link(("sent-remind", index), t("Remind"), c).on_click(cx.listener(move |view, _, _, cx| {
                let one = one.clone();
                let done = |_: &mut View, (), cx: &mut Context<View>| cx.emit(Said::Note(t("Reminder sent").into()));
                view.ask_door(move |door| door.remind(&one), done, cx);
            })));
            let sure = sending.sure.as_ref() == Some(&sent.id);
            let away = link(("sent-away", index), if sure { t("Really withdraw?") } else { t("Withdraw") }, c);
            deeds.push(away.when(sure, |away| away.text_color(c.danger)).on_click(cx.listener(move |view, _, _, cx| {
                if sure {
                    let id = two.clone();
                    return view.ask_door(move |door| door.withdraw(&id), |view, (), cx| view.load_list(cx), cx);
                }
                if let Some(sending) = &mut view.send {
                    sending.sure = Some(two.clone());
                }
                cx.notify();
            })));
        }
        div()
            .px(px(12.))
            .py(px(9.))
            .flex()
            .flex_col()
            .gap(px(5.))
            .rounded(px(10.))
            .border_1()
            .border_color(c.line)
            .child(head)
            .children(people)
            .when(!deeds.is_empty(), |row| row.child(div().pt(px(3.)).flex().gap(px(16.)).children(deeds)))
    }

    fn signer_row(at: (usize, usize), signer: &Signer, url: Option<String>, c: &Colors, cx: &mut Context<Self>) -> Div {
        let (mark, note, color) = match signer.signing_status.as_str() {
            _ if signer.role == "CC" => ("mail", t("Gets a copy"), gpui::Hsla::from(c.low)),
            "SIGNED" => ("check", t("Has signed"), c.accent.into()),
            "REJECTED" => ("x", t("Declined"), c.danger.into()),
            _ => ("clock", t("Not signed yet"), c.low.into()),
        };
        let name: SharedString = if signer.name.is_empty() { signer.email.clone().into() } else { signer.name.clone().into() };
        let copy = url.map(|url| {
            let note = tf("Link for {} copied", &[&name]);
            let button = small_icon(("sent-link", at.0 * 1000 + at.1), "copy", c).size(px(22.)).tooltip(tip(t("Copy link"), ""));
            button.on_click(cx.listener(move |_, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                cx.emit(Said::Note(note.clone().into()));
            }))
        });
        div()
            .h(px(22.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(12.5))
            .child(icon(mark, 13., color))
            .child(div().min_w_0().truncate().child(name.clone()))
            .child(div().flex_1().min_w_0().truncate().text_color(c.low).child(note))
            .children(copy)
    }
}
