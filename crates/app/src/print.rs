use crate::press::picture;
#[cfg(feature = "drive")]
use crate::view::View;
use anyhow::{Result, ensure};
use futures::channel::oneshot;
use gpui::Window;
use hayro::RenderCache;
use hayro::hayro_syntax::Pdf;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ops::RangeInclusive;
use std::ptr::null;
use vibeview_core::doc::{dress, plain};
use vibeview_lang::t;
use windows_sys::Win32::Foundation::{GlobalFree, HWND};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteDC, GetDeviceCaps, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, SRCCOPY, StretchDIBits,
    VERTRES,
};
use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, PD_NOSELECTION, PD_PAGENUMS, PD_RETURNDC, PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGW, PrintDlgW,
};

const FINEST: f32 = 300.;

struct Job {
    title: String,
    password: String,
    bytes: Vec<u8>,
}

pub fn owner(window: &Window) -> isize {
    match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(raw)) => raw.hwnd.get(),
        _ => 0,
    }
}

pub fn ask(owner: isize, title: String, password: String, bytes: Vec<u8>, count: usize) -> oneshot::Receiver<Result<bool>> {
    let (job, count) = (Job { title, password, bytes }, count.min(u16::MAX as usize) as u16);
    let (send, done) = oneshot::channel();
    std::thread::spawn(move || send.send(dialog(owner, job, count)));
    done
}

fn dialog(owner: isize, job: Job, count: u16) -> Result<bool> {
    let mut asked: PRINTDLGW = unsafe { std::mem::zeroed() };
    asked.lStructSize = size_of::<PRINTDLGW>() as u32;
    asked.hwndOwner = owner as HWND;
    asked.Flags = PD_RETURNDC | PD_USEDEVMODECOPIESANDCOLLATE | PD_NOSELECTION;
    (asked.nMinPage, asked.nMaxPage, asked.nFromPage, asked.nToPage, asked.nCopies) = (1, count, 1, count, 1);
    if unsafe { PrintDlgW(&mut asked) } == 0 {
        let error = unsafe { CommDlgExtendedError() };
        ensure!(error == 0, "{} ({error:#x})", t("Windows could not show the print dialog"));
        return Ok(false);
    }
    let pages = if asked.Flags & PD_PAGENUMS != 0 { asked.nFromPage.max(1)..=asked.nToPage.min(count) } else { 1..=count };
    let done = put(asked.hDC, job, pages, None);
    unsafe {
        DeleteDC(asked.hDC);
        GlobalFree(asked.hDevMode);
        GlobalFree(asked.hDevNames);
    }
    done.map(|()| true)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[cfg(feature = "drive")]
pub fn to_file(view: &View, printer: &str, path: &str) -> Result<()> {
    use windows_sys::Win32::Graphics::Gdi::CreateDCW;
    let dc = unsafe { CreateDCW(wide("WINSPOOL").as_ptr(), wide(printer).as_ptr(), null(), null()) };
    ensure!(!dc.is_null(), "no printer {printer}");
    let job = Job { title: view.title().to_string(), password: view.password().into(), bytes: view.bytes()()? };
    let done = put(dc, job, 1..=view.pages() as u16, Some(path));
    unsafe { DeleteDC(dc) };
    done
}

fn put(dc: HDC, job: Job, pages: RangeInclusive<u16>, path: Option<&str>) -> Result<()> {
    let bytes = dress(&job.bytes, &job.password)?.unwrap_or(job.bytes);
    let pdf = plain(bytes, &job.password)?;
    let (title, path) = (wide(&job.title), path.map(wide));
    let info = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: title.as_ptr(),
        lpszOutput: path.as_ref().map_or(null(), |path| path.as_ptr()),
        lpszDatatype: null(),
        fwType: 0,
    };
    ensure!(unsafe { StartDocW(dc, &info) } > 0, "{}", t("The printer does not take the document"));
    let cache = RenderCache::new();
    for page in pages {
        if let Err(error) = sheet(dc, &pdf, &cache, page as usize - 1) {
            unsafe { AbortDoc(dc) };
            return Err(error);
        }
    }
    ensure!(unsafe { EndDoc(dc) } > 0, "{}", t("The printer stopped"));
    Ok(())
}

fn turn(data: &[u8], wide: usize, high: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for y in 0..wide {
        for x in 0..high {
            let at = ((high - 1 - x) * wide + y) * 4;
            out.extend_from_slice(&data[at..at + 4]);
        }
    }
    out
}

fn sheet<'a>(dc: HDC, pdf: &'a Pdf, cache: &RenderCache<'a>, page: usize) -> Result<()> {
    let caps = |index: u32| unsafe { GetDeviceCaps(dc, index as i32) } as f32;
    let (across, down, fine) = (caps(HORZRES), caps(VERTRES), [caps(LOGPIXELSX), caps(LOGPIXELSY)]);
    let size = pdf.pages()[page].render_dimensions();
    let turned = (size.0 > size.1) != (across > down) && size.0 != size.1;
    let (wide, high) = if turned { (size.1, size.0) } else { size };
    let shrink = (across / (wide / 72. * fine[0])).min(down / (high / 72. * fine[1])).min(1.);
    let target = [wide / 72. * fine[0] * shrink, high / 72. * fine[1] * shrink];
    let scale = (fine[0].min(FINEST) / 72. * shrink).min(12_000. / size.0.max(size.1));
    let count = [((size.0 * scale).round() as u32).max(1), ((size.1 * scale).round() as u32).max(1)];
    let whole = [count[0] as f64 / size.0 as f64, count[1] as f64 / size.1 as f64];
    let data = picture(pdf, cache, page, whole, (0, 0), (count[0], count[1])).ok_or_else(|| anyhow::anyhow!(t("A page could not be drawn")))?;
    let (data, count) = if turned { (turn(&data, count[0] as usize, count[1] as usize), [count[1], count[0]]) } else { (data, count) };
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: count[0] as i32,
        biHeight: -(count[1] as i32),
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..info.bmiHeader
    };
    let [wide, high] = target.map(|side| side.round() as i32);
    let (left, top) = ((across as i32 - wide) / 2, (down as i32 - high) / 2);
    let done = unsafe {
        StartPage(dc) > 0
            && StretchDIBits(dc, left, top, wide, high, 0, 0, count[0] as i32, count[1] as i32, data.as_ptr().cast(), &info, DIB_RGB_COLORS, SRCCOPY)
                != 0
            && EndPage(dc) > 0
    };
    ensure!(done, "{}", t("The printer stopped"));
    Ok(())
}
