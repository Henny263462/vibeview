use super::paper::Paper;
use super::{Leaves, Said, State, View};
use anyhow::{Result, anyhow};
use gpui::{Context, Task};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;
use vibeview_core::doc::{Trouble, open, write};
use vibeview_core::model::Stroke;
use vibeview_lang::{t, tf};

pub type Stamp = Option<(SystemTime, u64)>;

#[derive(Default)]
pub struct File {
    pub paper: Arc<Paper>,
    pub leaves: Leaves,
    pub stamp: Stamp,
    saving: bool,
}

pub fn stamp(path: &Path) -> Stamp {
    let data = std::fs::metadata(path).ok()?;
    Some((data.modified().ok()?, data.len()))
}

impl View {
    pub fn load(&mut self, password: String, cx: &mut Context<Self>) {
        let (path, tried) = (self.path.clone(), !password.is_empty());
        let work = cx.background_executor().spawn(async move {
            let stamp = stamp(&path);
            let data = std::fs::read(&path).map_err(|error| Trouble::Other(error.into()))?;
            open(data, &password).map(|opened| (opened, stamp))
        });
        self.state = State::Loading;
        self.opening = Some(cx.spawn(async move |this, cx| {
            let opened = work.await;
            let _ = this.update(cx, |view, cx| {
                match opened {
                    Ok((opened, stamp)) => {
                        view.file.stamp = stamp;
                        view.take(opened, cx);
                    }
                    Err(Trouble::Password) => view.state = State::Password(tried),
                    Err(Trouble::Other(error)) => view.state = State::Broken(format!("{error:#}")),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn password(&self) -> &str {
        &self.paper.password
    }

    pub fn is_changed(&self) -> bool {
        if !self.is_ready() {
            return false;
        }
        let same = |(now, old): (&Arc<Vec<Arc<Stroke>>>, &Arc<Vec<Arc<Stroke>>>)| Arc::ptr_eq(now, old) || now == old;
        self.is_busy() || !Arc::ptr_eq(&self.paper, &self.file.paper) || !self.strokes.iter().zip(&self.file.leaves).all(same)
    }

    pub(super) fn may_draw(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(reason) = &self.paper.locked {
            cx.emit(Said::Problem(tf("This PDF cannot be changed: {}", &[reason])));
        }
        self.is_ready() && self.paper.locked.is_none()
    }

    pub fn bytes(&self) -> impl FnOnce() -> Result<Vec<u8>> + Send + use<> {
        let (paper, strokes) = (self.paper.clone(), self.strokes.clone());
        move || {
            let pages: Vec<&[_]> = strokes.iter().map(|page| page.as_slice()).collect();
            if paper.locked.is_some() { Ok(paper.base.to_vec()) } else { write(&paper.base, &paper.password, &pages) }
        }
    }

    pub fn ready_bytes(&mut self, cx: &mut Context<Self>) -> Task<Result<Vec<u8>>> {
        self.settle_input(cx);
        let idle = self.idle();
        cx.spawn(async move |this, cx| {
            let _ = idle.await;
            let make = this.read_with(cx, |view, _| view.bytes())?;
            cx.background_executor().spawn(async move { make() }).await
        })
    }

    pub fn save(&mut self, to: Option<PathBuf>, cx: &mut Context<Self>) -> Task<bool> {
        self.settle_input(cx);
        if self.is_busy() {
            let idle = self.idle();
            return cx.spawn(async move |this, cx| {
                let _ = idle.await;
                let Ok(saved) = this.update(cx, |view, cx| view.save(to, cx)) else { return false };
                saved.await
            });
        }
        if !self.is_ready() || self.file.saving || to.is_none() && !self.is_changed() {
            return Task::ready(!self.is_changed());
        }
        let here = to.is_none();
        if here && self.file.stamp.is_some() && stamp(&self.path).is_some_and(|now| Some(now) != self.file.stamp) {
            cx.emit(Said::Problem(t("Another program changed this file. Use “Save as” so that nothing is lost.").into()));
            return Task::ready(false);
        }
        let (paper, strokes, bytes) = (self.paper.clone(), self.strokes.clone(), self.bytes());
        let path = to.unwrap_or_else(|| self.path.clone());
        let target = path.clone();
        let work = cx.background_executor().spawn(async move {
            vibeview_core::files::write(&target, &bytes()?)?;
            stamp(&target).ok_or_else(|| anyhow!(t("The file is gone after saving")))
        });
        self.file.saving = true;
        cx.spawn(async move |this, cx| {
            let done = work.await;
            this.update(cx, |view, cx| {
                view.file.saving = false;
                match done {
                    Ok(stamp) => {
                        view.drop_rescue(cx);
                        view.path = path;
                        (view.file.paper, view.file.leaves, view.file.stamp) = (paper, strokes, Some(stamp));
                        if view.is_changed() {
                            view.save_rescue(cx);
                        }
                        cx.emit(Said::Note(t("Saved").into()));
                        cx.notify();
                        !view.is_changed()
                    }
                    Err(error) => {
                        cx.emit(Said::Problem(tf("Not saved: {}", &[&format!("{error:#}")])));
                        false
                    }
                }
            })
            .unwrap_or(false)
        })
    }

    pub fn save_as(&mut self, cx: &mut Context<Self>) {
        let folder = self.path.parent().unwrap_or(Path::new("")).to_path_buf();
        let name = self.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let asked = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = asked.await else { return };
            let path = if path.extension().is_some() { path } else { path.with_extension("pdf") };
            if let Ok(saved) = this.update(cx, |view, cx| view.save(Some(path), cx)) {
                saved.await;
            }
        })
        .detach();
    }
}
