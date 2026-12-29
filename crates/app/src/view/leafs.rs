use super::paper::Paper;
use super::show::Kept;
use super::{Leaves, Said, View};
use anyhow::{Result, anyhow};
use gpui::{Context, PathPromptOptions, Task, Window};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use vibeview_core::doc::{From, Slot, Trouble, arrange, open};
use vibeview_core::ink::turn;
use vibeview_lang::{many, t, tf};

type Other = Option<Arc<Vec<u8>>>;

fn pages(page: usize) -> Slot {
    Slot { from: From::Own(page), turn: 0 }
}

impl View {
    fn targets(&self) -> BTreeSet<usize> {
        if self.leafs.is_empty() { BTreeSet::from([self.page()]) } else { self.leafs.clone() }
    }

    pub fn pick_leaf(&mut self, page: usize, add: bool, range: bool, cx: &mut Context<Self>) {
        let last = self.leafs.last().copied().unwrap_or(self.page());
        if range {
            self.leafs.extend(page.min(last)..=page.max(last));
        } else if add {
            if self.leafs.is_empty() && page != self.page() {
                self.leafs.insert(self.page());
            }
            if !self.leafs.remove(&page) {
                self.leafs.insert(page);
            }
        } else {
            self.leafs = BTreeSet::from([page]);
        }
        cx.notify();
    }

    pub fn leaf_name(&self) -> String {
        many(self.leafs.len(), "One page selected", "{} pages selected")
    }

    pub(super) fn leaf_run(&mut self, id: &str, _: &mut Window, cx: &mut Context<Self>) {
        let targets = self.targets();
        match id {
            "page.show" => {
                self.leafs = targets;
                self.shelf.update(cx, |shelf, cx| shelf.set(cx, |saved| (saved.side, saved.chapters) = (true, false)));
                cx.emit(Said::Turned);
            }
            "page.extract" => self.extract(targets, cx),
            "page.note" => self.share(targets, cx),
            _ if !self.may_draw(cx) => {}
            "page.left" | "page.right" => {
                let by = if id == "page.right" { 1 } else { 3 };
                let slots = (0..self.pages()).map(|page| Slot { turn: if targets.contains(&page) { by } else { 0 }, ..pages(page) }).collect();
                self.rearrange(slots, None, targets, cx);
            }
            "page.delete" if targets.len() >= self.pages() => cx.emit(Said::Problem(t("A PDF needs at least one page").into())),
            "page.delete" => {
                let slots = (0..self.pages()).filter(|page| !targets.contains(page)).map(pages).collect();
                self.rearrange(slots, None, BTreeSet::new(), cx);
            }
            "page.blank" => {
                let at = targets.last().copied().unwrap_or(0) + 1;
                let size = self.size_of(at - 1);
                let mut slots: Vec<Slot> = (0..self.pages()).map(pages).collect();
                slots.insert(at, Slot { from: From::Blank(size.0, size.1), turn: 0 });
                self.rearrange(slots, None, BTreeSet::from([at]), cx);
            }
            "page.insert" => self.ask_insert(targets.last().copied().unwrap_or(0) + 1, cx),
            _ => {}
        }
        cx.notify();
    }

    pub fn move_leafs(&mut self, page: usize, gap: usize, cx: &mut Context<Self>) {
        let moving = if self.leafs.contains(&page) { self.leafs.clone() } else { BTreeSet::from([page]) };
        let front = (0..gap).filter(|page| !moving.contains(page));
        let back = (gap..self.pages()).filter(|page| !moving.contains(page));
        let order: Vec<usize> = front.chain(moving.iter().copied()).chain(back).collect();
        if order.iter().enumerate().all(|(index, page)| index == *page) || !self.may_draw(cx) {
            return;
        }
        let after = order.iter().enumerate().filter(|(_, page)| moving.contains(page)).map(|(index, _)| index).collect();
        let after = if self.leafs.is_empty() { BTreeSet::new() } else { after };
        self.rearrange(order.into_iter().map(pages).collect(), None, after, cx);
    }

