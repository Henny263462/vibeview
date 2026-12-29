use super::tabs::control;
use super::widgets::{heading, icon};
use super::window::Main;
use crate::renew::{VERSION, renew};
use crate::shelf::shelf;
use crate::theme::{Colors, FONT, colors};
use gpui::{
    AnyWindowHandle, Bounds, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, SharedString, Subscription, TitlebarOptions, Window,
    WindowBounds, WindowControlArea, WindowOptions, div, prelude::*, px, size,
};
use gpui_component::Root;
use vibeview_lang::t;

const PARTS: &[(&str, &str)] = &[("gear", "General"), ("pdf", "Default app"), ("download", "Updates"), ("info", "About VibeView")];
pub const CLAIM: usize = 1;
pub const UPDATES: usize = 2;

pub struct Ask(pub &'static str);

pub struct Settings {
    pub(super) part: usize,
    pub(super) chosen: bool,
    pub(super) trouble: Option<String>,
    pub(super) focus: FocusHandle,
    _watch: [Subscription; 3],
}

pub struct Desk {
    view: Entity<Settings>,
    window: Option<AnyWindowHandle>,
    _watch: Subscription,
}

impl EventEmitter<Ask> for Settings {}

impl Settings {
    pub fn new(part: usize, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let watch = [
            cx.observe(&renew(cx), |_, _, cx| cx.notify()),
            cx.observe(&shelf(cx), |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, |settings, _, cx| {
                settings.chosen = crate::claim::is_chosen();
                cx.notify();
            }),
        ];
        Self { part, chosen: crate::claim::is_chosen(), trouble: None, focus: cx.focus_handle(), _watch: watch }
    }

    pub(super) fn line(&self, title: impl Into<SharedString>, note: impl Into<SharedString>, c: &Colors, control: impl IntoElement) -> Div {
        let (title, note) = (title.into(), note.into());
        div()
            .py(px(13.))
            .flex()
            .items_center()
            .gap(px(20.))
            .border_b_1()
            .border_color(c.line)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::MEDIUM).child(title))
                    .when(!note.is_empty(), |text| text.child(div().text_size(px(12.5)).line_height(px(18.)).text_color(c.low).child(note))),
            )
            .child(control)
    }

    fn text(&self, lines: &[&str], c: &Colors) -> Div {
        div()
            .pt(px(6.))
            .flex()
            .flex_col()
            .gap(px(11.))
            .text_size(px(13.5))
            .line_height(px(21.))
            .text_color(c.mid)
            .children(lines.iter().map(|line| div().child(line.to_string())))
    }

    fn part(&self, c: &Colors, cx: &mut Context<Self>) -> Div {
        match self.part {
            0 => self.general(c, cx),
            CLAIM => self.claim(c, cx),
            UPDATES => self.updates(c, cx),
            _ => self.text(
                &[
                    &format!("VibeView {VERSION}"),
                    t("Free software under the AGPL 3.0, written entirely in Rust."),
                    t("Fonts: Inter, JetBrains Mono and Caveat (SIL Open Font License). Icons: Lucide (ISC). PDF rendering: hayro."),
                    t("VibeView only asks GitHub for new versions. You can turn that off under Updates. Your files stay on this computer, unless you send one off to be signed."),
                ],
                c,
            ),
        }
    }
}

impl Main {
    pub fn settings(&mut self, part: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(desk) = &self.desk {
            desk.view.update(cx, |view, cx| {
                view.part = part;
                cx.notify();
            });
            if let Some(handle) = desk.window {
                let _ = handle.update(cx, |_, window, _| window.activate_window());
            }
            return;
        }
        let view = cx.new(|cx| Settings::new(part, window, cx));
        let hear = cx.subscribe_in(&view, window, |main, _, ask: &Ask, window, cx| main.run(ask.0, window, cx));
        self.desk = Some(Desk { view: view.clone(), window: None, _watch: hear });
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(900.), px(660.)), cx))),
            window_min_size: Some(size(px(720.), px(420.))),
            titlebar: Some(TitlebarOptions { title: Some(t("Settings").into()), appears_transparent: true, traffic_light_position: None }),
            show: std::env::var_os("VIBEVIEW_DRIVE").is_none(),
            ..Default::default()
        };
        let main = cx.weak_entity();
        let opened = cx.open_window(options, move |window, cx| {
            window.focus(&view.read(cx).focus.clone(), cx);
            window.on_window_should_close(cx, move |_, cx| {
                let _ = main.update(cx, |main, _| main.desk = None);
                true
            });
            cx.new(|cx| Root::new(view, window, cx))
        });
        cx.spawn(async move |this, cx| {
            let opened = opened.await;
            let _ = this.update(cx, |main, cx| match opened {
                Ok(handle) => {
                    if let Some(desk) = &mut main.desk {
                        desk.window = Some(handle.into());
                    }
                }
                Err(error) => {
                    main.desk = None;
                    main.say(format!("{error:#}"), true, cx);
                }
            });
        })
        .detach();
    }

    #[cfg(feature = "drive")]
    pub fn desk_window(&self) -> Option<AnyWindowHandle> {
        self.desk.as_ref()?.window
    }

    pub fn shut_desk(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.desk.take().and_then(|desk| desk.window) {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = colors(cx);
        let hover = c.hover;
        let parts: Vec<_> = PARTS
            .iter()
            .enumerate()
            .map(|(index, (name, label))| {
                let on = index == self.part;
                div()
                    .id(("part", index))
                    .h(px(34.))
                    .px(px(11.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .text_size(px(13.5))
                    .text_color(if on { c.text } else { c.mid })
                    .when(on, |row| row.bg(c.hover))
                    .hover(move |style| style.bg(hover))
                    .child(icon(name, 16., if on { c.accent } else { c.low }))
                    .child(t(label))
                    .on_click(cx.listener(move |settings, _, _, cx| {
                        (settings.part, settings.trouble) = (index, None);
                        cx.notify();
                    }))
            })
            .collect();
        div()
            .size_full()
            .flex()
            .bg(c.bg)
            .text_color(c.text)
            .font_family(FONT)
            .text_size(px(14.))
            .line_height(px(20.))
            .track_focus(&self.focus)
            .child(
                div()
                    .w(px(205.))
                    .h_full()
                    .flex_none()
                    .p(px(12.))
                    .child(
                        div()
                            .h(px(38.))
                            .px(px(11.))
                            .flex()
                            .items_center()
                            .window_control_area(WindowControlArea::Drag)
                            .child(heading(t("Settings"), &c)),
                    )
                    .children(parts),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .bg(c.panel)
                    .border_l_1()
                    .border_color(c.line)
                    .child(
                        div()
                            .h(px(46.))
                            .flex()
                            .flex_none()
                            .child(
                                div()
                                    .flex_1()
                                    .pl(px(26.))
                                    .flex()
                                    .items_center()
                                    .window_control_area(WindowControlArea::Drag)
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(t(PARTS[self.part].1)),
                            )
                            .child(control("min", WindowControlArea::Min, &c))
                            .child(control("x", WindowControlArea::Close, &c)),
                    )
                    .child(div().id(("body", self.part)).flex_1().min_h_0().px(px(26.)).pb(px(20.)).overflow_y_scroll().child(self.part(&c, cx))),
            )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn parts_are_translated() {
        assert!(super::PARTS.iter().all(|(_, name)| vibeview_lang::known(name)));
    }
}
