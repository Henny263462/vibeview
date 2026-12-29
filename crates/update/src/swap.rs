use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use vibeview_lang::t;

const DAY: Duration = Duration::from_secs(24 * 3600);

pub fn beside(exe: &Path, mark: &str) -> PathBuf {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let name = exe.file_name().unwrap_or_default().to_string_lossy();
    exe.with_file_name(format!("{name}.{mark}-{}-{time}", std::process::id()))
}

pub fn swap(exe: &Path, new: &Path) -> Result<()> {
    let old = beside(exe, "old");
    std::fs::rename(exe, &old).context(t("The old version cannot be replaced"))?;
    if let Err(error) = std::fs::rename(new, exe) {
        std::fs::rename(&old, exe).context(t("The old version could not be brought back"))?;
        return Err(error).context(t("The new version cannot be put in place"));
    }
    Ok(())
}

pub fn sweep(exe: &Path) {
    let name = exe.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let (old, new) = (format!("{name}.old-"), format!("{name}.new-"));
    let Some(entries) = exe.parent().and_then(|folder| std::fs::read_dir(folder).ok()) else { return };
    for entry in entries.flatten() {
        let found = entry.file_name().to_string_lossy().into_owned();
        let aged = || entry.metadata().and_then(|data| data.modified()).is_ok_and(|time| time.elapsed().is_ok_and(|age| age > DAY));
        if found.starts_with(&old) || (found.starts_with(&new) && aged()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
