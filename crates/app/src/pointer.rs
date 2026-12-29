use crate::view::View;
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{App, Bounds, IntoElement, Pixels, Point, Styled, WeakEntity, Window, canvas, point, px};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::RefCell;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Input::Pointer::{
    GetPointerDeviceRects, GetPointerInfo, GetPointerPenInfoHistory, GetPointerType, POINTER_FLAG_CANCELED, POINTER_FLAG_INCONTACT, POINTER_INFO,
    POINTER_PEN_INFO,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, HTCLIENT, PEN_FLAG_BARREL, PEN_FLAG_ERASER, PEN_FLAG_INVERTED, PEN_MASK_PRESSURE, PT_PEN, PT_TOUCH, SetCursor,
    WM_POINTERCAPTURECHANGED, WM_POINTERDOWN, WM_POINTERLEAVE, WM_POINTERUP, WM_POINTERUPDATE, WM_SETCURSOR,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Down,
    Move,
    Up,
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub phase: Phase,
    pub at: Point<Pixels>,
    pub press: f32,
    pub eraser: bool,
    pub barrel: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Finger {
    pub phase: Phase,
    pub id: u32,
    pub at: Point<Pixels>,
}

enum Input {
    Pen(Sample),
    Finger(Finger),
}

pub struct Aim {
    pub view: WeakEntity<View>,
    pub area: Bounds<Pixels>,
    pub scale: f32,
    pub draws: bool,
    pub hides: bool,
}

#[derive(Default)]
struct State {
    send: Option<UnboundedSender<Input>>,
    aim: Option<Aim>,
    shields: Vec<Bounds<Pixels>>,
    down: Option<u32>,
    last: Option<Sample>,
    near: bool,
    fingers: Vec<Finger>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

pub fn install(window: &Window, cx: &App) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::Win32(raw) = handle.as_raw() else { return };
    let handle = window.window_handle();
    let (send, mut heard) = unbounded();
    STATE.with_borrow_mut(|state| state.send = Some(send));
    unsafe { SetWindowSubclass(raw.hwnd.get() as HWND, Some(hook), 1, 0) };
    cx.spawn(async move |cx| {
        while let Some(input) = heard.next().await {
            let view = STATE.with_borrow(|state| state.aim.as_ref().map(|aim| aim.view.clone()));
            let Some(view) = view else { continue };
            let _ = match input {
                Input::Pen(sample) => view.update(cx, |view, cx| view.pen(sample, cx)),
                Input::Finger(finger) => handle.update(cx, |_, window, cx| {
                    let _ = view.update(cx, |view, cx| view.finger(finger, window, cx));
                }),
            };
        }
    })
    .detach();
}

pub fn aim(aim: Aim) {
    STATE.with_borrow_mut(|state| {
        state.aim = Some(aim);
        state.shields.clear();
    });
}

pub fn near() -> bool {
    STATE.with_borrow(|state| state.near)
}

pub fn shield() -> impl IntoElement {
    canvas(|_, _, _| {}, |area, (), _, _| STATE.with_borrow_mut(|state| state.shields.push(area))).absolute().top_0().left_0().size_full()
}

unsafe extern "system" fn hook(hwnd: HWND, message: u32, wide: WPARAM, long: LPARAM, _: usize, _: usize) -> LRESULT {
    match message {
        WM_SETCURSOR if (long & 0xffff) as u32 == HTCLIENT && hides(hwnd) => {
            unsafe { SetCursor(std::ptr::null_mut()) };
            return 1;
        }
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERCAPTURECHANGED | WM_POINTERLEAVE
            if take(hwnd, message, (wide & 0xffff) as u32) =>
        {
            return 0;
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, message, wide, long) }
}

fn hides(hwnd: HWND) -> bool {
    let mut at = POINT { x: 0, y: 0 };
    let known = unsafe { GetCursorPos(&mut at) != 0 && ScreenToClient(hwnd, &mut at) != 0 };
    STATE.with_borrow(|state| {
        let Some(aim) = state.aim.as_ref().filter(|aim| known && (aim.hides || state.near && aim.draws)) else { return false };
        state.is_free(aim, point(px(at.x as f32 / aim.scale), px(at.y as f32 / aim.scale)))
    })
}

impl State {
    fn is_free(&self, aim: &Aim, at: Point<Pixels>) -> bool {
        aim.area.contains(&at) && !self.shields.iter().any(|shield| shield.contains(&at))
    }
}

fn touch(hwnd: HWND, message: u32, id: u32) -> bool {
    STATE.with_borrow_mut(|state| {
        let known = state.fingers.iter().position(|finger| finger.id == id);
        let mut info: POINTER_INFO = unsafe { std::mem::zeroed() };
        let read = unsafe { GetPointerInfo(id, &mut info) } != 0;
        let Some(aim) = &state.aim else { return false };
        let at = if read { Some(place(hwnd, &info, aim.scale)) } else { None };
        let lost = message == WM_POINTERCAPTURECHANGED || info.pointerFlags & POINTER_FLAG_CANCELED != 0;
        let (phase, at) = match (message, known, at) {
            (WM_POINTERDOWN, None, Some(at)) if state.is_free(aim, at) => (Phase::Down, at),
            (WM_POINTERUPDATE, Some(_), Some(at)) if !lost => (Phase::Move, at),
            (WM_POINTERUP | WM_POINTERCAPTURECHANGED | WM_POINTERUPDATE, Some(index), at) => (Phase::Up, at.unwrap_or(state.fingers[index].at)),
            _ => return false,
        };
        let finger = Finger { phase, id, at };
        match known {
            Some(index) if phase == Phase::Up => drop(state.fingers.remove(index)),
            Some(index) => state.fingers[index] = finger,
            None => state.fingers.push(finger),
        }
        if let Some(send) = state.send.as_ref().filter(|_| state.down.is_none() || phase == Phase::Up) {
            let _ = send.unbounded_send(Input::Finger(finger));
        }
        true
    })
}

fn take(hwnd: HWND, message: u32, id: u32) -> bool {
    let mut kind = 0;
    if unsafe { GetPointerType(id, &mut kind) } == 0 {
        return false;
    }
    if kind == PT_TOUCH {
        return touch(hwnd, message, id);
    }
    if kind != PT_PEN {
        return false;
    }
    if message == WM_POINTERLEAVE {
        STATE.with_borrow_mut(|state| state.near = false);
        return false;
    }
    STATE.with_borrow_mut(|state| {
        state.near = true;
        let down = state.down == Some(id);
        if message == WM_POINTERCAPTURECHANGED {
            if down {
                finish(state);
            }
            return down;
        }
        let Some(aim) = &state.aim else { return false };
        let samples = read(hwnd, id, aim.scale, if message == WM_POINTERDOWN { 1 } else { 64 });
        let Some((first, _)) = samples.first().copied() else { return down };
        let inside = aim.draws && state.is_free(aim, first.at);
        if message == WM_POINTERDOWN {
            if inside {
                state.down = Some(id);
                tell(state, Sample { phase: Phase::Down, ..first });
            }
            return inside;
        }
        if !down {
            return false;
        }
        for (sample, touching) in samples {
            if touching {
                tell(state, sample);
            }
        }
        if message == WM_POINTERUP {
            finish(state);
        }
        true
    })
}

fn finish(state: &mut State) {
    state.down = None;
    if let Some(last) = state.last.take() {
        tell(state, Sample { phase: Phase::Up, ..last });
    }
}

fn tell(state: &mut State, sample: Sample) {
    state.last = Some(sample);
    if let Some(send) = &state.send {
        let _ = send.unbounded_send(Input::Pen(sample));
    }
}

fn read(hwnd: HWND, id: u32, scale: f32, most: u32) -> Vec<(Sample, bool)> {
    let mut found: Vec<POINTER_PEN_INFO> = vec![unsafe { std::mem::zeroed() }; most as usize];
    let mut count = most;
    if unsafe { GetPointerPenInfoHistory(id, &mut count, found.as_mut_ptr()) } == 0 {
        return Vec::new();
    }
    found.truncate(count.min(most) as usize);
    found
        .iter()
        .rev()
        .map(|info| {
            let flags = info.pointerInfo.pointerFlags;
            let touching = flags & POINTER_FLAG_INCONTACT != 0 && flags & POINTER_FLAG_CANCELED == 0;
            let press = if info.penMask & PEN_MASK_PRESSURE != 0 { (info.pressure as f32 / 1024.).clamp(0.02, 1.) } else { 0.5 };
            let eraser = info.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0;
            let sample =
                Sample { phase: Phase::Move, at: place(hwnd, &info.pointerInfo, scale), press, eraser, barrel: info.penFlags & PEN_FLAG_BARREL != 0 };
            (sample, touching)
        })
        .collect()
}

fn place(hwnd: HWND, info: &POINTER_INFO, scale: f32) -> Point<Pixels> {
    let mut corner = POINT { x: 0, y: 0 };
    unsafe { ScreenToClient(hwnd, &mut corner) };
    let (mut device, mut screen): (RECT, RECT) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    let known = unsafe { GetPointerDeviceRects(info.sourceDevice, &mut device, &mut screen) } != 0
        && device.right > device.left
        && device.bottom > device.top;
    let raw = info.ptPixelLocation;
    let fine = |at: i32, from: (i32, i32), to: (i32, i32)| to.0 as f32 + (at - from.0) as f32 * (to.1 - to.0) as f32 / (from.1 - from.0) as f32;
    let (mut x, mut y) = (raw.x as f32, raw.y as f32);
    if known {
        let exact = info.ptHimetricLocation;
        let (fx, fy) = (
            fine(exact.x, (device.left, device.right), (screen.left, screen.right)),
            fine(exact.y, (device.top, device.bottom), (screen.top, screen.bottom)),
        );
        if (fx - x).abs() < 2. && (fy - y).abs() < 2. {
            (x, y) = (fx, fy);
        }
    }
    point(px((x + corner.x as f32) / scale), px((y + corner.y as f32) / scale))
}
