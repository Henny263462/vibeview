use crate::FILE;
use semver::Version;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel {
    #[default]
    Release,
    Dev,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: Version,
    pub url: String,
    pub hash: String,
    pub size: u64,
    pub page: String,
}

#[derive(Deserialize)]
pub struct Listed {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

impl Channel {
    pub fn of(version: &Version) -> Self {
        if version.pre.is_empty() { Self::Release } else { Self::Dev }
    }

    pub fn path(self) -> &'static str {
        match self {
            Self::Release => "releases/latest",
            Self::Dev => "releases?per_page=30",
        }
    }
}

impl Listed {
    fn offer(self, channel: Channel) -> Option<Offer> {
        let version = Version::parse(self.tag_name.strip_prefix('v')?).ok()?;
        if self.draft || (channel == Channel::Release && (self.prerelease || !version.pre.is_empty())) {
            return None;
        }
        let asset = self.assets.into_iter().find(|asset| asset.name == FILE)?;
        let hash = asset.digest?.strip_prefix("sha256:")?.to_lowercase();
        Some(Offer { version, url: asset.browser_download_url, hash, size: asset.size, page: self.html_url })
    }
}

pub fn best(list: Vec<Listed>, channel: Channel, now: &Version) -> Option<Offer> {
    list.into_iter().filter_map(|listed| listed.offer(channel)).filter(|offer| offer.version > *now).max_by(|a, b| a.version.cmp(&b.version))
}
