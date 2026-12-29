use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW, GetWindowThreadProcessId, HWND_MESSAGE, RegisterClassW,
    SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA, WNDCLASSW,
};

const MARK: usize = 0x5662_5677;
const TRIES: usize = 40;
const PATIENCE: u32 = 5000;

struct Door {
    window: HWND,
    lock: HANDLE,
    send: UnboundedSender<Vec<PathBuf>>,
}

thread_local! {
    static DOOR: RefCell<Option<Door>> = const { RefCell::new(None) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn name() -> String {
    let mut hasher = DefaultHasher::new();
    crate::saved::folder().hash(&mut hasher);
    format!("VibeView-{:016x}", hasher.finish())
}

fn pass(window: HWND, paths: &[PathBuf]) -> bool {
    let text: Vec<u16> = paths.iter().map(|path| path.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\n").encode_utf16().collect();
    let data = COPYDATASTRUCT { dwData: MARK, cbData: (text.len() * 2) as u32, lpData: text.as_ptr() as *mut _ };
    let (mut process, mut heard) = (0, 0);
    unsafe {
        GetWindowThreadProcessId(window, &mut process);
        AllowSetForegroundWindow(process);
        SendMessageTimeoutW(window, WM_COPYDATA, 0, &data as *const _ as LPARAM, SMTO_ABORTIFHUNG, PATIENCE, &mut heard) != 0 && heard == 1
    }
}

pub fn enter(paths: &[PathBuf]) -> Option<UnboundedReceiver<Vec<PathBuf>>> {
    let name = wide(&name());
    let mut lock: HANDLE = null_mut();
    for _ in 0..TRIES {
        lock = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if lock.is_null() || unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            break;
        }
        let window = unsafe { FindWindowExW(HWND_MESSAGE, null_mut(), name.as_ptr(), null()) };
        if !window.is_null() && pass(window, paths) {
            return None;
        }
        unsafe { CloseHandle(lock) };
        lock = null_mut();
        std::thread::sleep(Duration::from_millis(100));
    }
    let (send, heard) = unbounded();
    let window = unsafe {
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW { lpfnWndProc: Some(answer), hInstance: module, lpszClassName: name.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&class);
        CreateWindowExW(0, name.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), module, null())
    };
    DOOR.set(Some(Door { window, lock, send }));
    Some(heard)
}

pub fn shut() {
    if let Some(door) = DOOR.take() {
        unsafe {
            DestroyWindow(door.window);
            CloseHandle(door.lock);
        }
    }
}

unsafe extern "system" fn answer(window: HWND, message: u32, from: WPARAM, long: LPARAM) -> LRESULT {
    if message != WM_COPYDATA {
        return unsafe { DefWindowProcW(window, message, from, long) };
    }
    let data = unsafe { &*(long as *const COPYDATASTRUCT) };
    if data.dwData != MARK {
        return 0;
    }
    let text = match data.cbData {
        0 => String::new(),
        size => String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(data.lpData as *const u16, size as usize / 2) }),
    };
    let paths = text.split('\n').filter(|path| !path.is_empty()).map(PathBuf::from).collect();
    DOOR.with_borrow(|door| door.as_ref().is_some_and(|door| door.send.unbounded_send(paths).is_ok())) as LRESULT
}
