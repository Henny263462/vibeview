use super::bar::Field;
use super::sheet::Sheet;
use super::{Said, Tool, View};
use crate::post::{CLOUD, Door, Kind, Letter, Person, Sent, Spot, address};
use crate::vault;
use gpui::{Context, SharedString, Window, prelude::*};
use gpui_component::input::InputState;
use vibeview_core::doc::dress;
use vibeview_core::ink::Frame;
use vibeview_lang::{many, t};

#[derive(Clone, Copy, PartialEq)]
pub enum Stage {
    Door,
    People,
    Places,
    Check,
    List,
}

pub struct Line {
    pub name: Field,
    pub email: Field,
    pub signs: bool,
}

pub struct Mark {
    pub person: usize,
    pub kind: Kind,
    pub page: usize,
    pub area: Frame,
}

pub struct Sending {
    pub stage: Stage,
    pub door: Option<Door>,
    pub home: Field,
    pub token: Field,
    pub lines: Vec<Line>,
    pub message: Field,
    pub in_turn: bool,
    pub remind: Option<u32>,
    pub marks: Vec<Mark>,
    pub who: usize,
    pub kind: Kind,
    pub list: Option<Vec<Sent>>,
    pub sure: Option<String>,
    pub busy: bool,
    pub trouble: Option<SharedString>,
}

impl Sending {
    pub fn people(&self, cx: &gpui::App) -> Vec<Person> {
        let person = |line: &Line| Person { name: typed(&line.name, cx), email: typed(&line.email, cx), signs: line.signs };
        self.lines.iter().map(person).collect()
    }
}

fn typed(field: &Field, cx: &gpui::App) -> String {
    field.input.read(cx).value().trim().to_string()
}

impl View {
    fn blank(&self, hint: &'static str, value: String, secret: bool, window: &mut Window, cx: &mut Context<Self>) -> Field {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(value).masked(secret));
        let watch = cx.observe(&input, |_, _, cx| cx.notify());
        Field { input, _watch: watch }
    }

    fn line(&self, window: &mut Window, cx: &mut Context<Self>) -> Line {
        let name = self.blank(t("Name"), String::new(), false, window, cx);
        Line { name, email: self.blank(t("E-mail"), String::new(), false, window, cx), signs: true }
    }

