use anyhow::{Context, Result};
use std::path::Path;
use windows_registry::CURRENT_USER;
use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const KIND: &str = "VibeView.pdf";
const CHOICE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf\UserChoice";
const PAGE: &str = "ms-settings:defaultapps?registeredAppUser=VibeView";

pub fn is_chosen() -> bool {
    CURRENT_USER.open(CHOICE).and_then(|key| key.get_string("ProgId")).is_ok_and(|kind| kind == KIND)
}

fn put(path: &str, name: &str, value: &str) -> Result<()> {
    CURRENT_USER.create(path).and_then(|key| key.set_string(name, value)).with_context(|| path.to_string())
}

pub fn register(exe: &Path) -> Result<()> {
    let exe = exe.display();
    let kind = format!(r"Software\Classes\{KIND}");
    let abilities = r"Software\VibeView\Capabilities";
    put(&kind, "", "PDF")?;
    put(&format!(r"{kind}\DefaultIcon"), "", &format!("{exe},-2"))?;
    put(&format!(r"{kind}\Application"), "ApplicationName", "VibeView")?;
    put(&format!(r"{kind}\Application"), "ApplicationIcon", &format!("{exe},-1"))?;
    put(&format!(r"{kind}\shell\open\command"), "", &format!("\"{exe}\" \"%1\""))?;
    put(r"Software\Classes\.pdf\OpenWithProgids", KIND, "")?;
    put(abilities, "ApplicationName", "VibeView")?;
    put(abilities, "ApplicationDescription", "VibeView")?;
    put(abilities, "ApplicationIcon", &format!("{exe},-1"))?;
    put(&format!(r"{abilities}\FileAssociations"), ".pdf", KIND)?;
    put(r"Software\RegisteredApplications", "VibeView", abilities)?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
    Ok(())
}

pub fn ask() -> Result<()> {
    register(&std::env::current_exe()?)?;
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, page) = (wide("open"), wide(PAGE));
    let null = std::ptr::null();
    let done = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), page.as_ptr(), null, null, SW_SHOWNORMAL) };
    anyhow::ensure!(done as usize > 32, "{PAGE}");
    Ok(())
}
