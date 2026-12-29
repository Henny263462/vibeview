use super::bar::{Field, field};
use super::sheet::Sheet;
use super::{Said, Tool, View};
use crate::cert::{self, Known, Trust};
use crate::theme::Colors;
use crate::ui::widgets::{icon, main_button, quiet_button, tip};
use gpui::{App, Context, Div, FontWeight, SharedString, Window, div, prelude::*, px};
use gpui_component::input::InputState;
use std::path::PathBuf;
use vibeview_core::doc::{Place, draft};
use vibeview_core::ink::Frame;
use vibeview_core::model::Stroke;
use vibeview_lang::{t, tf};

#[derive(Clone)]
pub struct Proof {
    name: SharedString,
    trust: Trust,
    whole: bool,
}

pub struct Sealing {
    page: usize,
    area: Frame,
    slot: Option<vibeview_core::doc::Id>,
    certs: Vec<Known>,
    chosen: Option<usize>,
    sign: Option<usize>,
    name: Option<Field>,
    busy: bool,
}

impl View {
    pub(super) fn check_seals(&mut self, cx: &mut Context<Self>) {
        self.proofs.clear();
        if self.paper.seals.is_empty() {
            return;
        }
        let paper = self.paper.clone();
        let checked = cx.background_executor().spawn(async move {
            let part = |(start, long): (usize, usize)| paper.base.get(start..start + long).unwrap_or_default();
            let check = |seal: &vibeview_core::doc::Seal| {
                let verdict = cert::verify(&seal.proof, seal.parts.map(part));
                let name = if verdict.name.is_empty() { seal.name.clone() } else { verdict.name };
                Proof { name: name.into(), trust: verdict.trust, whole: seal.whole }
            };
            paper.seals.iter().map(check).collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let proofs = checked.await;
            let _ = this.update(cx, |view, cx| {
                view.proofs = proofs;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn proof_row(&self, c: &Colors, _: &mut Context<Self>) -> Option<Div> {
        let worst = |proof: &&Proof| match proof.trust {
            Trust::Changed => 0,
            Trust::Unreadable => 1,
            _ if !proof.whole => 2,
            Trust::Unknown => 3,
            Trust::Known => 4,
        };
        let proof = self.proofs.iter().min_by_key(worst)?;
        let names: Vec<&str> = self.proofs.iter().map(|proof| proof.name.as_ref()).collect();
        let last = self.proofs.iter().any(|proof| proof.whole);
        let (good, text, more) = match proof.trust {
            Trust::Changed => (false, t("The signature does not match, the file was changed"), ""),
            Trust::Unreadable => (false, t("This signature cannot be checked"), t("VibeView does not know its kind.")),
            _ if !last => (false, t("Something was added after signing"), t("The signed version itself is unchanged.")),
            Trust::Unknown => (true, t("Signed and unchanged"), t("Windows does not know who issued the certificate, so the name is not confirmed.")),
            Trust::Known => (true, t("Signed and unchanged"), t("The certificate comes from an issuer Windows trusts.")),
        };
        let color = if good { gpui::Hsla::from(c.accent) } else { c.danger.into() };
        let row = div()
            .id("proof")
            .flex()
            .items_center()
            .gap(px(9.))
            .child(icon(if good { "shield" } else { "alert" }, 16., color))
            .child(div().font_weight(FontWeight::MEDIUM).child(names.join(", ")))
            .child(div().text_color(c.mid).child(text))
            .when(!more.is_empty(), |row| row.tooltip(tip(more, "")));
        Some(div().child(row))
    }

    pub(super) fn begin_seal(&mut self, cx: &mut Context<Self>) {
        if !self.may_draw(cx) {
            return;
        }
        if !self.paper.password.is_empty() {
            return cx.emit(Said::Problem(t("PDFs with a password cannot be signed digitally").into()));
        }
        self.choose(Tool::Seal, cx);
    }

    pub(super) fn open_sealing(&mut self, page: usize, area: Frame, slot: Option<vibeview_core::doc::Id>, cx: &mut Context<Self>) {
        self.choose(Tool::Point, cx);
        self.signs = super::signs::load();
        let certs = cert::all().unwrap_or_default();
        let (chosen, sign) = ((!certs.is_empty()).then_some(0), (!self.signs.is_empty()).then_some(0));
        self.sheet = Some(Sheet::Seal(Sealing { page, area, slot, certs, chosen, sign, name: None, busy: false }));
        cx.notify();
    }

    fn row(
        &self,
        id: (&'static str, usize),
        on: bool,
        title: impl Into<SharedString>,
        note: impl Into<SharedString>,
        c: &Colors,
    ) -> gpui::Stateful<Div> {
        let hover = c.hover;
        div()
            .id(id)
            .px(px(11.))
            .py(px(7.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(9.))
            .border_1()
            .border_color(if on { c.main } else { c.line })
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(icon(if on { "check" } else { "user" }, 15., if on { c.accent } else { c.low }))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .child(title.into())
                    .child(div().text_size(px(12.)).line_height(px(16.)).text_color(c.low).child(note.into())),
            )
    }

    pub(super) fn sealing_body(&mut self, sealing: &mut Sealing, c: &Colors, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if sealing.name.is_none() {
            let known = self.shelf.read(cx).saved.signer.clone();
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("Your name")).default_value(known));
            if sealing.chosen.is_none() {
                input.update(cx, |input, cx| input.focus(window, cx));
            }
            let watch = cx.observe(&input, |_, _, cx| cx.notify());
            sealing.name = Some(Field { input, _watch: watch });
        }
        let me = cx.entity();
        let pick = |index: Option<usize>| {
            let me = me.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                me.update(cx, |view, cx| {
                    if let Some(Sheet::Seal(sealing)) = &mut view.sheet {
                        sealing.chosen = index;
                    }
                    cx.notify();
                })
            }
        };
        let rows: Vec<_> = sealing
            .certs
            .iter()
            .enumerate()
            .map(|(index, cert)| {
                let note = if cert.issuer == cert.name { t("Made on this computer").into() } else { tf("Issued by {}", &[&cert.issuer]) };
                self.row(("cert", index), sealing.chosen == Some(index), cert.name.clone(), note, c).on_click(pick(Some(index)))
            })
            .collect();
        let own = self
            .row(
                ("cert-new", 0),
                sealing.chosen.is_none(),
                t("New certificate"),
                t("Made on this computer. Others see your name as not confirmed."),
                c,
            )
            .on_click(pick(None));
        let name = sealing.name.as_ref().filter(|_| sealing.chosen.is_none());
        let name = name.map(|name| div().px(px(8.)).rounded(px(9.)).border_1().border_color(c.line).bg(c.bg).child(field(&name.input).h(px(36.))));
        let signs: Vec<_> = self
            .signs
            .iter()
            .enumerate()
            .map(|(index, sign)| {
                let on = sealing.sign == Some(index);
                self.show_strokes(("seal-sign", index), sign.strokes.clone(), 130., 50., cx)
                    .flex_none()
                    .border_2()
                    .border_color(if on { c.main } else { c.line })
                    .cursor_pointer()
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if let Some(Sheet::Seal(sealing)) = &mut view.sheet {
                            sealing.sign = (sealing.sign != Some(index)).then_some(index);
                        }
                        cx.notify();
                    }))
            })
            .collect();
        let done = main_button("seal-done", if sealing.busy { t("Signing …") } else { t("Sign and save") }, c)
            .on_click(cx.listener(|view, _, _, cx| view.seal(cx)));
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().id("certs").max_h(px(210.)).overflow_y_scroll().flex().flex_col().gap(px(6.)).children(rows).child(own))
            .children(name)
            .when(!signs.is_empty(), |body| body.child(div().id("seal-signs").flex().gap(px(6.)).overflow_x_scroll().children(signs)))
            .child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(18.))
                    .text_color(c.low)
                    .child(t("This seals the PDF: any later change is noticed. The result is saved as a new file, your original stays as it is.")),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(quiet_button("seal-stop", t("Cancel"), c).on_click(cx.listener(|view, _, window, cx| view.shut_sheet(window, cx))))
                    .child(done),
            )
    }

    fn seal(&mut self, cx: &mut Context<Self>) {
        let Some(Sheet::Seal(sealing)) = &mut self.sheet else { return };
        if sealing.busy {
            return;
        }
        let typed = sealing.name.as_ref().map(|name| name.input.read(cx).value().trim().to_string()).unwrap_or_default();
        let known = sealing.chosen.and_then(|index| sealing.certs.get(index).cloned());
        if known.is_none() && typed.is_empty() {
            return cx.emit(Said::Problem(t("Type your name first").into()));
        }
        sealing.busy = true;
        let ink: Vec<Stroke> = sealing.sign.and_then(|index| self.signs.get(index)).map(|sign| sign.strokes.clone()).unwrap_or_default();
        let (page, area, slot) = (sealing.page, sealing.area, sealing.slot);
        if known.is_none() {
            let name = typed.clone();
            self.shelf.update(cx, |shelf, cx| shelf.set(cx, |saved| saved.signer = name));
        }
        let (bytes, path) = (self.ready_bytes(cx), self.sealed_path());
        let work = cx.background_executor().spawn(async move {
            let bytes = bytes.await?;
            let cert = known.map_or_else(|| cert::create(&typed), Ok)?;
            let now = jiff::ZonedDateTime::now();
            let zone = now.strftime("%:z").to_string().replace(':', "'");
            let lines = vec![t("Digitally signed by").to_string(), cert.name.clone(), format!("{} {}", super::put::today(), now.strftime("%H:%M"))];
            let place =
                Place { page, area, field: slot, name: cert.name.clone(), lines, date: format!("D:{}{zone}'", now.strftime("%Y%m%d%H%M%S")), ink };
            let draft = draft(&bytes, "", &place)?;
            let proof = cert::sign(&cert::find(&cert.thumb)?, draft.parts())?;
            vibeview_core::files::write(&path, &draft.close(&proof)?)?;
            anyhow::Ok(path)
        });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |view, cx| {
                match done {
                    Ok(path) => {
                        view.sheet = None;
                        cx.emit(Said::Open(path, Some(t("Signed and saved as a new file").into())));
                    }
                    Err(error) => {
                        if let Some(Sheet::Seal(sealing)) = &mut view.sheet {
                            sealing.busy = false;
                        }
                        cx.emit(Said::Problem(tf("That did not work: {}", &[&format!("{error:#}")])));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn sealed_path(&self) -> PathBuf {
        let folder = self.path.parent().map(PathBuf::from).unwrap_or_default();
        let name = |count: usize| {
            let more = if count == 0 { String::new() } else { format!(" {}", count + 1) };
            folder.join(format!("{}-{}{more}.pdf", self.title(), t("signed")))
        };
        (0..).map(name).find(|path| !path.exists()).unwrap_or_default()
    }
}