    pub(super) fn begin_send(&mut self, list: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !list && !self.paper.password.is_empty() {
            return cx.emit(Said::Problem(t("PDFs with a password cannot be sent for signing").into()));
        }
        self.choose(Tool::Point, cx);
        let home = self.shelf.read(cx).saved.sign_home.clone();
        let mut sending = match self.send.take() {
            Some(sending) => sending,
            None => Box::new(Sending {
                stage: Stage::People,
                door: vault::token(&home).map(|token| Door { home: home.clone(), token }),
                home: self.blank(CLOUD, if home.is_empty() { CLOUD.into() } else { home }, false, window, cx),
                token: self.blank("api_…", String::new(), true, window, cx),
                lines: vec![self.line(window, cx)],
                message: self.blank(t("Message (optional)"), String::new(), false, window, cx),
                in_turn: false,
                remind: None,
                marks: Vec::new(),
                who: 0,
                kind: Kind::Sign,
                list: None,
                sure: None,
                busy: false,
                trouble: None,
            }),
        };
        sending.stage = match (&sending.door, list) {
            (None, _) => Stage::Door,
            (_, true) => Stage::List,
            _ => Stage::People,
        };
        sending.trouble = None;
        let input = if sending.stage == Stage::Door { &sending.token.input } else { &sending.lines[0].name.input };
        if sending.stage != Stage::List {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        let listing = sending.stage == Stage::List;
        (self.send, self.sheet) = (Some(sending), Some(Sheet::Send));
        if listing {
            self.load_list(cx);
        }
        cx.notify();
    }

    pub(super) fn ask_door<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(Door) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut View, T, &mut Context<View>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(sending) = self.send.as_mut().filter(|sending| !sending.busy) else { return };
        let Some(door) = sending.door.clone() else { return };
        (sending.busy, sending.trouble) = (true, None);
        let work = cx.background_executor().spawn(async move { work(door) });
        cx.spawn(async move |this, cx| {
            let made = work.await;
            let _ = this.update(cx, |view, cx| {
                if let Some(sending) = &mut view.send {
                    sending.busy = false;
                }
                match made {
                    Ok(made) => done(view, made, cx),
                    Err(error) => view.trouble(format!("{error:#}"), cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn trouble(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = text.into();
        match &mut self.send {
            Some(sending) if matches!(self.sheet, Some(Sheet::Send)) => sending.trouble = Some(text),
            _ => cx.emit(Said::Problem(text.to_string())),
        }
        cx.notify();
    }

    pub(super) fn enter_door(&mut self, cx: &mut Context<Self>) {
        let Some(sending) = &mut self.send else { return };
        let (home, token) = (address(&typed(&sending.home, cx)), typed(&sending.token, cx));
        let home = match home {
            Ok(home) if !token.is_empty() => home,
            Ok(_) => return self.trouble(t("Enter your API key"), cx),
            Err(error) => return self.trouble(format!("{error:#}"), cx),
        };
        sending.door = Some(Door { home, token });
        let work = |door: Door| door.list().and_then(|list| vault::keep(&door.home, &door.token).map(|()| (door, list)));
        let done = |view: &mut View, (door, list): (Door, Vec<Sent>), cx: &mut Context<View>| {
            view.shelf.update(cx, |shelf, cx| shelf.set(cx, |saved| saved.sign_home = door.home));
            if let Some(sending) = &mut view.send {
                (sending.stage, sending.list) = (Stage::People, Some(list));
            }
        };
        self.ask_door(work, done, cx);
    }

    pub(super) fn leave_door(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let home = self.shelf.read(cx).saved.sign_home.clone();
        vault::forget(&home);
        self.shelf.update(cx, |shelf, cx| shelf.set(cx, |saved| saved.sign_home.clear()));
        self.send = None;
        self.shut_sheet(window, cx);
        cx.emit(Said::Note(t("Signed out. The API key is gone from this computer.").into()));
    }

    pub(super) fn add_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let line = self.line(window, cx);
        line.name.input.update(cx, |input, cx| input.focus(window, cx));
        if let Some(sending) = &mut self.send {
            sending.lines.push(line);
        }
        cx.notify();
    }

    pub(super) fn drop_line(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(sending) = &mut self.send {
            sending.lines.remove(index);
            sending.marks.retain(|mark| mark.person != index);
            sending.marks.iter_mut().filter(|mark| mark.person > index).for_each(|mark| mark.person -= 1);
        }
        cx.notify();
    }

    pub(super) fn people(&self, cx: &gpui::App) -> Vec<Person> {
        self.send.as_ref().map(|sending| sending.people(cx)).unwrap_or_default()
    }

    pub(super) fn to_places(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let people = self.people(cx);
        if !people.iter().all(Person::is_whole) {
            return self.trouble(t("Every line needs a name and an e-mail address"), cx);
        }
        let Some(who) = people.iter().position(|person| person.signs) else {
            return self.trouble(t("At least one person has to sign"), cx);
        };
        let Some(sending) = &mut self.send else { return };
        sending.marks.retain(|mark| people[mark.person].signs);
        (sending.stage, sending.who, sending.kind, sending.trouble) = (Stage::Places, who, Kind::Sign, None);
        self.shut_sheet(window, cx);
        self.choose(Tool::Spot, cx);
    }

    pub(super) fn add_mark(&mut self, page: usize, area: Option<Frame>, spot: [f32; 2], cx: &mut Context<Self>) {
        let (wide, high) = self.size_of(page);
        let Some(sending) = &mut self.send else { return };
        let [across, down] = if sending.kind == Kind::Sign { [170., 52.] } else { [120., 22.] };
        let area = area.unwrap_or_else(|| {
            let (left, top) = ((spot[0] - across / 2.).min(wide - across).max(0.), (spot[1] - down / 2.).min(high - down).max(0.));
            Frame::new(left, top, across.min(wide), down.min(high))
        });
        sending.marks.push(Mark { person: sending.who, kind: sending.kind, page, area });
        cx.notify();
    }

    pub(super) fn without_place(&self, cx: &gpui::App) -> Option<String> {
        let marks = &self.send.as_ref()?.marks;
        let signed = |index: usize| marks.iter().any(|mark| mark.person == index && mark.kind == Kind::Sign);
        self.people(cx).into_iter().enumerate().find(|(index, person)| person.signs && !signed(*index)).map(|(_, person)| person.name)
    }

    pub(super) fn to_stage(&mut self, stage: Stage, cx: &mut Context<Self>) {
        self.choose(Tool::Point, cx);
        if let Some(sending) = &mut self.send {
            (sending.stage, sending.trouble) = (stage, None);
            self.sheet = Some(Sheet::Send);
        }
    }

    pub(super) fn send_off(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (people, title, sizes) = (self.people(cx), self.title().to_string(), self.paper.sizes.clone());
        let Some(sending) = self.send.as_ref().filter(|sending| !sending.busy) else { return };
        let spots = sending.marks.iter().filter(|mark| mark.page < sizes.len()).map(|mark| {
            let ((wide, high), area) = (sizes[mark.page], mark.area);
            let part = [area.left / wide, area.top / high, area.wide() / wide, area.high() / high].map(|part| part * 100.);
            Spot { person: mark.person, kind: mark.kind, page: mark.page, part }
        });
        let count = people.iter().filter(|person| person.signs).count();
        let (spots, message) = (spots.collect(), typed(&sending.message, cx));
        let letter = Letter { title, people, spots, in_turn: sending.in_turn, remind: sending.remind, message };
        let bytes = self.ready_bytes(cx);
        let work = move |door: Door| {
            let bytes = futures::executor::block_on(bytes)?;
            door.send(&letter, &dress(&bytes, "")?.unwrap_or(bytes))
        };
        let focus = self.focus.clone();
        window.focus(&focus, cx);
        let done = move |view: &mut View, (), cx: &mut Context<View>| {
            if let Some(sending) = &mut view.send {
                sending.marks.clear();
                (sending.stage, sending.list) = (Stage::List, None);
            }
            cx.emit(Said::Note(many(count, "Sent. One person gets an e-mail with the link.", "Sent. {} people get an e-mail with the link.").into()));
            view.load_list(cx);
        };
        self.ask_door(work, done, cx);
    }
}
