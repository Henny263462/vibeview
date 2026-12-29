use crate::saved::folder;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use vibeview_core::files::{read_json, write, write_json};

#[derive(Clone, Serialize, Deserialize)]
pub struct Rescue {
    pub path: PathBuf,
    pub time: u64,
    pub size: u64,
}

fn place(path: &Path, ending: &str) -> PathBuf {
    let mut hash = DefaultHasher::new();
    path.to_string_lossy().to_lowercase().hash(&mut hash);
    folder().join("rescue").join(format!("{:016x}.{ending}", hash.finish()))
}

impl Rescue {
    pub fn new(path: &Path, stamp: Option<(SystemTime, u64)>) -> Self {
        let time = stamp.and_then(|stamp| stamp.0.duration_since(UNIX_EPOCH).ok()).map_or(0, |time| time.as_nanos() as u64);
        Self { path: path.into(), time, size: stamp.map_or(0, |stamp| stamp.1) }
    }

    pub fn fits(&self, stamp: Option<(SystemTime, u64)>) -> bool {
        let now = Self::new(&self.path, stamp);
        (now.time, now.size) == (self.time, self.size)
    }

    pub fn store(&self, data: &[u8]) -> Result<()> {
        std::fs::create_dir_all(folder().join("rescue"))?;
        write(&place(&self.path, "pdf"), data)?;
        write_json(&place(&self.path, "json"), self)
    }

    pub fn find(path: &Path) -> Option<(Self, Vec<u8>)> {
        let known: Self = read_json(&place(path, "json")).ok()?;
        Some((known, std::fs::read(place(path, "pdf")).ok()?))
    }

    pub fn apart(&self, data: &[u8], word: &str) -> Result<PathBuf> {
        let name = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let target = folder().join("rescue").join(format!("{name} ({word}).pdf"));
        write(&target, data)?;
        Ok(target)
    }
}

pub fn forget(path: &Path) {
    for ending in ["json", "pdf"] {
        let _ = std::fs::remove_file(place(path, ending));
    }
}

pub fn all() -> Vec<PathBuf> {
    let files = std::fs::read_dir(folder().join("rescue")).into_iter().flatten().flatten().map(|file| file.path());
    files
        .filter(|path| path.extension().is_some_and(|ending| ending == "json"))
        .filter_map(|path| Some(read_json::<Rescue>(&path).ok()?.path))
        .collect()
}
