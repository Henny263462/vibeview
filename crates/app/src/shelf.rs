use crate::saved::Saved;
use gpui::{App, AppContext, Context, Entity, Global, Task};
use std::time::Duration;

pub struct Shelf {
    pub saved: Saved,
    storing: Option<Task<()>>,
}

struct Place(Entity<Shelf>);

impl Global for Place {}

pub fn shelf(cx: &App) -> Entity<Shelf> {
    cx.global::<Place>().0.clone()
}

impl Shelf {
    pub fn install(cx: &mut App) {
        let saved = Saved::load();
        vibeview_lang::choose(saved.language.as_deref());
        let entity = cx.new(|_| Self { saved, storing: None });
        cx.set_global(Place(entity));
    }

    pub fn set(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Saved)) {
        change(&mut self.saved);
        self.storing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(600)).await;
            let _ = this.update(cx, |shelf, _| shelf.saved.store());
        }));
        cx.notify();
    }
}
