use super::leave::Goal;
use super::window::Main;
use crate::renew::renew;
use crate::saved::Look;
use crate::shelf::shelf;
use crate::theme::{self, colors};
use gpui::{Context, PathPromptOptions, Window};
use vibeview_lang::{t, tf};

impl Main {
    pub fn run(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.tabs.len();
        match id {
            "app.open" => self.ask_files(window, cx),
            "app.side" => shelf(cx).update(cx, |shelf, cx| shelf.set(cx, |saved| saved.side = !saved.side)),
            "app.look" => {
                let look = if colors(cx).dark { Look::Light } else { Look::Dark };
                shelf(cx).update(cx, |shelf, cx| shelf.set(cx, |saved| saved.look = look));
                theme::apply(window, cx);
            }
            "app.full" => window.toggle_fullscreen(),
            "app.settings" => self.settings(0, window, cx),
            "app.update" => self.show_updates(window, cx),
            "app.restart" => self.leave(Goal::Restart, window, cx),
            "tab.close" => {
                if let Some(index) = self.active {
                    self.leave(Goal::Close(index), window, cx);
                }
            }
            "tab.back" => {
                if let Some(path) = self.shut.pop() {
                    self.open(vec![path], window, cx);
                }
            }
            "tab.next" if count > 1 => self.show(self.active.map(|index| (index + 1) % count), window, cx),
            "tab.last" if count > 1 => self.show(self.active.map(|index| (index + count - 1) % count), window, cx),
            "tool.finger" => shelf(cx).update(cx, |shelf, cx| shelf.set(cx, |saved| saved.finger = !saved.finger)),
            "send.start" => self.say("…", false, cx),
            "file.print" => self.print(window, cx),
            "file.reveal" => {
                if let Some(view) = self.view() {
                    cx.reveal_path(&view.read(cx).path.clone());
                }
            }
            _ => {
                if let Some(view) = self.view() {
                    view.update(cx, |view, cx| view.run(id, window, cx));
                }
            }
        }
        cx.notify();
    }

    pub(super) fn ask_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some(t("Open").into()) };
        let asked = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            let _ = this.update_in(cx, |main, window, cx| main.open(paths, window, cx));
        })
        .detach();
    }

    fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view().filter(|view| view.read(cx).is_ready()) else { return };
        let owner = crate::print::owner(window);
        let (bytes, title) = view.update(cx, |view, cx| (view.ready_bytes(cx), view.title()));
        let (password, count) = (view.read(cx).password().to_string(), view.read(cx).pages());
        cx.spawn(async move |this, cx| {
            let done = match bytes.await {
                Ok(bytes) => crate::print::ask(owner, title.to_string(), password, bytes, count).await,
                Err(error) => Ok(Err(error)),
            };
            let Ok(done) = done else { return };
            let _ = this.update(cx, |main, cx| match done {
                Ok(true) => main.say(t("Sent to the printer"), false, cx),
                Ok(false) => {}
                Err(error) => main.say(tf("Printing failed: {}", &[&format!("{error:#}")]), true, cx),
            });
        })
        .detach();
    }

    pub(super) fn restart(&mut self, cx: &mut Context<Self>) {
        crate::door::shut();
        let paths: Vec<_> = self.tabs.iter().map(|tab| tab.view.clone()).chain(self.view()).map(|view| view.read(cx).path.clone()).collect();
        match renew(cx).read(cx).start(&paths) {
            Ok(()) => cx.quit(),
            Err(error) => self.say(tf("VibeView could not restart: {}", &[&error]), true, cx),
        }
    }
}
