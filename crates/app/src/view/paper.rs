use super::show::Kept;
use super::{Leaves, Said, View, lay};
use crate::press::Press;
use anyhow::{Result, anyhow};
use futures::StreamExt;
use futures::channel::{mpsc::unbounded, oneshot};
use gpui::{Context, Task};
use hayro::hayro_syntax::Pdf;
use std::collections::VecDeque;
use std::sync::Arc;
use vibeview_core::doc::{Chapter, Field, Link, Opened, Seal, Trouble, open};
use vibeview_lang::{t, tf};

#[derive(Default)]
pub struct Paper {
    pub pdf: Option<Arc<Pdf>>,
    pub base: Arc<Vec<u8>>,
    pub password: String,
    pub sizes: Vec<(f32, f32)>,
    pub chapters: Vec<Chapter>,
    pub links: Vec<Vec<Link>>,
    pub fields: Vec<Vec<Field>>,
    pub seals: Vec<Seal>,
    pub locked: Option<String>,
}

#[derive(Debug)]
pub struct Quiet(pub String);

impl std::fmt::Display for Quiet {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.0)
    }
}

impl std::error::Error for Quiet {}

type Make = Box<dyn FnOnce(&Paper) -> Result<Vec<u8>> + Send>;
type Done = Box<dyn FnOnce(&mut View, Arc<Paper>, Leaves, &mut Context<View>)>;

#[derive(Default)]
pub struct Work {
    waiting: VecDeque<(Make, Done)>,
    now: Option<Task<()>>,
    calls: Vec<oneshot::Sender<()>>,
}

impl Paper {
    pub fn of(opened: Opened) -> (Arc<Self>, Leaves) {
        let Opened { pdf, base, password, sizes, strokes, chapters, links, fields, seals, locked } = opened;
        let leaves = strokes.into_iter().map(|page| Arc::new(page.into_iter().map(Arc::new).collect())).collect();
        (Arc::new(Self { pdf: Some(pdf), base, password, sizes, chapters, links, fields, seals, locked }), leaves)
    }
}

impl View {
    pub(super) fn is_busy(&self) -> bool {
        self.work.now.is_some()
    }

    pub(super) fn idle(&mut self) -> oneshot::Receiver<()> {
        let (send, done) = oneshot::channel();
        if self.is_busy() {
            self.work.calls.push(send);
        }
        done
    }

    pub(super) fn rework(
        &mut self,
        make: impl FnOnce(&Paper) -> Result<Vec<u8>> + Send + 'static,
        done: impl FnOnce(&mut View, Arc<Paper>, Leaves, &mut Context<View>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.work.waiting.push_back((Box::new(make), Box::new(done)));
        if !self.is_busy() {
            self.next_work(cx);
        }
    }

    fn next_work(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some((make, done)) = self.work.waiting.pop_front() else {
            (self.work.now, self.busy, self.stop) = (None, None, None);
            return self.work.calls.clear();
        };
        let paper = self.paper.clone();
        let made = cx.background_executor().spawn(async move {
            let data = make(&paper)?;
            open(data, &paper.password).map_err(|trouble| match trouble {
                Trouble::Password => anyhow!(t("That password is wrong.")),
                Trouble::Other(error) => error,
            })
        });
        self.work.now = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |view, cx| {
                match made {
                    Ok(opened) => {
                        let (paper, leaves) = Paper::of(opened);
                        done(view, paper, leaves, cx);
                    }
                    Err(error) => {
                        view.work.waiting.clear();
                        cx.emit(match error.downcast::<Quiet>() {
                            Ok(note) => Said::Note(note.0),
                            Err(error) => Said::Problem(tf("That did not work: {}", &[&format!("{error:#}")])),
                        });
                    }
                }
                view.next_work(cx);
            });
        }));
    }

    pub(super) fn hire(&mut self, cx: &mut Context<Self>) {
        let Some(pdf) = self.paper.pdf.clone() else { return };
        let (send, mut heard) = unbounded();
        let press = Press::new(pdf, self.night, send);
        let ear = cx.spawn(async move |this, cx| {
            while let Some(made) = heard.next().await {
                if this.update(cx, |view, cx| view.made(made, cx)).is_err() {
                    return;
                }
            }
        });
        self.press = Some((press, ear));
    }

    pub(super) fn wear(&mut self, paper: Arc<Paper>, kept: &[Kept], cx: &mut Context<Self>) {
        let (page, down) = self.whereabouts();
        let same = kept.len() == self.pages() && kept.iter().enumerate().all(|(index, kept)| kept.old() == Some(index));
        self.paper = paper;
        self.lay = lay::Lay::new(self.paper.sizes.clone());
        self.hire(cx);
        let mut texts = std::mem::take(&mut self.texts);
        for (index, kept) in kept.iter().enumerate() {
            if let Kept::Same(old) = kept
                && let Some(text) = texts.remove(old)
            {
                self.texts.insert(index, text);
            }
        }
        self.shown.renew(kept);
        self.chosen = None;
        if !same {
            (self.drag, self.filling, self.typing) = (None, None, None);
            self.trail.clear();
            self.picked.clear();
            self.leafs.clear();
            self.veils.clear();
            self.settle();
            let page = kept.iter().position(|kept| kept.old() == Some(page));
            let (page, down) = page.map_or((self.page().min(self.pages() - 1), None), |page| (page, Some(down)));
            self.at[1] = self.lay.corner(page)[1] + down.unwrap_or(0.);
            cx.emit(Said::Turned);
        }
        self.find_again(cx);
        self.check_seals(cx);
        self.hold();
        cx.notify();
    }

    pub(super) fn wear_anew(&mut self, paper: Arc<Paper>, leaves: Leaves, kept: &[Kept], cx: &mut Context<Self>) {
        self.keep_past();
        self.strokes = leaves;
        self.wear(paper, kept, cx);
        self.save_rescue(cx);
    }
}
