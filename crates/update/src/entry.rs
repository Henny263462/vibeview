use std::path::Path;
use windows_registry::CURRENT_USER;

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{C384B36E-34F8-4F91-B4A3-8E4AA3C60A33}_is1";

pub fn note(exe: &Path, version: &str) {
    let Ok(key) = CURRENT_USER.options().read().write().open(KEY) else { return };
    let Ok(folder) = key.get_string("InstallLocation") else { return };
    let same = std::fs::canonicalize(folder).ok().zip(exe.parent().and_then(|folder| std::fs::canonicalize(folder).ok()));
    if same.is_some_and(|(there, here)| there == here) && key.get_string("DisplayVersion").is_ok_and(|known| known != version) {
        let _ = key.set_string("DisplayVersion", version);
    }
}
