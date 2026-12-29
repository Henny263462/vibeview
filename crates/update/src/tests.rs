use crate::pick::best;
use crate::*;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::Ordering;

fn version(text: &str) -> Version {
    Version::parse(text).expect("version")
}

fn listed(tag: &str, prerelease: bool) -> serde_json::Value {
    let url = format!("https://example.org/{tag}/{FILE}");
    let asset = serde_json::json!({ "name": FILE, "browser_download_url": url, "size": 3, "digest": "sha256:AB" });
    serde_json::json!({ "tag_name": tag, "html_url": "page", "prerelease": prerelease, "assets": [asset] })
}

fn pick(tags: &[(&str, bool)], channel: Channel, now: &str) -> Option<String> {
    let list: Vec<_> = tags.iter().map(|(tag, early)| listed(tag, *early)).collect();
    let list = serde_json::from_value(list.into()).expect("list");
    best(list, channel, &version(now)).map(|offer| offer.version.to_string())
}

fn serve(status: &'static str, body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("port");
    let home = format!("http://{}", listener.local_addr().expect("address"));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.expect("stream");
            let _ = stream.read(&mut [0; 4096]);
            let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(&body);
        }
    });
    home
}

fn offer(url: String, body: &[u8]) -> Offer {
    let hash = Sha256::digest(body).iter().map(|byte| format!("{byte:02x}")).collect();
    Offer { version: version("9.0.0"), url, hash, size: body.len() as u64, page: String::new() }
}

const TAGS: &[(&str, bool)] = &[("v0.2.1-dev.9", true), ("v0.2.1-dev.10", true), ("v0.2.0", false), ("v0.1.0", false), ("other", false)];

#[test]
fn dev_takes_the_highest_build() {
    assert_eq!(pick(TAGS, Channel::Dev, "0.2.0").as_deref(), Some("0.2.1-dev.10"));
    assert_eq!(pick(TAGS, Channel::Dev, "0.2.1-dev.10"), None);
    assert_eq!(pick(&[("v0.2.1", false), TAGS[0]], Channel::Dev, "0.2.1-dev.9").as_deref(), Some("0.2.1"));
}

#[test]
fn release_never_takes_a_dev_build_or_goes_back() {
    assert_eq!(pick(TAGS, Channel::Release, "0.1.0").as_deref(), Some("0.2.0"));
    assert_eq!(pick(TAGS, Channel::Release, "0.2.1-dev.3"), None);
    assert_eq!(pick(&[("v0.3.0-dev.1", false)], Channel::Release, "0.1.0"), None);
}

#[test]
fn an_offer_needs_the_file_and_its_hash() {
    let mut bare = listed("v2.0.0", false);
    bare["assets"][0]["digest"] = serde_json::Value::Null;
    let list = serde_json::from_value(vec![bare].into()).expect("list");
    assert_eq!(best(list, Channel::Dev, &version("1.0.0")), None);
}

#[test]
fn reads_the_answer_of_each_channel() {
    let one = serve("200 OK", listed("v0.2.0", false).to_string().into_bytes());
    let many = serve("200 OK", serde_json::Value::from(vec![listed("v0.2.1-dev.4", true)]).to_string().into_bytes());
    let now = version("0.1.0");
    assert_eq!(look(&one, Channel::Release, &now).expect("release").expect("offer").hash, "ab");
    assert_eq!(look(&many, Channel::Dev, &now).expect("dev").expect("offer").version, version("0.2.1-dev.4"));
    assert_eq!(look(&serve("404 Not Found", Vec::new()), Channel::Release, &now).expect("none"), None);
    assert!(look(&serve("403 Forbidden", Vec::new()), Channel::Release, &now).is_err());
}

#[test]
fn keeps_only_a_complete_and_genuine_file() {
    let folder = tempfile::tempdir().expect("folder");
    let (body, target) = (vec![7; 400_000], folder.path().join("new"));
    let good = offer(serve("200 OK", body.clone()), &body);
    let count = Count::default();
    fetch(&good, &target, &count).expect("fetch");
    assert_eq!(count.bytes.load(Ordering::Relaxed), 400_000);
    assert_eq!(std::fs::read(&target).expect("file"), body);
    for bad in [Offer { hash: "00".into(), ..good.clone() }, Offer { size: 10, ..good.clone() }] {
        assert!(fetch(&bad, &target, &Count::default()).is_err());
        assert!(!target.exists());
    }
    let stopped = Count { stop: true.into(), ..Count::default() };
    assert!(fetch(&good, &target, &stopped).is_err());
}

#[test]
fn swaps_the_program_and_sweeps_up() {
    let folder = tempfile::tempdir().expect("folder");
    let exe = folder.path().join(FILE);
    std::fs::write(&exe, "one").expect("exe");
    let new = beside(&exe, "new");
    assert!(swap(&exe, &new).is_err());
    assert_eq!(std::fs::read_to_string(&exe).expect("kept"), "one");
    std::fs::write(&new, "two").expect("new");
    swap(&exe, &new).expect("swap");
    assert_eq!(std::fs::read_to_string(&exe).expect("swapped"), "two");
    let fresh = beside(&exe, "new");
    std::fs::write(&fresh, "three").expect("fresh");
    sweep(&exe);
    assert!(fresh.exists() && exe.exists());
    assert_eq!(std::fs::read_dir(folder.path()).expect("folder").count(), 2);
}