    fn rearrange(&mut self, slots: Vec<Slot>, other: Other, after: BTreeSet<usize>, cx: &mut Context<Self>) {
        if self.is_busy() {
            return;
        }
        self.settle_input(cx);
        let order = slots.clone();
        let make = move |paper: &Paper| arrange(&paper.base, &paper.password, &slots, other.as_ref().map(|data| data.as_slice()));
        let done = move |view: &mut Self, paper: Arc<Paper>, fresh: Leaves, cx: &mut Context<Self>| {
            let one = |(index, slot): (usize, &Slot)| match slot.from {
                From::Own(page) if slot.turn == 0 => (view.strokes[page].clone(), Kept::Same(page)),
                From::Own(page) => {
                    let size = view.size_of(page);
                    (Arc::new(view.strokes[page].iter().map(|stroke| Arc::new(turn(stroke, size, slot.turn))).collect()), Kept::New)
                }
                _ => (fresh.get(index).cloned().unwrap_or_default(), Kept::New),
            };
            let (leaves, kept): (Leaves, Vec<Kept>) = order.iter().enumerate().map(one).unzip();
            view.wear_anew(paper, leaves, &kept, cx);
            if let Some(page) = after.first().copied().filter(|page| !view.seen().contains(page)) {
                view.go_to(page, None, cx);
            }
            view.leafs = after;
        };
        self.rework(make, done, cx);
    }

    fn ask_insert(&mut self, at: usize, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(t("Insert").into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |view, cx| view.insert_file(path, at, cx));
        })
        .detach();
    }

    pub fn insert_file(&mut self, path: PathBuf, at: usize, cx: &mut Context<Self>) {
        let read = cx.background_executor().spawn(async move {
            let data = std::fs::read(&path)?;
            let opened = open(data.clone(), "").map_err(|trouble| match trouble {
                Trouble::Password => anyhow!(t("The PDF to insert is protected with a password")),
                Trouble::Other(error) => error,
            })?;
            anyhow::Ok((Arc::new(data), opened.sizes.len()))
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |view, cx| match read {
                Ok((data, count)) => {
                    let mut slots: Vec<Slot> = (0..view.pages()).map(pages).collect();
                    let at = at.min(slots.len());
                    slots.splice(at..at, (0..count).map(|page| Slot { from: From::Other(page), turn: 0 }));
                    view.rearrange(slots, Some(data), (at..at + count).collect(), cx);
                }
                Err(error) => cx.emit(Said::Problem(tf("That did not work: {}", &[&format!("{error:#}")]))),
            });
        })
        .detach();
    }

    fn taken(&mut self, targets: &BTreeSet<usize>, cx: &mut Context<Self>) -> Task<Result<Vec<u8>>> {
        let slots: Vec<Slot> = targets.iter().copied().map(pages).collect();
        let (whole, password) = (self.ready_bytes(cx), self.paper.password.clone());
        let all = slots.len() == self.pages();
        cx.background_executor().spawn(async move {
            let whole = whole.await?;
            if all { Ok(whole) } else { arrange(&whole, &password, &slots, None) }
        })
    }

    fn part_name(&self, targets: &BTreeSet<usize>) -> String {
        let (first, last) = (targets.first().map_or(1, |page| page + 1), targets.last().map_or(1, |page| page + 1));
        let spot = if first == last { tf("page {}", &[&first]) } else { tf("pages {}-{}", &[&first, &last]) };
        format!("{} ({spot}).pdf", self.title())
    }

    fn extract(&mut self, targets: BTreeSet<usize>, cx: &mut Context<Self>) {
        let folder = self.path.parent().unwrap_or(Path::new("")).to_path_buf();
        let asked = cx.prompt_for_new_path(&folder, Some(&self.part_name(&targets)));
        let data = self.taken(&targets, cx);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = asked.await else { return };
            let path = if path.extension().is_some() { path } else { path.with_extension("pdf") };
            let done = data.await.and_then(|data| vibeview_core::files::write(&path, &data));
            let _ = this.update(cx, |_, cx| match done {
                Ok(()) => cx.emit(Said::Open(path, None)),
                Err(error) => cx.emit(Said::Problem(tf("Not saved: {}", &[&format!("{error:#}")]))),
            });
        })
        .detach();
    }

    fn share(&mut self, targets: BTreeSet<usize>, cx: &mut Context<Self>) {
        let path = crate::saved::folder().join("shared").join(self.part_name(&targets));
        let data = self.taken(&targets, cx);
        cx.spawn(async move |this, cx| {
            let done = data.await.and_then(|data| {
                let folder = path.parent().unwrap_or(Path::new(""));
                let _ = std::fs::remove_dir_all(folder);
                std::fs::create_dir_all(folder)?;
                vibeview_core::files::write(&path, &data)?;
                crate::clip::put_file(&path)
            });
            let _ = this.update(cx, |_, cx| match done {
                Ok(()) => cx.emit(Said::Note(t("Copied. Press Ctrl V in VibeNote to paste the pages.").into())),
                Err(error) => cx.emit(Said::Problem(tf("That did not work: {}", &[&format!("{error:#}")]))),
            });
        })
        .detach();
    }
}
