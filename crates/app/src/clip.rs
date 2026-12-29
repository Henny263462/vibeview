use anyhow::{Result, ensure};
use std::path::Path;
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_HDROP;
use windows_sys::Win32::UI::Shell::DROPFILES;

pub fn put_file(path: &Path) -> Result<()> {
    let name: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0, 0]).collect();
    let head = size_of::<DROPFILES>();
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, head + name.len() * 2);
        ensure!(!memory.is_null(), std::io::Error::last_os_error());
        let place = GlobalLock(memory).cast::<u8>();
        let drop = DROPFILES { pFiles: head as u32, fWide: 1, ..std::mem::zeroed() };
        place.cast::<DROPFILES>().write_unaligned(drop);
        std::ptr::copy_nonoverlapping(name.as_ptr().cast::<u8>(), place.add(head), name.len() * 2);
        GlobalUnlock(memory);
        let mut open = false;
        for _ in 0..10 {
            open = OpenClipboard(std::ptr::null_mut()) != 0;
            if open {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let done = open && EmptyClipboard() != 0 && !SetClipboardData(CF_HDROP as u32, memory).is_null();
        let error = std::io::Error::last_os_error();
        if open {
            CloseClipboard();
        }
        if !done {
            GlobalFree(memory);
        }
        ensure!(done, error);
    }
    Ok(())
}
