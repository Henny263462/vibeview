use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::fs;
use std::path::Path;
use vibeview_lang::{t, tf};

pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    let folder = path.parent().context(t("File without a folder"))?;
    let name = path.file_name().context(t("File without a name"))?.to_string_lossy();
    let partial = folder.join(format!(".{name}.vibeview-tmp"));
    let done = fs::write(&partial, data)
        .with_context(|| tf("{} cannot be written", &[&path.display()]))
        .and_then(|()| rename(&partial, path).with_context(|| tf("{} cannot be replaced", &[&path.display()])));
    if done.is_err() {
        let _ = fs::remove_file(&partial);
    }
    done
}

fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last = Ok(());
    for wait in [0, 15, 40, 90, 200] {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        last = fs::rename(from, to);
        if last.is_ok() {
            break;
        }
    }
    last
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut data = serde_json::to_vec_pretty(value)?;
    data.push(b'\n');
    write(path, &data)
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let data = fs::read(path).with_context(|| tf("{} cannot be read", &[&path.display()]))?;
    serde_json::from_slice(&data).with_context(|| tf("{} is damaged", &[&path.display()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_whole_files_and_leaves_no_rest() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("deep/inside/a.json");
        write_json(&path, &vec![1, 2]).unwrap();
        write_json(&path, &vec![3]).unwrap();
        assert_eq!(read_json::<Vec<i32>>(&path).unwrap(), [3]);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }
}
