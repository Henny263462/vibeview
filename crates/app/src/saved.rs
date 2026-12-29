use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use vibeview_core::model::Nib;
use vibeview_update::Channel;

const RECENT: usize = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Look {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quill {
    pub nib: Nib,
    pub color: String,
    pub width: f32,
}

impl Default for Quill {
    fn default() -> Self {
        Self { nib: Nib::Pen, color: "#17181b".into(), width: 1.8 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub path: PathBuf,
    #[serde(default)]
    pub page: usize,
    #[serde(default)]
    pub down: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub look: Look,
    pub language: Option<String>,
    pub quills: Vec<Quill>,
    pub quill: usize,
    pub rub_parts: bool,
    pub finger: bool,
    pub side: bool,
    pub side_width: f32,
    pub chapters: bool,
    pub recent: Vec<Recent>,
    pub place: Option<[f32; 4]>,
    pub full: bool,
    pub updates: bool,
    pub channel: Option<Channel>,
    pub draws: bool,
    pub night: bool,
    pub text_size: f32,
    pub text_hand: bool,
    pub text_color: String,
    pub signer: String,
    pub sign_home: String,
}

impl Default for Saved {
    fn default() -> Self {
        let quill = |nib, color: &str, width| Quill { nib, color: color.into(), width };
        Self {
            look: Look::System,
            language: None,
            quills: vec![Quill::default(), quill(Nib::Pen, "#d9501c", 1.8), quill(Nib::Pen, "#2f7de1", 1.8), quill(Nib::Marker, "#ffd14a", 13.)],
            quill: 0,
            rub_parts: false,
            finger: false,
            side: true,
            side_width: 212.,
            chapters: false,
            recent: Vec::new(),
            place: None,
            full: false,
            updates: true,
            channel: None,
            draws: false,
            night: false,
            text_size: 12.,
            text_hand: false,
            text_color: "#17181b".into(),
            signer: String::new(),
            sign_home: String::new(),
        }
    }
}

pub fn folder() -> PathBuf {
    match std::env::var_os("VIBEVIEW_HOME") {
        Some(folder) => folder.into(),
        None => dirs::data_local_dir().unwrap_or_default().join("VibeView"),
    }
}

impl Saved {
    pub fn load() -> Self {
        let mut saved: Self = vibeview_core::files::read_json(&folder().join("settings.json")).unwrap_or_default();
        if saved.quills.is_empty() {
            saved.quills = Self::default().quills;
        }
        saved.quill = saved.quill.min(saved.quills.len() - 1);
        saved
    }

    pub fn store(&self) {
        if let Err(error) = vibeview_core::files::write_json(&folder().join("settings.json"), self) {
            eprintln!("{error:#}");
        }
    }

    pub fn used(&mut self, path: &Path, page: usize, down: f32) {
        self.recent.retain(|other| other.path != path);
        self.recent.insert(0, Recent { path: path.into(), page, down });
        self.recent.truncate(RECENT);
    }
}
