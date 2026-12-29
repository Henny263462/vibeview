use crate::pick::{Channel, Listed, Offer, best};
use anyhow::{Context, Result, bail, ensure};
use semver::Version;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use vibeview_lang::t;

const CHUNK: usize = 1 << 17;

#[derive(Default)]
pub struct Count {
    pub bytes: AtomicU64,
    pub stop: AtomicBool,
}

fn agent(url: &str) -> Agent {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    Agent::config_builder()
        .https_only(url.starts_with("https://"))
        .tls_config(tls)
        .user_agent("VibeView")
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(1800)))
        .build()
        .into()
}

pub fn look(home: &str, channel: Channel, now: &Version) -> Result<Option<Offer>> {
    let url = format!("{home}/{}", channel.path());
    let mut answer = match agent(&url).get(&url).header("Accept", "application/vnd.github+json").call() {
        Ok(answer) => answer,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(ureq::Error::StatusCode(403 | 429)) => bail!(t("GitHub accepts no more requests right now. Try again in an hour.")),
        Err(error) => return Err(error).context(t("GitHub cannot be reached")),
    };
    let list = match channel {
        Channel::Release => vec![answer.body_mut().read_json::<Listed>()?],
        Channel::Dev => answer.body_mut().read_json()?,
    };
    Ok(best(list, channel, now))
}

pub fn fetch(offer: &Offer, target: &Path, count: &Count) -> Result<()> {
    let done = load(offer, target, count);
    if done.is_err() {
        let _ = std::fs::remove_file(target);
    }
    done
}

fn load(offer: &Offer, target: &Path, count: &Count) -> Result<()> {
    let mut file = File::create(target).context(t("Nothing can be written into the folder of VibeView"))?;
    let answer = agent(&offer.url).get(&offer.url).call().context(t("The download could not be started"))?;
    let mut body = answer.into_body().into_reader().take(offer.size + 1);
    let (mut hash, mut chunk) = (Sha256::new(), vec![0; CHUNK]);
    loop {
        ensure!(!count.stop.load(Ordering::Relaxed), t("Cancelled"));
        let size = body.read(&mut chunk).context(t("The download was interrupted"))?;
        if size == 0 {
            break;
        }
        hash.update(&chunk[..size]);
        file.write_all(&chunk[..size])?;
        count.bytes.fetch_add(size as u64, Ordering::Relaxed);
    }
    file.sync_all()?;
    let found: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    ensure!(found == offer.hash, t("The downloaded file is damaged and was thrown away"));
    Ok(())
}
