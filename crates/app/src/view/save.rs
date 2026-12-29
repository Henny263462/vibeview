use super::paper::Paper;
use super::show::Kept;
use super::{Said, View};
use crate::rescue::{self, Rescue};
use gpui::{Context, Task};
use std::time::Duration;
use vibeview_core::doc::open;
use vibeview_lang::t;

const PAUSE: Duration = Duration::from_secs(4);
const LARGE: usize = 60 << 20;

impl View {
    pub(super) fn save_rescue(&mut self, cx: &mut Context<Self>) {
        let pause = if self.paper.base.len() > LARGE { PAUSE * 5 } else { PAUSE };
        self.rescuing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(pause).await;
            let Ok(Some((rescue, bytes))) = this.update(cx, |view, _| {
                if !view.is_changed() {
                    rescue::forget(&view.path);
                    return None;
                }
                Some((Rescue::new(&view.path, view.file.stamp), view.bytes()))
            }) else {
                return;
            };
            let stored = cx.background_executor().spawn(async move { rescue.store(&bytes()?) }).await;
            if let Err(error) = stored {
                eprintln!("{error:#}");
            }
        }));
    }

    pub fn drop_rescue(&mut self, _: &mut Context<Self>) {
        self.rescuing = None;
        rescue::forget(&self.path);
    }

    pub(super) fn find_rescue(&mut self, cx: &mut Context<Self>) {
        let (path, password, stamp) = (self.path.clone(), self.paper.password.clone(), self.file.stamp);
        let found = cx.background_executor().spawn(async move {
            let (rescue, data) = Rescue::find(&path)?;
            if !rescue.fits(stamp) {
                let apart = rescue.apart(&data, t("recovered")).ok()?;
                rescue::forget(&path);
                return Some(Err(apart));
            }
            open(data, &password).ok().map(Ok)
        });
        let task: Task<()> = cx.spawn(async move |this, cx| {
            let Some(found) = found.await else { return };
            let _ = this.update(cx, |view, cx| match found {
                Ok(opened) => {
                    let (paper, leaves) = Paper::of(opened);
                    let like = paper.sizes == view.paper.sizes;
                    let kept: Vec<Kept> = (0..paper.sizes.len()).map(|page| if like { Kept::Stale(page) } else { Kept::New }).collect();
                    view.wear_anew(paper, leaves, &kept, cx);
                    cx.emit(Said::Note(t("Your unsaved changes are back").into()));
                }
                Err(apart) => cx.emit(Said::Open(apart, Some(t("The file has changed since. Your unsaved version is open next to it.").into()))),
            });
        });
        self.rescuing = Some(task);
    }
}
